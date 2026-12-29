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

const POPUP_OPEN_STIFFNESS: f32 = 460.0;
const POPUP_OPEN_DAMPING: f32 = 33.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupPhase<T: Copy + Eq> {
    Closed,
    Opening { active: T },
    Open { active: T },
    Closing { active: T, next: Option<T> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopupTickResult<T: Copy + Eq> {
    pub just_opened: Option<T>,
    pub just_closed: bool,
    pub still_animating: bool,
}

/// Smooth open -> open -> close (and switch-to-next) transition controller for popups.
///
/// Motion is driven by a real `Spring1D`: mid-flight toggles (open→close→open, or
/// switching between popups) preserve velocity & momentum instead of snapping
/// back from an opposite-endpoint timer clock.
#[derive(Debug, Clone)]
pub struct PopupAnim<T: Copy + Eq> {
    pub phase: PopupPhase<T>,
    pub progress: f32,
    pub spring: Spring1D,
    pub open_secs: f32,
    pub close_secs: f32,
    pub switch_close_secs: f32,
    pub overshoot: f32,
    pub reduced_motion: bool,
    last_tick: Option<Instant>,
}

impl<T: Copy + Eq> PopupAnim<T> {
    pub fn new(open_secs: f32, close_secs: f32, switch_close_secs: f32, overshoot: f32) -> Self {
        Self {
            phase: PopupPhase::Closed,
            progress: 0.0,
            spring: Spring1D::new(0.0, POPUP_OPEN_STIFFNESS, POPUP_OPEN_DAMPING),
            open_secs,
            close_secs,
            switch_close_secs,
            overshoot,
            reduced_motion: false,
            last_tick: None,
        }
    }

    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
        if reduced {
            match self.phase {
                PopupPhase::Opening { active } => {
                    self.phase = PopupPhase::Open { active };
                    self.spring.snap(1.0);
                    self.progress = 1.0;
                    self.last_tick = None;
                }
                PopupPhase::Closing { next: Some(target), .. } => {
                    self.phase = PopupPhase::Open { active: target };
                    self.spring.snap(1.0);
                    self.progress = 1.0;
                    self.last_tick = None;
                }
                PopupPhase::Closing { next: None, .. } => {
                    self.close_instant();
                }
                PopupPhase::Closed | PopupPhase::Open { .. } => {}
            }
        }
    }

    fn apply_open_spring(&mut self) {
        let omega = 7.2 / self.open_secs.clamp(0.08, 1.2);
        let zeta = if self.overshoot <= 0.5 { 0.95 } else { 0.77 };
        self.spring.stiffness = omega * omega;
        self.spring.damping = 2.0 * zeta * omega;
        self.spring.set_target(1.0);
    }

    fn apply_close_spring(&mut self, switching: bool) {
        let (dur, numer) = if switching {
            (self.switch_close_secs.clamp(0.05, 0.8), 6.8)
        } else {
            (self.close_secs.clamp(0.06, 0.9), 6.8)
        };
        let omega = numer / dur;
        self.spring.stiffness = omega * omega;
        self.spring.damping = 2.0 * 0.98 * omega;
        self.spring.set_target(0.0);
    }

    /// Popup currently being drawn (still `Some` while animating closed).
    pub fn visible(&self) -> Option<T> {
        match self.phase {
            PopupPhase::Closed => None,
            PopupPhase::Opening { active }
            | PopupPhase::Open { active }
            | PopupPhase::Closing { active, .. } => Some(active),
        }
    }

    /// Logically active popup for highlight pills (clears immediately when closing).
    pub fn highlighted(&self) -> Option<T> {
        match self.phase {
            PopupPhase::Closed => None,
            PopupPhase::Opening { active } | PopupPhase::Open { active } => Some(active),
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
                if self.reduced_motion {
                    self.phase = PopupPhase::Open { active: target };
                    self.spring.snap(1.0);
                    self.progress = 1.0;
                    self.last_tick = None;
                } else {
                    self.phase = PopupPhase::Opening { active: target };
                    self.spring.snap(0.0);
                    self.progress = 0.0;
                    self.apply_open_spring();
                    self.last_tick = Some(now);
                }
                Some(target)
            }
            PopupPhase::Opening { active } | PopupPhase::Open { active } => {
                if active == target {
                    if self.reduced_motion {
                        self.close_instant();
                    } else {
                        self.phase = PopupPhase::Closing { active, next: None };
                        self.apply_close_spring(false);
                        self.last_tick.get_or_insert(now);
                    }
                    None
                } else if self.reduced_motion {
                    self.phase = PopupPhase::Open { active: target };
                    self.spring.snap(1.0);
                    self.progress = 1.0;
                    self.last_tick = None;
                    Some(target)
                } else {
                    self.phase = PopupPhase::Closing {
                        active,
                        next: Some(target),
                    };
                    self.apply_close_spring(true);
                    self.last_tick.get_or_insert(now);
                    None
                }
            }
            PopupPhase::Closing { active, next } => {
                if active == target && next.is_none() {
                    if self.reduced_motion {
                        self.phase = PopupPhase::Open { active: target };
                        self.spring.snap(1.0);
                        self.progress = 1.0;
                        self.last_tick = None;
                    } else {
                        // Preserve velocity so rapid close→open bounces seamlessly!
                        self.phase = PopupPhase::Opening { active: target };
                        self.apply_open_spring();
                        self.last_tick.get_or_insert(now);
                    }
                    Some(target)
                } else if next == Some(target) {
                    if self.reduced_motion {
                        self.close_instant();
                    } else {
                        self.phase = PopupPhase::Closing { active, next: None };
                        self.apply_close_spring(false);
                        self.last_tick.get_or_insert(now);
                    }
                    None
                } else if self.reduced_motion {
                    self.phase = PopupPhase::Open { active: target };
                    self.spring.snap(1.0);
                    self.progress = 1.0;
                    self.last_tick = None;
                    Some(target)
                } else {
                    self.phase = PopupPhase::Closing {
                        active,
                        next: Some(target),
                    };
                    self.apply_close_spring(true);
                    self.last_tick.get_or_insert(now);
                    None
                }
            }
        }
    }

    /// Smoothly close the active popup. Returns `true` if a close transition started or continues.
    pub fn close(&mut self, now: Instant) -> bool {
        match self.phase {
            PopupPhase::Closed => false,
            PopupPhase::Opening { active } | PopupPhase::Open { active } => {
                if self.reduced_motion {
                    self.close_instant();
                    false
                } else {
                    self.phase = PopupPhase::Closing { active, next: None };
                    self.apply_close_spring(false);
                    self.last_tick.get_or_insert(now);
                    true
                }
            }
            PopupPhase::Closing { active, .. } => {
                if self.reduced_motion {
                    self.close_instant();
                    false
                } else {
                    self.phase = PopupPhase::Closing { active, next: None };
                    self.apply_close_spring(false);
                    self.last_tick.get_or_insert(now);
                    true
                }
            }
        }
    }

    pub fn close_instant(&mut self) {
        self.phase = PopupPhase::Closed;
        self.spring.snap(0.0);
        self.progress = 0.0;
        self.last_tick = None;
    }

    /// Anchors the open spring clock right when the Wayland surface maps (`WindowOpened`)
    /// so zero opening frames are dropped during swapchain creation.
    pub fn reset_open_clock(&mut self, now: Instant) {
        if matches!(self.phase, PopupPhase::Opening { .. }) {
            if self.reduced_motion {
                if let PopupPhase::Opening { active } = self.phase {
                    self.phase = PopupPhase::Open { active };
                    self.spring.snap(1.0);
                    self.progress = 1.0;
                    self.last_tick = None;
                }
            } else {
                self.spring.snap(0.0);
                self.progress = 0.0;
                self.apply_open_spring();
                self.last_tick = Some(now);
            }
        }
    }

    fn step_spring_elapsed(&mut self, total_dt: f32) -> bool {
        let mut rem = total_dt.clamp(0.0, 0.5);
        if rem <= 0.0 {
            return true;
        }
        while rem > 0.0 {
            let chunk = rem.min(0.04);
            let _ = self.spring.step(chunk);
            rem -= chunk;
            let omega = self.spring.stiffness.sqrt().max(1.0);
            if (self.spring.pos - self.spring.target).abs() < 0.01
                && (self.spring.vel.abs() / omega) < 0.015
            {
                self.spring.snap(self.spring.target);
                return false;
            }
        }
        true
    }

    pub fn tick(&mut self, now: Instant) -> PopupTickResult<T> {
        let elapsed = self
            .last_tick
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32())
            .unwrap_or(0.016);
        self.last_tick = Some(now);

        match self.phase {
            PopupPhase::Closed => {
                self.last_tick = None;
                PopupTickResult {
                    just_opened: None,
                    just_closed: false,
                    still_animating: false,
                }
            }
            PopupPhase::Open { .. } => {
                self.spring.snap(1.0);
                self.progress = 1.0;
                self.last_tick = None;
                PopupTickResult {
                    just_opened: None,
                    just_closed: false,
                    still_animating: false,
                }
            }
            PopupPhase::Opening { active } => {
                if self.reduced_motion {
                    self.phase = PopupPhase::Open { active };
                    self.spring.snap(1.0);
                    self.progress = 1.0;
                    self.last_tick = None;
                    return PopupTickResult {
                        just_opened: None,
                        just_closed: false,
                        still_animating: false,
                    };
                }
                let moving = self.step_spring_elapsed(elapsed);
                self.progress = self.spring.pos;
                if !moving {
                    self.phase = PopupPhase::Open { active };
                    self.progress = 1.0;
                    self.last_tick = None;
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
            PopupPhase::Closing { next, .. } => {
                if self.reduced_motion {
                    return if let Some(target) = next {
                        self.phase = PopupPhase::Open { active: target };
                        self.spring.snap(1.0);
                        self.progress = 1.0;
                        self.last_tick = None;
                        PopupTickResult {
                            just_opened: Some(target),
                            just_closed: false,
                            still_animating: false,
                        }
                    } else {
                        self.close_instant();
                        PopupTickResult {
                            just_opened: None,
                            just_closed: true,
                            still_animating: false,
                        }
                    };
                }
                let moving = self.step_spring_elapsed(elapsed);
                self.progress = self.spring.pos;
                if !moving {
                    if let Some(target) = next {
                        self.phase = PopupPhase::Opening { active: target };
                        self.spring.snap(0.0);
                        self.progress = 0.0;
                        self.apply_open_spring();
                        PopupTickResult {
                            just_opened: Some(target),
                            just_closed: false,
                            still_animating: true,
                        }
                    } else {
                        self.phase = PopupPhase::Closed;
                        self.spring.snap(0.0);
                        self.progress = 0.0;
                        self.last_tick = None;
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

/// Clean velocity-preserving damped harmonic oscillator for UI motion.
/// Sub-stepped semi-implicit Euler keeps the motion stable at any frame rate
/// and reversals in flight carry their existing velocity (no pops).
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring1D {
    pub pos: f32,
    pub vel: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
}

#[allow(dead_code)]
impl Spring1D {
    pub fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            pos: initial,
            vel: 0.0,
            target: initial,
            stiffness,
            damping,
        }
    }

    /// Hard jump to `val` (kills velocity), e.g. when a popup opens at a new spot.
    pub fn snap(&mut self, val: f32) {
        self.pos = val;
        self.vel = 0.0;
        self.target = val;
    }

    pub fn set_target(&mut self, val: f32) {
        self.target = val;
    }

    /// Advances the spring by `dt` (clamped to 0.001..=0.05) with fixed-size sub-steps.
    /// Returns `true` while still moving; snaps cleanly onto `target` once settled.
    pub fn step(&mut self, dt: f32) -> bool {
        let dt = dt.clamp(0.001, 0.05);
        let sub_steps = (dt / 0.01).ceil() as usize;
        let h = dt / sub_steps as f32;
        for _ in 0..sub_steps {
            let accel = self.stiffness * (self.target - self.pos) - self.damping * self.vel;
            self.vel += accel * h;
            self.pos += self.vel * h;
        }
        if self.is_settled() {
            self.pos = self.target;
            self.vel = 0.0;
            return false;
        }
        true
    }

    pub fn is_settled(&self) -> bool {
        (self.pos - self.target).abs() < 0.001 && self.vel.abs() < 0.005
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
    fn popup_anim_spring_preserves_velocity_on_rapid_reversal() {
        let t0 = Instant::now();
        let mut anim = PopupAnim::new(0.32, 0.22, 0.14, 1.02);
        assert_eq!(anim.toggle(1u8, t0), Some(1));
        for i in 1..=3 {
            anim.tick(t0 + Duration::from_millis(i * 12));
        }
        let vel_open = anim.spring.vel;
        let pos_open = anim.spring.pos;
        assert!(vel_open > 1.0, "opening spring should carry upward velocity");

        // Rapid toggle to close: velocity stays positive while target flips to 0.0.
        let t_rev = t0 + Duration::from_millis(36);
        assert_eq!(anim.toggle(1u8, t_rev), None);
        assert_eq!(anim.spring.vel, vel_open);
        anim.tick(t_rev + Duration::from_millis(8));
        assert!(anim.spring.pos > pos_open, "inertia drifts forward before braking");

        // Rapid re-open mid-close preserves current momentum cleanly.
        let vel_mid_close = anim.spring.vel;
        assert_eq!(anim.toggle(1u8, t_rev + Duration::from_millis(12)), Some(1));
        assert_eq!(anim.spring.vel, vel_mid_close);
        assert_eq!(anim.phase, PopupPhase::Opening { active: 1 });
    }

    #[test]
    fn reduced_motion_snaps_instantly() {
        let t0 = Instant::now();
        let mut anim = PopupAnim::new(0.32, 0.22, 0.14, 1.02);
        anim.set_reduced_motion(true);
        assert_eq!(anim.toggle(1u8, t0), Some(1));
        assert_eq!(anim.phase, PopupPhase::Open { active: 1 });
        assert_eq!(anim.progress, 1.0);
        assert!(!anim.is_animating());

        // Switching snaps immediately without closing phase.
        assert_eq!(anim.toggle(2u8, t0 + Duration::from_millis(10)), Some(2));
        assert_eq!(anim.phase, PopupPhase::Open { active: 2 });
        assert_eq!(anim.progress, 1.0);

        // Closing snaps directly to Closed.
        assert!(!anim.close(t0 + Duration::from_millis(20)));
        assert_eq!(anim.phase, PopupPhase::Closed);
        assert_eq!(anim.progress, 0.0);
    }

    #[test]
    fn spring_settles_cleanly_to_target() {
        let mut s = Spring1D::new(0.0, 260.0, 32.0);
        assert!(s.is_settled(), "a fresh spring starts at its target");
        s.set_target(1.0);
        assert!(!s.is_settled());
        let mut steps = 0;
        loop {
            let moving = s.step(0.016);
            steps += 1;
            if !moving {
                break;
            }
            assert!(s.pos <= 1.05, "should not overshoot far past target");
            assert!(steps < 1000, "spring should settle in finite time");
        }
        assert!(s.is_settled());
        assert_eq!(s.pos, 1.0);
        assert_eq!(s.vel, 0.0);
    }

    #[test]
    fn spring_mid_flight_reversal_preserves_velocity() {
        let mut s = Spring1D::new(0.0, 260.0, 32.0);
        s.set_target(1.0);
        for _ in 0..5 {
            assert!(s.step(0.016));
        }
        let vel_mid = s.vel;
        let pos_mid = s.pos;
        assert!(vel_mid > 0.5, "spring should be moving toward target");

        // Reverse in flight: velocity must NOT reset or flip; inertia carries forward first.
        s.set_target(0.0);
        assert_eq!(s.vel, vel_mid); // target change alone preserves velocity
        let moving = s.step(0.016);
        assert!(moving);
        assert!(s.vel > 0.0 && s.vel < vel_mid, "inertia stays forward while braking");
        assert!(s.pos > pos_mid, "position keeps drifting forward on the first step");

        // Then the restored spring brakes smoothly and settles at 0.
        let mut steps = 0;
        loop {
            if !s.step(0.016) {
                break;
            }
            steps += 1;
            assert!(steps < 1000, "reversed spring should settle");
            assert!(s.pos >= -0.05, "no wild overshoot past reversed target");
        }
        assert!(s.is_settled());
        assert_eq!(s.pos, 0.0);
        assert_eq!(s.vel, 0.0);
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
