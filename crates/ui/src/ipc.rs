use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use wibu_proto::{
    AppEntry, LaptopStatus, NiriSnapshot, Request, Response, ThemePalette, daemon_socket_path,
    ui_socket_path,
};

pub fn send_ui_ipc(req: &Request) -> bool {
    let Ok(mut stream) = UnixStream::connect(ui_socket_path()) else {
        return false;
    };
    let Ok(mut line) = serde_json::to_string(req) else {
        return false;
    };
    line.push('\n');
    if stream.write_all(line.as_bytes()).is_err() {
        return false;
    }
    let mut reply = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut reply).is_ok()
}

pub fn rpc(req: &Request) -> Result<Response, String> {
    let mut stream = UnixStream::connect(daemon_socket_path()).map_err(|e| e.to_string())?;
    let mut line = serde_json::to_string(req).map_err(|e| e.to_string())?;
    line.push('\n');
    stream.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    let mut reply = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut reply).map_err(|e| e.to_string())?;
    serde_json::from_str::<Response>(reply.trim()).map_err(|e| e.to_string())
}

pub fn fetch_all_sync() -> (ThemePalette, LaptopStatus, NiriSnapshot) {
    let palette = match rpc(&Request::ThemePalette) {
        Ok(Response::ThemePalette(p)) => p,
        _ => ThemePalette::default(),
    };
    let laptop = match rpc(&Request::LaptopStatus) {
        Ok(Response::LaptopStatus(l)) => l,
        _ => LaptopStatus::default(),
    };
    let niri = match rpc(&Request::NiriSnapshot) {
        Ok(Response::NiriSnapshot(n)) => n,
        _ => NiriSnapshot::default(),
    };
    (palette, laptop, niri)
}

pub fn fetch_apps_sync() -> Vec<AppEntry> {
    match rpc(&Request::LauncherList) {
        Ok(Response::LauncherApps { apps }) => apps,
        _ => Vec::new(),
    }
}
