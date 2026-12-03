//! Native macOS Sequoia-proportioned controls wired to `ui-sdk-core` primitives via `ui-sdk-rune`.

use std::rc::Rc;

use rune::tok::motion;
use rune::{Color, El, Phase, Spring, col, el, row, text};
use ui_sdk_core::behaviors::CheckState;
use ui_sdk_core::change::Source;
use ui_sdk_core::primitives::{
    EnvPicker, InlineText, InlineTextAction, InlineTextOptions, MultiSelectAction,
    MultiSelectOptions, PickerAction, PickerOptions, RatingAction, RatingOptions, ScrubSlider,
    SegmentedTabs, SliderAction, SliderOptions, StarRating, SwitchAction, SwitchOptions, TabAction,
    TabOptions, TagMultiSelect, ToggleSwitch, TreeAction, TreeOptions, TreeView,
};
use ui_sdk_core::Primitive;
use ui_sdk_rune::{Dispatcher, OverlayLayer, SdkHost, apply_slot};

use crate::palette::{Palette, font};

/// Native macOS grouped inset section (`Form { Section("...") { ... } }.formStyle(.grouped)`).
pub fn mac_section(
    p: Palette,
    key: &str,
    title: &str,
    trailing: Option<El>,
    rows: impl IntoIterator<Item = El>,
) -> El {
    let rows: Vec<El> = rows.into_iter().collect();
    let count = rows.len();

    let mut card = col()
        .key("box")
        .w_full()
        .radius(10.0)
        .fill(p.card)
        .border(1.0, p.card_border)
        .shadow(0.5, 1.5, p.shadow_sm);

    for (i, r) in rows.into_iter().enumerate() {
        card = card.child(r);
        if i + 1 < count {
            card = card.child(
                el().key(format!("sep-{i}"))
                    .h(1.0)
                    .ml(14.0)
                    .mr(14.0)
                    .fill(p.separator)
                    .a11y_hidden(),
            );
        }
    }

    let mut hdr = row()
        .w_full()
        .px(12.0)
        .center_y()
        .justify_between()
        .child(text(title).font(font::SECTION).color(p.text));
    if let Some(tr) = trailing {
        hdr = hdr.child(tr);
    }

    col().key(key).w_full().gap(7.0).child(hdr).child(card)
}

/// Standard macOS System Settings row: left label (+ optional quiet subtitle), right control.
pub fn mac_row(
    p: Palette,
    key: &str,
    label: &str,
    subtitle: Option<&str>,
    control: El,
) -> El {
    let left = match subtitle {
        Some(sub) => col()
            .gap(1.5)
            .child(text(label).font(font::ROW_LABEL).color(p.text))
            .child(text(sub).font(font::ROW_SUBTITLE).color(p.text_secondary)),
        None => col().child(text(label).font(font::ROW_LABEL).color(p.text)),
    };

    row()
        .key(key)
        .w_full()
        .py(if subtitle.is_some() { 10.0 } else { 9.0 })
        .px(14.0)
        .center_y()
        .justify_between()
        .gap(16.0)
        .child(left)
        .child(control)
}

/// Standard native macOS push button (secondary or primary accent).
pub fn mac_button<S: 'static>(
    p: Palette,
    key: &str,
    label: &str,
    primary: bool,
    on_press: impl Fn(&mut S, &mut rune::Tx) + 'static,
) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .h(26.0)
        .px(11.0)
        .center()
        .radius(6.5)
        .fill(if primary { p.accent } else { p.control_bg })
        .hover(if primary {
            p.accent.brightness(1.07)
        } else {
            p.hover
        })
        .press(p.press)
        .border(1.0, if primary { p.accent } else { p.control_border })
        .shadow(0.5, 1.5, p.shadow_sm)
        .focus_ring(2.5, 1.5, p.accent)
        .on_press_tx(on_press)
        .child(
            text(label)
                .font(font::BUTTON)
                .color(if primary { p.on_accent } else { p.text })
                .a11y_hidden(),
        )
}

/// Subtle quiet text-button (used for `Select All` / `Clear` in section headers).
pub fn mac_quiet_button<S: 'static>(
    p: Palette,
    key: &str,
    label: &str,
    on_press: impl Fn(&mut S, &mut rune::Tx) + 'static,
) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .h(22.0)
        .px(7.0)
        .center()
        .radius(5.5)
        .hover(p.hover)
        .press(p.press)
        .focus_ring(2.0, 1.0, p.accent)
        .on_press_tx(on_press)
        .child(
            text(label)
                .font(font::CAPTION)
                .color(p.accent)
                .a11y_hidden(),
        )
}

/// Native macOS Sidebar Source List backed by our `SegmentedTabs` primitive.
pub fn render_sidebar_nav<S: SdkHost + 'static>(
    p: Palette,
    state: &<SegmentedTabs as Primitive>::State,
    opts: &TabOptions<'_>,
    dispatch: &Dispatcher<S, TabAction>,
) -> El {
    let slots = SegmentedTabs::slots(state, opts);
    let mut list = col().w_full().gap(2.0);

    for tab in slots.tabs {
        let visual = row()
            .w_full()
            .h(29.0)
            .px(10.0)
            .center_y()
            .radius(7.0)
            .fill(if tab.selected {
                p.sidebar_selected
            } else {
                Color::TRANSPARENT
            })
            .hover(if tab.selected {
                p.sidebar_selected
            } else {
                p.hover
            })
            .focus_ring(2.0, 0.0, p.accent)
            .child(
                text(tab.item.label)
                    .font(if tab.selected {
                        font::SIDEBAR_ITEM_ACTIVE
                    } else {
                        font::SIDEBAR_ITEM
                    })
                    .color(if tab.selected { p.text } else { p.text_secondary })
                    .a11y_hidden(),
            );
        list = list.child(apply_slot(visual, tab.slot, dispatch));
    }

    apply_slot(list, slots.list, dispatch)
}

/// Native macOS `NSPopUpButton` + `NSMenu` floating popover (`EnvPicker` primitive).
pub fn render_macos_popup_picker<S: SdkHost + 'static>(
    p: Palette,
    state: &<EnvPicker as Primitive>::State,
    opts: &PickerOptions<'_>,
    dispatch: &Dispatcher<S, PickerAction>,
    layer: &mut OverlayLayer,
) -> El {
    let slots = EnvPicker::slots(state, opts);
    let selected_item = opts
        .items
        .iter()
        .find(|i| i.key == state.value)
        .unwrap_or(&opts.items[0]);

    let trigger_visual = row()
        .w(188.0)
        .h(26.0)
        .pl(10.0)
        .pr(6.0)
        .center_y()
        .justify_between()
        .radius(6.5)
        .fill(p.control_bg)
        .hover(p.hover)
        .press(p.press)
        .border(1.0, p.control_border)
        .shadow(0.5, 1.5, p.shadow_sm)
        .focus_ring(2.5, 1.5, p.accent)
        .child(
            text(selected_item.label)
                .font(font::CONTROL)
                .color(p.text)
                .a11y_hidden(),
        )
        .child(
            // Classic macOS NSPopUpButton double-chevron pill
            el().size(16.0, 16.0)
                .radius(4.0)
                .center()
                .fill(p.accent)
                .a11y_hidden()
                .child(
                    text("⌄")
                        .font(rune::tok::TextStyle::new(11.0, 700.0))
                        .color(p.on_accent),
                ),
        );

    let trigger_el = apply_slot(trigger_visual, slots.trigger, dispatch);

    if let Some(content_slot) = slots.content {
        let mut menu = col()
            .w(232.0)
            .padding(5.0)
            .gap(1.0)
            .radius(9.5)
            .fill(p.popover_bg)
            .border(1.0, p.popover_border)
            .shadow(2.0, 8.0, p.shadow_md)
            .shadow(10.0, 28.0, p.shadow_popover)
            .motion(motion::SNAPPY);

        if !state.typeahead.buffer.is_empty() {
            menu = menu.child(
                row()
                    .w_full()
                    .px(8.0)
                    .py(3.0)
                    .justify_between()
                    .child(
                        text(format!("Filter: {}", state.typeahead.buffer))
                            .font(font::CAPTION)
                            .color(p.text_secondary),
                    ),
            );
        }

        for item in slots.items {
            let active = item.highlighted && !item.item.disabled;
            let text_color = if active {
                p.on_accent
            } else if item.item.disabled {
                p.text_tertiary
            } else {
                p.text
            };
            let sub_color = if active {
                p.on_accent.alpha(0.78)
            } else {
                p.text_tertiary
            };

            let row_visual = row()
                .w_full()
                .h(28.0)
                .px(8.0)
                .center_y()
                .justify_between()
                .radius(5.5)
                .fill(if active { p.accent } else { Color::TRANSPARENT })
                .hover(if active { p.accent } else { p.hover })
                .focus_ring(0.0, 0.0, Color::TRANSPARENT)
                .child(
                    row()
                        .center_y()
                        .gap(6.0)
                        .a11y_hidden()
                        .child(
                            el().w(12.0).center().child(
                                text(if item.selected { "✓" } else { "" })
                                    .font(font::BUTTON)
                                    .color(text_color),
                            ),
                        )
                        .child(text(item.item.label).font(font::CONTROL).color(text_color)),
                )
                .child(
                    text(if item.item.disabled {
                        "Locked"
                    } else {
                        item.item.key
                    })
                    .font(font::CAPTION)
                    .color(sub_color)
                    .a11y_hidden(),
                );

            menu = menu.child(apply_slot(row_visual, item.slot, dispatch));
        }

        layer.push(apply_slot(menu, content_slot, dispatch));
    }

    trigger_el
}

/// Native macOS `NSSlider` with subtle recessed track, calm System Blue fill, crisp white knob,
/// and right-aligned tabular readout (`ScrubSlider` primitive).
pub fn render_macos_slider<S: SdkHost + 'static>(
    p: Palette,
    state: &<ScrubSlider as Primitive>::State,
    opts: &SliderOptions<'_>,
    dispatch: &Dispatcher<S, SliderAction>,
) -> El {
    let slots = ScrubSlider::slots(state, opts);
    let track_w = 196.0_f32;
    let frac = slots.fraction;
    let fill_w = (track_w * frac).max(4.0);
    let knob_d = 16.0_f32;
    let knob_x = (track_w * frac - knob_d / 2.0).clamp(0.0, track_w - knob_d);

    let d_drag = Rc::clone(dispatch);
    let track_visual = el()
        .w(track_w)
        .h(22.0)
        .center_y()
        .radius(6.0)
        .focus_ring(2.5, 2.0, p.accent)
        .motion(Spring::new(0.16, 0.0))
        .on_drag(move |s: &mut S, drag, tx| {
            let w = drag.w.max(1.0);
            let f = (drag.x / w).clamp(0.0, 1.0);
            match drag.phase {
                Phase::Down | Phase::Move => {
                    if drag.escaped() || drag.cancelled() {
                        d_drag(s, SliderAction::CancelDrag, Source::Keyboard, tx);
                    } else {
                        d_drag(
                            s,
                            SliderAction::DragFraction {
                                fraction: f,
                                fine: tx.mods().shift,
                            },
                            Source::Pointer,
                            tx,
                        );
                    }
                }
                Phase::Up => {
                    if drag.escaped() || drag.cancelled() {
                        d_drag(s, SliderAction::CancelDrag, Source::Keyboard, tx);
                    } else {
                        d_drag(
                            s,
                            SliderAction::DragFraction {
                                fraction: f,
                                fine: tx.mods().shift,
                            },
                            Source::Pointer,
                            tx,
                        );
                        d_drag(s, SliderAction::CommitDrag, Source::Pointer, tx);
                    }
                }
            }
        })
        .child(
            el().key("rail")
                .w(track_w)
                .h(4.0)
                .radius(2.0)
                .fill(p.control_track)
                .a11y_hidden(),
        )
        .child(
            el().key("fill")
                .size(fill_w, 4.0)
                .absolute(0.0, 9.0)
                .radius(2.0)
                .fill(p.accent)
                .a11y_hidden(),
        )
        .child(
            el().key("knob")
                .size(knob_d, knob_d)
                .absolute(knob_x, 3.0)
                .radius(knob_d / 2.0)
                .fill(p.knob)
                .border(0.5, oklcha_edge(p.dark))
                .shadow(1.0, 3.0, p.shadow_md)
                .shadow(0.0, 0.5, p.shadow_sm)
                .a11y_hidden(),
        );

    let track_el = apply_slot(track_visual, slots.track, dispatch);
    let value_str = if opts.unit == "ms" {
        format!("{:.0} ms", slots.value)
    } else {
        format!("{:.0}{}", slots.value, opts.unit)
    };

    row()
        .center_y()
        .gap(12.0)
        .child(track_el)
        .child(
            el().w(48.0).center_y().child(
                text(value_str)
                    .font(font::MONO)
                    .color(if slots.scrubbing {
                        p.accent
                    } else {
                        p.text_secondary
                    }),
            ),
        )
}

fn oklcha_edge(dark: bool) -> Color {
    if dark {
        rune::oklcha(0.0, 0.0, 0.0, 0.35)
    } else {
        rune::oklcha(0.0, 0.0, 0.0, 0.14)
    }
}

/// Native macOS `NSSwitch` (`36×20pt` capsule with crisp `16pt` knob).
pub fn render_macos_switch<S: SdkHost + 'static>(
    p: Palette,
    state: &<ToggleSwitch as Primitive>::State,
    opts: &SwitchOptions<'_>,
    dispatch: &Dispatcher<S, SwitchAction>,
) -> El {
    let slots = ToggleSwitch::slots(state, opts);
    let on = slots.checked;
    let (w, h, k) = (36.0, 20.0, 16.0);
    let inset = (h - k) / 2.0;

    let switch_visual = el()
        .size(w, h)
        .radius(h / 2.0)
        .fill(if on { p.accent } else { p.control_track })
        .focus_ring(2.5, 2.0, p.accent)
        .motion(motion::SNAPPY)
        .child(
            el().key(format!("{}-knob", opts.id))
                .size(k, k)
                .absolute(if on { w - k - inset } else { inset }, inset)
                .radius(k / 2.0)
                .fill(p.knob)
                .shadow(1.0, 2.5, p.shadow_md)
                .shadow(0.0, 0.5, p.shadow_sm)
                .a11y_hidden(),
        );

    apply_slot(switch_visual, slots.root, dispatch)
}

/// Quiet native 5-star rating (`StarRating` primitive) without chunky boxes.
pub fn render_macos_rating<S: SdkHost + 'static>(
    p: Palette,
    state: &<StarRating as Primitive>::State,
    opts: &RatingOptions<'_>,
    dispatch: &Dispatcher<S, RatingAction>,
) -> El {
    let slots = StarRating::slots(state, opts);
    let tier = match state.value {
        1 => "Experimental",
        2 => "Needs soak",
        3 => "Staging-ready",
        4 => "Production-ready",
        _ => "Ready to ship",
    };

    let mut group_visual = row().center_y().gap(2.0);
    for star in slots.stars {
        let visual = el()
            .size(24.0, 24.0)
            .center()
            .radius(5.0)
            .hover(p.hover)
            .focus_ring(2.0, 0.0, p.accent)
            .child(
                text(if star.filled { "★" } else { "☆" })
                    .font(rune::tok::TextStyle::new(15.0, 500.0))
                    .color(if star.filled { p.amber } else { p.text_tertiary })
                    .a11y_hidden(),
            );
        group_visual = group_visual.child(apply_slot(visual, star.slot, dispatch));
    }

    row()
        .center_y()
        .gap(10.0)
        .child(text(tier).font(font::ROW_SUBTITLE).color(p.text_secondary))
        .child(apply_slot(group_visual, slots.group, dispatch))
}

/// Native macOS Outline View (`TreeView` primitive) with disclosure triangles & tri-state checkboxes.
pub fn render_macos_tree<S: SdkHost + 'static>(
    p: Palette,
    state: &<TreeView as Primitive>::State,
    opts: &TreeOptions<'_>,
    dispatch: &Dispatcher<S, TreeAction>,
) -> El {
    let slots = TreeView::slots(state, opts);
    let mut rows_col = col().w_full().padding(6.0).gap(1.0);

    for r in slots.rows {
        let indent = r.row.depth as f32 * 20.0;
        let (glyph, fill, border, glyph_color) = match r.row.check {
            CheckState::Checked => ("✓", p.accent, p.accent, p.on_accent),
            CheckState::Mixed => ("–", p.accent, p.accent, p.on_accent),
            CheckState::Unchecked => ("", p.control_bg, p.control_border, p.text_tertiary),
        };

        let chevron = if let Some(toggle_slot) = r.toggle_slot {
            let btn = el()
                .size(18.0, 18.0)
                .center()
                .radius(4.0)
                .hover(p.hover)
                .child(
                    text(if r.row.expanded { "▾" } else { "▸" })
                        .font(font::CAPTION)
                        .color(p.text_secondary)
                        .a11y_hidden(),
                );
            apply_slot(btn, toggle_slot, dispatch)
        } else {
            el().size(18.0, 18.0).a11y_hidden()
        };

        let checkbox = apply_slot(
            el().size(15.0, 15.0)
                .center()
                .radius(4.0)
                .fill(fill)
                .border(1.0, border)
                .motion(motion::SNAPPY)
                .child(
                    text(glyph)
                        .font(rune::tok::TextStyle::new(10.0, 700.0))
                        .color(glyph_color)
                        .a11y_hidden(),
                ),
            r.check_slot,
            dispatch,
        );

        let row_visual = row()
            .w_full()
            .h(29.0)
            .pl(6.0 + indent)
            .pr(10.0)
            .center_y()
            .justify_between()
            .radius(6.0)
            .fill(if r.focused {
                p.sidebar_selected
            } else {
                Color::TRANSPARENT
            })
            .hover(p.hover)
            .focus_ring(2.0, 0.0, p.accent)
            .child(
                row()
                    .center_y()
                    .gap(7.0)
                    .child(chevron)
                    .child(checkbox)
                    .child(
                        text(r.row.label)
                            .font(if r.row.is_branch {
                                font::SIDEBAR_ITEM_ACTIVE
                            } else {
                                font::ROW_LABEL
                            })
                            .color(p.text)
                            .a11y_hidden(),
                    ),
            )
            .child(
                text(r.row.detail)
                    .font(font::CAPTION)
                    .color(p.text_secondary)
                    .a11y_hidden(),
            );

        rows_col = rows_col.child(apply_slot(row_visual, r.item_slot, dispatch));
    }

    apply_slot(rows_col, slots.tree, dispatch)
}

/// Clean macOS region token selector (`TagMultiSelect` primitive).
pub fn render_macos_region_tokens<S: SdkHost + 'static>(
    p: Palette,
    state: &<TagMultiSelect as Primitive>::State,
    opts: &MultiSelectOptions<'_>,
    dispatch: &Dispatcher<S, MultiSelectAction>,
) -> El {
    let slots = TagMultiSelect::slots(state, opts);
    let mut chips = row().w_full().padding(12.0).gap(6.0);

    for item in slots.items {
        let chip = row()
            .grow(1.0)
            .h(30.0)
            .center()
            .radius(6.5)
            .fill(if item.selected { p.accent } else { p.control_bg })
            .border(
                1.0,
                if item.selected {
                    p.accent
                } else {
                    p.control_border
                },
            )
            .hover(if item.selected {
                p.accent.brightness(1.06)
            } else {
                p.hover
            })
            .shadow(0.5, 1.0, p.shadow_sm)
            .focus_ring(2.0, 1.0, p.accent)
            .motion(motion::SNAPPY)
            .child(
                text(item.item.code)
                    .font(font::MONO)
                    .color(if item.selected { p.on_accent } else { p.text })
                    .a11y_hidden(),
            );
        chips = chips.child(apply_slot(chip, item.slot, dispatch));
    }

    apply_slot(chips, slots.list, dispatch)
}

/// Clean macOS inline-editable release codename (`InlineText` primitive).
pub fn render_macos_inline_text<S: SdkHost + 'static>(
    p: Palette,
    state: &<InlineText as Primitive>::State,
    opts: &InlineTextOptions<'_>,
    dispatch: &Dispatcher<S, InlineTextAction>,
) -> El {
    let slots = InlineText::slots(state, opts);
    if !slots.editing {
        let trigger = row()
            .h(26.0)
            .px(10.0)
            .center_y()
            .gap(8.0)
            .radius(6.5)
            .fill(p.control_bg)
            .hover(p.hover)
            .border(1.0, p.control_border)
            .shadow(0.5, 1.0, p.shadow_sm)
            .focus_ring(2.5, 1.5, p.accent)
            .child(
                text(state.value.clone())
                    .font(font::MONO)
                    .color(p.text)
                    .a11y_hidden(),
            )
            .child(
                text("Edit")
                    .font(font::CAPTION)
                    .color(p.accent)
                    .a11y_hidden(),
            );
        return apply_slot(trigger, slots.display_trigger, dispatch);
    }

    let d_commit = Rc::clone(dispatch);
    let d_cancel = Rc::clone(dispatch);
    let presets = ["aurora-v2.4", "nebula-rc1", "solstice-v3.0"];
    let mut preset_row = row().center_y().gap(5.0);
    for name in presets {
        let d_pick = Rc::clone(dispatch);
        let active = state.draft() == name;
        preset_row = preset_row.child(
            el().key(format!("preset-{name}"))
                .role("button")
                .label(name)
                .focusable(true)
                .h(24.0)
                .px(8.0)
                .center()
                .radius(5.5)
                .fill(if active { p.accent_soft } else { p.control_bg })
                .border(1.0, if active { p.accent } else { p.control_border })
                .on_press_tx(move |s: &mut S, tx| {
                    d_pick(
                        s,
                        InlineTextAction::UpdateDraft(name.to_owned()),
                        Source::Pointer,
                        tx,
                    );
                })
                .child(
                    text(name)
                        .font(font::MONO_SM)
                        .color(if active { p.accent } else { p.text })
                        .a11y_hidden(),
                ),
        );
    }

    row()
        .center_y()
        .gap(8.0)
        .child(preset_row)
        .child(mac_button(
            p,
            &format!("{}/commit", opts.id),
            "Save",
            true,
            move |s: &mut S, tx| {
                d_commit(s, InlineTextAction::Commit, Source::Pointer, tx);
            },
        ))
        .child(mac_button(
            p,
            &format!("{}/cancel", opts.id),
            "Cancel",
            false,
            move |s: &mut S, tx| {
                d_cancel(s, InlineTextAction::Cancel, Source::Pointer, tx);
            },
        ))
}

/// Compact macOS Light / Dark segmented switcher for the sidebar footer.
pub fn render_appearance_segmented<S: SdkHost + 'static>(
    p: Palette,
    dark: bool,
    dispatch: &Dispatcher<S, SwitchAction>,
) -> El {
    let (w, h, pad) = (116.0, 24.0, 2.0);
    let seg = (w - 2.0 * pad) / 2.0;
    let idx = if dark { 1 } else { 0 };
    let d_light = Rc::clone(dispatch);
    let d_dark = Rc::clone(dispatch);

    let seg_btn = |key: &'static str,
                   label: &'static str,
                   selected: bool,
                   target_dark: bool,
                   d: Dispatcher<S, SwitchAction>| {
        el().key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .size(seg, h - 2.0 * pad)
            .center()
            .radius(5.0)
            .on_press_tx(move |s: &mut S, tx| {
                d(
                    s,
                    SwitchAction::Set(target_dark, ui_sdk_core::primitives::SwitchReason::Press),
                    Source::Pointer,
                    tx,
                );
            })
            .child(
                text(label)
                    .font(font::CAPTION)
                    .color(if selected { p.text } else { p.text_secondary })
                    .a11y_hidden(),
            )
    };

    el().key("theme-dark")
        .size(w, h)
        .padding(pad)
        .radius(6.5)
        .fill(p.control_track)
        .motion(motion::SNAPPY)
        .child(
            el().key("appearance-indicator")
                .size(seg, h - 2.0 * pad)
                .absolute(pad + idx as f32 * seg, pad)
                .radius(5.0)
                .fill(p.control_bg)
                .shadow(0.5, 2.0, p.shadow_sm)
                .lead(motion::LEAD, motion::SNAPPY)
                .a11y_hidden(),
        )
        .child(
            row()
                .child(seg_btn("theme-light-seg", "Light", !dark, false, d_light))
                .child(seg_btn("theme-dark-seg", "Dark", dark, true, d_dark)),
        )
}
