use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::AsyncWriteExt;
use tokio::net::UnixStream;
use tokio::sync::RwLock;
use wibu_proto::{NotificationAction, NotificationItem, NotificationSnapshot, Request, ui_socket_path};
use zbus::fdo::RequestNameFlags;
use zbus::names::WellKnownName;
use zbus::object_server::SignalEmitter;
use zbus::OwnedVariant;

const MAX_NOTIFS: usize = 60;
static DBUS_CONN: OnceLock<zbus::Connection> = OnceLock::new();

/// Parses D-Bus `actions` flat pairs (`[key0, label0, key1, label1, ...]`).
pub fn parse_actions(raw: &[String]) -> Vec<NotificationAction> {
    let mut out = Vec::new();
    for pair in raw.as_chunks::<2>().0 {
        let id = pair[0].trim();
        let label = pair[1].trim();
        if !id.is_empty() && !label.is_empty() {
            out.push(NotificationAction {
                id: id.to_string(),
                label: label.to_string(),
            });
        }
    }
    out
}

/// Emits `org.freedesktop.Notifications.ActionInvoked(id, action_key)` to sending apps.
pub async fn emit_action_invoked(id: u32, action_key: &str) -> bool {
    let Some(conn) = DBUS_CONN.get() else {
        return false;
    };
    let Ok(iface_ref) = conn
        .object_server()
        .interface::<_, FdoNotifications>("/org/freedesktop/Notifications")
        .await
    else {
        return false;
    };
    FdoNotifications::action_invoked(iface_ref.signal_emitter(), id, action_key)
        .await
        .is_ok()
}

#[derive(Debug, Default)]
pub struct NotifyStore {
    next_id: u32,
    pub dnd: bool,
    pub items: Vec<NotificationItem>,
}

fn state_path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
        });
    base.join("wibu-shell/notifications.json")
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Strips simple Pango/HTML markup (`<b>`, `<i>`, `<a href=...>`) from notification body text.
pub fn strip_markup(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .trim()
        .to_string()
}

impl NotifyStore {
    pub fn load() -> Self {
        let p = state_path();
        let Ok(raw) = fs::read_to_string(&p) else {
            return Self::default();
        };
        let Ok(snap) = serde_json::from_str::<NotificationSnapshot>(&raw) else {
            return Self::default();
        };
        let max_id = snap.items.iter().map(|n| n.id).max().unwrap_or(0);
        Self {
            next_id: max_id,
            dnd: snap.dnd,
            items: snap.items,
        }
    }

    fn save(&self) {
        if cfg!(test) {
            return;
        }
        let p = state_path();
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let snap = self.snapshot();
        if let Ok(json) = serde_json::to_string_pretty(&snap) {
            let _ = fs::write(&p, json);
        }
    }

    pub fn snapshot(&self) -> NotificationSnapshot {
        NotificationSnapshot {
            dnd: self.dnd,
            items: self.items.clone(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push(
        &mut self,
        replaces_id: u32,
        app_name: String,
        app_icon: String,
        summary: String,
        body: String,
        urgency: u8,
        expire_ms: i32,
    ) -> u32 {
        self.push_with_actions(
            replaces_id,
            app_name,
            app_icon,
            summary,
            body,
            urgency,
            expire_ms,
            Vec::new(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_with_actions(
        &mut self,
        replaces_id: u32,
        app_name: String,
        app_icon: String,
        summary: String,
        body: String,
        urgency: u8,
        expire_ms: i32,
        actions: Vec<NotificationAction>,
    ) -> u32 {
        let id = if replaces_id > 0 {
            self.items.retain(|n| n.id != replaces_id);
            replaces_id
        } else {
            self.next_id = self.next_id.wrapping_add(1).max(1);
            self.next_id
        };
        let item = NotificationItem {
            id,
            app_name: if app_name.trim().is_empty() {
                "System".into()
            } else {
                app_name.trim().to_string()
            },
            app_icon: app_icon.trim().to_string(),
            summary: strip_markup(&summary),
            body: strip_markup(&body),
            urgency: urgency.min(2),
            timestamp: now_epoch(),
            expire_ms,
            read: false,
            actions,
        };
        self.items.insert(0, item);
        if self.items.len() > MAX_NOTIFS {
            self.items.truncate(MAX_NOTIFS);
        }
        self.save();
        id
    }

    pub fn dismiss(&mut self, id: u32) -> bool {
        let before = self.items.len();
        self.items.retain(|n| n.id != id);
        let removed = self.items.len() != before;
        if removed {
            self.save();
        }
        removed
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.save();
    }

    pub fn set_dnd(&mut self, enabled: bool) {
        self.dnd = enabled;
        self.save();
    }
}

pub async fn trigger_ui_notify() {
    let sock = ui_socket_path();
    let Ok(mut stream) = UnixStream::connect(&sock).await else {
        return;
    };
    let req = Request::UiShow {
        panel: "notify".into(),
        title: None,
        value: None,
    };
    if let Ok(mut line) = serde_json::to_string(&req) {
        line.push('\n');
        let _ = stream.write_all(line.as_bytes()).await;
    }
}

struct FdoNotifications {
    store: Arc<RwLock<NotifyStore>>,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl FdoNotifications {
    fn get_capabilities(&self) -> Vec<String> {
        vec!["body".into(), "body-markup".into(), "persistence".into()]
    }

    fn get_server_information(&self) -> (String, String, String, String) {
        (
            "Wibu-Shell".into(),
            "Luxion-AI".into(),
            env!("CARGO_PKG_VERSION").into(),
            "1.2".into(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    async fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedVariant>,
        expire_timeout: i32,
    ) -> u32 {
        let urgency = hints
            .get("urgency")
            .and_then(|v| u8::try_from(v).ok())
            .unwrap_or(1);
        let parsed_actions = parse_actions(&actions);
        let (id, show_toast) = {
            let mut st = self.store.write().await;
            let id = st.push_with_actions(
                replaces_id,
                app_name,
                app_icon,
                summary,
                body,
                urgency,
                expire_timeout,
                parsed_actions,
            );
            (id, !st.dnd || urgency >= 2)
        };
        if show_toast {
            tokio::spawn(trigger_ui_notify());
        }
        crate::events::emit("notify");
        id
    }

    async fn close_notification(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
        id: u32,
    ) {
        let removed = self.store.write().await.dismiss(id);
        if removed {
            let _ = Self::notification_closed(&emitter, id, 3).await;
            tokio::spawn(trigger_ui_notify());
            crate::events::emit("notify");
        }
    }

    #[zbus(signal)]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        id: u32,
        action_key: &str,
    ) -> zbus::Result<()>;
}

/// Serves `org.freedesktop.Notifications` on Session D-Bus.
/// Politely retries name acquisition if another notification daemon owns it right now.
pub async fn run_dbus_service(store: Arc<RwLock<NotifyStore>>) {
    let Ok(conn) = zbus::Connection::session().await else {
        return;
    };
    let _ = DBUS_CONN.set(conn.clone());
    let iface = FdoNotifications { store };
    if conn
        .object_server()
        .at("/org/freedesktop/Notifications", iface)
        .await
        .is_err()
    {
        return;
    }

    let Ok(name) = WellKnownName::try_from("org.freedesktop.Notifications") else {
        return;
    };
    let flags = RequestNameFlags::ALLOW_REPLACEMENT | RequestNameFlags::DO_NOT_QUEUE;
    loop {
        match conn.request_name_with_flags(name.clone(), flags).await {
            Ok(zbus::fdo::RequestNameReply::PrimaryOwner | zbus::fdo::RequestNameReply::AlreadyOwner) => {
                // Hold the connection alive until daemon shuts down.
                std::future::pending::<()>().await;
            }
            _ => {
                tokio::time::sleep(Duration::from_secs(6)).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_markup_and_stores_newest_first() {
        assert_eq!(strip_markup("<b>Hello</b> &amp; <i>world</i>"), "Hello & world");
        let mut st = NotifyStore::default();
        let id1 = st.push(0, "Firefox".into(), "".into(), "Download".into(), "<i>Done</i>".into(), 1, 5000);
        let id2 = st.push(0, "Discord".into(), "".into(), "Ping".into(), "Yo".into(), 2, -1);
        assert_eq!(st.items.len(), 2);
        assert_eq!(st.items[0].id, id2);
        assert_eq!(st.items[1].id, id1);
        assert_eq!(st.items[1].body, "Done");
        assert!(st.dismiss(id1));
        assert_eq!(st.items.len(), 1);
    }

    #[test]
    fn parses_notification_actions_pairs() {
        let raw = vec![
            "ok".into(),
            "Open".into(),
            "later".into(),
            "Snooze".into(),
            "".into(),
            "Skip".into(),
            "dangling".into(),
        ];
        let parsed = parse_actions(&raw);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].id, "ok");
        assert_eq!(parsed[0].label, "Open");
        assert_eq!(parsed[1].id, "later");
        assert_eq!(parsed[1].label, "Snooze");
    }
}
