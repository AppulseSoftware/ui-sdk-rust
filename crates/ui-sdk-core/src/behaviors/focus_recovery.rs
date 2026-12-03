//! `FocusRecovery` behavior: when the currently focused item disappears (deleted, filtered out,
//! or disabled), chooses the nearest surviving sibling or a container fallback.

use crate::effect::{Effects, UiEffect};

/// Compute the next focus key when `removed_or_focused` is no longer present among `remaining`.
///
/// Strategy (matching `@ui-sdk/core`'s `createFocusRecovery`):
/// 1. If `previous_order` had `focused` at index `i`, prefer the first surviving key at `>= i`.
/// 2. Otherwise prefer the closest surviving key `< i`.
/// 3. Otherwise fall back to `fallback_key` (e.g. a search input or parent container).
pub fn recover_focus<'a>(
    focused: Option<&str>,
    previous_order: &[&str],
    remaining_enabled: &[&'a str],
    fallback_key: &'a str,
) -> &'a str {
    let Some(focused) = focused else {
        return remaining_enabled.first().copied().unwrap_or(fallback_key);
    };
    if let Some(&still_there) = remaining_enabled.iter().find(|&&k| k == focused) {
        return still_there;
    }

    if let Some(old_idx) = previous_order.iter().position(|&k| k == focused) {
        for &candidate in &previous_order[old_idx + 1..] {
            if let Some(&alive) = remaining_enabled.iter().find(|&&k| k == candidate) {
                return alive;
            }
        }
        for &candidate in previous_order[..old_idx].iter().rev() {
            if let Some(&alive) = remaining_enabled.iter().find(|&&k| k == candidate) {
                return alive;
            }
        }
    }

    remaining_enabled.first().copied().unwrap_or(fallback_key)
}

/// Emit a [`UiEffect::Focus`] targeting the recovered key.
pub fn recover_focus_effect(
    focused: Option<&str>,
    previous_order: &[&str],
    remaining_enabled: &[&str],
    fallback_key: &str,
    ring: bool,
) -> Effects<UiEffect> {
    let next = recover_focus(focused, previous_order, remaining_enabled, fallback_key);
    Effects::one(UiEffect::Focus {
        key: next.to_owned(),
        ring,
    })
}
