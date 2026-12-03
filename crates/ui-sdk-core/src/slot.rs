//! Typestate WAI-ARIA Slot descriptors.
//!
//! Just like `@ui-sdk/core`'s TypeScript role contracts, declaring a role enforces its required
//! accessibility states, focus behavior, activation, and keyboard handling **at compile time**:
//!
//! - `Slot::button(key)` requires `.press(..)` before `.build()` compiles.
//! - `Slot::switch(key)` requires `.checked(..)` and `.press(..)` before `.build()` compiles.
//! - `Slot::option(key)` requires `.focus(..)`, `.selected(..)`, and `.press(..)` before `.build()`.
//! - `Slot::listbox(key)` requires `.keys(..)` and `.on_key(..)` before `.build()`.
//! - `Slot::tab(key)` requires `.focus(..)`, `.selected(..)`, `.controls(..)`, and `.press(..)`.
//! - `Slot::tablist(key)` requires `.orientation(..)`, `.keys(..)`, and `.on_key(..)`.
//! - `Slot::radio(key)` requires `.focus(..)`, `.checked(..)`, and `.press(..)`.
//! - `Slot::slider(key)` requires `.range(..)` and `.on_key(..)` before `.build()`.

use std::marker::PhantomData;

use crate::behaviors::CheckState;
use crate::input::{Key, KeyEvent};

/// How a focusable part participates in keyboard Tab navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusMode {
    /// Normal Tab stop (`tabindex="0"`).
    TabStop,
    /// Roving tabindex: only the active item is a Tab stop (`tab_stop: true`).
    Roving { tab_stop: bool },
    /// Focus stays on an owning composite (e.g. combobox input) via `aria-activedescendant`.
    ActiveDescendant,
    /// Not focusable (e.g. disabled).
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HasPopup {
    Menu,
    Listbox,
    Tree,
    Grid,
    Dialog,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnchorSpec {
    pub anchor_key: String,
    pub side: Side,
    pub align: Align,
    pub gap: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RangeValue {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

/// Marker types for compile-time ARIA role enforcement.
pub mod role {
    #[derive(Clone, Copy, Debug)]
    pub struct Button;
    #[derive(Clone, Copy, Debug)]
    pub struct Switch;
    #[derive(Clone, Copy, Debug)]
    pub struct OptionRole;
    #[derive(Clone, Copy, Debug)]
    pub struct Listbox;
    #[derive(Clone, Copy, Debug)]
    pub struct Tab;
    #[derive(Clone, Copy, Debug)]
    pub struct TabList;
    #[derive(Clone, Copy, Debug)]
    pub struct TabPanel;
    #[derive(Clone, Copy, Debug)]
    pub struct Radio;
    #[derive(Clone, Copy, Debug)]
    pub struct RadioGroup;
    #[derive(Clone, Copy, Debug)]
    pub struct Slider;
}

/// Typestate flags (zero-sized compile-time proofs).
pub struct Missing;
pub struct Set;

/// Renderer-agnostic, fully-validated slot specification emitted by a [`crate::Primitive`].
pub struct SlotSpec<A> {
    pub key: String,
    pub role: &'static str,
    pub label: Option<String>,
    pub description: Option<String>,
    pub focus: FocusMode,
    pub disabled: bool,
    pub expanded: Option<bool>,
    pub selected: Option<bool>,
    pub checked: Option<bool>,
    pub checked_mixed: bool,
    pub multiselectable: bool,
    pub level: Option<u32>,
    pub controls: Option<String>,
    pub labelled_by: Option<String>,
    pub has_popup: Option<HasPopup>,
    pub orientation: Option<Orientation>,
    pub range: Option<RangeValue>,
    pub anchor: Option<AnchorSpec>,
    pub modal: bool,
    pub focus_return_to: Option<String>,
    pub handled_keys: &'static [Key],
    pub press_action: Option<A>,
    pub escape_action: Option<A>,
    pub outside_press_action: Option<A>,
    pub key_mapper: Option<Box<dyn Fn(&KeyEvent) -> Option<A>>>,
}

impl<A> SlotSpec<A> {
    fn new(key: impl Into<String>, role: &'static str) -> Self {
        Self {
            key: key.into(),
            role,
            label: None,
            description: None,
            focus: FocusMode::None,
            disabled: false,
            expanded: None,
            selected: None,
            checked: None,
            checked_mixed: false,
            multiselectable: false,
            level: None,
            controls: None,
            labelled_by: None,
            has_popup: None,
            orientation: None,
            range: None,
            anchor: None,
            modal: false,
            focus_return_to: None,
            handled_keys: &[],
            press_action: None,
            escape_action: None,
            outside_press_action: None,
            key_mapper: None,
        }
    }
}

/// Entry points for building compile-time checked slots.
pub struct Slot;

impl Slot {
    pub fn button<A>(key: impl Into<String>) -> ButtonSlotBuilder<A, Missing> {
        let mut spec = SlotSpec::new(key, "button");
        spec.focus = FocusMode::TabStop;
        ButtonSlotBuilder {
            spec,
            _p: PhantomData,
        }
    }

    pub fn switch<A>(key: impl Into<String>) -> SwitchSlotBuilder<A, Missing, Missing> {
        let mut spec = SlotSpec::new(key, "switch");
        spec.focus = FocusMode::TabStop;
        SwitchSlotBuilder {
            spec,
            _m: PhantomData,
        }
    }

    pub fn option<A>(key: impl Into<String>) -> OptionSlotBuilder<A, Missing, Missing, Missing> {
        OptionSlotBuilder {
            spec: SlotSpec::new(key, "option"),
            _m: PhantomData,
        }
    }

    pub fn listbox<A>(key: impl Into<String>) -> ListboxSlotBuilder<A, Missing, Missing> {
        ListboxSlotBuilder {
            spec: SlotSpec::new(key, "listbox"),
            _m: PhantomData,
        }
    }

    pub fn tab<A>(key: impl Into<String>) -> TabSlotBuilder<A, Missing, Missing, Missing, Missing> {
        TabSlotBuilder {
            spec: SlotSpec::new(key, "tab"),
            _m: PhantomData,
        }
    }

    pub fn tablist<A>(key: impl Into<String>) -> TabListSlotBuilder<A, Missing, Missing, Missing> {
        TabListSlotBuilder {
            spec: SlotSpec::new(key, "tablist"),
            _m: PhantomData,
        }
    }

    pub fn tabpanel<A>(key: impl Into<String>) -> TabPanelSlotBuilder<A> {
        TabPanelSlotBuilder {
            spec: SlotSpec::new(key, "tabpanel"),
        }
    }

    pub fn radio<A>(key: impl Into<String>) -> RadioSlotBuilder<A, Missing, Missing, Missing> {
        RadioSlotBuilder {
            spec: SlotSpec::new(key, "radio"),
            _m: PhantomData,
        }
    }

    pub fn radiogroup<A>(key: impl Into<String>) -> RadioGroupSlotBuilder<A, Missing, Missing> {
        RadioGroupSlotBuilder {
            spec: SlotSpec::new(key, "radiogroup"),
            _m: PhantomData,
        }
    }

    pub fn slider<A>(key: impl Into<String>) -> SliderSlotBuilder<A, Missing, Missing> {
        let mut spec = SlotSpec::new(key, "slider");
        spec.focus = FocusMode::TabStop;
        SliderSlotBuilder {
            spec,
            _m: PhantomData,
        }
    }

    pub fn tree<A>(key: impl Into<String>) -> TreeSlotBuilder<A, Missing, Missing> {
        TreeSlotBuilder {
            spec: SlotSpec::new(key, "tree"),
            _m: PhantomData,
        }
    }

    pub fn treeitem<A>(key: impl Into<String>) -> TreeItemSlotBuilder<A, Missing, Missing, Missing> {
        TreeItemSlotBuilder {
            spec: SlotSpec::new(key, "treeitem"),
            _m: PhantomData,
        }
    }

    pub fn checkbox<A>(key: impl Into<String>) -> CheckboxSlotBuilder<A, Missing, Missing> {
        let mut spec = SlotSpec::new(key, "checkbox");
        spec.focus = FocusMode::TabStop;
        CheckboxSlotBuilder {
            spec,
            _m: PhantomData,
        }
    }
}

// ─── Button ────────────────────────────────────────────────────────────────────

pub struct ButtonSlotBuilder<A, HasPress> {
    spec: SlotSpec<A>,
    _p: PhantomData<HasPress>,
}

impl<A, P> ButtonSlotBuilder<A, P> {
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.spec.label = Some(label.into());
        self
    }
    pub fn expanded(mut self, open: bool) -> Self {
        self.spec.expanded = Some(open);
        self
    }
    pub fn controls(mut self, key: impl Into<String>) -> Self {
        self.spec.controls = Some(key.into());
        self
    }
    pub fn has_popup(mut self, kind: HasPopup) -> Self {
        self.spec.has_popup = Some(kind);
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.spec.disabled = disabled;
        self
    }
    pub fn press(mut self, action: A) -> ButtonSlotBuilder<A, Set> {
        self.spec.press_action = Some(action);
        ButtonSlotBuilder {
            spec: self.spec,
            _p: PhantomData,
        }
    }
}

impl<A> ButtonSlotBuilder<A, Set> {
    pub fn build(self) -> SlotSpec<A> {
        self.spec
    }
}

// ─── Switch ────────────────────────────────────────────────────────────────────

pub struct SwitchSlotBuilder<A, HasChecked, HasPress> {
    spec: SlotSpec<A>,
    _m: PhantomData<(HasChecked, HasPress)>,
}

impl<A, C, P> SwitchSlotBuilder<A, C, P> {
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.spec.label = Some(label.into());
        self
    }
    pub fn description(mut self, desc: impl Into<String>) -> Self {
        self.spec.description = Some(desc.into());
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.spec.disabled = disabled;
        self
    }
    pub fn checked(mut self, on: bool) -> SwitchSlotBuilder<A, Set, P> {
        self.spec.checked = Some(on);
        SwitchSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn press(mut self, action: A) -> SwitchSlotBuilder<A, C, Set> {
        self.spec.press_action = Some(action);
        SwitchSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
}

impl<A> SwitchSlotBuilder<A, Set, Set> {
    pub fn build(self) -> SlotSpec<A> {
        self.spec
    }
}

// ─── Option ────────────────────────────────────────────────────────────────────

pub struct OptionSlotBuilder<A, HasFocus, HasSelected, HasPress> {
    spec: SlotSpec<A>,
    _m: PhantomData<(HasFocus, HasSelected, HasPress)>,
}

impl<A, F, S, P> OptionSlotBuilder<A, F, S, P> {
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.spec.label = Some(label.into());
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.spec.disabled = disabled;
        self
    }
    pub fn focus(mut self, mode: FocusMode) -> OptionSlotBuilder<A, Set, S, P> {
        self.spec.focus = mode;
        OptionSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn selected(mut self, selected: bool) -> OptionSlotBuilder<A, F, Set, P> {
        self.spec.selected = Some(selected);
        OptionSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn press(mut self, action: A) -> OptionSlotBuilder<A, F, S, Set> {
        self.spec.press_action = Some(action);
        OptionSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
}

impl<A> OptionSlotBuilder<A, Set, Set, Set> {
    pub fn build(self) -> SlotSpec<A> {
        self.spec
    }
}

// ─── Listbox ───────────────────────────────────────────────────────────────────

pub struct ListboxSlotBuilder<A, HasKeys, HasOnKey> {
    spec: SlotSpec<A>,
    _m: PhantomData<(HasKeys, HasOnKey)>,
}

impl<A, K, O> ListboxSlotBuilder<A, K, O> {
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.spec.label = Some(label.into());
        self
    }
    pub fn orientation(mut self, orientation: Orientation) -> Self {
        self.spec.orientation = Some(orientation);
        self
    }
    pub fn multiselectable(mut self, multi: bool) -> Self {
        self.spec.multiselectable = multi;
        self
    }
    pub fn anchored(mut self, anchor_key: impl Into<String>, side: Side, align: Align, gap: f32) -> Self {
        self.spec.anchor = Some(AnchorSpec {
            anchor_key: anchor_key.into(),
            side,
            align,
            gap,
        });
        self
    }
    pub fn modal(mut self, modal: bool) -> Self {
        self.spec.modal = modal;
        self
    }
    pub fn focus_return(mut self, trigger_key: impl Into<String>) -> Self {
        self.spec.focus_return_to = Some(trigger_key.into());
        self
    }
    pub fn dismiss_on_escape(mut self, action: A) -> Self {
        self.spec.escape_action = Some(action);
        self
    }
    pub fn dismiss_on_outside_press(mut self, action: A) -> Self {
        self.spec.outside_press_action = Some(action);
        self
    }
    pub fn keys(mut self, keys: &'static [Key]) -> ListboxSlotBuilder<A, Set, O> {
        self.spec.handled_keys = keys;
        ListboxSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn on_key(mut self, mapper: impl Fn(&KeyEvent) -> Option<A> + 'static) -> ListboxSlotBuilder<A, K, Set> {
        self.spec.key_mapper = Some(Box::new(mapper));
        ListboxSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
}

impl<A> ListboxSlotBuilder<A, Set, Set> {
    pub fn build(self) -> SlotSpec<A> {
        self.spec
    }
}

// ─── Tab & TabList & TabPanel ──────────────────────────────────────────────────

pub struct TabSlotBuilder<A, HasFocus, HasSelected, HasControls, HasPress> {
    spec: SlotSpec<A>,
    _m: PhantomData<(HasFocus, HasSelected, HasControls, HasPress)>,
}

impl<A, F, S, C, P> TabSlotBuilder<A, F, S, C, P> {
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.spec.label = Some(label.into());
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.spec.disabled = disabled;
        self
    }
    pub fn focus(mut self, mode: FocusMode) -> TabSlotBuilder<A, Set, S, C, P> {
        self.spec.focus = mode;
        TabSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn selected(mut self, selected: bool) -> TabSlotBuilder<A, F, Set, C, P> {
        self.spec.selected = Some(selected);
        TabSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn controls(mut self, panel_key: impl Into<String>) -> TabSlotBuilder<A, F, S, Set, P> {
        self.spec.controls = Some(panel_key.into());
        TabSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn press(mut self, action: A) -> TabSlotBuilder<A, F, S, C, Set> {
        self.spec.press_action = Some(action);
        TabSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
}

impl<A> TabSlotBuilder<A, Set, Set, Set, Set> {
    pub fn build(self) -> SlotSpec<A> {
        self.spec
    }
}

pub struct TabListSlotBuilder<A, HasOrientation, HasKeys, HasOnKey> {
    spec: SlotSpec<A>,
    _m: PhantomData<(HasOrientation, HasKeys, HasOnKey)>,
}

impl<A, Or, K, Ok> TabListSlotBuilder<A, Or, K, Ok> {
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.spec.label = Some(label.into());
        self
    }
    pub fn orientation(mut self, orientation: Orientation) -> TabListSlotBuilder<A, Set, K, Ok> {
        self.spec.orientation = Some(orientation);
        TabListSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn keys(mut self, keys: &'static [Key]) -> TabListSlotBuilder<A, Or, Set, Ok> {
        self.spec.handled_keys = keys;
        TabListSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn on_key(mut self, mapper: impl Fn(&KeyEvent) -> Option<A> + 'static) -> TabListSlotBuilder<A, Or, K, Set> {
        self.spec.key_mapper = Some(Box::new(mapper));
        TabListSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
}

impl<A> TabListSlotBuilder<A, Set, Set, Set> {
    pub fn build(self) -> SlotSpec<A> {
        self.spec
    }
}

pub struct TabPanelSlotBuilder<A> {
    spec: SlotSpec<A>,
}

impl<A> TabPanelSlotBuilder<A> {
    pub fn labelled_by(mut self, tab_key: impl Into<String>) -> Self {
        self.spec.labelled_by = Some(tab_key.into());
        self
    }
    pub fn build(self) -> SlotSpec<A> {
        self.spec
    }
}

// ─── Radio & RadioGroup ────────────────────────────────────────────────────────

pub struct RadioSlotBuilder<A, HasFocus, HasChecked, HasPress> {
    spec: SlotSpec<A>,
    _m: PhantomData<(HasFocus, HasChecked, HasPress)>,
}

impl<A, F, C, P> RadioSlotBuilder<A, F, C, P> {
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.spec.label = Some(label.into());
        self
    }
    pub fn focus(mut self, mode: FocusMode) -> RadioSlotBuilder<A, Set, C, P> {
        self.spec.focus = mode;
        RadioSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn checked(mut self, checked: bool) -> RadioSlotBuilder<A, F, Set, P> {
        self.spec.checked = Some(checked);
        RadioSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn press(mut self, action: A) -> RadioSlotBuilder<A, F, C, Set> {
        self.spec.press_action = Some(action);
        RadioSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
}

impl<A> RadioSlotBuilder<A, Set, Set, Set> {
    pub fn build(self) -> SlotSpec<A> {
        self.spec
    }
}

pub struct RadioGroupSlotBuilder<A, HasKeys, HasOnKey> {
    spec: SlotSpec<A>,
    _m: PhantomData<(HasKeys, HasOnKey)>,
}

impl<A, K, Ok> RadioGroupSlotBuilder<A, K, Ok> {
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.spec.label = Some(label.into());
        self
    }
    pub fn orientation(mut self, orientation: Orientation) -> Self {
        self.spec.orientation = Some(orientation);
        self
    }
    pub fn multiselectable(mut self, multi: bool) -> Self {
        self.spec.multiselectable = multi;
        self
    }
    pub fn keys(mut self, keys: &'static [Key]) -> RadioGroupSlotBuilder<A, Set, Ok> {
        self.spec.handled_keys = keys;
        RadioGroupSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn on_key(mut self, mapper: impl Fn(&KeyEvent) -> Option<A> + 'static) -> RadioGroupSlotBuilder<A, K, Set> {
        self.spec.key_mapper = Some(Box::new(mapper));
        RadioGroupSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
}

impl<A> RadioGroupSlotBuilder<A, Set, Set> {
    pub fn build(self) -> SlotSpec<A> {
        self.spec
    }
}

// ─── Slider ────────────────────────────────────────────────────────────────────

pub struct SliderSlotBuilder<A, HasRange, HasOnKey> {
    spec: SlotSpec<A>,
    _m: PhantomData<(HasRange, HasOnKey)>,
}

impl<A, R, Ok> SliderSlotBuilder<A, R, Ok> {
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.spec.label = Some(label.into());
        self
    }
    pub fn orientation(mut self, orientation: Orientation) -> Self {
        self.spec.orientation = Some(orientation);
        self
    }
    pub fn multiselectable(mut self, multi: bool) -> Self {
        self.spec.multiselectable = multi;
        self
    }
    pub fn keys(mut self, keys: &'static [Key]) -> Self {
        self.spec.handled_keys = keys;
        self
    }
    pub fn range(mut self, value: f64, min: f64, max: f64, step: f64) -> SliderSlotBuilder<A, Set, Ok> {
        self.spec.range = Some(RangeValue {
            value,
            min,
            max,
            step,
        });
        SliderSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn on_key(mut self, mapper: impl Fn(&KeyEvent) -> Option<A> + 'static) -> SliderSlotBuilder<A, R, Set> {
        self.spec.key_mapper = Some(Box::new(mapper));
        SliderSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
}

impl<A> SliderSlotBuilder<A, Set, Set> {
    pub fn build(self) -> SlotSpec<A> {
        self.spec
    }
}

// ─── Tree & TreeItem ───────────────────────────────────────────────────────────

pub struct TreeSlotBuilder<A, HasKeys, HasOnKey> {
    spec: SlotSpec<A>,
    _m: PhantomData<(HasKeys, HasOnKey)>,
}

impl<A, K, Ok> TreeSlotBuilder<A, K, Ok> {
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.spec.label = Some(label.into());
        self
    }
    pub fn multiselectable(mut self, yes: bool) -> Self {
        self.spec.multiselectable = yes;
        self
    }
    pub fn keys(mut self, keys: &'static [Key]) -> TreeSlotBuilder<A, Set, Ok> {
        self.spec.handled_keys = keys;
        TreeSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn on_key(mut self, mapper: impl Fn(&KeyEvent) -> Option<A> + 'static) -> TreeSlotBuilder<A, K, Set> {
        self.spec.key_mapper = Some(Box::new(mapper));
        TreeSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
}

impl<A> TreeSlotBuilder<A, Set, Set> {
    pub fn build(self) -> SlotSpec<A> {
        self.spec
    }
}

pub struct TreeItemSlotBuilder<A, HasFocus, HasSelected, HasPress> {
    spec: SlotSpec<A>,
    _m: PhantomData<(HasFocus, HasSelected, HasPress)>,
}

impl<A, F, S, P> TreeItemSlotBuilder<A, F, S, P> {
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.spec.label = Some(label.into());
        self
    }
    pub fn level(mut self, level: u32) -> Self {
        self.spec.level = Some(level);
        self
    }
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.spec.expanded = Some(expanded);
        self
    }
    pub fn check_state(mut self, state: CheckState) -> Self {
        match state {
            CheckState::Unchecked => {
                self.spec.checked = Some(false);
                self.spec.checked_mixed = false;
            }
            CheckState::Checked => {
                self.spec.checked = Some(true);
                self.spec.checked_mixed = false;
            }
            CheckState::Mixed => {
                self.spec.checked = None;
                self.spec.checked_mixed = true;
            }
        }
        self
    }
    pub fn focus(mut self, mode: FocusMode) -> TreeItemSlotBuilder<A, Set, S, P> {
        self.spec.focus = mode;
        TreeItemSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn selected(mut self, selected: bool) -> TreeItemSlotBuilder<A, F, Set, P> {
        self.spec.selected = Some(selected);
        TreeItemSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn press(mut self, action: A) -> TreeItemSlotBuilder<A, F, S, Set> {
        self.spec.press_action = Some(action);
        TreeItemSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
}

impl<A> TreeItemSlotBuilder<A, Set, Set, Set> {
    pub fn build(self) -> SlotSpec<A> {
        self.spec
    }
}

// ─── Checkbox (supports tri-state Mixed) ───────────────────────────────────────

pub struct CheckboxSlotBuilder<A, HasChecked, HasPress> {
    spec: SlotSpec<A>,
    _m: PhantomData<(HasChecked, HasPress)>,
}

impl<A, C, P> CheckboxSlotBuilder<A, C, P> {
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.spec.label = Some(label.into());
        self
    }
    pub fn check_state(mut self, state: CheckState) -> CheckboxSlotBuilder<A, Set, P> {
        match state {
            CheckState::Unchecked => {
                self.spec.checked = Some(false);
                self.spec.checked_mixed = false;
            }
            CheckState::Checked => {
                self.spec.checked = Some(true);
                self.spec.checked_mixed = false;
            }
            CheckState::Mixed => {
                self.spec.checked = None;
                self.spec.checked_mixed = true;
            }
        }
        CheckboxSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
    pub fn press(mut self, action: A) -> CheckboxSlotBuilder<A, C, Set> {
        self.spec.press_action = Some(action);
        CheckboxSlotBuilder {
            spec: self.spec,
            _m: PhantomData,
        }
    }
}

impl<A> CheckboxSlotBuilder<A, Set, Set> {
    pub fn build(self) -> SlotSpec<A> {
        self.spec
    }
}
