use std::collections::HashMap;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::process::Command;
use tokio::sync::{RwLock, mpsc, oneshot};
use tokio::task::AbortHandle;
use wibu_proto::{PolkitPromptInfo, Request, ui_socket_path};
use zbus::{OwnedVariant, Variant};

const HELPER_PATH: &str = "/usr/lib/polkit-1/polkit-agent-helper-1";
const HELPER_SOCKET_PATH: &str = "/run/polkit/agent-helper.socket";
const AGENT_OBJ_PATH: &str = "/org/wibushell/PolkitAgent";

struct ActiveAuth {
    info: PolkitPromptInfo,
    demo: bool,
    stdin_tx: Option<mpsc::Sender<String>>,
    done_tx: Option<oneshot::Sender<bool>>,
    child_pid: Option<u32>,
    abort_handles: Vec<AbortHandle>,
}

#[derive(Default)]
pub struct PolkitStore {
    active: Option<ActiveAuth>,
}

impl PolkitStore {
    pub fn current(&self) -> Option<PolkitPromptInfo> {
        self.active.as_ref().map(|a| a.info.clone())
    }

    pub fn start_demo(&mut self) -> PolkitPromptInfo {
        let user = std::env::var("USER").unwrap_or_else(|_| "luxion".into());
        let info = PolkitPromptInfo {
            cookie: "demo-cookie".into(),
            action_id: "org.wibushell.demo.authenticate".into(),
            message: "Autentikasi diperlukan untuk mengubah konfigurasi sistem Wibu-Shell".into(),
            icon_name: "dialog-password".into(),
            user,
            prompt: "Password".into(),
            echo_on: false,
            failed: false,
            error: String::new(),
            busy: false,
        };
        self.active = Some(ActiveAuth {
            info: info.clone(),
            demo: true,
            stdin_tx: None,
            done_tx: None,
            child_pid: None,
            abort_handles: Vec::new(),
        });
        info
    }

    pub fn cancel_cookie(&mut self, cookie: &str) -> bool {
        let matches = self
            .active
            .as_ref()
            .map(|a| cookie.is_empty() || a.info.cookie == cookie)
            .unwrap_or(false);
        if !matches {
            return false;
        }
        if let Some(mut act) = self.active.take() {
            // Drop sender first and abort reader/writer so socket-activated helpers see EOF promptly.
            act.stdin_tx.take();
            for h in act.abort_handles.drain(..) {
                h.abort();
            }
            if let Some(pid) = act.child_pid {
                let _ = std::process::Command::new("kill")
                    .args(["-TERM", &pid.to_string()])
                    .status();
            }
            if let Some(tx) = act.done_tx.take() {
                let _ = tx.send(false);
            }
        }
        true
    }
}

pub async fn trigger_ui_polkit(show: bool) {
    if cfg!(test) {
        return;
    }
    let sock = ui_socket_path();
    let Ok(mut stream) = UnixStream::connect(&sock).await else {
        return;
    };
    let req = if show {
        Request::UiShow {
            panel: "polkit".into(),
            title: None,
            value: None,
        }
    } else {
        Request::UiClose {
            panel: Some("polkit".into()),
        }
    };
    if let Ok(mut line) = serde_json::to_string(&req) {
        line.push('\n');
        let _ = stream.write_all(line.as_bytes()).await;
    }
}

pub async fn respond(store: &Arc<RwLock<PolkitStore>>, cookie: &str, response: String) -> Result<String, String> {
    let (demo, stdin_tx) = {
        let mut st = store.write().await;
        let Some(act) = st.active.as_mut() else {
            return Err("tidak ada sesi autentikasi aktif".into());
        };
        if !cookie.is_empty() && act.info.cookie != cookie {
            return Err("cookie autentikasi tidak cocok".into());
        }
        if act.demo {
            if response.trim().is_empty() {
                act.info.failed = true;
                act.info.error = "Password kosong — coba lagi (mode demo)".into();
                return Ok("retry".into());
            }
            st.active = None;
            (true, None)
        } else {
            act.info.busy = true;
            act.info.failed = false;
            act.info.error.clear();
            (false, act.stdin_tx.clone())
        }
    };

    if demo {
        trigger_ui_polkit(false).await;
        return Ok("authenticated".into());
    }

    if let Some(tx) = stdin_tx {
        tx.send(response)
            .await
            .map_err(|_| "gagal mengirim password ke polkit helper".to_string())?;
        Ok("submitted".into())
    } else {
        Err("polkit helper belum siap".into())
    }
}

fn username_for_uid(uid: u32) -> String {
    if let Ok(raw) = std::fs::read_to_string("/etc/passwd") {
        let needle = format!(":{uid}:");
        for line in raw.lines() {
            if line.contains(&needle) {
                let mut cols = line.split(':');
                if let (Some(name), Some(_), Some(u)) = (cols.next(), cols.next(), cols.next())
                    && u.parse::<u32>().ok() == Some(uid)
                {
                    return name.to_string();
                }
            }
        }
    }
    std::env::var("USER").unwrap_or_else(|_| "root".into())
}

fn extract_user(identities: &[(String, HashMap<String, OwnedVariant>)]) -> String {
    for (kind, map) in identities {
        if kind == "unix-user"
            && let Some(uid_val) = map.get("uid")
            && let Ok(uid) = u32::try_from(uid_val)
        {
            return username_for_uid(uid);
        }
    }
    std::env::var("USER").unwrap_or_else(|_| "root".into())
}

fn detect_session_id() -> Option<String> {
    if let Ok(id) = std::env::var("XDG_SESSION_ID")
        && !id.trim().is_empty()
    {
        return Some(id.trim().to_string());
    }
    if let Ok(out) = std::process::Command::new("loginctl")
        .args(["show-user", &std::env::var("USER").unwrap_or_default(), "-p", "Display", "--value"])
        .output()
    {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}

type HelperRead = Pin<Box<dyn AsyncRead + Send>>;
type HelperWrite = Pin<Box<dyn AsyncWrite + Send>>;

async fn connect_polkit_helper(
    user: &str,
    cookie: &str,
    socket_path: &str,
) -> Result<(HelperRead, HelperWrite, Option<tokio::process::Child>, bool), String> {
    // Polkit 127/128+ uses systemd socket activation instead of a setuid-root helper binary.
    if std::path::Path::new(socket_path).exists() {
        match UnixStream::connect(socket_path).await {
            Ok(stream) => {
                let (read_half, mut write_half) = stream.into_split();
                // Socket-activated protocol expects `user\n` then `cookie\n` before PAM messages.
                write_half
                    .write_all(format!("{user}\n{cookie}\n").as_bytes())
                    .await
                    .map_err(|e| format!("write polkit socket preamble: {e}"))?;
                write_half
                    .flush()
                    .await
                    .map_err(|e| format!("flush polkit socket preamble: {e}"))?;
                return Ok((Box::pin(read_half), Box::pin(write_half), None, true));
            }
            Err(e) => {
                eprintln!("[wibud:polkit] socket {socket_path} unavailable ({e}), falling back to setuid helper");
            }
        }
    }

    let mut child = Command::new(HELPER_PATH)
        .arg(user)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn polkit helper: {e}"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "helper stdin missing".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "helper stdout missing".to_string())?;
    if let Some(stderr) = child.stderr.take() {
        tokio::spawn(async move {
            let mut err_lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = err_lines.next_line().await {
                eprintln!("[wibud:polkit-helper] {line}");
            }
        });
    }
    // Legacy setuid helper takes `user` via argv and `cookie\n` as the first stdin line.
    stdin
        .write_all(format!("{cookie}\n").as_bytes())
        .await
        .map_err(|e| format!("write polkit cookie: {e}"))?;
    stdin
        .flush()
        .await
        .map_err(|e| format!("flush polkit cookie: {e}"))?;
    Ok((Box::pin(stdout), Box::pin(stdin), Some(child), false))
}

/// Drives one polkit helper exchange (shared between D-Bus agent and unit tests).
#[allow(clippy::too_many_arguments)]
async fn drive_helper_exchange(
    store: Arc<RwLock<PolkitStore>>,
    info: PolkitPromptInfo,
    reader: HelperRead,
    mut writer: HelperWrite,
    mut child: Option<tokio::process::Child>,
    is_socket: bool,
) -> bool {
    let cookie_reader = info.cookie.clone();
    let pid = child.as_ref().and_then(|c| c.id());
    let (stdin_tx, mut stdin_rx) = mpsc::channel::<String>(4);
    let writer_task = tokio::spawn(async move {
        while let Some(resp) = stdin_rx.recv().await {
            if writer.write_all(format!("{resp}\n").as_bytes()).await.is_err() {
                break;
            }
            if writer.flush().await.is_err() {
                break;
            }
        }
    });
    let writer_abort = writer_task.abort_handle();

    let (done_tx, done_rx) = oneshot::channel::<bool>();
    let store_reader = store.clone();
    let reader_task = tokio::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        let mut ok = false;
        while let Ok(Some(line)) = lines.next_line().await {
            let mut st = store_reader.write().await;
            let Some(act) = st.active.as_mut() else {
                break;
            };
            if act.info.cookie != cookie_reader {
                break;
            }
            if let Some(p) = line.strip_prefix("PAM_PROMPT_ECHO_OFF ") {
                act.info.prompt = p.trim().trim_end_matches(':').to_string();
                act.info.echo_on = false;
                act.info.busy = false;
                drop(st);
                trigger_ui_polkit(true).await;
            } else if let Some(p) = line.strip_prefix("PAM_PROMPT_ECHO_ON ") {
                act.info.prompt = p.trim().trim_end_matches(':').to_string();
                act.info.echo_on = true;
                act.info.busy = false;
                drop(st);
                trigger_ui_polkit(true).await;
            } else if let Some(msg) = line.strip_prefix("PAM_ERROR_MSG ") {
                let err_msg = msg.trim().to_string();
                eprintln!("[wibud:polkit] PAM_ERROR_MSG: {err_msg}");
                act.info.failed = true;
                act.info.error = err_msg;
                act.info.busy = false;
                drop(st);
                trigger_ui_polkit(true).await;
            } else if line.trim() == "SUCCESS" {
                ok = true;
                break;
            } else if line.trim() == "FAILURE" {
                eprintln!(
                    "[wibud:polkit] helper returned FAILURE (mode={})",
                    if is_socket { "socket" } else { "setuid" }
                );
                act.info.failed = true;
                if act.info.error.is_empty() {
                    act.info.error = "Autentikasi gagal — password salah".into();
                }
                act.info.busy = false;
                break;
            }
        }
        writer_abort.abort();
        if let Some(mut c) = child.take() {
            let _ = c.wait().await;
        }
        let mut st = store_reader.write().await;
        if st
            .active
            .as_ref()
            .is_some_and(|a| a.info.cookie == cookie_reader)
            && let Some(mut act) = st.active.take()
            && let Some(tx) = act.done_tx.take()
        {
            let _ = tx.send(ok);
        }
        drop(st);
        trigger_ui_polkit(false).await;
    });
    let reader_abort = reader_task.abort_handle();

    {
        let mut st = store.write().await;
        st.cancel_cookie("");
        st.active = Some(ActiveAuth {
            info,
            demo: false,
            stdin_tx: Some(stdin_tx),
            done_tx: Some(done_tx),
            child_pid: pid,
            abort_handles: vec![reader_abort, writer_task.abort_handle()],
        });
    }
    trigger_ui_polkit(true).await;

    matches!(done_rx.await, Ok(true))
}

struct PolkitAgent {
    store: Arc<RwLock<PolkitStore>>,
}

#[zbus::interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl PolkitAgent {
    #[allow(clippy::too_many_arguments)]
    async fn begin_authentication(
        &self,
        action_id: String,
        message: String,
        icon_name: String,
        _details: HashMap<String, String>,
        cookie: String,
        identities: Vec<(String, HashMap<String, OwnedVariant>)>,
    ) -> zbus::fdo::Result<()> {
        let user = extract_user(&identities);
        let (reader, writer, child, is_socket) =
            connect_polkit_helper(&user, &cookie, HELPER_SOCKET_PATH)
                .await
                .map_err(|e| {
                    eprintln!("[wibud:polkit] {e}");
                    zbus::fdo::Error::Failed(e)
                })?;

        let info = PolkitPromptInfo {
            cookie,
            action_id,
            message,
            icon_name,
            user,
            prompt: "Password".into(),
            echo_on: false,
            failed: false,
            error: String::new(),
            busy: false,
        };

        if drive_helper_exchange(self.store.clone(), info, reader, writer, child, is_socket).await {
            Ok(())
        } else {
            Err(zbus::fdo::Error::Failed("Dismissed".into()))
        }
    }

    async fn cancel_authentication(&self, cookie: String) -> zbus::fdo::Result<()> {
        if self.store.write().await.cancel_cookie(&cookie) {
            trigger_ui_polkit(false).await;
        }
        Ok(())
    }
}

/// Exports the Polkit AuthenticationAgent on System D-Bus and registers for the active session.
/// Politely retries if another polkit agent currently owns the session.
pub async fn run_polkit_agent(store: Arc<RwLock<PolkitStore>>) {
    let Ok(conn) = zbus::Connection::system().await else {
        return;
    };
    let agent = PolkitAgent { store };
    if conn.object_server().at(AGENT_OBJ_PATH, agent).await.is_err() {
        return;
    }
    let Some(session_id) = detect_session_id() else {
        return;
    };
    let Ok(proxy) = zbus::Proxy::new(
        &conn,
        "org.freedesktop.PolicyKit1",
        "/org/freedesktop/PolicyKit1/Authority",
        "org.freedesktop.PolicyKit1.Authority",
    )
    .await
    else {
        return;
    };

    let mut subject_details: HashMap<&str, Variant<'_>> = HashMap::new();
    subject_details.insert("session-id", Variant::from(session_id.as_str()));
    let subject = ("unix-session", subject_details);
    let locale = std::env::var("LANG").unwrap_or_else(|_| "en_US.UTF-8".into());

    loop {
        match proxy
            .call::<_, _, ()>(
                "RegisterAuthenticationAgent",
                &(&subject, locale.as_str(), AGENT_OBJ_PATH),
            )
            .await
        {
            Ok(()) => {
                eprintln!("[wibud:polkit] registered agent for session {session_id}");
                std::future::pending::<()>().await;
            }
            Err(e) => {
                eprintln!("[wibud:polkit] RegisterAuthenticationAgent deferred: {e}");
                tokio::time::sleep(Duration::from_secs(8)).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::UnixListener;

    #[tokio::test]
    async fn socket_activated_helper_sends_user_cookie_and_handles_success() {
        let sock_path = std::env::temp_dir().join(format!(
            "wibu-polkit-test-{}-{}.sock",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::remove_file(&sock_path);
        let listener = UnixListener::bind(&sock_path).expect("bind test unix socket");
        let sock_str = sock_path.to_string_lossy().to_string();

        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            let (r, mut w) = stream.into_split();
            let mut lines = BufReader::new(r).lines();
            let user = lines.next_line().await.expect("read user").expect("user line");
            let cookie = lines
                .next_line()
                .await
                .expect("read cookie")
                .expect("cookie line");
            assert_eq!(user, "alice");
            assert_eq!(cookie, "tok-123");
            w.write_all(b"PAM_PROMPT_ECHO_OFF Password: \n")
                .await
                .expect("prompt");
            let pw = lines.next_line().await.expect("read pw").expect("pw line");
            assert_eq!(pw, "hunter2");
            w.write_all(b"SUCCESS\n").await.expect("success");
        });

        let (reader, writer, child, is_socket) =
            connect_polkit_helper("alice", "tok-123", &sock_str)
                .await
                .expect("connect helper");
        assert!(is_socket);
        assert!(child.is_none());

        let store = Arc::new(RwLock::new(PolkitStore::default()));
        let info = PolkitPromptInfo {
            cookie: "tok-123".into(),
            action_id: "org.freedesktop.policykit.exec".into(),
            message: "test".into(),
            icon_name: "dialog-password".into(),
            user: "alice".into(),
            prompt: "Password".into(),
            echo_on: false,
            failed: false,
            error: String::new(),
            busy: false,
        };
        let s2 = store.clone();
        let exch = tokio::spawn(async move {
            drive_helper_exchange(s2, info, reader, writer, child, is_socket).await
        });

        tokio::time::sleep(Duration::from_millis(50)).await;
        let res = respond(&store, "tok-123", "hunter2".into()).await;
        assert!(res.is_ok());
        assert!(exch.await.expect("exchange join"));
        server.await.expect("server join");
        let _ = std::fs::remove_file(&sock_path);
    }
}
