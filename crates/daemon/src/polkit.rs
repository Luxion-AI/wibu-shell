use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::process::Command;
use tokio::sync::{RwLock, mpsc, oneshot};
use wibu_proto::{PolkitPromptInfo, Request, ui_socket_path};
use zbus::{OwnedVariant, Variant};

const HELPER_PATH: &str = "/usr/lib/polkit-1/polkit-agent-helper-1";
const AGENT_OBJ_PATH: &str = "/org/wibushell/PolkitAgent";

struct ActiveAuth {
    info: PolkitPromptInfo,
    demo: bool,
    stdin_tx: Option<mpsc::Sender<String>>,
    done_tx: Option<oneshot::Sender<bool>>,
    child_pid: Option<u32>,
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
        let mut child = Command::new(HELPER_PATH)
            .arg(&user)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| zbus::fdo::Error::Failed(format!("spawn polkit helper: {e}")))?;

        let pid = child.id();
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| zbus::fdo::Error::Failed("helper stdin missing".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| zbus::fdo::Error::Failed("helper stdout missing".into()))?;

        // First line to polkit-agent-helper-1 is always the cookie.
        let _ = stdin.write_all(format!("{cookie}\n").as_bytes()).await;
        let _ = stdin.flush().await;

        let (stdin_tx, mut stdin_rx) = mpsc::channel::<String>(4);
        tokio::spawn(async move {
            while let Some(resp) = stdin_rx.recv().await {
                if stdin.write_all(format!("{resp}\n").as_bytes()).await.is_err() {
                    break;
                }
                let _ = stdin.flush().await;
            }
        });

        let (done_tx, done_rx) = oneshot::channel::<bool>();
        let info = PolkitPromptInfo {
            cookie: cookie.clone(),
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
        {
            let mut st = self.store.write().await;
            st.cancel_cookie("");
            st.active = Some(ActiveAuth {
                info,
                demo: false,
                stdin_tx: Some(stdin_tx),
                done_tx: Some(done_tx),
                child_pid: pid,
            });
        }
        trigger_ui_polkit(true).await;

        let store_reader = self.store.clone();
        let cookie_reader = cookie.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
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
                    act.info.failed = true;
                    act.info.error = msg.trim().to_string();
                    act.info.busy = false;
                    drop(st);
                    trigger_ui_polkit(true).await;
                } else if line.trim() == "SUCCESS" {
                    ok = true;
                    break;
                } else if line.trim() == "FAILURE" {
                    act.info.failed = true;
                    if act.info.error.is_empty() {
                        act.info.error = "Autentikasi gagal — password salah".into();
                    }
                    act.info.busy = false;
                    break;
                }
            }
            let _ = child.wait().await;
            let mut st = store_reader.write().await;
            if let Some(mut act) = st.active.take()
                && let Some(tx) = act.done_tx.take()
            {
                let _ = tx.send(ok);
            }
            drop(st);
            trigger_ui_polkit(false).await;
        });

        match done_rx.await {
            Ok(true) => Ok(()),
            _ => Err(zbus::fdo::Error::Failed("Dismissed".into())),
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
/// Politely retries if another agent (like `qs -c sekaipop`) currently owns the session.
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
                std::future::pending::<()>().await;
            }
            Err(_) => {
                tokio::time::sleep(Duration::from_secs(8)).await;
            }
        }
    }
}
