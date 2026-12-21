//! Shared easing functions, popup transition state machine, and backdrop dim animation.

use std::time::Instant;

/// Smooth cubic ease-in (`0..1 -> 0..1`) for natural exit motion.
pub fn ease_in_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * x
}

/// Crisp ease-out-back with configurable overshoot (e.g. `1.10` gentle, `1.55` playful).
pub fn ease_out_back(t: f32, overshoot: f32) -> f32 {
    let x = t.clamp(0.0, 1.0) - 1.0;
    1.0 + (overshoot + 1.0) * x * x * x + overshoot * x * x
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PopupPhase<T: Copy + Eq> {
    Closed,
    Opening { active: T, started: Instant },
    Open { active: T },
    Closing {
        active: T,
        started: Instant,
        next: Option<T>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopupTickResult<T: Copy + Eq> {
    pub just_opened: Option<T>,
    pub just_closed: bool,
    pub still_animating: bool,
}

/// Smooth open -> open -> close (and switch-to-next) transition controller for popups.
#[derive(Debug, Clone)]
pub struct PopupAnim<T: Copy + Eq> {
    pub phase: PopupPhase<T>,
    pub progress: f32,
    pub open_secs: f32,
    pub close_secs: f32,
    pub switch_close_secs: f32,
    pub overshoot: f32,
}

impl<T: Copy + Eq> PopupAnim<T> {
    pub fn new(open_secs: f32, close_secs: f32, switch_close_secs: f32, overshoot: f32) -> Self {
        Self {
            phase: PopupPhase::Closed,
            progress: 0.0,
            open_secs,
            close_secs,
            switch_close_secs,
            overshoot,
        }
    }

    /// Popup currently being drawn (still `Some` while animating closed).
    pub fn visible(&self) -> Option<T> {
        match self.phase {
            PopupPhase::Closed => None,
            PopupPhase::Opening { active, .. }
            | PopupPhase::Open { active }
            | PopupPhase::Closing { active, .. } => Some(active),
        }
    }

    /// Logically active popup for highlight pills (clears immediately when closing).
    pub fn highlighted(&self) -> Option<T> {
        match self.phase {
            PopupPhase::Closed => None,
            PopupPhase::Opening { active, .. } | PopupPhase::Open { active } => Some(active),
            PopupPhase::Closing { next, .. } => next,
        }
    }

    pub fn is_open_or_opening(&self) -> bool {
        matches!(
            self.phase,
            PopupPhase::Opening { .. } | PopupPhase::Open { .. }
        )
    }

    pub fn is_active(&self) -> bool {
        !matches!(self.phase, PopupPhase::Closed)
    }

    pub fn is_animating(&self) -> bool {
        matches!(
            self.phase,
            PopupPhase::Opening { .. } | PopupPhase::Closing { .. }
        )
    }

    /// Toggle `target`: opens if closed, smoothly closes if same, or smoothly switches if different.
    /// Returns `Some(target)` when `target` begins opening right away (so caller can fetch data/resize).
    pub fn toggle(&mut self, target: T, now: Instant) -> Option<T> {
        match self.phase {
            PopupPhase::Closed => {
                self.phase = PopupPhase::Opening {
                    active: target,
                    started: now,
                };
                self.progress = 0.0;
                Some(target)
            }
            PopupPhase::Opening { active, .. } | PopupPhase::Open { active } => {
                if active == target {
                    self.phase = PopupPhase::Closing {
                        active,
                        started: now,
                        next: None,
                    };
                } else {
                    self.phase = PopupPhase::Closing {
                        active,
                        started: now,
                        next: Some(target),
                    };
                }
                None
            }
            PopupPhase::Closing { active, next, .. } => {
                if active == target && next.is_none() {
                    self.phase = PopupPhase::Opening {
                        active: target,
                        started: now,
                    };
                    Some(target)
                } else if next == Some(target) {
                    self.phase = PopupPhase::Closing {
                        active,
                        started: now,
                        next: None,
                    };
                    None
                } else {
                    self.phase = PopupPhase::Closing {
                        active,
                        started: now,
                        next: Some(target),
                    };
                    None
                }
            }
        }
    }

    /// Smoothly close the active popup. Returns `true` if a close transition started or continues.
    pub fn close(&mut self, now: Instant) -> bool {
        match self.phase {
            PopupPhase::Closed => false,
            PopupPhase::Opening { active, .. } | PopupPhase::Open { active } => {
                self.phase = PopupPhase::Closing {
                    active,
                    started: now,
                    next: None,
                };
                true
            }
            PopupPhase::Closing {
                active, started, ..
            } => {
                self.phase = PopupPhase::Closing {
                    active,
                    started,
                    next: None,
                };
                true
            }
        }
    }

    pub fn close_instant(&mut self) {
        self.phase = PopupPhase::Closed;
        self.progress = 0.0;
    }

    /// Anchors the open spring clock right when the Wayland surface maps (`WindowOpened`)
    /// so zero opening frames are dropped during swapchain creation.
    pub fn reset_open_clock(&mut self, now: Instant) {
        if let PopupPhase::Opening { active, .. } = self.phase {
            self.phase = PopupPhase::Opening {
                active,
                started: now,
            };
            self.progress = 0.0;
        }
    }

    pub fn tick(&mut self, now: Instant) -> PopupTickResult<T> {
        match self.phase {
            PopupPhase::Closed => PopupTickResult {
                just_opened: None,
                just_closed: false,
                still_animating: false,
            },
            PopupPhase::Open { .. } => {
                self.progress = 1.0;
                PopupTickResult {
                    just_opened: None,
                    just_closed: false,
                    still_animating: false,
                }
            }
            PopupPhase::Opening { active, started } => {
                let raw = (now.saturating_duration_since(started).as_secs_f32()
                    / self.open_secs.max(0.01))
                .clamp(0.0, 1.0);
                self.progress = ease_out_back(raw, self.overshoot);
                if raw >= 1.0 {
                    self.phase = PopupPhase::Open { active };
                    self.progress = 1.0;
                    PopupTickResult {
                        just_opened: None,
                        just_closed: false,
                        still_animating: false,
                    }
                } else {
                    PopupTickResult {
                        just_opened: None,
                        just_closed: false,
                        still_animating: true,
                    }
                }
            }
            PopupPhase::Closing {
                started,
                next,
                ..
            } => {
                let dur = if next.is_some() {
                    self.switch_close_secs
                } else {
                    self.close_secs
                }
                .max(0.01);
                let raw = (now.saturating_duration_since(started).as_secs_f32() / dur).clamp(0.0, 1.0);
                self.progress = 1.0 - ease_in_cubic(raw);
                if raw >= 1.0 {
                    if let Some(target) = next {
                        self.phase = PopupPhase::Opening {
                            active: target,
                            started: now,
                        };
                        self.progress = 0.0;
                        PopupTickResult {
                            just_opened: Some(target),
                            just_closed: false,
                            still_animating: true,
                        }
                    } else {
                        self.phase = PopupPhase::Closed;
                        self.progress = 0.0;
                        PopupTickResult {
                            just_opened: None,
                            just_closed: true,
                            still_animating: false,
                        }
                    }
                } else {
                    PopupTickResult {
                        just_opened: None,
                        just_closed: false,
                        still_animating: true,
                    }
                }
            }
        }
    }

    /// Vertical slide displacement (`hidden_px` is negative for Top Bar drop-down, positive for Dock rise-up).
    pub fn slide_y(&self, hidden_px: f32) -> f32 {
        match self.phase {
            PopupPhase::Closed => hidden_px,
            PopupPhase::Open { .. } => 0.0,
            PopupPhase::Opening { .. } => (1.0 - self.progress) * hidden_px,
            PopupPhase::Closing { .. } => (1.0 - self.progress) * hidden_px * 1.18,
        }
    }
}

/// Smoothly fades the subtle dark click-outside scrim in and out.
#[derive(Debug, Clone)]
pub struct ScrimAnim {
    pub alpha: f32,
    pub target: f32,
    pub max_alpha: f32,
    last_tick: Instant,
}

impl ScrimAnim {
    pub fn new(max_alpha: f32) -> Self {
        Self {
            alpha: 0.0,
            target: 0.0,
            max_alpha,
            last_tick: Instant::now(),
        }
    }

    pub fn set_visible(&mut self, vis: bool) {
        let next = if vis { self.max_alpha } else { 0.0 };
        if (next - self.target).abs() > 0.001 {
            self.target = next;
            self.last_tick = Instant::now();
        }
    }

    pub fn is_animating(&self) -> bool {
        (self.alpha - self.target).abs() > 0.002
    }

    #[cfg(test)]
    pub fn is_visible(&self) -> bool {
        self.target > 0.001 || self.alpha > 0.002
    }

    /// Returns `true` when fade-out has just settled completely to `0.0`.
    pub fn tick(&mut self, now: Instant) -> bool {
        let dt = now
            .saturating_duration_since(self.last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        self.last_tick = now;
        let speed = if self.target > self.alpha { 14.0 } else { 18.0 };
        let k = 1.0 - (-dt * speed).exp();
        let was_above = self.alpha > 0.002;
        self.alpha += (self.target - self.alpha) * k;
        if (self.alpha - self.target).abs() <= 0.002 {
            self.alpha = self.target;
        }
        was_above && self.target <= 0.001 && self.alpha <= 0.002
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn popup_anim_opens_switches_and_closes_smoothly() {
        let t0 = Instant::now();
        let mut anim = PopupAnim::new(0.32, 0.22, 0.14, 0.95);
        assert_eq!(anim.visible(), None);

        assert_eq!(anim.toggle(1u8, t0), Some(1));
        assert_eq!(anim.visible(), Some(1));
        assert!(anim.is_animating());

        let mid = anim.tick(t0 + Duration::from_millis(160));
        assert!(mid.still_animating);
        assert!(anim.progress > 0.4);

        let done = anim.tick(t0 + Duration::from_millis(360));
        assert!(!done.still_animating);
        assert_eq!(anim.phase, PopupPhase::Open { active: 1 });
        assert!((anim.slide_y(-44.0)).abs() < 0.01);

        // Switch 1 -> 2 runs quick close then opens 2
        let t1 = t0 + Duration::from_millis(400);
        assert_eq!(anim.toggle(2u8, t1), None);
        assert_eq!(anim.visible(), Some(1));
        assert_eq!(anim.highlighted(), Some(2));
        let sw = anim.tick(t1 + Duration::from_millis(160));
        assert_eq!(sw.just_opened, Some(2));
        assert_eq!(anim.visible(), Some(2));

        // Finish opening 2 then close
        let t2 = t1 + Duration::from_millis(520);
        anim.tick(t2);
        assert!(anim.close(t2));
        assert_eq!(anim.highlighted(), None);
        assert_eq!(anim.visible(), Some(2));
        let cl = anim.tick(t2 + Duration::from_millis(260));
        assert!(cl.just_closed);
        assert_eq!(anim.visible(), None);
    }

    #[test]
    fn scrim_anim_fades_in_and_out() {
        let mut s = ScrimAnim::new(0.14);
        let t0 = Instant::now();
        s.set_visible(true);
        assert!(s.is_visible());
        assert!(!s.tick(t0 + Duration::from_millis(40)));
        assert!(s.alpha > 0.0);
        s.set_visible(false);
        let mut settled = false;
        for step in 1..=25 {
            if s.tick(t0 + Duration::from_millis(40 + step * 30)) {
                settled = true;
                break;
            }
        }
        assert!(settled);
        assert!(!s.is_visible());
    }
}
