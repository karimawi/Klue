//! Colours and widget styles. Light and Dark use the logo's colours (#FFBE32 and #1D1B1B);
//! the Match themes use the selected carrier's (Home and the tray popup, which show several,
//! stay Light or Dark).

use iced::{
    Background, Border, Color, Shadow,
    border::Radius,
    widget::{button, container, scrollable, text_input},
};
use klue_core::{Carrier, store::Theme};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// Page background.
    pub bg: Color,
    /// Surfaces: meter tracks, fields, hovered rows.
    pub sf: Color,
    pub tx: Color,
    /// Secondary text.
    pub mu: Color,
    /// Strong dividers and outlines.
    pub dv: Color,
    /// Soft dividers.
    pub dvs: Color,
    /// Accent fill (buttons, meters, selected items).
    pub ac: Color,
    /// Accent as text on the page background (kickers, links).
    pub ac_tx: Color,
    /// Text on the accent fill.
    pub on: Color,
    /// Errors and low quota.
    pub danger: Color,
    /// Title bar and carrier rail: background, text, muted text, divider, hovered item,
    /// selection bar.
    pub ch: Color,
    pub cht: Color,
    pub chm: Color,
    pub chdv: Color,
    pub ch_act: Color,
    pub ch_bar: Color,
    /// Behind the number tabs.
    pub strip: Color,
}

const fn rgb(hex: u32) -> Color {
    rgba(hex, 1.0)
}

const fn rgba(hex: u32, a: f32) -> Color {
    Color {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a,
    }
}

/// The logo's colours.
pub const YELLOW: Color = rgb(0xFFBE32);
pub const INK: Color = rgb(0x1D1B1B);

pub const LIGHT: Palette = Palette {
    bg: rgb(0xF5F4F1),
    sf: rgb(0xE9E7E2),
    tx: INK,
    mu: rgba(0x1D1B1B, 0.64),
    dv: rgba(0x1D1B1B, 0.34),
    dvs: rgba(0x1D1B1B, 0.12),
    ac: YELLOW,
    ac_tx: rgb(0x8A5B00),
    on: INK,
    danger: rgb(0xC8321E),
    ch: rgb(0xF5F4F1),
    cht: INK,
    chm: rgba(0x1D1B1B, 0.64),
    chdv: rgba(0x1D1B1B, 0.34),
    ch_act: rgba(0x1D1B1B, 0.07),
    ch_bar: rgb(0xEFA81C),
    strip: rgb(0xE9E7E2),
};

pub const DARK: Palette = Palette {
    bg: INK,
    sf: rgb(0x2B2828),
    tx: rgb(0xF5F1EA),
    mu: rgba(0xF5F1EA, 0.62),
    dv: rgba(0xF5F1EA, 0.24),
    dvs: rgba(0xF5F1EA, 0.10),
    ac: YELLOW,
    ac_tx: YELLOW,
    on: INK,
    danger: rgb(0xFF6B57),
    ch: rgb(0x151313),
    cht: rgb(0xF5F1EA),
    chm: rgba(0xF5F1EA, 0.6),
    chdv: rgba(0xF5F1EA, 0.16),
    ch_act: rgba(0xFFFFFF, 0.07),
    ch_bar: YELLOW,
    strip: rgb(0x242121),
};

// ---------------------------------------------------------------------------------------
// The carriers' own colours, light and dark. Accents, title bars and the greys come from
// their brands; what those have no colour for (tinted surfaces, an accent light enough to
// read as text on a dark page) is a shade of the same colour.

// te.eg names its purples #5C2C91 (dark), #7545AA (light) and #9C2799 (mid).
const WE: Palette = Palette {
    bg: rgb(0xF5F2F8),
    sf: rgb(0xE9E2F1),
    tx: rgb(0x1E1430),
    mu: rgba(0x1E1430, 0.68),
    dv: rgba(0x1E1430, 0.36),
    dvs: rgba(0x1E1430, 0.13),
    ac: rgb(0x5C2C91),
    ac_tx: rgb(0x5C2C91),
    on: rgb(0xFFFFFF),
    danger: rgb(0xC21F3A),
    ch: rgb(0x5C2C91),
    cht: rgb(0xFFFFFF),
    chm: rgba(0xFFFFFF, 0.78),
    chdv: rgba(0xFFFFFF, 0.22),
    ch_act: rgba(0xFFFFFF, 0.15),
    ch_bar: rgb(0xFFFFFF),
    strip: rgb(0xE9E2F1),
};

const WE_DARK: Palette = Palette {
    bg: rgb(0x18111F),
    sf: rgb(0x251B32),
    tx: rgb(0xF3EEF8),
    mu: rgba(0xF3EEF8, 0.64),
    dv: rgba(0xF3EEF8, 0.26),
    dvs: rgba(0xF3EEF8, 0.11),
    ac: rgb(0x7545AA),
    ac_tx: rgb(0xBE9BE6),
    on: rgb(0xFFFFFF),
    danger: rgb(0xFF6F7D),
    ch: rgb(0x2E1649),
    cht: rgb(0xFFFFFF),
    chm: rgba(0xFFFFFF, 0.68),
    chdv: rgba(0xFFFFFF, 0.16),
    ch_act: rgba(0xFFFFFF, 0.1),
    ch_bar: rgb(0xBE9BE6),
    strip: rgb(0x251B32),
};

// Vodafone Egypt's site: red #E60000, dark reds #BD0000 and #990000, greys #333333 and #F4F4F4.
const VODAFONE: Palette = Palette {
    bg: rgb(0xF4F4F4),
    sf: rgb(0xEBEBEB),
    tx: rgb(0x333333),
    mu: rgba(0x333333, 0.8),
    dv: rgba(0x333333, 0.36),
    dvs: rgba(0x333333, 0.14),
    ac: rgb(0xE60000),
    ac_tx: rgb(0xBD0000),
    on: rgb(0xFFFFFF),
    danger: rgb(0xBD0000),
    ch: rgb(0xE60000),
    cht: rgb(0xFFFFFF),
    chm: rgba(0xFFFFFF, 0.95),
    chdv: rgba(0xFFFFFF, 0.28),
    ch_act: rgba(0x000000, 0.16),
    ch_bar: rgb(0xFFFFFF),
    strip: rgb(0xEBEBEB),
};

const VODAFONE_DARK: Palette = Palette {
    bg: rgb(0x1A1A1A),
    sf: rgb(0x2B2B2B),
    tx: rgb(0xF4F4F4),
    mu: rgba(0xF4F4F4, 0.66),
    dv: rgba(0xF4F4F4, 0.26),
    dvs: rgba(0xF4F4F4, 0.11),
    ac: rgb(0xE60000),
    ac_tx: rgb(0xFF6666),
    on: rgb(0xFFFFFF),
    danger: rgb(0xFF8A7A),
    ch: rgb(0x990000),
    cht: rgb(0xFFFFFF),
    chm: rgba(0xFFFFFF, 0.8),
    chdv: rgba(0xFFFFFF, 0.22),
    ch_act: rgba(0x000000, 0.2),
    ch_bar: rgb(0xFFFFFF),
    strip: rgb(0x2B2B2B),
};

// Orange's design system: orange #FF7900 with black text on it, black, white, and greys #EEEEEE,
// #333333 and #141414. Its red is #CD3C14 on light and #FF4D4D on dark.
const ORANGE: Palette = Palette {
    bg: rgb(0xFFFFFF),
    sf: rgb(0xEEEEEE),
    tx: rgb(0x000000),
    mu: rgba(0x000000, 0.65),
    dv: rgba(0x000000, 0.32),
    dvs: rgba(0x000000, 0.12),
    ac: rgb(0xFF7900),
    ac_tx: rgb(0xB35200),
    on: rgb(0x000000),
    danger: rgb(0xCD3C14),
    ch: rgb(0x000000),
    cht: rgb(0xFFFFFF),
    chm: rgba(0xFFFFFF, 0.66),
    chdv: rgba(0xFF7900, 0.45),
    ch_act: rgba(0xFF7900, 0.2),
    ch_bar: rgb(0xFF7900),
    strip: rgb(0xEEEEEE),
};

const ORANGE_DARK: Palette = Palette {
    bg: rgb(0x141414),
    sf: rgb(0x2A2A2A),
    tx: rgb(0xFFFFFF),
    mu: rgba(0xFFFFFF, 0.62),
    dv: rgba(0xFFFFFF, 0.28),
    dvs: rgba(0xFFFFFF, 0.11),
    ac: rgb(0xFF7900),
    ac_tx: rgb(0xFF7900),
    on: rgb(0x000000),
    danger: rgb(0xFF4D4D),
    ch: rgb(0x000000),
    cht: rgb(0xFFFFFF),
    chm: rgba(0xFFFFFF, 0.62),
    chdv: rgba(0xFF7900, 0.45),
    ch_act: rgba(0xFF7900, 0.16),
    ch_bar: rgb(0xFF7900),
    strip: rgb(0x2A2A2A),
};

// eand.com: red #E00800, indigo #191329, light grey #F4F3F5 and dark red #BB0700.
const ETISALAT: Palette = Palette {
    bg: rgb(0xF4F3F5),
    sf: rgb(0xE7E5EA),
    tx: rgb(0x191329),
    mu: rgba(0x191329, 0.68),
    dv: rgba(0x191329, 0.36),
    dvs: rgba(0x191329, 0.13),
    ac: rgb(0xE00800),
    ac_tx: rgb(0xBB0700),
    on: rgb(0xFFFFFF),
    danger: rgb(0xBB0700),
    ch: rgb(0x191329),
    cht: rgb(0xFFFFFF),
    chm: rgba(0xFFFFFF, 0.66),
    chdv: rgba(0xFFFFFF, 0.16),
    ch_act: rgba(0xFFFFFF, 0.1),
    ch_bar: rgb(0xE00800),
    strip: rgb(0xE7E5EA),
};

const ETISALAT_DARK: Palette = Palette {
    bg: rgb(0x191329),
    sf: rgb(0x272039),
    tx: rgb(0xF4F3F5),
    mu: rgba(0xF4F3F5, 0.66),
    dv: rgba(0xF4F3F5, 0.26),
    dvs: rgba(0xF4F3F5, 0.11),
    ac: rgb(0xE00800),
    ac_tx: rgb(0xFF6B5E),
    on: rgb(0xFFFFFF),
    danger: rgb(0xFF8578),
    ch: rgb(0x0F0B1A),
    cht: rgb(0xFFFFFF),
    chm: rgba(0xFFFFFF, 0.64),
    chdv: rgba(0xFFFFFF, 0.14),
    ch_act: rgba(0xFFFFFF, 0.08),
    ch_bar: rgb(0xE00800),
    strip: rgb(0x272039),
};

/// `neutral` is where no carrier is shown: Home and the tray popup.
pub fn palette(theme: Theme, carrier: Carrier, neutral: bool) -> Palette {
    match (theme, carrier) {
        (Theme::Light, _) => LIGHT,
        (Theme::Dark, _) => DARK,
        (Theme::Match, _) if neutral => LIGHT,
        (Theme::MatchDark, _) if neutral => DARK,
        (Theme::Match, Carrier::We) => WE,
        (Theme::Match, Carrier::Vodafone) => VODAFONE,
        (Theme::Match, Carrier::Orange) => ORANGE,
        (Theme::Match, Carrier::Etisalat) => ETISALAT,
        (Theme::MatchDark, Carrier::We) => WE_DARK,
        (Theme::MatchDark, Carrier::Vodafone) => VODAFONE_DARK,
        (Theme::MatchDark, Carrier::Orange) => ORANGE_DARK,
        (Theme::MatchDark, Carrier::Etisalat) => ETISALAT_DARK,
    }
}

/// Swatches on the theme cards in Settings.
pub fn swatches(theme: Theme) -> [Color; 4] {
    match theme {
        Theme::Light => [LIGHT.bg, LIGHT.sf, LIGHT.tx, LIGHT.ac],
        Theme::Dark => [DARK.bg, DARK.sf, DARK.tx, DARK.ac],
        Theme::Match => [LIGHT.bg, WE.ac, VODAFONE.ac, ORANGE.ac],
        Theme::MatchDark => [ORANGE_DARK.bg, WE_DARK.ac, VODAFONE_DARK.ac, ORANGE_DARK.ac],
    }
}

/// `color` at `alpha` times its opacity.
pub fn fade(color: Color, alpha: f32) -> Color {
    Color { a: color.a * alpha, ..color }
}

/// `a` blended `t` of the way towards `b`.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a + (b.a - a.a) * t }
}

/// A brighter shade of `color`: what adds to a consolidated bundle, the `n`th part after the
/// bundle's own a little brighter each time.
pub fn brighter(color: Color, n: usize) -> Color {
    mix(color, Color::WHITE, (0.22 + 0.14 * n.saturating_sub(1) as f32).min(0.6))
}

// ---------------------------------------------------------------------------------------
// Containers

pub fn border(color: Color, width: f32, radius: f32) -> Border {
    Border { color, width, radius: Radius::from(radius) }
}

pub fn fill(color: Color, radius: f32) -> container::Style {
    container::Style { background: Some(Background::Color(color)), border: border(Color::TRANSPARENT, 0.0, radius), ..Default::default() }
}

pub fn outlined(background: Color, line: Color, radius: f32) -> container::Style {
    container::Style { background: Some(Background::Color(background)), border: border(line, 1.0, radius), ..Default::default() }
}

/// [`fill`] as a container style.
pub fn bg(color: Color, radius: f32) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| fill(color, radius)
}

/// [`outlined`] as a container style.
pub fn bg_line(background: Color, line: Color, radius: f32) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| outlined(background, line, radius)
}

// No blurred shadows: tiny-skia redraws them over their whole area on every partial
// redraw, so they darken with each cursor blink. Borders instead.

/// A floating panel (dialogs).
pub fn panel(p: Palette, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.bg)),
        text_color: Some(p.tx),
        border: border(p.dv, 1.0, radius),
        ..Default::default()
    }
}

pub fn tooltip(p: Palette) -> container::Style {
    container::Style {
        background: Some(Background::Color(p.tx)),
        text_color: Some(p.bg),
        border: border(Color::TRANSPARENT, 0.0, 7.0),
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------------------
// Buttons

fn btn(background: Option<Color>, text: Color, line: Option<(Color, f32)>, radius: f32) -> button::Style {
    button::Style {
        background: background.map(Background::Color),
        text_color: text,
        border: match line {
            Some((c, w)) => border(c, w, radius),
            None => border(Color::TRANSPARENT, 0.0, radius),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

fn hovered(status: button::Status) -> bool {
    matches!(status, button::Status::Hovered | button::Status::Pressed)
}

/// Filled accent button.
pub fn primary(p: Palette) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Disabled => fade(p.ac, 0.55),
            button::Status::Hovered => mix(p.ac, p.tx, 0.08),
            button::Status::Pressed => mix(p.ac, p.tx, 0.16),
            button::Status::Active => p.ac,
        };
        btn(Some(bg), p.on, None, 9.0)
    }
}

/// Outlined button (also the icon-only tool buttons).
pub fn outline(p: Palette, radius: f32) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let text = if status == button::Status::Disabled { fade(p.tx, 0.45) } else { p.tx };
        btn(hovered(status).then_some(p.sf), text, Some((p.dv, 1.0)), radius)
    }
}

/// Text-only accent button ("Change", "Make main").
pub fn link(p: Palette) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| btn(hovered(status).then_some(p.sf), p.ac_tx, None, 9.0)
}

/// Borderless button that only shows a background when hovered.
pub fn ghost(text: Color, hover: Color, radius: f32) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| btn(hovered(status).then_some(hover), text, None, radius)
}

/// One option of a segmented control.
pub fn segment(on: bool, fill: Color, on_text: Color, off_text: Color, radius: f32) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let text = if status == button::Status::Disabled { fade(off_text, 0.45) } else if on { on_text } else { off_text };
        btn(on.then_some(fill), text, None, radius)
    }
}

/// A small button on the title bar's colors: no chrome until pointed at.
pub fn chrome_button(p: Palette) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| btn(hovered(status).then_some(p.ch_act), p.cht, None, 7.0)
}

/// Window buttons in the title bar; `close` turns red when hovered.
pub fn window_button(p: Palette, close: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| match (hovered(status), close) {
        (true, true) => btn(Some(rgb(0xE81123)), rgb(0xFFFFFF), None, 0.0),
        (true, false) => btn(Some(p.ch_act), p.cht, None, 0.0),
        _ => btn(None, p.cht, None, 0.0),
    }
}

/// A clickable row or card: no chrome, `hover` background when pointed at, `on`
/// background when selected.
pub fn plain(hover: Color, on: Option<Color>, radius: f32) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: on.or(hovered(status).then_some(hover)).map(Background::Color),
        text_color: Color::BLACK,
        border: border(Color::TRANSPARENT, 0.0, radius),
        shadow: Shadow::default(),
        snap: true,
    }
}

// ---------------------------------------------------------------------------------------
// Inputs

pub fn field(p: Palette, error: bool) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: Background::Color(p.sf),
            border: if error {
                border(p.danger, 2.0, 9.0)
            } else if focused {
                border(p.ac, 2.0, 9.0)
            } else {
                border(p.dv, 1.0, 9.0)
            },
            icon: p.mu,
            placeholder: p.mu,
            value: p.tx,
            selection: fade(p.ac, 0.45),
        }
    }
}

pub fn scroller(p: Palette) -> impl Fn(&iced::Theme, scrollable::Status) -> scrollable::Style {
    move |theme, status| {
        let mut style = scrollable::default(theme, status);
        let rail = scrollable::Rail {
            background: None,
            border: border(Color::TRANSPARENT, 0.0, 4.0),
            scroller: scrollable::Scroller { background: Background::Color(fade(p.tx, 0.22)), border: border(Color::TRANSPARENT, 0.0, 4.0) },
        };
        style.vertical_rail = rail;
        style.horizontal_rail = rail;
        style.container = container::Style::default();
        style
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG contrast of `a` over `b`.
    fn contrast(a: Color, b: Color) -> f32 {
        let a = Color { a: 1.0, ..mix(b, Color { a: 1.0, ..a }, a.a) };
        let l = |c: Color| {
            let f = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
        };
        let (x, y) = (l(a).max(l(b)), l(a).min(l(b)));
        (x + 0.05) / (y + 0.05)
    }

    #[test]
    fn every_theme_can_be_read() {
        for theme in [Theme::Light, Theme::Dark, Theme::Match, Theme::MatchDark] {
            for carrier in Carrier::ALL {
                let p = palette(theme, carrier, false);
                let dark = matches!(theme, Theme::Dark | Theme::MatchDark);
                assert_eq!(contrast(p.bg, Color::BLACK) < 3.0, dark, "{theme:?} {carrier:?} is the wrong kind of page");
                for (what, text, on) in [("text", p.tx, p.bg), ("muted text", p.mu, p.bg), ("accent text", p.ac_tx, p.bg), ("errors", p.danger, p.bg), ("text on the accent", p.on, p.ac), ("the title bar", p.cht, p.ch), ("muted text in the title bar", p.chm, p.ch), ("text on surfaces", p.tx, p.sf)] {
                    let c = contrast(text, on);
                    assert!(c >= 4.4, "{theme:?} {carrier:?}: {what} has {c:.1}:1");
                }
            }
        }
    }
}
