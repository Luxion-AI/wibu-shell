//! Native Wayland Idle Auto-Dim Watcher (`ext_idle_notifier_v1`).
//!
//! Uses zero external tools (`swayidle` / `hypridle` not needed!) to smoothly dim BOTH
//! internal (`eDP-1` LED backlight) and external (`HDMI-A-2` CRTC gamma LUT) displays
//! after 3 minutes of inactivity — unless Cinema or Game mode is active or disabled in Settings.

use crate::display_gamma::GammaHandle;
use crate::hardware;
use crate::smart_modes::SmartModeStore;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;
use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};
use wibu_proto::ShellConfig;

const IDLE_DIM_MS: u32 = 180_000; // 3 minutes idle -> gentle dim
const DIM_FACTOR_PCT: u8 = 45; // dims external LUT to 45% of its saved level

#[derive(Default)]
struct IdleState {
    notifier: Option<ExtIdleNotifierV1>,
    seat: Option<wl_seat::WlSeat>,
    notif: Option<ExtIdleNotificationV1>,
    pending_idle: Option<bool>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for IdleState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            if interface == "ext_idle_notifier_v1" {
                state.notifier = Some(registry.bind::<ExtIdleNotifierV1, _, _>(
                    name,
                    version.min(1),
                    qh,
                    (),
                ));
            } else if interface == "wl_seat" && state.seat.is_none() {
                state.seat = Some(registry.bind::<wl_seat::WlSeat, _, _>(
                    name,
                    version.min(7),
                    qh,
                    (),
                ));
            }
            if state.notif.is_none()
                && let (Some(n), Some(seat)) = (&state.notifier, &state.seat)
            {
                state.notif = Some(n.get_idle_notification(IDLE_DIM_MS, seat, qh, ()));
            }
        }
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for IdleState {
    fn event(
        state: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Idled => state.pending_idle = Some(true),
            ext_idle_notification_v1::Event::Resumed => state.pending_idle = Some(false),
            _ => {}
        }
    }
}

delegate_noop!(IdleState: ignore ExtIdleNotifierV1);
delegate_noop!(IdleState: ignore wl_seat::WlSeat);

pub fn spawn_idle_watcher(
    gamma: GammaHandle,
    cfg: Arc<RwLock<ShellConfig>>,
    modes: Arc<RwLock<SmartModeStore>>,
    rt: tokio::runtime::Handle,
) {
    let _ = std::thread::Builder::new()
        .name("wibu-idle".into())
        .spawn(move || run_idle_loop(gamma, cfg, modes, rt));
}

fn run_idle_loop(
    gamma: GammaHandle,
    cfg: Arc<RwLock<ShellConfig>>,
    modes: Arc<RwLock<SmartModeStore>>,
    rt: tokio::runtime::Handle,
) {
    let mut dimmed = false;
    let mut saved_laptop_pct: Option<u8> = None;

    loop {
        let Ok(conn) = Connection::connect_to_env() else {
            std::thread::sleep(Duration::from_secs(3));
            continue;
        };
        let mut queue = conn.new_event_queue::<IdleState>();
        let qh = queue.handle();
        let _reg = conn.display().get_registry(&qh, ());
        let mut state = IdleState::default();

        if queue.roundtrip(&mut state).is_err() {
            std::thread::sleep(Duration::from_secs(3));
            continue;
        }
        if state.notif.is_none() {
            // Compositor lacks ext_idle_notifier_v1 — retry slowly without spinning
            std::thread::sleep(Duration::from_secs(15));
            continue;
        }

        loop {
            if queue.blocking_dispatch(&mut state).is_err() {
                break;
            }
            let Some(became_idle) = state.pending_idle.take() else {
                continue;
            };
            if became_idle {
                let (enabled, busy_mode) = rt.block_on(async {
                    let c = cfg.read().await.idle_dim_enabled;
                    let m = modes.read().await;
                    (c, m.cinema_active || m.game_active)
                });
                if !enabled || busy_mode || dimmed {
                    continue;
                }
                dimmed = true;
                gamma.set_idle_dim_pct(DIM_FACTOR_PCT);
                let bl = hardware::read_backlight();
                if bl.available && bl.percent > 15 {
                    let orig = bl.percent.clamp(15, 100) as u8;
                    saved_laptop_pct = Some(orig);
                    let target = ((u16::from(orig) * u16::from(DIM_FACTOR_PCT)) / 100).max(10) as u8;
                    rt.block_on(async {
                        let _ = hardware::set_brightness(target).await;
                    });
                }
            } else if dimmed {
                dimmed = false;
                gamma.set_idle_dim_pct(100);
                if let Some(orig) = saved_laptop_pct.take() {
                    rt.block_on(async {
                        let _ = hardware::set_brightness(orig).await;
                    });
                }
            }
        }

        // Always restore brightness on reconnect so screen never stays stuck dim
        if dimmed {
            dimmed = false;
            gamma.set_idle_dim_pct(100);
            if let Some(orig) = saved_laptop_pct.take() {
                rt.block_on(async {
                    let _ = hardware::set_brightness(orig).await;
                });
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}
