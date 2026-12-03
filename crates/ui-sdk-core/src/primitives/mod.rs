//! Composable primitives built on top of [`crate::behaviors`].

pub mod env_picker;
pub mod inline_text;
pub mod multi_select;
pub mod scrub_slider;
pub mod segmented_tabs;
pub mod star_rating;
pub mod toggle_switch;
pub mod tree_view;

pub use env_picker::{
    EnvPicker, PickerAction, PickerItem, PickerItemSlot, PickerOptions, PickerReason, PickerSlots,
    PickerState,
};
pub use inline_text::{
    InlineText, InlineTextAction, InlineTextOptions, InlineTextReason, InlineTextSlots,
};
pub use multi_select::{
    MultiSelectAction, MultiSelectOptions, MultiSelectReason, MultiSelectSlots, MultiSelectState,
    TagItemSlot, TagMultiSelect, TagOption,
};
pub use scrub_slider::{
    ScrubSlider, SliderAction, SliderOptions, SliderReason, SliderSlots, SliderState,
};
pub use segmented_tabs::{
    SegmentedTabs, TabAction, TabActivation, TabItem, TabItemSlot, TabOptions, TabReason, TabSlots,
    TabState,
};
pub use star_rating::{
    RatingAction, RatingOptions, RatingReason, RatingSlots, RatingStarSlot, RatingState, StarRating,
};
pub use toggle_switch::{
    SwitchAction, SwitchOptions, SwitchReason, SwitchSlots, SwitchState, ToggleSwitch,
};
pub use tree_view::{
    TreeAction, TreeOptions, TreeReason, TreeRowSlot, TreeSlots, TreeView, TreeViewState,
};
