//! `Typeahead` behavior and `fuzzy_score` text ranker.

use crate::input::{Key, KeyEvent};

/// Score `query` against `candidate` (higher = stronger match; `None` = no match).
///
/// Prefers exact prefix > word-boundary match > contiguous substring > ordered subsequence.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    let c = candidate.to_ascii_lowercase();
    if c == q {
        return Some(1000);
    }
    if c.starts_with(&q) {
        return Some(800 - (c.len() - q.len()) as i32);
    }
    if let Some(pos) = c.find(&q) {
        let word_boundary = pos == 0
            || matches!(
                c.as_bytes()[pos - 1],
                b' ' | b'-' | b'_' | b'/' | b'.'
            );
        let base = if word_boundary { 600 } else { 400 };
        return Some(base - pos as i32 * 2 - (c.len() - q.len()) as i32);
    }

    // Subsequence match with gap penalty.
    let mut score = 200i32;
    let mut last_idx = None;
    let mut search_from = 0usize;
    for ch in q.chars() {
        let found = c[search_from..].find(ch)?;
        let idx = search_from + found;
        if let Some(prev) = last_idx {
            let gap = idx - prev - 1;
            if gap == 0 {
                score += 12;
            } else {
                score -= gap as i32 * 3;
            }
        }
        last_idx = Some(idx);
        search_from = idx + ch.len_utf8();
    }
    Some(score.max(1))
}

/// Byte ranges in `candidate` matched by `query` (for highlighting search hits).
pub fn match_ranges(query: &str, candidate: &str) -> Vec<std::ops::Range<usize>> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let c = candidate.to_ascii_lowercase();
    if let Some(pos) = c.find(&q) {
        return vec![pos..pos + q.len()];
    }
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    let mut from = 0;
    for ch in q.chars() {
        let Some(rel) = c[from..].find(ch) else {
            return Vec::new();
        };
        let start = from + rel;
        let end = start + ch.len_utf8();
        if let Some(last) = ranges.last_mut()
            && last.end == start
        {
            last.end = end;
        } else {
            ranges.push(start..end);
        }
        from = end;
    }
    ranges
}

/// Split `candidate` into `(slice, matched)` segments for rendering highlighted text.
pub fn match_segments<'a>(query: &str, candidate: &'a str) -> Vec<(&'a str, bool)> {
    let ranges = match_ranges(query, candidate);
    if ranges.is_empty() {
        return vec![(candidate, false)];
    }
    let mut out = Vec::new();
    let mut cursor = 0;
    for r in ranges {
        if r.start > cursor && candidate.is_char_boundary(r.start) {
            out.push((&candidate[cursor..r.start], false));
        }
        if candidate.is_char_boundary(r.start) && candidate.is_char_boundary(r.end) {
            out.push((&candidate[r.start..r.end], true));
            cursor = r.end;
        }
    }
    if cursor < candidate.len() {
        out.push((&candidate[cursor..], false));
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TypeaheadState {
    pub buffer: String,
    pub last_key_time: f64,
}

impl TypeaheadState {
    pub fn clear(&mut self) {
        self.buffer.clear();
    }
}

/// Accumulates typed characters (resetting after `timeout_secs` idle) and picks the best match.
#[derive(Clone, Copy, Debug)]
pub struct Typeahead {
    timeout_secs: f64,
}

impl Default for Typeahead {
    fn default() -> Self {
        Self { timeout_secs: 0.9 }
    }
}

impl Typeahead {
    pub const fn new(timeout_secs: f64) -> Self {
        Self { timeout_secs }
    }

    /// Feed a key event; returns the best matching item key `(key, label, disabled)` if matched.
    pub fn handle_key<'a>(
        &self,
        state: &mut TypeaheadState,
        ev: &KeyEvent,
        items: &[(&'a str, &'a str, bool)],
    ) -> Option<&'a str> {
        if ev.mods.has_shortcut_mods() {
            return None;
        }
        let Key::Char(ch) = ev.key else {
            return None;
        };
        if ch.is_control() || (ch == ' ' && state.buffer.is_empty()) {
            return None;
        }

        if ev.time_secs - state.last_key_time > self.timeout_secs {
            state.buffer.clear();
        }
        state.last_key_time = ev.time_secs;
        state.buffer.push(ch);

        items
            .iter()
            .filter(|(_, _, disabled)| !*disabled)
            .filter_map(|&(key, label, _)| {
                let s1 = fuzzy_score(&state.buffer, label);
                let s2 = fuzzy_score(&state.buffer, key);
                s1.max(s2).map(|score| (score, key))
            })
            .max_by_key(|(score, _)| *score)
            .map(|(_, key)| key)
    }
}
