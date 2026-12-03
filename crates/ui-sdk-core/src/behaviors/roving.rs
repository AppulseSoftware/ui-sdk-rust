//! `RovingFocus` behavior: single Tab stop + Arrow/Home/End navigation with disabled-item
//! skipping, wrapping, and RTL direction support.

use crate::input::{Key, KeyEvent};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RovingAxis {
    #[default]
    Vertical,
    Horizontal,
    Both,
}

#[derive(Clone, Copy, Debug)]
pub struct RovingItem<'a> {
    pub key: &'a str,
    pub disabled: bool,
}

impl<'a> RovingItem<'a> {
    pub const fn enabled(key: &'a str) -> Self {
        Self {
            key,
            disabled: false,
        }
    }

    pub const fn new(key: &'a str, disabled: bool) -> Self {
        Self { key, disabled }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RovingState {
    pub active: Option<String>,
}

impl RovingState {
    pub fn is_active(&self, key: &str) -> bool {
        self.active.as_deref() == Some(key)
    }

    pub fn set_active(&mut self, key: impl Into<String>) {
        self.active = Some(key.into());
    }

    /// Which item holds the Tab stop (`tabindex="0"`): the active item if present and enabled,
    /// otherwise `preferred`, otherwise the first enabled item.
    pub fn is_tab_stop<'a>(&self, key: &str, preferred: Option<&str>, items: &[RovingItem<'a>]) -> bool {
        let stop = self
            .active
            .as_deref()
            .filter(|k| items.iter().any(|it| it.key == *k && !it.disabled))
            .or_else(|| {
                preferred.filter(|k| items.iter().any(|it| it.key == *k && !it.disabled))
            })
            .or_else(|| items.iter().find(|it| !it.disabled).map(|it| it.key));
        stop == Some(key)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RovingOutcome {
    Moved(String),
    Activate(String),
    Ignored,
}

#[derive(Clone, Copy, Debug)]
pub struct RovingFocus {
    axis: RovingAxis,
    wrap: bool,
    space_activates: bool,
}

impl RovingFocus {
    pub const fn vertical() -> Self {
        Self {
            axis: RovingAxis::Vertical,
            wrap: true,
            space_activates: false,
        }
    }

    pub const fn horizontal() -> Self {
        Self {
            axis: RovingAxis::Horizontal,
            wrap: true,
            space_activates: false,
        }
    }

    pub const fn both() -> Self {
        Self {
            axis: RovingAxis::Both,
            wrap: true,
            space_activates: true,
        }
    }

    pub const fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }

    pub const fn space_activates(mut self, yes: bool) -> Self {
        self.space_activates = yes;
        self
    }

    /// Ensure `state.active` points to a valid enabled item (preferring `preferred` if given).
    pub fn sync_active(&self, state: &mut RovingState, preferred: Option<&str>, items: &[RovingItem<'_>]) {
        let valid = state
            .active
            .as_deref()
            .is_some_and(|k| items.iter().any(|i| i.key == k && !i.disabled));
        if valid {
            return;
        }
        let chosen = preferred
            .filter(|k| items.iter().any(|i| i.key == *k && !i.disabled))
            .or_else(|| items.iter().find(|i| !i.disabled).map(|i| i.key));
        state.active = chosen.map(str::to_owned);
    }

    pub fn handle_key(
        &self,
        state: &mut RovingState,
        ev: &KeyEvent,
        items: &[RovingItem<'_>],
    ) -> RovingOutcome {
        if ev.mods.has_shortcut_mods() || items.is_empty() {
            return RovingOutcome::Ignored;
        }

        let enabled: Vec<&str> = items.iter().filter(|i| !i.disabled).map(|i| i.key).collect();
        if enabled.is_empty() {
            return RovingOutcome::Ignored;
        }

        let current_pos = state
            .active
            .as_deref()
            .and_then(|k| enabled.iter().position(|e| *e == k));

        let step = match (&ev.key, self.axis) {
            (Key::Down, RovingAxis::Vertical | RovingAxis::Both) => Some(1isize),
            (Key::Up, RovingAxis::Vertical | RovingAxis::Both) => Some(-1isize),
            (Key::Right, RovingAxis::Horizontal | RovingAxis::Both) => {
                Some(if ev.rtl { -1 } else { 1 })
            }
            (Key::Left, RovingAxis::Horizontal | RovingAxis::Both) => {
                Some(if ev.rtl { 1 } else { -1 })
            }
            (Key::Home, _) => {
                let target = enabled[0].to_owned();
                state.active = Some(target.clone());
                return RovingOutcome::Moved(target);
            }
            (Key::End, _) => {
                let target = enabled[enabled.len() - 1].to_owned();
                state.active = Some(target.clone());
                return RovingOutcome::Moved(target);
            }
            (Key::Enter, _) => {
                let target = current_pos.map(|i| enabled[i]).unwrap_or(enabled[0]).to_owned();
                return RovingOutcome::Activate(target);
            }
            (Key::Space, _) if self.space_activates => {
                let target = current_pos.map(|i| enabled[i]).unwrap_or(enabled[0]).to_owned();
                return RovingOutcome::Activate(target);
            }
            _ => None,
        };

        let Some(delta) = step else {
            return RovingOutcome::Ignored;
        };

        let len = enabled.len() as isize;
        let next = match current_pos {
            Some(pos) => {
                let raw = pos as isize + delta;
                if self.wrap {
                    raw.rem_euclid(len) as usize
                } else {
                    raw.clamp(0, len - 1) as usize
                }
            }
            None if delta > 0 => 0,
            None => enabled.len() - 1,
        };

        let target = enabled[next].to_owned();
        state.active = Some(target.clone());
        RovingOutcome::Moved(target)
    }
}
