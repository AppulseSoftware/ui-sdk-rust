//! Renderer-agnostic keyboard input types.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub cmd: bool,
}

impl Modifiers {
    pub const fn none() -> Self {
        Self {
            shift: false,
            ctrl: false,
            alt: false,
            cmd: false,
        }
    }

    pub const fn has_shortcut_mods(self) -> bool {
        self.ctrl || self.alt || self.cmd
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Enter,
    Space,
    Escape,
    Tab,
    Backspace,
    Char(char),
    Other(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyEvent {
    pub key: Key,
    pub mods: Modifiers,
    /// Monotonic event timestamp in seconds (for typeahead timeout, hover warmup, etc.).
    pub time_secs: f64,
    /// Whether the active reading direction is RTL (mirrors Left/Right in horizontal roving).
    pub rtl: bool,
}

impl KeyEvent {
    pub fn simple(key: Key) -> Self {
        Self {
            key,
            mods: Modifiers::none(),
            time_secs: 0.0,
            rtl: false,
        }
    }

    pub fn with_shift(mut self) -> Self {
        self.mods.shift = true;
        self
    }

    pub fn at(mut self, time_secs: f64) -> Self {
        self.time_secs = time_secs;
        self
    }
}
