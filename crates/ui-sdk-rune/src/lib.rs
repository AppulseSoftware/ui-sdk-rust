//! `ui-sdk-rune`: Rune GPU-rendered adapter for `ui-sdk-core`.
//!
//! Translates `ui-sdk-core`'s compile-time-verified [`SlotSpec`]s and [`UiEffect`]s into
//! `rune::El` trees, `rune::Tx` focus/announcement commands, top-layer anchored overlays,
//! semantic [`agent::AgentBridge`] introspection, and headless [`testing::check_pattern`] audits.

pub mod agent;
pub mod testing;

use std::rc::Rc;

use rune::{Align, El, HasPopup, Key as RuneKey, KeyEvent as RuneKeyEvent, Orientation, Side, Tx, el};
use ui_sdk_core::change::{ChangeLog, ChangeOutcome, Source};
use ui_sdk_core::effect::{Effects, UiEffect};
use ui_sdk_core::input::{Key, KeyEvent, Modifiers};
use ui_sdk_core::slot::{
    Align as CoreAlign, FocusMode, HasPopup as CoreHasPopup, Orientation as CoreOrientation,
    Side as CoreSide, SlotSpec,
};
use ui_sdk_core::{Primitive, StepOutput};

/// Optional app-state capability so `ui-sdk-rune` automatically logs accepted/blocked changes
/// and feeds screen-reader live-region announcements.
pub trait SdkHost {
    fn change_log_mut(&mut self) -> &mut ChangeLog;
    fn set_announcement(&mut self, msg: String);
}

/// Overlay layer mounted above the window body via [`root_with_layer`] so popovers and menus
/// escape clipping ancestors and draw above later siblings.
#[derive(Default)]
pub struct OverlayLayer {
    overlays: Vec<El>,
}

impl OverlayLayer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, overlay: El) {
        self.overlays.push(overlay);
    }

    pub fn is_empty(&self) -> bool {
        self.overlays.is_empty()
    }
}

/// Wrap the root body and any mounted overlays in a full-size container.
pub fn root_with_layer(body: El, layer: OverlayLayer) -> El {
    let mut root = el().key("ui-sdk-root").w_full().h_full().child(body.w_full().h_full());
    for overlay in layer.overlays {
        root = root.child(overlay);
    }
    root
}

/// Convert a Rune `KeyEvent` + `Tx` into a renderer-agnostic `ui_sdk_core::input::KeyEvent`.
pub fn translate_key(ev: &RuneKeyEvent, tx: &Tx) -> KeyEvent {
    let key = match &ev.key {
        RuneKey::Up => Key::Up,
        RuneKey::Down => Key::Down,
        RuneKey::Left => Key::Left,
        RuneKey::Right => Key::Right,
        RuneKey::Home => Key::Home,
        RuneKey::End => Key::End,
        RuneKey::PageUp => Key::PageUp,
        RuneKey::PageDown => Key::PageDown,
        RuneKey::Enter => Key::Enter,
        RuneKey::Escape => Key::Escape,
        RuneKey::Tab => Key::Tab,
        RuneKey::Backspace => Key::Backspace,
        RuneKey::Text(s) if s == " " => Key::Space,
        RuneKey::Text(s) => {
            let mut chars = s.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Key::Char(c),
                _ => Key::Other(s.clone()),
            }
        }
        other => Key::Other(format!("{other:?}")),
    };

    KeyEvent {
        key,
        mods: Modifiers {
            shift: ev.mods.shift,
            ctrl: ev.mods.ctrl,
            alt: ev.mods.alt,
            cmd: ev.mods.cmd,
        },
        time_secs: tx.clock(),
        rtl: false,
    }
}

/// Execute `ui-sdk-core` side effects on Rune's `Tx` and optional app host.
pub fn apply_effects<S: SdkHost>(fx: Effects<UiEffect>, app: &mut S, tx: &mut Tx) {
    for effect in fx {
        match effect {
            UiEffect::Focus { key, ring } => tx.focus(key, ring),
            UiEffect::FocusWhenShown { key, ring } => tx.focus_when_shown(key, ring),
            UiEffect::ReturnFocus { key, ring } => tx.return_focus(key, ring),
            UiEffect::Blur => tx.blur(),
            UiEffect::AnnouncePolite(msg) | UiEffect::AnnounceAssertive(msg) => {
                app.set_announcement(msg);
            }
            UiEffect::WakeAfter { delay_secs, .. } => {
                tx.wake_at(tx.clock() + delay_secs.max(0.0));
            }
        }
    }
}

/// Record a primitive's [`StepOutput`] into the app's [`ChangeLog`] and execute its effects.
pub fn commit_step<S, P>(
    app: &mut S,
    component_id: &str,
    out: StepOutput<P::Value, P::Reason>,
    tx: &mut Tx,
) -> bool
where
    S: SdkHost,
    P: Primitive,
{
    apply_effects(out.effects, app, tx);
    match out.change {
        ChangeOutcome::Accepted(c) if c.committed => {
            app.change_log_mut().push_accepted(
                P::NAME,
                component_id,
                format!("{} → {}", c.previous, c.value),
                c.reason.to_string(),
                c.source,
            );
        }
        ChangeOutcome::Blocked { change, by } => {
            app.change_log_mut().push_blocked(
                P::NAME,
                component_id,
                format!("{} ↛ {}", change.previous, change.value),
                change.reason.to_string(),
                change.source,
                by,
            );
        }
        _ => {}
    }
    out.consumed
}

/// Dispatch closure shared by all slots of one bound primitive instance.
pub type Dispatcher<S, A> = Rc<dyn Fn(&mut S, A, Source, &mut Tx) -> bool>;

/// Create a [`Dispatcher`] when `P::Options<'static>` is `Copy` (the common case for static items + copy policy).
pub fn dispatch_copy<S, P>(
    id: impl Into<String>,
    project: impl Fn(&mut S) -> &mut P::State + 'static,
    policy_of: impl Fn(&S) -> P::Options<'static> + 'static,
) -> Dispatcher<S, P::Action>
where
    S: SdkHost + 'static,
    P: Primitive + 'static,
{
    let id = id.into();
    Rc::new(move |app: &mut S, action: P::Action, source: Source, tx: &mut Tx| {
        let opts = policy_of(app);
        let out = P::step(project(app), &opts, action, source);
        commit_step::<S, P>(app, &id, out, tx)
    })
}

/// Apply a compile-time-verified [`SlotSpec`] onto a caller-styled `rune::El`.
///
/// Sets `key`, `role`, `label`, `description`, ARIA states (`expanded`, `checked`, `selected`,
/// `controls`, `labelled_by`, `has_popup`, `orientation`, `range_value`), focus/roving tabindex,
/// anchored positioning, modal/Escape dismissal, and press/key handlers.
pub fn apply_slot<S, A>(mut node: El, slot: SlotSpec<A>, dispatch: &Dispatcher<S, A>) -> El
where
    S: 'static,
    A: Clone + 'static,
{
    node = node.key(slot.key).role(slot.role);

    if let Some(label) = slot.label {
        node = node.label(label);
    }
    if let Some(desc) = slot.description {
        node = node.description(desc);
    }
    if slot.disabled {
        node = node.disabled(true);
    }
    if let Some(expanded) = slot.expanded {
        node = node.expanded(expanded);
    }
    if slot.checked_mixed {
        node = node.checked_mixed();
    } else if let Some(checked) = slot.checked {
        node = node.checked(checked);
    }
    if slot.multiselectable {
        node = node.multiselectable(true);
    }
    if let Some(level) = slot.level {
        node = node.level(level);
    }
    if let Some(selected) = slot.selected {
        node = node.focus_selected(selected);
    }
    if let Some(controls) = slot.controls {
        node = node.controls(controls);
    }
    if let Some(labelled_by) = slot.labelled_by {
        node = node.labelled_by(labelled_by);
    }
    if let Some(popup) = slot.has_popup {
        node = node.has_popup(match popup {
            CoreHasPopup::Menu => HasPopup::Menu,
            CoreHasPopup::Listbox => HasPopup::Listbox,
            CoreHasPopup::Tree => HasPopup::Tree,
            CoreHasPopup::Grid => HasPopup::Grid,
            CoreHasPopup::Dialog => HasPopup::Dialog,
        });
    }
    if let Some(orient) = slot.orientation {
        node = node.orientation(match orient {
            CoreOrientation::Horizontal => Orientation::Horizontal,
            CoreOrientation::Vertical => Orientation::Vertical,
        });
    }
    if let Some(range) = slot.range {
        node = node
            .range_value(range.value, range.min, range.max)
            .range_step(range.step);
    }

    match slot.focus {
        FocusMode::TabStop => {
            if !slot.disabled {
                node = node.focusable(true);
            }
        }
        FocusMode::Roving { tab_stop } => {
            if !slot.disabled {
                node = node.focusable(true).tab_index(if tab_stop { 0 } else { -1 });
            }
        }
        FocusMode::ActiveDescendant | FocusMode::None => {}
    }

    if let Some(anchor) = slot.anchor {
        let side = match anchor.side {
            CoreSide::Top => Side::Top,
            CoreSide::Bottom => Side::Bottom,
            CoreSide::Left => Side::Left,
            CoreSide::Right => Side::Right,
        };
        let align = match anchor.align {
            CoreAlign::Start => Align::Start,
            CoreAlign::Center => Align::Center,
            CoreAlign::End => Align::End,
        };
        node = node.anchored_fit(anchor.anchor_key, side, align, anchor.gap);
    }

    if let Some(trigger_key) = slot.focus_return_to {
        node = node.focus_return(trigger_key);
    }

    if !slot.disabled {
        if let Some(press_action) = slot.press_action {
            let d = Rc::clone(dispatch);
            node = node.press_on_return().on_press_tx(move |s: &mut S, tx| {
                let source = if tx.by_keys() {
                    Source::Keyboard
                } else {
                    Source::Pointer
                };
                d(s, press_action.clone(), source, tx);
            });
        }
    }

    if let Some(mapper) = slot.key_mapper {
        let d = Rc::clone(dispatch);
        node = node.on_key(move |s: &mut S, ev, tx| {
            let core_ev = translate_key(ev, tx);
            if let Some(action) = mapper(&core_ev) {
                d(s, action, Source::Keyboard, tx)
            } else {
                false
            }
        });
    }

    if slot.modal {
        let outside = slot.outside_press_action.clone();
        let escape = slot.escape_action.clone();
        if let Some(dismiss_action) = outside.or(escape) {
            let d = Rc::clone(dispatch);
            node = node.modal_tx(true, move |s: &mut S, tx| {
                let source = if tx.by_keys() {
                    Source::Keyboard
                } else {
                    Source::Pointer
                };
                d(s, dismiss_action.clone(), source, tx);
            });
        }
    } else if let Some(escape_action) = slot.escape_action {
        let d = Rc::clone(dispatch);
        node = node.on_escape(move |s: &mut S, tx| {
            d(s, escape_action.clone(), Source::Keyboard, tx);
        });
    }

    node
}
