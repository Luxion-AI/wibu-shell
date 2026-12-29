//! Native Rust System Tray backend (`org.kde.StatusNotifierWatcher` + `StatusNotifierItem`
//! + `com.canonical.dbusmenu`) inside `wibud`.
//!
//! Zero Qt/GTK dependencies:
//! - Claims `org.kde.StatusNotifierWatcher` & `org.kde.StatusNotifierHost-<pid>` on Session D-Bus
//! - Probes every registered SNI app (`Id`, `Title`, `Status`, `IconName`, `IconThemePath`,
//!   `IconPixmap` ARGB32 -> cached PNG, `Menu` object path, `ItemIsMenu`)
//! - Automatically unregisters exited apps via `org.freedesktop.DBus.NameOwnerChanged`
//! - Fetches and invokes live `com.canonical.dbusmenu` menus on demand
//! - Persists pinned tray app IDs in `~/.local/state/wibu-shell/tray-pins.json`

use anyhow::{Result, anyhow};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::RwLock;
use wibu_proto::{TrayItem, TrayMenuEntry, TraySnapshot};
use zbus::fdo::RequestNameFlags;
use zbus::names::WellKnownName;
use zbus::object_server::SignalEmitter;
use zbus::{OwnedObjectPath, OwnedVariant, Variant};

#[derive(Debug, Default)]
pub struct TrayStore {
    /// Key = `"<bus_name><obj_path>"`, preserving insertion order.
    order: Vec<String>,
    items: HashMap<String, TrayItem>,
    pinned_ids: HashSet<String>,
    hosts: Vec<String>,
}

fn state_path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
        });
    base.join("wibu-shell/tray-pins.json")
}

fn cache_icons_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        });
    base.join("wibu-shell/tray-icons")
}

impl TrayStore {
    pub fn load() -> Self {
        let mut st = Self::default();
        if let Ok(raw) = fs::read_to_string(state_path())
            && let Ok(list) = serde_json::from_str::<Vec<String>>(&raw)
        {
            for id in list {
                if !id.trim().is_empty() {
                    st.pinned_ids.insert(id);
                }
            }
        }
        st
    }

    fn save_pins(&self) {
        if cfg!(test) {
            return;
        }
        let p = state_path();
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut list: Vec<String> = self.pinned_ids.iter().cloned().collect();
        list.sort();
        if let Ok(json) = serde_json::to_string_pretty(&list) {
            let _ = fs::write(p, json);
        }
    }

    pub fn snapshot(&self) -> TraySnapshot {
        let mut items = Vec::with_capacity(self.order.len());
        for k in &self.order {
            if let Some(it) = self.items.get(k) {
                let mut clone = it.clone();
                clone.pinned = self.pinned_ids.contains(&clone.id);
                items.push(clone);
            }
        }
        let mut pinned_ids: Vec<String> = self.pinned_ids.iter().cloned().collect();
        pinned_ids.sort();
        TraySnapshot { items, pinned_ids }
    }

    pub fn registered_keys(&self) -> Vec<String> {
        self.order.clone()
    }

    pub fn upsert(&mut self, key: String, mut item: TrayItem) {
        item.pinned = self.pinned_ids.contains(&item.id);
        if !self.items.contains_key(&key) {
            self.order.push(key.clone());
        }
        self.items.insert(key, item);
    }

    pub fn remove_by_owner(&mut self, owner: &str) -> Vec<String> {
        let mut removed = Vec::new();
        self.order.retain(|k| {
            let matches_owner = self
                .items
                .get(k)
                .map(|it| it.service == owner)
                .unwrap_or(false)
                || k.starts_with(owner);
            if matches_owner {
                removed.push(k.clone());
                self.items.remove(k);
                false
            } else {
                true
            }
        });
        removed
    }

    pub fn toggle_pin(&mut self, id: &str) -> TraySnapshot {
        let norm = id.trim().to_string();
        if !norm.is_empty() {
            if !self.pinned_ids.remove(&norm) {
                self.pinned_ids.insert(norm);
            }
            self.save_pins();
        }
        self.snapshot()
    }
}

fn fnv1a_hex(data: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in data {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in bytes {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn push_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let mut crc_in = Vec::with_capacity(4 + data.len());
    crc_in.extend_from_slice(tag);
    crc_in.extend_from_slice(data);
    out.extend_from_slice(&crc32_ieee(&crc_in).to_be_bytes());
}

/// Zero-dependency pure-Rust PNG encoder (uncompressed zlib stored blocks) for SNI `IconPixmap`
/// ARGB32 big-endian buffers (used by Electron/Vesktop/Discord/Steam tray icons).
pub fn encode_argb32_to_png(width: u32, height: u32, argb: &[u8]) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || width > 512 || height > 512 {
        return None;
    }
    let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    if argb.len() < expected {
        return None;
    }
    // Build raw filtered scanlines: [filter=0, R, G, B, A, ...] per row
    let row_bytes = (width as usize) * 4;
    let mut raw = Vec::with_capacity((row_bytes + 1) * (height as usize));
    for y in 0..(height as usize) {
        raw.push(0); // filter type 0 (None)
        let row_start = y * row_bytes;
        for x in 0..(width as usize) {
            let p = row_start + x * 4;
            let a = argb[p];
            let r = argb[p + 1];
            let g = argb[p + 2];
            let b = argb[p + 3];
            raw.push(r);
            raw.push(g);
            raw.push(b);
            raw.push(a);
        }
    }

    // Wrap raw scanlines in valid RFC 1950 zlib stream using uncompressed DEFLATE blocks (max 65535 bytes each)
    let mut zdata = Vec::with_capacity(raw.len() + 32);
    zdata.push(0x78); // CMF: DEFLATE, 32K window
    zdata.push(0x01); // FLG: no dict, check bits valid (0x7801 % 31 == 0)
    let mut pos = 0usize;
    while pos < raw.len() {
        let chunk_len = (raw.len() - pos).min(65535);
        let is_final = pos + chunk_len >= raw.len();
        zdata.push(if is_final { 0x01 } else { 0x00 });
        let len16 = chunk_len as u16;
        zdata.extend_from_slice(&len16.to_le_bytes());
        zdata.extend_from_slice(&(!len16).to_le_bytes());
        zdata.extend_from_slice(&raw[pos..pos + chunk_len]);
        pos += chunk_len;
    }
    zdata.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(zdata.len() + 64);
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]); // PNG signature
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // RGBA
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    push_png_chunk(&mut png, b"IHDR", &ihdr);
    push_png_chunk(&mut png, b"IDAT", &zdata);
    push_png_chunk(&mut png, b"IEND", &[]);
    Some(png)
}

fn cache_pixmap_png(pixmaps: &[(i32, i32, Vec<u8>)]) -> Option<String> {
    let best = pixmaps
        .iter()
        .filter(|(w, h, data)| *w > 0 && *h > 0 && !data.is_empty())
        .min_by_key(|(w, h, _)| {
            let sz = (*w).max(*h);
            // Prefer >= 24px icons closest to 32px
            if sz >= 24 { (sz - 32).abs() } else { 1000 + (32 - sz) }
        })?;
    let png = encode_argb32_to_png(best.0 as u32, best.1 as u32, &best.2)?;
    let dir = cache_icons_dir();
    let _ = fs::create_dir_all(&dir);
    let path = dir.join(format!("{}.png", fnv1a_hex(&png)));
    if !path.is_file() {
        let _ = fs::write(&path, &png);
    }
    Some(path.to_string_lossy().to_string())
}

fn resolve_tray_icon_file(icon_name: &str, theme_path: &str) -> Option<String> {
    let name = icon_name.trim();
    if name.is_empty() {
        return None;
    }
    let direct = Path::new(name);
    if direct.is_absolute() && direct.is_file() {
        return Some(name.to_string());
    }

    let mut roots: Vec<PathBuf> = Vec::new();
    if !theme_path.trim().is_empty() {
        roots.push(PathBuf::from(theme_path.trim()));
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    roots.push(home.join(".local/share/icons"));
    roots.push(PathBuf::from("/usr/share/icons/hicolor"));
    roots.push(PathBuf::from("/usr/share/icons/Papirus"));
    roots.push(PathBuf::from("/usr/share/icons/Papirus-Dark"));
    roots.push(PathBuf::from("/usr/share/icons/breeze-dark"));
    roots.push(PathBuf::from("/usr/share/icons/Adwaita"));
    roots.push(PathBuf::from("/usr/share/pixmaps"));

    let subdirs = [
        "",
        "scalable/apps",
        "scalable/status",
        "48x48/apps",
        "48x48/status",
        "32x32/apps",
        "32x32/status",
        "24x24/status",
        "24x24/apps",
        "22x22/status",
        "22x22/apps",
        "64x64/apps",
        "128x128/apps",
        "256x256/apps",
    ];
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        for sub in subdirs {
            let dir = if sub.is_empty() {
                root.clone()
            } else {
                root.join(sub)
            };
            for ext in ["svg", "png"] {
                let cand = dir.join(format!("{name}.{ext}"));
                if cand.is_file() {
                    return Some(cand.to_string_lossy().to_string());
                }
            }
        }
    }
    None
}

pub fn strip_mnemonic(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '_' {
            if chars.peek() == Some(&'_') {
                out.push('_');
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

fn parse_sni_target(service_arg: &str, sender: Option<&str>) -> Option<(String, String)> {
    let s = service_arg.trim();
    if s.is_empty() {
        return None;
    }
    if s.starts_with('/') {
        let bus = sender?.to_string();
        Some((bus, s.to_string()))
    } else if let Some((bus, rest)) = s.split_once('/') {
        Some((bus.to_string(), format!("/{rest}")))
    } else {
        Some((s.to_string(), "/StatusNotifierItem".to_string()))
    }
}

async fn probe_sni_item(conn: &zbus::Connection, service: &str, path: &str) -> Option<TrayItem> {
    let ifaces = [
        "org.kde.StatusNotifierItem",
        "org.freedesktop.StatusNotifierItem",
    ];
    let mut proxy = None;
    for iface in ifaces {
        if let Ok(p) = zbus::Proxy::new(conn, service.to_string(), path.to_string(), iface).await
            && (p.get_property::<String>("Id").await.is_ok()
                || p.get_property::<String>("Title").await.is_ok()
                || p.get_property::<String>("IconName").await.is_ok())
        {
            proxy = Some(p);
            break;
        }
    }
    let p = proxy?;
    let id = p
        .get_property::<String>("Id")
        .await
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| service.to_string());
    let title = p
        .get_property::<String>("Title")
        .await
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| id.clone());
    let status = p
        .get_property::<String>("Status")
        .await
        .unwrap_or_else(|_| "Active".into());
    let icon_name = p.get_property::<String>("IconName").await.unwrap_or_default();
    let icon_theme = p
        .get_property::<String>("IconThemePath")
        .await
        .unwrap_or_default();
    let pixmaps: Vec<(i32, i32, Vec<u8>)> = p
        .get_property("IconPixmap")
        .await
        .unwrap_or_default();
    let icon_path = resolve_tray_icon_file(&icon_name, &icon_theme)
        .or_else(|| cache_pixmap_png(&pixmaps));
    let menu_path = p
        .get_property::<OwnedObjectPath>("Menu")
        .await
        .ok()
        .map(|o| o.to_string())
        .filter(|m| !m.is_empty() && m != "/");
    let item_is_menu = p.get_property::<bool>("ItemIsMenu").await.unwrap_or(false);

    Some(TrayItem {
        service: service.to_string(),
        path: path.to_string(),
        id,
        title,
        status,
        icon_name,
        icon_path,
        menu_path,
        item_is_menu,
        pinned: false,
    })
}

type RawDbusMenuNode = (i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>);

fn parse_dbusmenu_tuple(node: RawDbusMenuNode) -> Option<TrayMenuEntry> {
    let (id, props, raw_children) = node;
    let label = props
        .get("label")
        .and_then(|v| <&str>::try_from(v).ok())
        .map(strip_mnemonic)
        .unwrap_or_default();
    let enabled = props
        .get("enabled")
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(true);
    let visible = props
        .get("visible")
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(true);
    let is_separator = props
        .get("type")
        .and_then(|v| <&str>::try_from(v).ok())
        .map(|s| s == "separator")
        .unwrap_or(false);
    let toggle_type = props
        .get("toggle-type")
        .and_then(|v| <&str>::try_from(v).ok())
        .map(String::from)
        .unwrap_or_default();
    let toggle_state = props
        .get("toggle-state")
        .and_then(|v| i32::try_from(v).ok())
        .unwrap_or(-1);

    if !visible {
        return None;
    }

    let mut children = Vec::new();
    for child in raw_children {
        if let Ok(tuple) = RawDbusMenuNode::try_from(child)
            && let Some(entry) = parse_dbusmenu_tuple(tuple)
        {
            children.push(entry);
        }
    }

    Some(TrayMenuEntry {
        id,
        label,
        enabled,
        is_separator,
        toggle_type,
        toggle_state,
        children,
    })
}

pub async fn fetch_tray_menu(service: &str, menu_path: &str) -> Result<Vec<TrayMenuEntry>> {
    let conn = zbus::Connection::session().await?;
    let proxy = zbus::Proxy::new(
        &conn,
        service.to_string(),
        menu_path.to_string(),
        "com.canonical.dbusmenu",
    )
    .await?;
    let prop_names: Vec<&str> = Vec::new();
    let (_rev, root): (u32, RawDbusMenuNode) =
        proxy.call("GetLayout", &(0_i32, -1_i32, prop_names)).await?;
    let root_entry =
        parse_dbusmenu_tuple(root).ok_or_else(|| anyhow!("failed parsing dbusmenu layout"))?;
    Ok(root_entry.children)
}

pub async fn click_tray_menu(service: &str, menu_path: &str, id: i32) -> Result<String> {
    let conn = zbus::Connection::session().await?;
    let proxy = zbus::Proxy::new(
        &conn,
        service.to_string(),
        menu_path.to_string(),
        "com.canonical.dbusmenu",
    )
    .await?;
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0);
    let data = Variant::I32(0);
    proxy
        .call::<_, _, ()>("Event", &(id, "clicked", data, ts))
        .await?;
    Ok("clicked tray menu item".into())
}

pub async fn activate_tray_item(service: &str, path: &str, secondary: bool) -> Result<String> {
    let conn = zbus::Connection::session().await?;
    let method = if secondary {
        "SecondaryActivate"
    } else {
        "Activate"
    };
    for iface in [
        "org.kde.StatusNotifierItem",
        "org.freedesktop.StatusNotifierItem",
    ] {
        if let Ok(proxy) = zbus::Proxy::new(&conn, service.to_string(), path.to_string(), iface).await
            && proxy.call::<_, _, ()>(method, &(0_i32, 0_i32)).await.is_ok()
        {
            return Ok(format!("{method} sent"));
        }
    }
    Err(anyhow!("failed calling {method} on {service}{path}"))
}

struct StatusNotifierWatcher {
    store: Arc<RwLock<TrayStore>>,
    conn: zbus::Connection,
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl StatusNotifierWatcher {
    async fn register_status_notifier_item(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        service: &str,
    ) {
        let sender = header.sender().map(|s| s.to_string());
        let Some((bus, path)) = parse_sni_target(service, sender.as_deref()) else {
            return;
        };
        let key = format!("{bus}{path}");
        if let Some(item) = probe_sni_item(&self.conn, &bus, &path).await {
            self.store.write().await.upsert(key.clone(), item);
            let _ = Self::status_notifier_item_registered(&emitter, &key).await;
            crate::events::emit("tray");
        }
    }

    async fn register_status_notifier_host(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        service: &str,
    ) {
        let mut g = self.store.write().await;
        if !g.hosts.iter().any(|h| h == service) {
            g.hosts.push(service.to_string());
        }
        drop(g);
        let _ = Self::status_notifier_host_registered(&emitter).await;
    }

    #[zbus(property)]
    async fn registered_status_notifier_items(&self) -> Vec<String> {
        self.store.read().await.registered_keys()
    }

    #[zbus(property)]
    async fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    async fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Runs `org.kde.StatusNotifierWatcher` on Session D-Bus, cleans up vanished owners,
/// and gently refreshes registered SNI item status/icons every 8s when items are present.
pub async fn run_tray_watcher(store: Arc<RwLock<TrayStore>>) {
    let Ok(conn) = zbus::Connection::session().await else {
        return;
    };
    let watcher = StatusNotifierWatcher {
        store: store.clone(),
        conn: conn.clone(),
    };
    if conn
        .object_server()
        .at("/StatusNotifierWatcher", watcher)
        .await
        .is_err()
    {
        return;
    }

    // Claim a host name so strict Qt/Electron apps recognize an active SNI host.
    let host_name = format!("org.kde.StatusNotifierHost-{}", std::process::id());
    if let Ok(hn) = WellKnownName::try_from(host_name.as_str()) {
        let _ = conn.request_name(hn).await;
    }

    let Ok(watcher_name) = WellKnownName::try_from("org.kde.StatusNotifierWatcher") else {
        return;
    };
    let flags = RequestNameFlags::ALLOW_REPLACEMENT | RequestNameFlags::DO_NOT_QUEUE;
    loop {
        match conn.request_name_with_flags(watcher_name.clone(), flags).await {
            Ok(zbus::fdo::RequestNameReply::PrimaryOwner | zbus::fdo::RequestNameReply::AlreadyOwner) => {
                break;
            }
            _ => {
                tokio::time::sleep(Duration::from_secs(6)).await;
            }
        }
    }

    // Spawn periodic light refresh & liveness check for registered items (zero cost when empty!)
    let store_poll = store.clone();
    let conn_poll = conn.clone();
    tokio::spawn(async move {
        let Ok(dbus_proxy) = zbus::fdo::DBusProxy::new(&conn_poll).await else {
            return;
        };
        loop {
            tokio::time::sleep(Duration::from_secs(6)).await;
            let current: Vec<(String, String, String)> = {
                let g = store_poll.read().await;
                g.order
                    .iter()
                    .filter_map(|k| g.items.get(k).map(|it| (k.clone(), it.service.clone(), it.path.clone())))
                    .collect()
            };
            if current.is_empty() {
                continue;
            }
            for (key, bus, path) in current {
                let alive = zbus::names::BusName::try_from(bus.as_str())
                    .ok()
                    .map(|bn| dbus_proxy.name_has_owner(bn));
                let has_owner = match alive {
                    Some(fut) => fut.await.unwrap_or(false),
                    None => false,
                };
                if !has_owner {
                    store_poll.write().await.remove_by_owner(&bus);
                    crate::events::emit("tray");
                    continue;
                }
                if let Some(updated) = probe_sni_item(&conn_poll, &bus, &path).await {
                    let changed = {
                        let mut g = store_poll.write().await;
                        let prev = g.items.get(&key);
                        let diff = prev.is_none_or(|p| p != &updated);
                        g.upsert(key, updated);
                        diff
                    };
                    if changed {
                        crate::events::emit("tray");
                    }
                }
            }
        }
    });

    std::future::pending::<()>().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_png_from_argb32() {
        // 2x2 opaque cyan ARGB32
        let argb = [
            0xFF, 0x00, 0xFF, 0xCC, 0xFF, 0x00, 0xFF, 0xCC,
            0xFF, 0x00, 0xFF, 0xCC, 0xFF, 0x00, 0xFF, 0xCC,
        ];
        let png = encode_argb32_to_png(2, 2, &argb).expect("valid png");
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        assert!(png.windows(4).any(|w| w == b"IHDR"));
        assert!(png.windows(4).any(|w| w == b"IDAT"));
        assert!(png.windows(4).any(|w| w == b"IEND"));
    }

    #[test]
    fn strips_dbusmenu_mnemonics_and_parses_sni_targets() {
        assert_eq!(strip_mnemonic("_Quit"), "Quit");
        assert_eq!(strip_mnemonic("Foo__Bar _Baz"), "Foo_Bar Baz");
        assert_eq!(
            parse_sni_target("/StatusNotifierItem", Some(":1.42")),
            Some((":1.42".into(), "/StatusNotifierItem".into()))
        );
        assert_eq!(
            parse_sni_target("org.kde.StatusNotifierItem-12-1", Some(":1.42")),
            Some(("org.kde.StatusNotifierItem-12-1".into(), "/StatusNotifierItem".into()))
        );
    }
}
