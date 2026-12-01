//! The colour roles of the IGRIS palette. Screens ask for a role, never for a colour, so truecolor,
//! 16 colours and no colour all stay in step. Colour supports the hierarchy and never carries it.
//!
//! The colours come from the character art: the lavender armour (`GLOW`, `SHEEN`), the violet glow of the
//! eyes (`VIOLET` for keys and calls to action, `ACCENT` for the deep end of a gradient), the crimson of the
//! cape (`RED`, your action) and the cool shadow (`GUIDE`). Pure black behind, so they stand out.

use super::theme::{ColorDepth, Theme};
use ratatui::style::{Color, Modifier, Style};

pub const RED: (u8, u8, u8) = (0xff, 0x30, 0x38);
pub const VIOLET: (u8, u8, u8) = (0xb0, 0x8c, 0xff);
pub const ACCENT: (u8, u8, u8) = (0x6a, 0x3d, 0xf0);
pub const GUIDE: (u8, u8, u8) = (0x6f, 0xa8, 0xff);
/// Ready, done, added: a soft mint, so success never looks like plain text.
pub const OK: (u8, u8, u8) = (0x8e, 0xf0, 0xc4);
/// The backdrop of the app in truecolor: pure black, whatever the terminal's own background is.
pub const BG: (u8, u8, u8) = (0x00, 0x00, 0x00);
/// Plain text on that backdrop: the lavender white of the armour.
const TEXT: (u8, u8, u8) = (0xe6, 0xe1, 0xf2);
pub const GUIDE_GLOW: (u8, u8, u8) = (0xbc, 0xd6, 0xff);
pub const GLOW: (u8, u8, u8) = (0xee, 0xe5, 0xff);
const DIM: (u8, u8, u8) = (0x8d, 0x88, 0xa8);
const BORDER: (u8, u8, u8) = (0x3a, 0x35, 0x52);
const HOVER: (u8, u8, u8) = (0x1a, 0x15, 0x27);
const INK: (u8, u8, u8) = (0x08, 0x04, 0x0f);
/// The bright band of a sheen (wordmark and progress bar).
pub const SHEEN: (u8, u8, u8) = (0xfa, 0xf7, 0xff);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Text,
    /// Secondary text: details, labels in hints.
    Dim,
    Link,
    /// Ready, done, added.
    Ok,
    /// Your action: needs a step, the current step, removed.
    Bad,
    Optional,
    Info,
    Border,
    BorderFocus,
    /// A key in a hint.
    Key,
    Hover,
    /// The primary button: dark text on the violet.
    Primary,
    /// The one call to action of a chain question: bold violet text, no rectangle. The chain
    /// draws a glint over it when motion is on.
    Cta,
    /// The guidance box (what to do next): periwinkle from the cool shadows of the reference art,
    /// apart from the violet of keys and the call to action.
    Guide,
}

pub fn rgb((r, g, b): (u8, u8, u8)) -> Color {
    Color::Rgb(r, g, b)
}

impl Theme {
    /// Black behind everything and lavender-white text, in truecolor only: the colours of the theme are
    /// tuned for black, so the app brings its own instead of trusting the terminal's. Other depths keep
    /// the terminal's colours.
    pub fn backdrop(&self) -> Style {
        match self.depth {
            ColorDepth::True => Style::new().fg(rgb(TEXT)).bg(rgb(BG)),
            _ => Style::new(),
        }
    }

    pub fn style(&self, role: Role) -> Style {
        let fg = |c| Style::new().fg(rgb(c));
        let dim = Style::new().add_modifier(Modifier::DIM);
        match (self.depth, role) {
            (_, Role::Text) => Style::new(),
            (ColorDepth::True, Role::Dim | Role::Optional) => fg(DIM),
            (_, Role::Dim | Role::Optional) => dim,
            (ColorDepth::True, Role::Link | Role::Key | Role::Info | Role::BorderFocus) => {
                fg(VIOLET)
            }
            (ColorDepth::Ansi16, Role::Link | Role::Key | Role::Info | Role::BorderFocus) => {
                Style::new().fg(Color::LightMagenta)
            }
            (ColorDepth::None, Role::Link | Role::Key | Role::Info | Role::BorderFocus) => {
                Style::new()
            }
            (ColorDepth::True, Role::Ok) => fg(OK),
            (ColorDepth::Ansi16, Role::Ok) => Style::new().fg(Color::LightGreen),
            (ColorDepth::None, Role::Ok) => Style::new(),
            (ColorDepth::True, Role::Bad) => fg(RED),
            (ColorDepth::Ansi16, Role::Bad) => Style::new().fg(Color::Red),
            (ColorDepth::None, Role::Bad) => Style::new().add_modifier(Modifier::BOLD),
            (ColorDepth::True, Role::Border) => fg(BORDER),
            (_, Role::Border) => dim,
            (ColorDepth::True, Role::Hover) => Style::new().bg(rgb(HOVER)),
            (_, Role::Hover) => Style::new().add_modifier(Modifier::BOLD),
            (ColorDepth::True, Role::Primary) => Style::new()
                .fg(rgb(INK))
                .bg(rgb(VIOLET))
                .add_modifier(Modifier::BOLD),
            (ColorDepth::Ansi16, Role::Primary) => Style::new()
                .fg(Color::Black)
                .bg(Color::LightMagenta)
                .add_modifier(Modifier::BOLD),
            (ColorDepth::None, Role::Primary) => {
                Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD)
            }
            (ColorDepth::True, Role::Cta) => fg(VIOLET).add_modifier(Modifier::BOLD),
            (ColorDepth::Ansi16, Role::Cta) => Style::new()
                .fg(Color::LightMagenta)
                .add_modifier(Modifier::BOLD),
            (ColorDepth::None, Role::Cta) => {
                Style::new().add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
            }
            (ColorDepth::True, Role::Guide) => fg(GUIDE),
            (ColorDepth::Ansi16, Role::Guide) => Style::new().fg(Color::LightBlue),
            (ColorDepth::None, Role::Guide) => Style::new().add_modifier(Modifier::BOLD),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::theme::Glyphs;

    fn t(depth: ColorDepth) -> Theme {
        Theme {
            depth,
            glyphs: Glyphs::Unicode,
            motion: false,
        }
    }

    #[test]
    fn needs_a_step_is_the_plume_red_in_truecolor_red_in_16_colours_and_bold_without_colour() {
        assert_eq!(
            t(ColorDepth::True).style(Role::Bad).fg,
            Some(Color::Rgb(0xff, 0x30, 0x38))
        );
        assert_eq!(t(ColorDepth::Ansi16).style(Role::Bad).fg, Some(Color::Red));
        let none = t(ColorDepth::None).style(Role::Bad);
        assert_eq!(none.fg, None);
        assert!(
            none.add_modifier.contains(Modifier::BOLD),
            "still stands out"
        );
    }

    #[test]
    fn the_guidance_box_is_periwinkle_light_blue_in_16_colours_and_bold_without_colour() {
        assert_eq!(
            t(ColorDepth::True).style(Role::Guide).fg,
            Some(Color::Rgb(0x6f, 0xa8, 0xff))
        );
        assert_eq!(
            t(ColorDepth::Ansi16).style(Role::Guide).fg,
            Some(Color::LightBlue)
        );
        let none = t(ColorDepth::None).style(Role::Guide);
        assert_eq!(none.fg, None);
        assert!(none.add_modifier.contains(Modifier::BOLD));
    }

    #[test]
    fn ready_is_a_mint_that_differs_from_plain_text_and_from_the_armour_lavender() {
        let ok = t(ColorDepth::True).style(Role::Ok).fg;
        assert_eq!(ok, Some(Color::Rgb(0x8e, 0xf0, 0xc4)));
        assert_ne!(ok, Some(rgb(GLOW)));
        assert_eq!(
            t(ColorDepth::Ansi16).style(Role::Ok).fg,
            Some(Color::LightGreen)
        );
    }

    #[test]
    fn the_backdrop_is_black_with_lavender_white_text_in_truecolor_only() {
        let b = t(ColorDepth::True).backdrop();
        assert_eq!(b.bg, Some(Color::Rgb(0, 0, 0)));
        assert_eq!(b.fg, Some(Color::Rgb(0xe6, 0xe1, 0xf2)));
        for d in [ColorDepth::Ansi16, ColorDepth::None] {
            assert_eq!(t(d).backdrop(), Style::new(), "{d:?}");
        }
    }

    #[test]
    fn secondary_text_is_the_dim_tone_or_the_dim_attribute() {
        assert_eq!(
            t(ColorDepth::True).style(Role::Dim).fg,
            Some(Color::Rgb(0x8d, 0x88, 0xa8))
        );
        for d in [ColorDepth::Ansi16, ColorDepth::None] {
            let s = t(d).style(Role::Dim);
            assert_eq!(s.fg, None);
            assert!(s.add_modifier.contains(Modifier::DIM));
        }
    }

    #[test]
    fn no_colour_means_no_colour_on_any_role() {
        for role in [
            Role::Text,
            Role::Dim,
            Role::Link,
            Role::Ok,
            Role::Bad,
            Role::Optional,
            Role::Info,
            Role::Border,
            Role::BorderFocus,
            Role::Key,
            Role::Hover,
            Role::Primary,
            Role::Cta,
        ] {
            let s = t(ColorDepth::None).style(role);
            assert!(s.fg.is_none() && s.bg.is_none(), "{role:?}: {s:?}");
        }
    }

    #[test]
    fn the_primary_button_is_dark_text_on_the_violet_and_hover_only_tints_in_truecolor() {
        let s = t(ColorDepth::True).style(Role::Primary);
        assert_eq!(s.bg, Some(Color::Rgb(0xb0, 0x8c, 0xff)));
        assert_eq!(s.fg, Some(Color::Rgb(0x08, 0x04, 0x0f)));
        assert!(s.add_modifier.contains(Modifier::BOLD));
        let s = t(ColorDepth::Ansi16).style(Role::Primary);
        assert_eq!(
            (s.fg, s.bg),
            (Some(Color::Black), Some(Color::LightMagenta))
        );
        assert!(
            t(ColorDepth::None)
                .style(Role::Primary)
                .add_modifier
                .contains(Modifier::REVERSED | Modifier::BOLD)
        );
        assert_eq!(
            t(ColorDepth::True).style(Role::Hover).bg,
            Some(Color::Rgb(0x1a, 0x15, 0x27))
        );
        assert_eq!(t(ColorDepth::Ansi16).style(Role::Hover).bg, None);
    }

    #[test]
    fn the_call_to_action_is_bold_violet_text_with_no_rectangle_and_underlined_without_colour() {
        let s = t(ColorDepth::True).style(Role::Cta);
        assert_eq!(s.fg, Some(Color::Rgb(0xb0, 0x8c, 0xff)));
        assert_eq!(s.bg, None);
        assert!(s.add_modifier.contains(Modifier::BOLD));
        let s = t(ColorDepth::Ansi16).style(Role::Cta);
        assert_eq!((s.fg, s.bg), (Some(Color::LightMagenta), None));
        assert!(s.add_modifier.contains(Modifier::BOLD));
        let s = t(ColorDepth::None).style(Role::Cta);
        assert!(
            s.add_modifier
                .contains(Modifier::BOLD | Modifier::UNDERLINED)
        );
    }

    #[test]
    fn violet_text_and_the_dark_text_on_a_violet_button_both_have_enough_contrast() {
        let lum = |(r, g, b): (u8, u8, u8)| {
            let c = |v: u8| {
                let v = f64::from(v) / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * c(r) + 0.7152 * c(g) + 0.0722 * c(b)
        };
        let ratio = (lum(VIOLET) + 0.05) / (lum(INK) + 0.05);
        assert!(ratio >= 4.5, "{ratio}");
    }

    #[test]
    fn dim_text_keeps_enough_contrast_on_the_palette_background() {
        // WCAG relative luminance of #7d8790 against #0b1114: must be at least 4.5:1.
        let lum = |(r, g, b): (u8, u8, u8)| {
            let c = |v: u8| {
                let v = f64::from(v) / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * c(r) + 0.7152 * c(g) + 0.0722 * c(b)
        };
        let ratio = (lum(DIM) + 0.05) / (lum(INK) + 0.05);
        assert!(ratio >= 4.5, "{ratio}");
    }
}
