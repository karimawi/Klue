//! What widgets are drawn with. Like [`crate::svg::Svg`], positions are given from the start
//! of the line and mirrored in Arabic, so each widget is laid out once for both. Text takes
//! any weight, see-through ink and letter spacing, and shrinks to fit.

use std::fmt::Write as _;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use klue_core::Carrier;

use crate::{
    fonts, look,
    svg::{Align, escape},
};

/// Up to two decimals, without trailing zeros.
fn n(v: f32) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

/// How a piece of text is written.
#[derive(Debug, Clone, Copy)]
pub(super) struct Type {
    size: f32,
    weight: u16,
    colour: &'static str,
    align: Align,
    opacity: f32,
    /// Between letters, in points; not used for Arabic, whose letters join.
    spacing: f32,
    /// As wide as it may get: smaller first, down to 11 points, then cut short.
    max: f32,
}

pub(super) const fn text(size: f32, weight: u16, colour: &'static str) -> Type {
    Type { size, weight, colour, align: Align::Start, opacity: 1.0, spacing: 0.0, max: f32::INFINITY }
}

impl Type {
    pub const fn end(self) -> Type {
        self.align(Align::End)
    }

    pub const fn middle(self) -> Type {
        self.align(Align::Middle)
    }

    pub const fn align(mut self, align: Align) -> Type {
        self.align = align;
        self
    }

    pub const fn faint(mut self, opacity: f32) -> Type {
        self.opacity = opacity;
        self
    }

    pub const fn spaced(mut self, spacing: f32) -> Type {
        self.spacing = spacing;
        self
    }

    pub const fn within(mut self, max: f32) -> Type {
        self.max = max;
        self
    }
}

/// DM Sans is drawn for the size it's read at: sturdier small, finer large.
fn optical(size: f32) -> f32 {
    if size >= 30.0 { 40.0 } else { 14.0 }
}

/// The Arabic font has three weights.
fn arabic_weight(weight: u16) -> u16 {
    match weight {
        0..=550 => 400,
        551..=650 => 600,
        _ => 700,
    }
}

pub(super) fn width(s: &str, size: f32, weight: u16) -> f32 {
    if s.chars().any(fonts::is_arabic) { fonts::width(s, size, arabic_weight(weight)) } else { fonts::variable_width(s, size, weight, optical(size)) }
}

/// The largest size up to `most` at which a big figure is no wider than `max`.
pub(super) fn fit_figure(s: &str, max: f32, most: f32) -> f32 {
    let wide = width(s, most, 800) * 0.975;
    if wide <= max { most } else { (most * max / wide * 2.0).floor() / 2.0 }
}

/// The first of `says` that fits in `max`, or the last.
pub(super) fn fitting<'a>(says: &[&'a str], size: f32, weight: u16, max: f32) -> &'a str {
    says.iter().copied().find(|s| width(s, size.min(11.0), weight) <= max).unwrap_or(says[says.len() - 1])
}

pub(super) struct Pen {
    pub w: f32,
    pub h: f32,
    pub rtl: bool,
    out: String,
    defs: String,
    /// Starts this pen's ids, so one drawn inside another has its own.
    prefix: String,
    ids: usize,
}

impl Pen {
    pub fn new(w: f32, h: f32, rtl: bool) -> Self {
        Self { w, h, rtl, out: String::new(), defs: String::new(), prefix: "k".into(), ids: 0 }
    }

    fn id(&mut self) -> String {
        self.ids += 1;
        format!("{}{}", self.prefix, self.ids)
    }

    /// The left edge of a box `w` wide that starts at `x`.
    pub fn bx(&self, x: f32, w: f32) -> f32 {
        if self.rtl { self.w - x - w } else { x }
    }

    pub fn px(&self, x: f32) -> f32 {
        if self.rtl { self.w - x } else { x }
    }

    /// Writes `s` with its baseline at `y`, and says how wide it came out.
    pub fn text(&mut self, x: f32, y: f32, s: &str, t: Type) -> f32 {
        let mut size = t.size;
        let mut s = std::borrow::Cow::Borrowed(s);
        let arabic = s.chars().any(fonts::is_arabic);
        let spacing = if arabic { 0.0 } else { t.spacing };
        let mut wide = width(&s, size, t.weight);
        if wide > t.max && size > 11.0 {
            size = ((size * t.max / wide * 4.0).floor() / 4.0).max(11.0);
            wide = width(&s, size, t.weight);
        }
        if wide > t.max {
            let mut chars: Vec<char> = s.chars().collect();
            while wide > t.max && chars.pop().is_some() {
                s = std::borrow::Cow::Owned(chars.iter().collect::<String>().trim_end().to_string() + "…");
                wide = width(&s, size, t.weight);
            }
        }
        let anchor = match (t.align, self.rtl) {
            (Align::Middle, _) => "middle",
            (Align::Start, false) | (Align::End, true) => "start",
            (Align::Start, true) | (Align::End, false) => "end",
        };
        // Arabic goes in a right-to-left embedding, see crate::svg::Svg::text. On an English
        // widget only a name can be Arabic, and only if it starts so.
        let starts = s.chars().find(|c| c.is_alphabetic()).is_some_and(fonts::is_arabic);
        let content = if arabic && (self.rtl || starts) { format!("\u{202B}{s}\u{202C}") } else { s.to_string() };
        let (family, weight) = if arabic { (fonts::GOOGLE_SANS, arabic_weight(t.weight)) } else { (fonts::DM_SANS_VARIABLE, t.weight) };
        let _ = write!(self.out, r#"<text x="{}" y="{}" font-family="{family}" font-size="{}" font-weight="{weight}" fill="{}" text-anchor="{anchor}" xml:space="preserve""#, n(self.px(x)), n(y), n(size), t.colour);
        if !arabic {
            let _ = write!(self.out, r#" font-variation-settings="'opsz' {}, 'wght' {weight}""#, optical(size));
        }
        if t.opacity < 1.0 {
            let _ = write!(self.out, r#" fill-opacity="{}""#, n(t.opacity));
        }
        if spacing != 0.0 {
            let _ = write!(self.out, r#" letter-spacing="{}""#, n(spacing));
        }
        let _ = write!(self.out, ">{}</text>", escape(&content));
        wide + spacing * s.chars().count() as f32
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: &str, opacity: f32) {
        let x = self.bx(x, w);
        let _ = write!(self.out, r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{fill}"{}/>"#, n(x), n(y), n(w.max(0.0)), n(h.max(0.0)), n(r), faint("fill-opacity", opacity));
    }

    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, s: Stroke) {
        let (x1, x2) = (self.px(x1), self.px(x2));
        let dash = if s.dotted { r#" stroke-dasharray="1 4.5" stroke-linecap="round""# } else { "" };
        let _ = write!(
            self.out,
            r#"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{}" stroke-width="{}"{}{dash}/>"#,
            n(x1),
            n(y1),
            n(x2),
            n(y2),
            s.colour,
            n(s.width),
            faint("stroke-opacity", s.opacity)
        );
    }

    /// A path in page coordinates.
    pub fn path(&mut self, d: &str, fill: &str, opacity: f32) {
        let _ = write!(self.out, r#"<path d="{d}" fill="{fill}"{}/>"#, faint("opacity", opacity));
    }

    pub fn dot(&mut self, x: f32, y: f32, r: f32, fill: &str, opacity: f32, ring: Option<(&str, f32)>) {
        let ring = ring.map(|(colour, w)| format!(r#" stroke="{colour}" stroke-width="{}""#, n(w))).unwrap_or_default();
        let _ = write!(self.out, r#"<circle cx="{}" cy="{}" r="{}" fill="{fill}"{}{ring}/>"#, n(self.px(x)), n(y), n(r), faint("fill-opacity", opacity));
    }

    fn image(&mut self, x: f32, y: f32, z: f32, href: &str) {
        let _ = write!(self.out, r#"<image x="{}" y="{}" width="{}" height="{}" href="{href}"/>"#, n(x), n(y), n(z), n(z));
    }

    /// The carrier's logo on its tile, `z` square. `ring` sets it off from what's behind.
    pub fn logo(&mut self, x: f32, y: f32, z: f32, carrier: Carrier, ring: Option<&str>) {
        let tile = look::tile(carrier);
        let x = self.bx(x, z);
        let r = z * 0.27;
        let clip = self.id();
        let _ = write!(self.defs, r#"<clipPath id="{clip}"><rect x="{}" y="{}" width="{}" height="{}" rx="{}"/></clipPath>"#, n(x), n(y), n(z), n(z), n(r));
        let _ = write!(self.out, r#"<g clip-path="url(#{clip})"><rect x="{}" y="{}" width="{}" height="{}" fill="{}"/>"#, n(x), n(y), n(z), n(z), tile.background);
        let share = z * if carrier == Carrier::Orange { 1.0 } else { tile.scale };
        self.image(x + (z - share) / 2.0, y + (z - share) / 2.0, share, &tile.logo);
        self.out.push_str("</g>");
        let edge = match (ring, carrier) {
            (Some(colour), _) => format!(r#"stroke="{colour}" stroke-width="1.2""#),
            // e&'s tile is white, and needs an edge on light grounds.
            (None, Carrier::Etisalat) => r##"stroke="#191329" stroke-opacity=".14" stroke-width="1""##.to_string(),
            (None, _) => return,
        };
        let _ = write!(self.out, r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="none" {edge}/>"#, n(x), n(y), n(z), n(z), n(r));
    }

    /// The carrier's logo alone, in white, on its own colour. Orange's keeps its tile.
    pub fn plain_logo(&mut self, x: f32, y: f32, z: f32, carrier: Carrier) {
        if carrier == Carrier::Orange {
            return self.logo(x, y, z, carrier, Some("#FFFFFF"));
        }
        static EAND: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
            let svg = String::from_utf8_lossy(include_bytes!("../../../klue-app/assets/logos/eand.svg")).replace("#F20519", "#FFFFFF");
            format!("data:image/svg+xml;base64,{}", STANDARD.encode(svg))
        });
        let share = z * 0.98;
        let href = if carrier == Carrier::Etisalat { EAND.as_str() } else { look::tile(carrier).logo.as_str() };
        self.image(self.bx(x, z) + (z - share) / 2.0, y + (z - share) / 2.0, share, href);
    }

    /// The caution sign, `z` wide, standing on `y`.
    pub fn warning(&mut self, x: f32, y: f32, z: f32, fill: &str, on: &str) {
        let x = self.bx(x, z);
        let h = z * 0.88;
        let _ = write!(
            self.out,
            r#"<path d="M{} {} L{} {} L{} {} Z" fill="{fill}" stroke="{fill}" stroke-width="{}" stroke-linejoin="round"/><path d="M{} {} v{} M{} {} v.01" stroke="{on}" stroke-width="{}" stroke-linecap="round"/>"#,
            n(x + z / 2.0),
            n(y - h + 1.0),
            n(x + z - 1.0),
            n(y - 1.0),
            n(x + 1.0),
            n(y - 1.0),
            n(z * 0.16),
            n(x + z / 2.0),
            n(y - h * 0.62),
            n(h * 0.22),
            n(x + z / 2.0),
            n(y - h * 0.16),
            n(z * 0.13)
        );
    }

    /// A small clock standing on `y`, for figures from a while ago.
    pub fn clock(&mut self, x: f32, y: f32, z: f32, colour: &str) {
        let (cx, cy) = (self.bx(x, z) + z / 2.0, y - z / 2.0 + 0.5);
        let _ = write!(
            self.out,
            r#"<path d="M{} {} v{} l{} {}" fill="none" stroke="{colour}" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/><circle cx="{}" cy="{}" r="{}" fill="none" stroke="{colour}" stroke-width="1.3"/>"#,
            n(cx),
            n(cy - z * 0.25),
            n(z * 0.27),
            n(z * 0.18),
            n(z * 0.1),
            n(cx),
            n(cy),
            n(z / 2.0 - 0.7)
        );
    }

    /// Everything until [`Pen::close`] shows only inside `path`.
    pub fn clip(&mut self, path: &str) {
        let id = self.id();
        let _ = write!(self.defs, r#"<clipPath id="{id}"><path d="{path}"/></clipPath>"#);
        let _ = write!(self.out, r#"<g clip-path="url(#{id})">"#);
    }

    /// The same, inside a rounded box.
    pub fn clip_box(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let id = self.id();
        let x = self.bx(x, w);
        let _ = write!(self.defs, r#"<clipPath id="{id}"><rect x="{}" y="{}" width="{}" height="{}" rx="{}"/></clipPath>"#, n(x), n(y), n(w), n(h), n(r));
        let _ = write!(self.out, r#"<g clip-path="url(#{id})">"#);
    }

    pub fn close(&mut self) {
        self.out.push_str("</g>");
    }

    /// Draws `shape` with `holes` cut out of it: what's behind shows through.
    pub fn cut_out(&mut self, shape: impl FnOnce(&mut Pen), holes: impl FnOnce(&mut Pen)) {
        let id = self.id();
        let mut mask = self.inner(self.w, self.h);
        holes(&mut mask);
        let Pen { out, defs, .. } = mask;
        self.defs.push_str(&defs);
        let _ = write!(
            self.defs,
            r#"<mask id="{id}" maskUnits="userSpaceOnUse" x="0" y="0" width="{w}" height="{h}"><rect width="{w}" height="{h}" fill="white"/>{out}</mask>"#,
            w = n(self.w),
            h = n(self.h)
        );
        let _ = write!(self.out, r#"<g mask="url(#{id})">"#);
        shape(self);
        self.close();
    }

    fn inner(&mut self, w: f32, h: f32) -> Pen {
        Pen { prefix: format!("{}-", self.id()), ..Pen::new(w, h, self.rtl) }
    }

    /// Draws one widget's part in a box of its own, laid out from its own corner.
    pub fn part(&mut self, x: f32, y: f32, w: f32, h: f32, draw: impl FnOnce(&mut Pen)) {
        let mut inner = self.inner(w, h);
        draw(&mut inner);
        let id = self.id();
        self.defs.push_str(&inner.defs);
        let _ = write!(self.defs, r#"<clipPath id="{id}"><rect width="{}" height="{}"/></clipPath>"#, n(w), n(h));
        let _ = write!(self.out, r#"<g transform="translate({} {})"><g clip-path="url(#{id})">{}</g></g>"#, n(self.bx(x, w)), n(y), inner.out);
    }

    /// The picture, its corners rounded by `corner`.
    pub fn finish(self, corner: f32) -> String {
        let (w, h) = (n(self.w), n(self.h));
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><defs><clipPath id="edge"><rect width="{w}" height="{h}" rx="{}"/></clipPath>{}</defs><g clip-path="url(#edge)">{}</g></svg>"#,
            n(corner),
            self.defs,
            self.out
        )
    }
}

/// How a line is drawn.
#[derive(Debug, Clone, Copy)]
pub(super) struct Stroke {
    pub colour: &'static str,
    pub width: f32,
    pub opacity: f32,
    pub dotted: bool,
}

pub(super) const fn stroke(colour: &'static str, width: f32, opacity: f32) -> Stroke {
    Stroke { colour, width, opacity, dotted: false }
}

fn faint(name: &str, opacity: f32) -> String {
    if opacity < 1.0 { format!(r#" {name}="{}""#, n(opacity)) } else { String::new() }
}

/// One decimal is plenty for a curve.
fn p(v: f32) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map(String::from).unwrap_or(s)
}

/// A curve through points sorted by x that never overshoots them (monotone cubic), as a path.
fn curve(points: &[(f32, f32)]) -> String {
    let mut out = format!("M{} {}", p(points[0].0), p(points[0].1));
    let count = points.len();
    if count < 3 {
        for (x, y) in &points[1..] {
            let _ = write!(out, " L{} {}", p(*x), p(*y));
        }
        return out;
    }
    let dx: Vec<f32> = points.windows(2).map(|w| (w[1].0 - w[0].0).max(f32::EPSILON)).collect();
    let slope: Vec<f32> = points.windows(2).zip(&dx).map(|(w, dx)| (w[1].1 - w[0].1) / dx).collect();
    let mut tangent = vec![slope[0]];
    for i in 1..count - 1 {
        tangent.push(if slope[i - 1] * slope[i] <= 0.0 {
            0.0
        } else {
            3.0 * (dx[i - 1] + dx[i]) / ((2.0 * dx[i] + dx[i - 1]) / slope[i - 1] + (dx[i] + 2.0 * dx[i - 1]) / slope[i])
        });
    }
    tangent.push(slope[count - 2]);
    for i in 0..count - 1 {
        let third = dx[i] / 3.0;
        let (a, b) = (points[i], points[i + 1]);
        let _ = write!(
            out,
            " C{} {} {} {} {} {}",
            p(a.0 + third),
            p(a.1 + third * tangent[i]),
            p(b.0 - third),
            p(b.1 - third * tangent[i + 1]),
            p(b.0),
            p(b.1)
        );
    }
    out
}

/// A row of waves from `x0` to `x1` around `y`: `height` tall, `length` long, shifted by `phase`.
pub(super) fn waves(x0: f32, x1: f32, y: f32, height: f32, length: f32, phase: f32) -> Vec<(f32, f32)> {
    let step = length / 8.0;
    let mut out = Vec::new();
    let mut x = x0;
    while x < x1 + step {
        out.push((x, y + height * (x / length * std::f32::consts::TAU + phase).sin()));
        x += step;
    }
    out
}

/// What's under a curve, down to `bottom`, in page coordinates.
pub(super) fn below(points: &[(f32, f32)], bottom: f32) -> String {
    format!("{} L{} {} L{} {} Z", curve(points), p(points[points.len() - 1].0), p(bottom), p(points[0].0), p(bottom))
}

/// What's over a curve, up past the top.
pub(super) fn above(points: &[(f32, f32)]) -> String {
    format!("{} L{} -4 L{} -4 Z", curve(points), p(points[points.len() - 1].0), p(points[0].0))
}

impl Pen {
    /// Points from the start of the line as page points, still sorted by x.
    pub fn mirrored(&self, mut points: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
        if self.rtl {
            for point in &mut points {
                point.0 = self.w - point.0;
            }
            points.reverse();
        }
        points
    }
}
