//! Native macOS Sequoia color & typography palette built directly on `rune::tok`.
//!
//! One calm system accent (macOS System Blue), authentic neutral graphite/alabaster surfaces,
//! hairline separators, and restrained typography—zero neon glows or rainbow badge walls.

use rune::tok::{self, TextStyle};
use rune::{Color, oklch, oklcha};

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub window_bg: Color,
    pub sidebar_bg: Color,
    pub card: Color,
    pub card_border: Color,
    pub separator: Color,
    pub control_bg: Color,
    pub control_border: Color,
    pub control_track: Color,
    pub hover: Color,
    pub press: Color,
    pub sidebar_selected: Color,
    pub popover_bg: Color,
    pub popover_border: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub on_accent: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub text_tertiary: Color,
    pub knob: Color,
    pub green: Color,
    pub red: Color,
    pub amber: Color,
    pub shadow_sm: Color,
    pub shadow_md: Color,
    pub shadow_popover: Color,
}

impl Palette {
    pub fn macos(dark: bool) -> Self {
        let accent = tok::accent(0, dark); // Authentic macOS System Blue

        if dark {
            Self {
                dark: true,
                window_bg: oklch(0.225, 0.002, 260.0),       // ~#1E1E1F macOS Dark canvas
                sidebar_bg: oklch(0.252, 0.003, 260.0),      // ~#242426 macOS Dark sidebar
                card: oklch(0.268, 0.003, 260.0),            // ~#28282A grouped inset card
                card_border: oklcha(1.0, 0.0, 0.0, 0.085),
                separator: oklcha(1.0, 0.0, 0.0, 0.075),
                control_bg: oklch(0.325, 0.003, 260.0),      // macOS push/popup button fill
                control_border: oklcha(1.0, 0.0, 0.0, 0.13),
                control_track: oklcha(1.0, 0.0, 0.0, 0.14),
                hover: oklcha(1.0, 0.0, 0.0, 0.06),
                press: oklcha(1.0, 0.0, 0.0, 0.11),
                sidebar_selected: oklcha(1.0, 0.0, 0.0, 0.10),
                popover_bg: oklch(0.255, 0.004, 260.0),
                popover_border: oklcha(1.0, 0.0, 0.0, 0.15),
                accent,
                accent_soft: accent.alpha(0.18),
                on_accent: oklch(0.99, 0.0, 0.0),
                text: oklcha(1.0, 0.0, 0.0, 0.90),
                text_secondary: oklcha(1.0, 0.0, 0.0, 0.56),
                text_tertiary: oklcha(1.0, 0.0, 0.0, 0.36),
                knob: oklch(0.985, 0.0, 0.0),
                green: oklch(0.72, 0.17, 148.0),             // macOS systemGreen dark
                red: oklch(0.67, 0.21, 25.0),                // macOS systemRed dark
                amber: oklch(0.78, 0.15, 76.0),              // macOS systemOrange/Yellow
                shadow_sm: oklcha(0.0, 0.0, 0.0, 0.28),
                shadow_md: oklcha(0.0, 0.0, 0.0, 0.38),
                shadow_popover: oklcha(0.0, 0.0, 0.0, 0.56),
            }
        } else {
            Self {
                dark: false,
                window_bg: oklch(0.966, 0.002, 260.0),       // ~#F5F5F7 macOS Light canvas
                sidebar_bg: oklch(0.938, 0.003, 260.0),      // ~#EBEBED macOS Light sidebar
                card: oklch(1.0, 0.0, 0.0),                  // Pure white grouped inset card
                card_border: oklcha(0.0, 0.0, 0.0, 0.08),
                separator: oklcha(0.0, 0.0, 0.0, 0.065),
                control_bg: oklch(1.0, 0.0, 0.0),
                control_border: oklcha(0.0, 0.0, 0.0, 0.13),
                control_track: oklcha(0.0, 0.0, 0.0, 0.10),
                hover: oklcha(0.0, 0.0, 0.0, 0.045),
                press: oklcha(0.0, 0.0, 0.0, 0.085),
                sidebar_selected: oklcha(0.0, 0.0, 0.0, 0.075),
                popover_bg: oklch(0.992, 0.002, 260.0),
                popover_border: oklcha(0.0, 0.0, 0.0, 0.12),
                accent,
                accent_soft: accent.alpha(0.13),
                on_accent: oklch(1.0, 0.0, 0.0),
                text: oklcha(0.0, 0.0, 0.0, 0.86),
                text_secondary: oklcha(0.0, 0.0, 0.0, 0.52),
                text_tertiary: oklcha(0.0, 0.0, 0.0, 0.34),
                knob: oklch(1.0, 0.0, 0.0),
                green: oklch(0.58, 0.17, 148.0),
                red: oklch(0.56, 0.21, 25.0),
                amber: oklch(0.65, 0.16, 72.0),
                shadow_sm: oklcha(0.0, 0.0, 0.0, 0.06),
                shadow_md: oklcha(0.0, 0.0, 0.0, 0.10),
                shadow_popover: oklcha(0.0, 0.0, 0.0, 0.18),
            }
        }
    }
}

pub mod font {
    use super::TextStyle;

    pub const WINDOW_TITLE: TextStyle = TextStyle::new(15.0, 620.0).tracking(-0.2);
    pub const SECTION: TextStyle = TextStyle::new(12.5, 600.0).tracking(-0.1);
    pub const SIDEBAR_GROUP: TextStyle = TextStyle::new(11.0, 600.0);
    pub const SIDEBAR_ITEM: TextStyle = TextStyle::new(13.0, 480.0);
    pub const SIDEBAR_ITEM_ACTIVE: TextStyle = TextStyle::new(13.0, 560.0);
    pub const ROW_LABEL: TextStyle = TextStyle::new(13.0, 450.0);
    pub const ROW_SUBTITLE: TextStyle = TextStyle::new(11.5, 420.0);
    pub const CONTROL: TextStyle = TextStyle::new(12.5, 470.0);
    pub const BUTTON: TextStyle = TextStyle::new(12.5, 520.0);
    pub const CAPTION: TextStyle = TextStyle::new(11.0, 440.0);
    pub const MONO: TextStyle = TextStyle::new(11.5, 460.0).mono();
    pub const MONO_SM: TextStyle = TextStyle::new(11.0, 460.0).mono();
}
