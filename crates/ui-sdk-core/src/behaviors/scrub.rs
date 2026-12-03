//! `Scrub` / `Commit` behavior: bounded numeric value scrubbing with live preview,
//! keyboard stepping (Arrow / Page / Home / End / Shift fine-step), and Escape cancel-to-restore.

use crate::input::{Key, KeyEvent};

#[derive(Clone, Debug, PartialEq)]
pub struct ScrubState {
    pub value: f64,
    /// Pre-drag value saved so pressing Escape mid-scrub restores cleanly.
    pub draft_origin: Option<f64>,
}

impl ScrubState {
    pub const fn new(value: f64) -> Self {
        Self {
            value,
            draft_origin: None,
        }
    }

    pub const fn is_scrubbing(&self) -> bool {
        self.draft_origin.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrubOutcome {
    Draft { previous: f64, value: f64 },
    Committed { previous: f64, value: f64 },
    Cancelled { restored: f64 },
    Ignored,
}

#[derive(Clone, Copy, Debug)]
pub struct Scrub {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub page_step: f64,
    pub fine_step: f64,
}

impl Scrub {
    pub fn new(min: f64, max: f64, step: f64) -> Self {
        let span = (max - min).abs().max(f64::EPSILON);
        Self {
            min,
            max,
            step: step.max(f64::EPSILON),
            page_step: (span / 10.0).max(step),
            fine_step: (step / 5.0).max(0.1),
        }
    }

    pub fn clamp_snap(&self, raw: f64, fine: bool) -> f64 {
        let s = if fine { self.fine_step } else { self.step };
        let clamped = raw.clamp(self.min, self.max);
        let steps = ((clamped - self.min) / s).round();
        (self.min + steps * s).clamp(self.min, self.max)
    }

    pub fn fraction(&self, value: f64) -> f32 {
        let span = (self.max - self.min).abs();
        if span <= f64::EPSILON {
            return 0.0;
        }
        ((value - self.min) / span).clamp(0.0, 1.0) as f32
    }

    pub fn value_from_fraction(&self, frac: f32, fine: bool) -> f64 {
        let raw = self.min + (self.max - self.min) * f64::from(frac.clamp(0.0, 1.0));
        self.clamp_snap(raw, fine)
    }

    pub fn begin_or_update_drag(
        &self,
        state: &mut ScrubState,
        fraction: f32,
        fine: bool,
    ) -> ScrubOutcome {
        if state.draft_origin.is_none() {
            state.draft_origin = Some(state.value);
        }
        let prev = state.value;
        let next = self.value_from_fraction(fraction, fine);
        state.value = next;
        if (next - prev).abs() > f64::EPSILON {
            ScrubOutcome::Draft {
                previous: prev,
                value: next,
            }
        } else {
            ScrubOutcome::Ignored
        }
    }

    pub fn commit_drag(&self, state: &mut ScrubState) -> ScrubOutcome {
        let Some(origin) = state.draft_origin.take() else {
            return ScrubOutcome::Ignored;
        };
        if (state.value - origin).abs() > f64::EPSILON {
            ScrubOutcome::Committed {
                previous: origin,
                value: state.value,
            }
        } else {
            ScrubOutcome::Ignored
        }
    }

    pub fn cancel_drag(&self, state: &mut ScrubState) -> ScrubOutcome {
        let Some(origin) = state.draft_origin.take() else {
            return ScrubOutcome::Ignored;
        };
        state.value = origin;
        ScrubOutcome::Cancelled { restored: origin }
    }

    pub fn set_direct(&self, state: &mut ScrubState, raw: f64) -> ScrubOutcome {
        let prev = state.value;
        let next = self.clamp_snap(raw, false);
        state.draft_origin = None;
        state.value = next;
        if (next - prev).abs() > f64::EPSILON {
            ScrubOutcome::Committed {
                previous: prev,
                value: next,
            }
        } else {
            ScrubOutcome::Ignored
        }
    }

    pub fn handle_key(&self, state: &mut ScrubState, ev: &KeyEvent) -> ScrubOutcome {
        if ev.mods.has_shortcut_mods() {
            return ScrubOutcome::Ignored;
        }
        if ev.key == Key::Escape && state.is_scrubbing() {
            return self.cancel_drag(state);
        }
        let step = if ev.mods.shift {
            self.fine_step
        } else {
            self.step
        };
        let prev = state.value;
        let next = match ev.key {
            Key::Right | Key::Up => self.clamp_snap(prev + step, ev.mods.shift),
            Key::Left | Key::Down => self.clamp_snap(prev - step, ev.mods.shift),
            Key::PageUp => self.clamp_snap(prev + self.page_step, false),
            Key::PageDown => self.clamp_snap(prev - self.page_step, false),
            Key::Home => self.min,
            Key::End => self.max,
            _ => return ScrubOutcome::Ignored,
        };
        state.value = next;
        if (next - prev).abs() > f64::EPSILON {
            ScrubOutcome::Committed {
                previous: prev,
                value: next,
            }
        } else {
            ScrubOutcome::Ignored
        }
    }
}
