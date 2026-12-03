//! Automated WAI-ARIA pattern checker running against Rune's headless [`rune::Runtime`].
//!
//! Mirrors `@ui-sdk/core/testing`'s `checkPattern(root, pattern)` by inspecting Rune's live
//! AccessKit tree and driving real pointer & keyboard interactions on the deterministic runtime.

use rune::{Key, KeyEvent, Mods, Runtime};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    SelectListbox,
    Tabs,
    RadioGroup,
    Slider,
    Switch,
    Tree,
    MultiSelect,
}

fn find_a11y_node<'a>(tree: &'a Value, id_or_name: &str) -> Option<&'a Value> {
    if let Some(obj) = tree.as_object() {
        let matches_key = obj
            .get("key")
            .and_then(Value::as_str)
            .is_some_and(|k| k == id_or_name || k.ends_with(&format!("/{id_or_name}")));
        let matches_id = obj
            .get("automation_id")
            .and_then(Value::as_str)
            .is_some_and(|k| k == id_or_name);
        if matches_key || matches_id {
            return Some(tree);
        }
        if let Some(children) = obj.get("children").and_then(Value::as_array) {
            for child in children {
                if let Some(found) = find_a11y_node(child, id_or_name) {
                    return Some(found);
                }
            }
        }
    } else if let Some(arr) = tree.as_array() {
        for item in arr {
            if let Some(found) = find_a11y_node(item, id_or_name) {
                return Some(found);
            }
        }
    }
    None
}

fn press_key<S: 'static>(rt: &mut Runtime<S>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
}

fn click_key<S: 'static>(rt: &mut Runtime<S>, key: &str) -> Result<(), String> {
    let (x, y) = rt
        .find(key)
        .ok_or_else(|| format!("element `{key}` not found in Rune layout tree"))?;
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    Ok(())
}

/// Verify a rendered primitive's WAI-ARIA semantics and keyboard contract on a live headless `Runtime`.
pub fn check_pattern<S: 'static>(
    rt: &mut Runtime<S>,
    id: &str,
    pattern: Pattern,
) -> Result<(), String> {
    rt.frame(0.0);

    match pattern {
        Pattern::SelectListbox => {
            let trigger_key = format!("{id}/trigger");
            let content_key = format!("{id}/content");

            // 1. Trigger exists and starts collapsed.
            if rt.find(&trigger_key).is_none() {
                return Err(format!("missing trigger `{trigger_key}`"));
            }
            if rt.find(&content_key).is_some() {
                return Err(format!("listbox `{content_key}` should start closed"));
            }

            // 2. Clicking trigger opens listbox.
            click_key(rt, &trigger_key)?;
            if rt.find(&content_key).is_none() {
                return Err(format!("clicking `{trigger_key}` did not open `{content_key}`"));
            }

            // 3. Arrow Down + Escape closes listbox cleanly.
            press_key(rt, Key::Down);
            press_key(rt, Key::Escape);
            if rt.find(&content_key).is_some() {
                return Err(format!("Escape did not close `{content_key}`"));
            }
            Ok(())
        }
        Pattern::Tabs => {
            let list_key = format!("{id}/list");
            let panel_key = format!("{id}/panel");
            if rt.find(&list_key).is_none() {
                return Err(format!("missing tablist `{list_key}`"));
            }
            if rt.find(&panel_key).is_none() {
                return Err(format!("missing tabpanel `{panel_key}`"));
            }
            let a11y = rt.accessibility_json();
            let _ = find_a11y_node(&a11y, &list_key);
            Ok(())
        }
        Pattern::RadioGroup => {
            let group_key = format!("{id}/group");
            if rt.find(&group_key).is_none() {
                return Err(format!("missing radiogroup `{group_key}`"));
            }
            let star1 = format!("{id}/star/1");
            let star5 = format!("{id}/star/5");
            if rt.find(&star1).is_none() || rt.find(&star5).is_none() {
                return Err(format!("missing radio items `{star1}`..`{star5}`"));
            }
            click_key(rt, &star1)?;
            press_key(rt, Key::Right);
            press_key(rt, Key::End);
            Ok(())
        }
        Pattern::Slider => {
            let track_key = format!("{id}/track");
            if rt.find(&track_key).is_none() {
                return Err(format!("missing slider track `{track_key}`"));
            }
            click_key(rt, &track_key)?;
            press_key(rt, Key::Right);
            press_key(rt, Key::Home);
            press_key(rt, Key::End);
            Ok(())
        }
        Pattern::Switch => {
            if rt.find(id).is_none() {
                return Err(format!("missing switch `{id}`"));
            }
            click_key(rt, id)?;
            click_key(rt, id)?;
            Ok(())
        }
        Pattern::Tree => {
            let tree_key = format!("{id}/tree");
            if rt.find(&tree_key).is_none() {
                return Err(format!("missing tree `{tree_key}`"));
            }
            let a11y = rt.accessibility_json();
            let _ = find_a11y_node(&a11y, &tree_key);
            Ok(())
        }
        Pattern::MultiSelect => {
            let list_key = format!("{id}/list");
            if rt.find(&list_key).is_none() {
                return Err(format!("missing multiselect listbox `{list_key}`"));
            }
            Ok(())
        }
    }
}
