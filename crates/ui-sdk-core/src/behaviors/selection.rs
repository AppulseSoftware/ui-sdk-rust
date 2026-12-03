//! `Selection` behavior: single, multi, toggle, Shift-range selection, select-all, and clear.

use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectionMode {
    #[default]
    Single,
    Multi,
    Toggle,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectionState {
    pub selected: BTreeSet<String>,
    pub anchor: Option<String>,
}

impl SelectionState {
    pub fn with_selected<I, S>(keys: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let selected: BTreeSet<String> = keys.into_iter().map(Into::into).collect();
        let anchor = selected.iter().next().cloned();
        Self { selected, anchor }
    }

    pub fn is_selected(&self, key: &str) -> bool {
        self.selected.contains(key)
    }

    pub fn count(&self) -> usize {
        self.selected.len()
    }

    pub fn ordered(&self, universe: &[&str]) -> Vec<String> {
        universe
            .iter()
            .filter(|k| self.selected.contains(**k))
            .map(|k| (*k).to_owned())
            .collect()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Selection {
    pub mode: SelectionMode,
    pub disallow_empty: bool,
}

impl Selection {
    pub const fn single() -> Self {
        Self {
            mode: SelectionMode::Single,
            disallow_empty: false,
        }
    }

    pub const fn multi() -> Self {
        Self {
            mode: SelectionMode::Multi,
            disallow_empty: false,
        }
    }

    pub const fn disallow_empty(mut self, yes: bool) -> Self {
        self.disallow_empty = yes;
        self
    }

    /// Select or toggle `key`. When `extend` (Shift) is true in `Multi` mode, selects the
    /// inclusive range from `state.anchor` to `key` in `ordered_enabled`.
    pub fn press(
        &self,
        state: &mut SelectionState,
        key: &str,
        extend: bool,
        ordered_enabled: &[&str],
    ) -> bool {
        if !ordered_enabled.contains(&key) {
            return false;
        }
        let before = state.selected.clone();

        match self.mode {
            SelectionMode::Single => {
                state.selected.clear();
                state.selected.insert(key.to_owned());
                state.anchor = Some(key.to_owned());
            }
            SelectionMode::Toggle => {
                if state.selected.contains(key) {
                    if !self.disallow_empty || state.selected.len() > 1 {
                        state.selected.remove(key);
                    }
                } else {
                    state.selected.clear();
                    state.selected.insert(key.to_owned());
                    state.anchor = Some(key.to_owned());
                }
            }
            SelectionMode::Multi => {
                if extend {
                    let anchor_key = state.anchor.as_deref().unwrap_or(key);
                    if let (Some(a), Some(b)) = (
                        ordered_enabled.iter().position(|k| *k == anchor_key),
                        ordered_enabled.iter().position(|k| *k == key),
                    ) {
                        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                        for &item in &ordered_enabled[lo..=hi] {
                            state.selected.insert(item.to_owned());
                        }
                    }
                } else if state.selected.contains(key) {
                    if !self.disallow_empty || state.selected.len() > 1 {
                        state.selected.remove(key);
                    }
                    state.anchor = Some(key.to_owned());
                } else {
                    state.selected.insert(key.to_owned());
                    state.anchor = Some(key.to_owned());
                }
            }
        }

        state.selected != before
    }

    pub fn select_all(&self, state: &mut SelectionState, ordered_enabled: &[&str]) -> bool {
        if self.mode != SelectionMode::Multi {
            return false;
        }
        let before = state.selected.clone();
        for &k in ordered_enabled {
            state.selected.insert(k.to_owned());
        }
        state.selected != before
    }

    pub fn clear(&self, state: &mut SelectionState) -> bool {
        if self.disallow_empty || state.selected.is_empty() {
            return false;
        }
        state.selected.clear();
        state.anchor = None;
        true
    }
}
