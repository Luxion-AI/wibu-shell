//! Native Pterodactyl Client API + Wings WebSocket client for the Wibu MC Tablet.
//!
//! Pure Rust replacement for SekaiPop's `scripts/pterodactyl/pterodactyl.py`:
//! blocking `ureq` REST calls (run on `spawn_blocking`) and a `tungstenite` console
//! stream that only lives while the tablet is open.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Bumped whenever the selected server / credentials change so the live stream reconnects.
pub static CONFIG_GEN: AtomicU64 = AtomicU64::new(0);

const USER_AGENT: &str = "Wibu-Shell-MC-Tablet/1.0";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PteroConfig {
    #[serde(default)]
    pub url: String,
    #[serde(default, rename = "apiKey")]
    pub api_key: String,
    #[serde(default, rename = "serverId")]
    pub server_id: String,
    #[serde(default, rename = "serverName")]
    pub server_name: String,
}

impl PteroConfig {
    pub fn has_credentials(&self) -> bool {
        !self.url.trim().is_empty() && !self.api_key.trim().is_empty()
    }

    pub fn configured(&self) -> bool {
        self.has_credentials() && !self.server_id.trim().is_empty()
    }

    pub fn masked_key(&self) -> String {
        mask_key(&self.api_key)
    }
}

pub fn mask_key(key: &str) -> String {
    let k = key.trim();
    let n = k.chars().count();
    if n == 0 {
        return String::new();
    }
    if n <= 10 {
        return "*".repeat(n);
    }
    let head: String = k.chars().take(6).collect();
    let tail: String = k.chars().skip(n - 4).collect();
    format!("{head}...{tail}")
}

pub fn norm_url(url: &str) -> String {
    let u = url.trim().trim_end_matches('/');
    if u.is_empty() || u.starts_with("http://") || u.starts_with("https://") {
        u.to_string()
    } else {
        format!("https://{u}")
    }
}

fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join(".config")
        })
}

pub fn config_path() -> PathBuf {
    config_dir().join("wibu-shell").join("pterodactyl.json")
}

/// Loads `~/.config/wibu-shell/pterodactyl.json`.
pub fn load_config() -> PteroConfig {
    let path = config_path();
    if let Ok(raw) = std::fs::read_to_string(&path)
        && let Ok(cfg) = serde_json::from_str::<PteroConfig>(&raw)
    {
        return cfg;
    }
    PteroConfig::default()
}

pub fn save_config(cfg: &PteroConfig) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
    let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    CONFIG_GEN.fetch_add(1, Ordering::SeqCst);
    Ok(())
}

// ===================== Data models =====================

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ServerInfo {
    pub identifier: String,
    pub uuid: String,
    pub name: String,
    pub node: String,
    pub ip: String,
    pub port: u64,
    pub sftp_ip: String,
    pub sftp_port: u64,
    pub memory_limit_mb: u64,
    pub disk_limit_mb: u64,
    pub cpu_limit: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Resources {
    pub state: String,
    pub cpu: f32,
    pub memory_bytes: u64,
    pub memory_limit_bytes: u64,
    pub disk_bytes: u64,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub uptime_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Backup {
    pub uuid: String,
    pub name: String,
    pub bytes: u64,
    pub is_successful: bool,
    pub is_locked: bool,
    pub created_at: String,
    pub completed_at: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileEntry {
    pub name: String,
    pub size: u64,
    pub is_file: bool,
    pub is_symlink: bool,
    pub modified_at: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Schedule {
    pub id: u64,
    pub name: String,
    pub cron: String,
    pub is_active: bool,
    pub is_processing: bool,
    pub last_run_at: String,
    pub next_run_at: String,
    pub tasks: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StartupVar {
    pub name: String,
    pub env_variable: String,
    pub server_value: String,
    pub is_editable: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Startup {
    pub command: String,
    pub vars: Vec<StartupVar>,
}

// ===================== Jobs (blocking, run via spawn_blocking) =====================

#[derive(Debug, Clone)]
pub enum Job {
    Status,
    Servers,
    Power(&'static str),
    Command(String),
    Backups,
    BackupCreate(String),
    BackupLock(String),
    BackupDelete(String),
    BackupRestore(String),
    BackupDownload(String),
    Files(String),
    FileRead(String),
    Schedules,
    ScheduleRun(u64),
    Startup,
    SaveConfig { url: String, key: String, server_id: String },
    SelectServer { id: String, name: String },
}

#[derive(Debug, Clone)]
pub enum JobResult {
    Status(Result<(ServerInfo, Resources), String>),
    Servers(Result<Vec<ServerInfo>, String>),
    Backups(Result<Vec<Backup>, String>),
    Files(String, Result<Vec<FileEntry>, String>),
    FileRead(String, Result<(String, bool), String>),
    Schedules(Result<Vec<Schedule>, String>),
    Startup(Result<Startup, String>),
    Config(Result<(PteroConfig, Vec<ServerInfo>), String>),
    /// Generic action acknowledgement: (ok message | error, follow-up refresh hint)
    Done(Result<String, String>, Refresh),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refresh {
    None,
    Backups,
    Status,
    Schedules,
}

impl Job {
    pub fn run(self) -> JobResult {
        let cfg = load_config();
        match self {
            Job::Status => JobResult::Status(cmd_status(&cfg)),
            Job::Servers => JobResult::Servers(list_servers(&cfg)),
            Job::Power(sig) => JobResult::Done(
                server_post(&cfg, "/power", Some(json!({ "signal": sig })))
                    .map(|_| format!("Signal {sig} terkirim")),
                Refresh::Status,
            ),
            Job::Command(cmd) => JobResult::Done(
                server_post(&cfg, "/command", Some(json!({ "command": cmd })))
                    .map(|_| format!("> {cmd}")),
                Refresh::None,
            ),
            Job::Backups => JobResult::Backups(cmd_backups(&cfg)),
            Job::BackupCreate(name) => {
                let payload = if name.trim().is_empty() {
                    json!({})
                } else {
                    json!({ "name": name.trim() })
                };
                JobResult::Done(
                    server_post(&cfg, "/backups", Some(payload)).map(|_| "Backup dibuat, sedang diproses".into()),
                    Refresh::Backups,
                )
            }
            Job::BackupLock(uuid) => JobResult::Done(
                server_post(&cfg, &format!("/backups/{uuid}/lock"), None).map(|v| {
                    if v["attributes"]["is_locked"].as_bool() == Some(true) {
                        "Backup dikunci".into()
                    } else {
                        "Backup dibuka kuncinya".into()
                    }
                }),
                Refresh::Backups,
            ),
            Job::BackupDelete(uuid) => JobResult::Done(
                server_req(&cfg, "DELETE", &format!("/backups/{uuid}"), None).map(|_| "Backup dihapus".into()),
                Refresh::Backups,
            ),
            Job::BackupRestore(uuid) => JobResult::Done(
                server_post(&cfg, &format!("/backups/{uuid}/restore"), Some(json!({ "truncate": false })))
                    .map(|_| "Restore dimulai".into()),
                Refresh::Status,
            ),
            Job::BackupDownload(uuid) => JobResult::Done(
                server_req(&cfg, "GET", &format!("/backups/{uuid}/download"), None).and_then(|v| {
                    let url = v["attributes"]["url"].as_str().unwrap_or_default().to_string();
                    if url.is_empty() {
                        return Err("URL download tidak tersedia".into());
                    }
                    let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
                    Ok("Download dibuka di browser".into())
                }),
                Refresh::None,
            ),
            Job::Files(dir) => {
                let res = cmd_files(&cfg, &dir);
                JobResult::Files(dir, res)
            }
            Job::FileRead(path) => {
                let res = cmd_file_read(&cfg, &path);
                JobResult::FileRead(path, res)
            }
            Job::Schedules => JobResult::Schedules(cmd_schedules(&cfg)),
            Job::ScheduleRun(id) => JobResult::Done(
                server_post(&cfg, &format!("/schedules/{id}/execute"), None).map(|_| "Schedule dijalankan".into()),
                Refresh::Schedules,
            ),
            Job::Startup => JobResult::Startup(cmd_startup(&cfg)),
            Job::SaveConfig { url, key, server_id } => JobResult::Config(cmd_save_config(&cfg, &url, &key, &server_id)),
            Job::SelectServer { id, name } => {
                let mut next = cfg.clone();
                next.server_id = id;
                next.server_name = name;
                JobResult::Config(save_config(&next).map(|_| (next, Vec::new())))
            }
        }
    }
}

// ===================== HTTP helpers =====================

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .user_agent(USER_AGENT)
        .build()
        .into()
}

fn api_err(status: u16, raw: &str) -> String {
    if let Ok(v) = serde_json::from_str::<Value>(raw)
        && let Some(detail) = v["errors"][0]["detail"].as_str()
    {
        return format!("HTTP {status}: {detail}");
    }
    let snippet: String = raw.trim().chars().take(140).collect();
    if snippet.is_empty() {
        format!("HTTP {status}")
    } else {
        format!("HTTP {status}: {snippet}")
    }
}

fn api_raw(base: &str, key: &str, method: &str, path: &str, payload: Option<Value>, accept_raw: bool) -> Result<String, String> {
    if base.is_empty() || key.is_empty() {
        return Err("Panel URL / Client API Key belum disetel (tab Setup).".into());
    }
    let url = format!("{base}{path}");
    let a = agent();
    let auth = format!("Bearer {key}");
    let accept = if accept_raw { "*/*" } else { "application/json" };
    let result = match method {
        "GET" => a.get(&url).header("Authorization", &auth).header("Accept", accept).call(),
        "DELETE" => a.delete(&url).header("Authorization", &auth).header("Accept", accept).call(),
        "POST" | "PUT" => {
            let body = payload.map(|p| serde_json::to_vec(&p).unwrap_or_default()).unwrap_or_default();
            let req = if method == "POST" { a.post(&url) } else { a.put(&url) };
            req.header("Authorization", &auth)
                .header("Accept", accept)
                .header("Content-Type", "application/json")
                .send(&body[..])
        }
        _ => return Err(format!("method {method} tidak didukung")),
    };
    let mut resp = result.map_err(|e| format!("Koneksi gagal: {e}"))?;
    let status = resp.status().as_u16();
    let raw = resp
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_string()
        .unwrap_or_default();
    if (200..300).contains(&status) {
        Ok(raw)
    } else {
        Err(api_err(status, &raw))
    }
}

fn api_json(cfg_url: &str, key: &str, method: &str, path: &str, payload: Option<Value>) -> Result<Value, String> {
    let raw = api_raw(cfg_url, key, method, path, payload, false)?;
    if raw.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&raw).map_err(|e| format!("JSON tidak valid: {e}"))
}

fn require_server(cfg: &PteroConfig) -> Result<(String, String, String), String> {
    let url = norm_url(&cfg.url);
    let key = cfg.api_key.trim().to_string();
    if url.is_empty() || key.is_empty() {
        return Err("Panel URL / Client API Key belum disetel (tab Setup).".into());
    }
    let sid = cfg.server_id.trim().to_string();
    if sid.is_empty() {
        return Err("Server belum dipilih (tab Setup).".into());
    }
    Ok((url, key, sid))
}

fn server_req(cfg: &PteroConfig, method: &str, sub: &str, payload: Option<Value>) -> Result<Value, String> {
    let (url, key, sid) = require_server(cfg)?;
    api_json(&url, &key, method, &format!("/api/client/servers/{sid}{sub}"), payload)
}

fn server_post(cfg: &PteroConfig, sub: &str, payload: Option<Value>) -> Result<Value, String> {
    server_req(cfg, "POST", sub, payload)
}

fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

fn u(v: &Value) -> u64 {
    v.as_u64()
        .or_else(|| v.as_f64().map(|f| f.max(0.0) as u64))
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        .unwrap_or(0)
}

pub fn parse_server_item(item: &Value) -> ServerInfo {
    let a = &item["attributes"];
    let limits = &a["limits"];
    let mut ip = String::new();
    let mut port = 0;
    if let Some(allocs) = a["relationships"]["allocations"]["data"].as_array() {
        for al in allocs {
            let aa = &al["attributes"];
            if aa["is_default"].as_bool() == Some(true) || ip.is_empty() {
                ip = s(&aa["ip_alias"]);
                if ip.is_empty() {
                    ip = s(&aa["ip"]);
                }
                port = u(&aa["port"]);
            }
        }
    }
    ServerInfo {
        identifier: s(&a["identifier"]),
        uuid: s(&a["uuid"]),
        name: s(&a["name"]),
        node: s(&a["node"]),
        ip,
        port,
        sftp_ip: s(&a["sftp_details"]["ip"]),
        sftp_port: u(&a["sftp_details"]["port"]),
        memory_limit_mb: u(&limits["memory"]),
        disk_limit_mb: u(&limits["disk"]),
        cpu_limit: u(&limits["cpu"]),
    }
}

fn list_servers(cfg: &PteroConfig) -> Result<Vec<ServerInfo>, String> {
    let url = norm_url(&cfg.url);
    let res = api_json(&url, cfg.api_key.trim(), "GET", "/api/client", None)?;
    Ok(res["data"].as_array().map(|d| d.iter().map(parse_server_item).collect()).unwrap_or_default())
}

fn cmd_status(cfg: &PteroConfig) -> Result<(ServerInfo, Resources), String> {
    let info = parse_server_item(&server_req(cfg, "GET", "", None)?);
    let r = server_req(cfg, "GET", "/resources", None)?;
    let attr = &r["attributes"];
    let res = &attr["resources"];
    Ok((
        info.clone(),
        Resources {
            state: s(&attr["current_state"]),
            cpu: res["cpu_absolute"].as_f64().unwrap_or(0.0) as f32,
            memory_bytes: u(&res["memory_bytes"]),
            memory_limit_bytes: info.memory_limit_mb * 1024 * 1024,
            disk_bytes: u(&res["disk_bytes"]),
            rx_bytes: u(&res["network_rx_bytes"]),
            tx_bytes: u(&res["network_tx_bytes"]),
            uptime_ms: u(&res["uptime"]),
        },
    ))
}

fn cmd_backups(cfg: &PteroConfig) -> Result<Vec<Backup>, String> {
    let res = server_req(cfg, "GET", "/backups", None)?;
    let mut out: Vec<Backup> = res["data"]
        .as_array()
        .map(|d| {
            d.iter()
                .map(|it| {
                    let a = &it["attributes"];
                    Backup {
                        uuid: s(&a["uuid"]),
                        name: s(&a["name"]),
                        bytes: u(&a["bytes"]),
                        is_successful: a["is_successful"].as_bool() == Some(true),
                        is_locked: a["is_locked"].as_bool() == Some(true),
                        created_at: s(&a["created_at"]),
                        completed_at: s(&a["completed_at"]),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    // Newest first
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(out)
}

pub fn url_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn cmd_files(cfg: &PteroConfig, dir: &str) -> Result<Vec<FileEntry>, String> {
    let res = server_req(cfg, "GET", &format!("/files/list?directory={}", url_encode(dir)), None)?;
    let mut out: Vec<FileEntry> = res["data"]
        .as_array()
        .map(|d| {
            d.iter()
                .map(|it| {
                    let a = &it["attributes"];
                    FileEntry {
                        name: s(&a["name"]),
                        size: u(&a["size"]),
                        is_file: a["is_file"].as_bool() == Some(true),
                        is_symlink: a["is_symlink"].as_bool() == Some(true),
                        modified_at: s(&a["modified_at"]),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| a.is_file.cmp(&b.is_file).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

fn cmd_file_read(cfg: &PteroConfig, path: &str) -> Result<(String, bool), String> {
    let (url, key, sid) = require_server(cfg)?;
    let mut text = api_raw(
        &url,
        &key,
        "GET",
        &format!("/api/client/servers/{sid}/files/contents?file={}", url_encode(path)),
        None,
        true,
    )?;
    let mut truncated = false;
    if text.len() > 200_000 {
        let mut cut = 200_000;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
        truncated = true;
    }
    Ok((text, truncated))
}

fn cmd_schedules(cfg: &PteroConfig) -> Result<Vec<Schedule>, String> {
    let res = server_req(cfg, "GET", "/schedules?include=tasks", None)?;
    Ok(res["data"]
        .as_array()
        .map(|d| {
            d.iter()
                .map(|it| {
                    let a = &it["attributes"];
                    let c = &a["cron"];
                    let star = |v: &Value| {
                        let t = s(v);
                        if t.is_empty() { "*".to_string() } else { t }
                    };
                    let tasks = a["relationships"]["tasks"]["data"]
                        .as_array()
                        .map(|ts| {
                            ts.iter()
                                .map(|t| {
                                    let ta = &t["attributes"];
                                    format!("{}: {}", s(&ta["action"]), s(&ta["payload"]))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    Schedule {
                        id: u(&a["id"]),
                        name: s(&a["name"]),
                        cron: format!(
                            "{} {} {} {} {}",
                            star(&c["minute"]),
                            star(&c["hour"]),
                            star(&c["day_of_month"]),
                            star(&c["month"]),
                            star(&c["day_of_week"])
                        ),
                        is_active: a["is_active"].as_bool() == Some(true),
                        is_processing: a["is_processing"].as_bool() == Some(true),
                        last_run_at: s(&a["last_run_at"]),
                        next_run_at: s(&a["next_run_at"]),
                        tasks,
                    }
                })
                .collect()
        })
        .unwrap_or_default())
}

fn cmd_startup(cfg: &PteroConfig) -> Result<Startup, String> {
    let res = server_req(cfg, "GET", "/startup", None)?;
    let vars = res["data"]
        .as_array()
        .map(|d| {
            d.iter()
                .map(|it| {
                    let a = &it["attributes"];
                    let mut val = s(&a["server_value"]);
                    if val.is_empty() {
                        val = s(&a["default_value"]);
                    }
                    StartupVar {
                        name: s(&a["name"]),
                        env_variable: s(&a["env_variable"]),
                        server_value: val,
                        is_editable: a["is_editable"].as_bool() == Some(true),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Startup {
        command: s(&res["meta"]["startup_command"]),
        vars,
    })
}

fn cmd_save_config(old: &PteroConfig, url: &str, key: &str, wanted: &str) -> Result<(PteroConfig, Vec<ServerInfo>), String> {
    let url = norm_url(url);
    if url.is_empty() {
        return Err("Panel URL wajib diisi.".into());
    }
    let mut key = key.trim().to_string();
    if (key.is_empty() || key == old.masked_key()) && !old.api_key.is_empty() {
        key = old.api_key.clone();
    }
    if key.is_empty() {
        return Err("Client API Key wajib diisi.".into());
    }
    let res = api_json(&url, &key, "GET", "/api/client", None)?;
    let servers: Vec<ServerInfo> = res["data"].as_array().map(|d| d.iter().map(parse_server_item).collect()).unwrap_or_default();
    let wanted = wanted.trim();
    let chosen = if wanted.is_empty() {
        servers.first().cloned().ok_or("Login berhasil, tapi tidak ada server di akun ini.")?
    } else if let Some(s) = servers.iter().find(|s| s.identifier == wanted) {
        s.clone()
    } else {
        parse_server_item(&api_json(&url, &key, "GET", &format!("/api/client/servers/{wanted}"), None)?)
    };
    let cfg = PteroConfig {
        url,
        api_key: key,
        server_id: chosen.identifier,
        server_name: chosen.name,
    };
    save_config(&cfg)?;
    Ok((cfg, servers))
}

// ===================== Live Wings WebSocket stream =====================

#[derive(Debug, Clone)]
pub enum StreamEvent {
    Connected,
    Console(Vec<String>),
    Status(String),
    Stats(Resources),
    Error(String),
}

/// Strips ANSI escape sequences / control chars from Wings console output.
pub fn clean_line(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            match chars.peek() {
                Some('[') => {
                    chars.next();
                    for n in chars.by_ref() {
                        if ('@'..='~').contains(&n) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(n) = chars.next() {
                        if n == '\u{7}' {
                            break;
                        }
                        if n == '\u{1b}' {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {
                    chars.next();
                }
            }
            continue;
        }
        if c == '\r' || (c.is_control() && c != '\t') {
            continue;
        }
        if c == '\t' {
            out.push_str("    ");
        } else {
            out.push(c);
        }
    }
    out.trim_end().to_string()
}

trait WsIo: Read + Write + Send {}
impl<T: Read + Write + Send> WsIo for T {}

#[allow(deprecated)]
fn tls_config() -> Result<Arc<rustls::ClientConfig>, String> {
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("rustls protocol versions: {e}"))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(cfg))
}

fn ws_credentials(cfg: &PteroConfig) -> Result<(String, String), String> {
    let v = server_req(cfg, "GET", "/websocket", None)?;
    let token = s(&v["data"]["token"]);
    let socket = s(&v["data"]["socket"]);
    if token.is_empty() || socket.is_empty() {
        return Err("Token WebSocket Pterodactyl kosong".into());
    }
    Ok((token, socket))
}

type Ws = tungstenite::WebSocket<Box<dyn WsIo>>;

fn ws_connect(socket_url: &str, origin: &str) -> Result<(Ws, TcpStream), String> {
    use tungstenite::client::IntoClientRequest;
    let parsed = socket_url
        .split_once("://")
        .ok_or_else(|| format!("URL socket tidak valid: {socket_url}"))?;
    let tls = parsed.0.eq_ignore_ascii_case("wss");
    let host_port = parsed.1.split('/').next().unwrap_or_default();
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => (h.to_string(), p.parse::<u16>().unwrap_or(443)),
        _ => (host_port.to_string(), if tls { 443 } else { 80 }),
    };
    use std::net::ToSocketAddrs;
    let addrs = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| format!("WS resolve: {e}"))?;
    let mut tcp_opt = None;
    let mut last_err = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, Duration::from_secs(10)) {
            Ok(s) => {
                tcp_opt = Some(s);
                break;
            }
            Err(e) => last_err = Some(e),
        }
    }
    let tcp = tcp_opt.ok_or_else(|| {
        format!(
            "WS connect: {}",
            last_err
                .map(|e| e.to_string())
                .unwrap_or_else(|| "no addresses resolved".into())
        )
    })?;
    tcp.set_read_timeout(Some(Duration::from_secs(20))).ok();
    tcp.set_nodelay(true).ok();
    let watch = tcp.try_clone().map_err(|e| e.to_string())?;
    let io: Box<dyn WsIo> = if tls {
        let name = rustls::pki_types::ServerName::try_from(host.clone()).map_err(|e| e.to_string())?;
        let conn = rustls::ClientConnection::new(tls_config()?, name).map_err(|e| e.to_string())?;
        Box::new(rustls::StreamOwned::new(conn, tcp))
    } else {
        Box::new(tcp)
    };
    let mut req = socket_url.into_client_request().map_err(|e| e.to_string())?;
    if let Ok(o) = origin.parse() {
        req.headers_mut().insert("Origin", o);
    }
    if let Ok(ua) = USER_AGENT.parse() {
        req.headers_mut().insert("User-Agent", ua);
    }
    let (ws, _resp) = tungstenite::client(req, io).map_err(|e| format!("WS handshake: {e}"))?;
    Ok((ws, watch))
}

fn send_json(ws: &mut Ws, v: Value) -> Result<(), String> {
    ws.send(tungstenite::Message::text(v.to_string())).map_err(|e| e.to_string())
}

/// Blocking stream loop. `emit` returns `false` when the receiver is gone (tablet closed) -> exit.
pub fn run_stream(mut emit: impl FnMut(StreamEvent) -> bool) {
    loop {
        let gen0 = CONFIG_GEN.load(Ordering::SeqCst);
        let cfg = load_config();
        if !cfg.configured() {
            if !emit(StreamEvent::Error("Belum dikonfigurasi — buka tab Setup".into())) {
                return;
            }
            // Wait for a config change
            for _ in 0..40 {
                std::thread::sleep(Duration::from_millis(250));
                if CONFIG_GEN.load(Ordering::SeqCst) != gen0 {
                    break;
                }
            }
            continue;
        }
        let res = (|| -> Result<bool, String> {
            let (token, sock) = ws_credentials(&cfg)?;
            let (mut ws, _watch) = ws_connect(&sock, &norm_url(&cfg.url))?;
            send_json(&mut ws, json!({ "event": "auth", "args": [token] }))?;
            if !emit(StreamEvent::Connected) {
                return Ok(false);
            }
            loop {
                if CONFIG_GEN.load(Ordering::SeqCst) != gen0 {
                    let _ = ws.close(None);
                    return Ok(true);
                }
                let msg = match ws.read() {
                    Ok(m) => m,
                    Err(tungstenite::Error::Io(e))
                        if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) =>
                    {
                        // keepalive + liveness check of the receiver
                        ws.send(tungstenite::Message::Ping(Vec::new().into())).map_err(|e| e.to_string())?;
                        if !emit(StreamEvent::Console(Vec::new())) {
                            return Ok(false);
                        }
                        continue;
                    }
                    Err(e) => return Err(format!("WS: {e}")),
                };
                let text = match msg {
                    tungstenite::Message::Text(t) => t.to_string(),
                    tungstenite::Message::Close(_) => return Err("WS ditutup server".into()),
                    _ => continue,
                };
                let Ok(v) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                let ev = v["event"].as_str().unwrap_or_default();
                let args = &v["args"];
                let alive = match ev {
                    "auth success" => {
                        send_json(&mut ws, json!({ "event": "send logs", "args": [null] }))?;
                        send_json(&mut ws, json!({ "event": "send stats", "args": [null] }))?;
                        true
                    }
                    "console output" | "install output" => {
                        let raw = s(&args[0]);
                        let lines: Vec<String> = raw.lines().map(clean_line).collect();
                        emit(StreamEvent::Console(lines))
                    }
                    "status" => emit(StreamEvent::Status(s(&args[0]))),
                    "stats" => {
                        let st: Value = match &args[0] {
                            Value::String(raw) => serde_json::from_str(raw).unwrap_or(Value::Null),
                            other => other.clone(),
                        };
                        emit(StreamEvent::Stats(Resources {
                            state: s(&st["state"]),
                            cpu: st["cpu_absolute"].as_f64().unwrap_or(0.0) as f32,
                            memory_bytes: u(&st["memory_bytes"]),
                            memory_limit_bytes: u(&st["memory_limit_bytes"]),
                            disk_bytes: u(&st["disk_bytes"]),
                            rx_bytes: u(&st["network"]["rx_bytes"]),
                            tx_bytes: u(&st["network"]["tx_bytes"]),
                            uptime_ms: u(&st["uptime"]),
                        }))
                    }
                    "token expiring" | "token expired" => {
                        let (tok, _) = ws_credentials(&cfg)?;
                        send_json(&mut ws, json!({ "event": "auth", "args": [tok] }))?;
                        true
                    }
                    "daemon error" | "jwt error" => emit(StreamEvent::Error(s(&args[0]))),
                    _ => true,
                };
                if !alive {
                    let _ = ws.close(None);
                    return Ok(false);
                }
            }
        })();
        match res {
            Ok(true) => continue,
            Ok(false) => return,
            Err(e) => {
                if !emit(StreamEvent::Error(e)) {
                    return;
                }
            }
        }
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(250));
            if CONFIG_GEN.load(Ordering::SeqCst) != gen0 {
                break;
            }
        }
    }
}

// ===================== Minecraft console telemetry =====================

#[derive(Debug, Clone, PartialEq)]
pub struct McTelemetry {
    pub online: u32,
    pub max: u32,
    pub players: Vec<String>,
    pub tps: f32,
    pub world_time: &'static str,
    pub weather: &'static str,
}

impl Default for McTelemetry {
    fn default() -> Self {
        Self {
            online: 0,
            max: 20,
            players: Vec::new(),
            tps: 20.0,
            world_time: "DAY",
            weather: "CLEAR",
        }
    }
}

fn lower_find<'a>(hay: &'a str, needle: &str) -> Option<(usize, &'a str)> {
    let lh = hay.to_ascii_lowercase();
    lh.find(needle).map(|i| (i, &hay[i + needle.len()..]))
}

fn leading_number(s: &str) -> Option<(u32, &str)> {
    let t = s.trim_start();
    let end = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
    if end == 0 {
        return None;
    }
    t[..end].parse().ok().map(|n| (n, &t[end..]))
}

fn player_before(line: &str, marker: &str) -> Option<String> {
    let (idx, _) = lower_find(line, marker)?;
    let head = line[..idx].trim_end();
    let name = head.rsplit(|c: char| c.is_whitespace() || c == ':' || c == ']').next()?.trim();
    let valid = (2..=16).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then(|| name.to_string())
}

impl McTelemetry {
    /// Port of SekaiPop `PterodactylService.parsePlayersFromLine`.
    pub fn ingest(&mut self, line: &str) {
        // "There are 2 of a max of 20 players online: A, B" / "There are 0 out of maximum 15 players online."
        if let Some((_, rest)) = lower_find(line, "there are ")
            && let Some((n, rest)) = leading_number(rest)
        {
            let rest_l = rest.to_ascii_lowercase();
            let max_part = if let Some(r) = rest_l.strip_prefix(" of a max of ") {
                Some(&rest[rest.len() - r.len()..])
            } else if let Some(r) = rest_l.strip_prefix(" out of maximum ") {
                Some(&rest[rest.len() - r.len()..])
            } else {
                rest_l.strip_prefix('/').map(|r| &rest[rest.len() - r.len()..])
            };
            if let Some(mp) = max_part
                && let Some((m, tail)) = leading_number(mp)
                && tail.to_ascii_lowercase().contains("players online")
            {
                self.online = n;
                self.max = m.max(1);
                let names = tail.split_once(':').map(|(_, r)| r.trim()).unwrap_or("");
                self.players = names
                    .split(',')
                    .map(|p| p.trim().trim_end_matches('.').to_string())
                    .filter(|p| !p.is_empty())
                    .collect();
                return;
            }
        }
        if let Some(p) = player_before(line, " joined the game") {
            if !self.players.contains(&p) {
                self.players.push(p);
            }
            self.online = self.online.max(self.players.len() as u32);
        } else if let Some(p) = player_before(line, " left the game") {
            self.players.retain(|n| n != &p);
            self.online = self.players.len() as u32;
        }
        // "TPS from last 1m, 5m, 15m: *20.0, 20.0, 20.0"
        if let Some((_, rest)) = lower_find(line, "tps")
            && let Some((_, after)) = rest.split_once(':')
        {
            let t = after.trim_start().trim_start_matches('*');
            let end = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
            if let Ok(v) = t[..end].parse::<f32>() {
                self.tps = v.clamp(0.0, 20.0);
            }
        }
        let l = line.to_ascii_lowercase();
        if l.contains("set the weather to clear") || l.contains("weather clear") {
            self.weather = "CLEAR";
        } else if l.contains("set the weather to rain") || l.contains("weather rain") {
            self.weather = "RAIN";
        } else if l.contains("set the weather to thunder") || l.contains("weather thunder") {
            self.weather = "THUNDER";
        }
        if ["set the time to 1000", "set the time to 6000", "time set day", "time set noon"]
            .iter()
            .any(|m| l.contains(m))
        {
            self.world_time = "DAY";
        } else if ["set the time to 13000", "set the time to 18000", "time set night", "time set midnight"]
            .iter()
            .any(|m| l.contains(m))
        {
            self.world_time = "NIGHT";
        }
    }
}

// ===================== Formatting helpers =====================

pub fn fmt_bytes(b: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else {
        format!("{v:.2} {}", UNITS[i])
    }
}

pub fn fmt_uptime(ms: u64) -> String {
    let total = ms / 1000;
    let (d, h, m, sec) = (total / 86_400, (total / 3600) % 24, (total / 60) % 60, total % 60);
    if d > 0 {
        format!("{d}d {h}h {m}m")
    } else if h > 0 {
        format!("{h}h {m}m {sec}s")
    } else {
        format!("{m}m {sec}s")
    }
}

/// "2026-12-12T04:00:12+00:00" -> "2026-12-12 04:00:12"
pub fn fmt_iso(ts: &str) -> String {
    if let Some(prefix) = ts.get(..19) {
        prefix.replace('T', " ")
    } else {
        ts.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minecraft_console_telemetry() {
        let mut t = McTelemetry::default();
        t.ingest("[13:10:21 INFO]: There are 0 out of maximum 15 players online.");
        assert_eq!((t.online, t.max), (0, 15));
        t.ingest("[13:11:00 INFO]: There are 2 of a max of 20 players online: Steve, Alex");
        assert_eq!((t.online, t.max), (2, 20));
        assert_eq!(t.players, vec!["Steve".to_string(), "Alex".to_string()]);
        t.ingest("[13:12:00 INFO]: KhlillSixteen joined the game");
        assert!(t.players.contains(&"KhlillSixteen".to_string()));
        assert_eq!(t.online, 3);
        t.ingest("[13:08:38 INFO]: System chat: Steve left the game");
        assert!(!t.players.contains(&"Steve".to_string()));
        t.ingest("[13:00:00 INFO]: TPS from last 1m, 5m, 15m: *19.5, 20.0, 20.0");
        assert!((t.tps - 19.5).abs() < 0.01);
        t.ingest("Set the weather to rain");
        assert_eq!(t.weather, "RAIN");
        t.ingest("Set the time to 13000");
        assert_eq!(t.world_time, "NIGHT");
    }

    #[test]
    fn cleans_ansi_and_formats() {
        assert_eq!(clean_line("\u{1b}[33m[INFO]\u{1b}[0m hello\r"), "[INFO] hello");
        assert_eq!(mask_key("ptlc_abcdefghijklmnop"), "ptlc_a...mnop");
        assert_eq!(fmt_bytes(3_693_000_000), "3.44 GiB");
        assert_eq!(fmt_uptime(6_321_000), "1h 45m 21s");
        assert_eq!(url_encode("/plugins/a b"), "%2Fplugins%2Fa%20b");
        assert_eq!(norm_url("panel.alstore.space/"), "https://panel.alstore.space");
    }
}
