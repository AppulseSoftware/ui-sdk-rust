//! `Popup` behavior: open/close lifecycle, presets (`Popover`, `Dialog`, `Menu`, `Tooltip`),
//! dismissal rules, and focus entry/return effects.

use crate::effect::{Effects, UiEffect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupPreset {
    Popover,
    Dialog,
    Menu,
    Tooltip,
}

impl PopupPreset {
    pub const fn is_modal(self) -> bool {
        matches!(self, Self::Popover | Self::Dialog | Self::Menu)
    }

    pub const fn returns_focus_on_escape(self) -> bool {
        !matches!(self, Self::Tooltip)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DismissReason {
    Escape,
    OutsidePress,
    Selection,
    Toggle,
    Programmatic,
    Agent,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PopupState {
    pub open: bool,
    pub opened_by_keyboard: bool,
    pub last_dismiss: Option<DismissReason>,
}

impl PopupState {
    pub const fn is_open(&self) -> bool {
        self.open
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Popup {
    preset: PopupPreset,
}

impl Popup {
    pub const fn new(preset: PopupPreset) -> Self {
        Self { preset }
    }

    pub const fn preset(&self) -> PopupPreset {
        self.preset
    }

    pub fn open(
        &self,
        state: &mut PopupState,
        focus_target: Option<String>,
        by_keyboard: bool,
    ) -> Effects<UiEffect> {
        if state.open {
            return Effects::none();
        }
        state.open = true;
        state.opened_by_keyboard = by_keyboard;
        state.last_dismiss = None;
        if let Some(key) = focus_target {
            Effects::one(UiEffect::FocusWhenShown {
                key,
                ring: by_keyboard,
            })
        } else {
            Effects::none()
        }
    }

    pub fn close(
        &self,
        state: &mut PopupState,
        trigger_key: &str,
        reason: DismissReason,
    ) -> Effects<UiEffect> {
        if !state.open {
            return Effects::none();
        }
        let ring = state.opened_by_keyboard || reason == DismissReason::Escape;
        state.open = false;
        state.last_dismiss = Some(reason);
        let return_focus = match reason {
            DismissReason::OutsidePress | DismissReason::Programmatic | DismissReason::Agent => false,
            DismissReason::Escape => self.preset.returns_focus_on_escape(),
            DismissReason::Selection | DismissReason::Toggle => true,
        };
        if return_focus {
            Effects::one(UiEffect::ReturnFocus {
                key: trigger_key.to_owned(),
                ring,
            })
        } else {
            Effects::none()
        }
    }

    pub fn toggle(
        &self,
        state: &mut PopupState,
        trigger_key: &str,
        focus_target: Option<String>,
        by_keyboard: bool,
    ) -> Effects<UiEffect> {
        if state.open {
            self.close(state, trigger_key, DismissReason::Toggle)
        } else {
            self.open(state, focus_target, by_keyboard)
        }
    }
}
