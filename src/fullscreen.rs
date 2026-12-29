//! Fullscreen chrome visibility is independent of video playback and frame timing.
use std::time::{Duration, Instant};

const HOLD: Duration = Duration::from_millis(2600);
const FADE: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct Controls {
    fullscreen: bool,
    last_activity: Option<Instant>,
    opacity: f32,
}

impl Controls {
    pub fn sync(&mut self, fullscreen: bool) {
        if self.fullscreen != fullscreen {
            self.fullscreen = fullscreen;
            self.last_activity = None;
            self.opacity = if fullscreen { 0. } else { 1. };
        }
    }

    pub fn reveal(&mut self, now: Instant) {
        if self.fullscreen {
            self.last_activity = Some(now);
            self.opacity = 1.;
        }
    }

    pub fn tick(&mut self, now: Instant) -> bool {
        let next = if !self.fullscreen {
            1.
        } else if let Some(last) = self.last_activity {
            let elapsed = now.saturating_duration_since(last);
            let fade = elapsed.saturating_sub(HOLD);
            1. - (fade.as_secs_f32() / FADE.as_secs_f32()).min(1.)
        } else {
            0.
        };
        let changed = next != self.opacity;
        self.opacity = next;
        changed
    }

    pub fn opacity(&self) -> f32 {
        if self.fullscreen { self.opacity } else { 1. }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_screen_starts_clean_and_motion_reveals_then_fades() {
        let start = Instant::now();
        let mut c = Controls::default();
        assert_eq!(c.opacity(), 1.);
        c.sync(true);
        assert_eq!(c.opacity(), 0.);
        c.reveal(start);
        assert_eq!(c.opacity(), 1.);
        assert!(!c.tick(start + HOLD));
        assert!(c.tick(start + HOLD + FADE / 2));
        assert!((c.opacity() - 0.5).abs() < 0.001);
        assert!(c.tick(start + HOLD + FADE));
        assert_eq!(c.opacity(), 0.);
        assert!(!c.tick(start + HOLD + FADE * 2));
        c.reveal(start + HOLD + FADE * 2);
        assert_eq!(c.opacity(), 1.);
        c.sync(false);
        assert_eq!(c.opacity(), 1.);
        c.sync(true);
        assert_eq!(c.opacity(), 0.);
    }
}
