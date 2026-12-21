//! Native Linux Joystick API (`/dev/input/js*`) reader for physical gamepad control of
//! ROG Ally Wibu Pad (`EqPad`).
//!
//! Zero external crate bloat: reads standard 8-byte `js_event` structs using `O_NONBLOCK`
//! ONLY while `eq_pad_vis` is active (0% CPU, 0 open FDs when closed).

use crate::eq_pad::EqPadMsg;
use crate::eq_widget::EqCurvePreset;
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

const JS_EVENT_BUTTON: u8 = 0x01;
const JS_EVENT_AXIS: u8 = 0x02;
const JS_EVENT_INIT: u8 = 0x80;

const DEADZONE: f32 = 0.24;
const REPEAT_COOLDOWN: Duration = Duration::from_millis(145);
const RESCAN_INTERVAL: Duration = Duration::from_millis(1200);

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct JsEvent {
    pub time: u32,
    pub value: i16,
    pub kind: u8,
    pub number: u8,
}

#[derive(Debug, Default)]
pub struct GamepadReader {
    file: Option<File>,
    pub device_path: Option<String>,
    last_scan: Option<Instant>,
    pub left_stick: (f32, f32),
    pub right_stick: (f32, f32),
    last_l_x: Option<Instant>,
    last_l_y: Option<Instant>,
    last_r_x: Option<Instant>,
    last_r_y: Option<Instant>,
}

impl GamepadReader {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_connected(&self) -> bool {
        self.file.is_some()
    }

    pub fn disconnect(&mut self) {
        self.file = None;
        self.device_path = None;
        self.left_stick = (0.0, 0.0);
        self.right_stick = (0.0, 0.0);
    }

    fn try_connect(&mut self, now: Instant) {
        if self
            .last_scan
            .is_some_and(|t| now.saturating_duration_since(t) < RESCAN_INTERVAL)
        {
            return;
        }
        self.last_scan = Some(now);
        for idx in 0..4 {
            let path = format!("/dev/input/js{idx}");
            if let Ok(f) = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&path)
            {
                self.file = Some(f);
                self.device_path = Some(path);
                return;
            }
        }
    }

    /// Non-blocking poll of pending joystick events + smooth directional repeat while sticks
    /// are held past the deadzone. Returns zero or more `EqPadMsg` actions.
    pub fn poll(&mut self, now: Instant) -> Vec<EqPadMsg> {
        let mut out = Vec::new();
        if self.file.is_none() {
            self.try_connect(now);
        }
        let mut disconnected = false;
        let mut pending_evs = Vec::new();
        if let Some(ref mut f) = self.file {
            let mut buf = [0u8; 8];
            loop {
                match f.read_exact(&mut buf) {
                    Ok(()) => {
                        pending_evs.push(JsEvent {
                            time: u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]),
                            value: i16::from_ne_bytes([buf[4], buf[5]]),
                            kind: buf[6],
                            number: buf[7],
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        for ev in pending_evs {
            if let Some(msg) = self.process_event(ev) {
                out.push(msg);
            }
        }
        if disconnected {
            self.disconnect();
            return out;
        }

        // Continuous stick detent stepping while analog sticks are held
        if self.left_stick.0.abs() > 0.52
            && self
                .last_l_x
                .is_none_or(|t| now.saturating_duration_since(t) >= REPEAT_COOLDOWN)
        {
            self.last_l_x = Some(now);
            out.push(EqPadMsg::StepBand(if self.left_stick.0 > 0.0 { 1 } else { -1 }));
        }
        if self.left_stick.1.abs() > 0.52
            && self
                .last_l_y
                .is_none_or(|t| now.saturating_duration_since(t) >= REPEAT_COOLDOWN)
        {
            self.last_l_y = Some(now);
            out.push(EqPadMsg::NudgeSelectedGain(if self.left_stick.1 < 0.0 {
                1.0
            } else {
                -1.0
            }));
        }
        if self.right_stick.0.abs() > 0.58
            && self
                .last_r_x
                .is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_millis(240))
        {
            self.last_r_x = Some(now);
            out.push(EqPadMsg::CyclePreset(if self.right_stick.0 > 0.0 {
                1
            } else {
                -1
            }));
        }
        if self.right_stick.1.abs() > 0.52
            && self
                .last_r_y
                .is_none_or(|t| now.saturating_duration_since(t) >= REPEAT_COOLDOWN)
        {
            self.last_r_y = Some(now);
            out.push(EqPadMsg::NudgePreamp(if self.right_stick.1 < 0.0 {
                0.5
            } else {
                -0.5
            }));
        }

        out
    }

    pub fn process_event(&mut self, ev: JsEvent) -> Option<EqPadMsg> {
        let is_init = (ev.kind & JS_EVENT_INIT) != 0;
        let kind = ev.kind & !JS_EVENT_INIT;
        if is_init {
            return None;
        }
        match kind {
            JS_EVENT_BUTTON if ev.value == 1 => map_xbox_button(ev.number),
            JS_EVENT_AXIS => {
                let norm = (f32::from(ev.value) / 32767.0).clamp(-1.0, 1.0);
                let dz = if norm.abs() < DEADZONE { 0.0 } else { norm };
                match ev.number {
                    // Left analog stick
                    0 => {
                        self.left_stick.0 = dz;
                        if dz == 0.0 {
                            self.last_l_x = None;
                        }
                        None
                    }
                    1 => {
                        self.left_stick.1 = dz;
                        if dz == 0.0 {
                            self.last_l_y = None;
                        }
                        None
                    }
                    // Right analog stick (standard xpad: 3/4, some controllers: 2/3)
                    3 => {
                        self.right_stick.0 = dz;
                        if dz == 0.0 {
                            self.last_r_x = None;
                        }
                        None
                    }
                    4 => {
                        self.right_stick.1 = dz;
                        if dz == 0.0 {
                            self.last_r_y = None;
                        }
                        None
                    }
                    // Hat / D-Pad X (axis 6) & Y (axis 7)
                    6 => {
                        if ev.value < -16000 {
                            Some(EqPadMsg::StepBand(-1))
                        } else if ev.value > 16000 {
                            Some(EqPadMsg::StepBand(1))
                        } else {
                            None
                        }
                    }
                    7 => {
                        if ev.value < -16000 {
                            Some(EqPadMsg::NudgeSelectedGain(1.0))
                        } else if ev.value > 16000 {
                            Some(EqPadMsg::NudgeSelectedGain(-1.0))
                        } else {
                            None
                        }
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// Standard Linux `xpad` / ROG Ally / Xbox / Steam Deck button indices.
fn map_xbox_button(btn: u8) -> Option<EqPadMsg> {
    match btn {
        0 => Some(EqPadMsg::ApplyCurve(EqCurvePreset::VShape)),    // A
        1 => Some(EqPadMsg::ApplyCurve(EqCurvePreset::Vocal)),     // B
        2 => Some(EqPadMsg::ApplyCurve(EqCurvePreset::BassBoost)), // X
        3 => Some(EqPadMsg::ApplyCurve(EqCurvePreset::Flat)),      // Y
        4 => Some(EqPadMsg::ToggleBypass),                         // LB
        5 => Some(EqPadMsg::CyclePreset(1)),                       // RB
        6 => Some(EqPadMsg::ToggleAutoEq),                         // View / Back
        7 => Some(EqPadMsg::ToggleScreenTab),                      // Menu / Armoury
        8 => Some(EqPadMsg::Close),                                // Guide / Xbox
        9 => Some(EqPadMsg::ResetSelectedBand),                    // L3 click
        10 => Some(EqPadMsg::SetPreamp(0.0, true)),                // R3 click
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_xbox_buttons_and_dpad_axes_cleanly() {
        let mut r = GamepadReader::new();
        // Init events are ignored
        assert!(r
            .process_event(JsEvent {
                time: 0,
                value: 1,
                kind: JS_EVENT_BUTTON | JS_EVENT_INIT,
                number: 0,
            })
            .is_none());

        // LB toggles DSP bypass
        assert!(matches!(
            r.process_event(JsEvent {
                time: 10,
                value: 1,
                kind: JS_EVENT_BUTTON,
                number: 4,
            }),
            Some(EqPadMsg::ToggleBypass)
        ));

        // D-Pad up nudges gain +1.0 dB
        assert!(matches!(
            r.process_event(JsEvent {
                time: 12,
                value: -32767,
                kind: JS_EVENT_AXIS,
                number: 7,
            }),
            Some(EqPadMsg::NudgeSelectedGain(g)) if (g - 1.0).abs() < 0.01
        ));

        // Left stick deadzone filters tiny drift
        r.process_event(JsEvent {
            time: 14,
            value: 3000,
            kind: JS_EVENT_AXIS,
            number: 0,
        });
        assert_eq!(r.left_stick.0, 0.0);

        // Full tilt registers cleanly
        r.process_event(JsEvent {
            time: 16,
            value: 30000,
            kind: JS_EVENT_AXIS,
            number: 0,
        });
        assert!(r.left_stick.0 > 0.85);
    }
}
