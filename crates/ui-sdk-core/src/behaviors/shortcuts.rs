//! `Shortcuts` behavior: scoped keyboard chord registry respecting modals and text input focus.

use crate::input::{Key, KeyEvent, Modifiers};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub id: &'static str,
    pub label: &'static str,
    pub key: Key,
    pub mods: Modifiers,
    pub allow_in_text_input: bool,
}

impl Shortcut {
    pub const fn cmd(id: &'static str, label: &'static str, ch: char) -> Self {
        Self {
            id,
            label,
            key: Key::Char(ch),
            mods: Modifiers {
                shift: false,
                ctrl: false,
                alt: false,
                cmd: true,
            },
            allow_in_text_input: false,
        }
    }

    pub const fn cmd_shift(id: &'static str, label: &'static str, ch: char) -> Self {
        Self {
            id,
            label,
            key: Key::Char(ch),
            mods: Modifiers {
                shift: true,
                ctrl: false,
                alt: false,
                cmd: true,
            },
            allow_in_text_input: false,
        }
    }

    pub fn matches(&self, ev: &KeyEvent, text_focused: bool) -> bool {
        if text_focused && !self.allow_in_text_input {
            return false;
        }
        let key_ok = match (&self.key, &ev.key) {
            (Key::Char(a), Key::Char(b)) => a.eq_ignore_ascii_case(b),
            (a, b) => a == b,
        };
        key_ok && self.mods == ev.mods
    }

    pub fn format_display(&self, mac: bool) -> String {
        let mut out = String::new();
        if self.mods.ctrl {
            out.push_str(if mac { "⌃" } else { "Ctrl+" });
        }
        if self.mods.alt {
            out.push_str(if mac { "⌥" } else { "Alt+" });
        }
        if self.mods.shift {
            out.push_str(if mac { "⇧" } else { "Shift+" });
        }
        if self.mods.cmd {
            out.push_str(if mac { "⌘" } else { "Ctrl+" });
        }
        match &self.key {
            Key::Char(c) => out.push(c.to_ascii_uppercase()),
            Key::Escape => out.push_str("Esc"),
            Key::Enter => out.push_str("↵"),
            other => out.push_str(&format!("{other:?}")),
        }
        out
    }
}

#[derive(Clone, Debug, Default)]
pub struct ShortcutRegistry {
    shortcuts: Vec<Shortcut>,
}

impl ShortcutRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(mut self, shortcut: Shortcut) -> Self {
        self.shortcuts.push(shortcut);
        self
    }

    pub fn resolve(&self, ev: &KeyEvent, text_focused: bool, modal_open: bool) -> Option<&'static str> {
        if modal_open {
            return None;
        }
        self.shortcuts
            .iter()
            .find(|s| s.matches(ev, text_focused))
            .map(|s| s.id)
    }
}
