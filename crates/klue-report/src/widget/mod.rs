//! Widgets for a phone's Home Screen: what's left on a line (or several), or what was used,
//! in two styles, each in Klue's colours or the carrier's. Klue Server draws them for the
//! phone, and the app's wizard for its preview.
// Places and sizes, as in the rest of the drawing code.
#![allow(clippy::too_many_arguments)]

mod figures;
mod lock;
mod palette;
mod pen;
mod poster;
mod tank;
pub mod words;

use klue_core::{
    store::Account,
    widget::{Colours, MOST_LINES, Show, Size, Style, Widget},
};

use self::{
    figures::{Quota, Usage},
    pen::{Pen, stroke, text, width},
    tank::Place,
};
use crate::{Look, svg::Align, words::{ar, pick}};

/// The corners a Home Screen widget gets on an iPhone, for previews.
pub const CORNER: f32 = 22.0;

/// How round the picture's own corners are: iPhones round widgets themselves, Android leaves
/// it to the widget.
pub fn corner(size: Size) -> f32 {
    if size.is_android() { 26.0 } else { 0.0 }
}

/// The widget as an SVG, for the lines it shows, in its order. `None` without a line. The
/// language is the widget's own, not `look`'s.
pub fn svg(widget: &Widget, lines: &[&Account], look: &Look, corner: f32) -> Option<String> {
    let look = &Look { lang: widget.lang, ..look.clone() };
    // What adds to the package counts with it.
    let lines: Vec<Account> = lines.iter().take(MOST_LINES).map(|a| a.consolidated().unwrap_or_else(|| (*a).clone())).collect();
    let first = lines.first()?;
    let (w, h) = widget.size.points();
    let mut c = Pen::new(w, h, ar(look.lang));
    let several = widget.show == Show::Quota && lines.len() > 1;
    if several && widget.size.takes_several() {
        match widget.style {
            Style::Tank => tanks(&mut c, &lines, widget, look),
            Style::Poster => bands(&mut c, &lines, widget, look),
        }
    } else if several {
        // Only the large sizes have room.
        note(&mut c, None, widget, pick(look.lang, "Several lines need the large size", "عدة خطوط تحتاج المقاس الكبير"));
    } else {
        match (Quota::of(first, look), widget.show) {
            (Some(q), Show::Quota) if widget.size.is_lock_screen() => lock::quota(&mut c, &q, widget.style, widget.size),
            (Some(q), Show::Quota) => match widget.style {
                Style::Tank => tank::quota(&mut c, &q, Place::Whole(widget.size), widget.look),
                Style::Poster => poster::quota(&mut c, &q, widget.size, widget.look),
            },
            (Some(q), Show::Usage) => {
                let u = Usage::of(first, widget.by, look)?;
                match widget.style {
                    _ if widget.size.is_lock_screen() => lock::usage(&mut c, q.unit_name, &u, widget.style, widget.size),
                    Style::Tank => tank::usage(&mut c, &q, &u, widget.size, widget.look),
                    Style::Poster => poster::usage(&mut c, &q, &u, widget.size, widget.look),
                }
            }
            (None, _) => nothing_yet(&mut c, first, widget),
        }
    }
    Some(c.finish(corner))
}

/// A PNG of the widget, `scale` pixels to the point, its corners as round as `corner` says.
pub fn png(widget: &Widget, lines: &[&Account], look: &Look, corner: f32, scale: f32) -> Option<Vec<u8>> {
    crate::png(&svg(widget, lines, look, corner)?, scale)
}

/// The widget on a phone's wallpaper, as a PNG with nothing see-through, for where there's
/// no phone around it. The Lock Screen's are shown larger than life.
pub fn preview(widget: &Widget, lines: &[&Account], look: &Look, scale: f32) -> Option<Vec<u8>> {
    let corner = if widget.size.is_android() || widget.size.is_lock_screen() { corner(widget.size) } else { CORNER };
    let inner = svg(widget, lines, look, corner)?;
    let (w, h) = widget.size.points();
    let zoom = if widget.size.is_lock_screen() { 1.8 } else { 1.0 };
    let (width, height) = (400.0, if h > 230.0 { 420.0 } else { 260.0 });
    let inner = inner.replacen(
        &format!(r#"width="{w}" height="{h}""#),
        &format!(r#"x="{}" y="{}" width="{}" height="{}""#, (width - w * zoom) / 2.0, (height - h * zoom) / 2.0, w * zoom, h * zoom),
        1,
    );
    let on_wall = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"><defs><linearGradient id="sky" x1="0" y1="0" x2="0.4" y2="1"><stop offset="0" stop-color="#6E7D9C"/><stop offset="1" stop-color="#363F5A"/></linearGradient></defs><rect width="{width}" height="{height}" fill="url(#sky)"/>{inner}</svg>"##
    );
    crate::png(&on_wall, scale)
}

/// The widget's own pixels, for the app to show: width, height, and red, green, blue and
/// alpha for each.
pub fn pixels(widget: &Widget, lines: &[&Account], look: &Look, corner: f32, scale: f32) -> Option<(u32, u32, Vec<u8>)> {
    let drawn = crate::draw(&svg(widget, lines, look, corner)?, scale)?;
    let (w, h) = (drawn.width(), drawn.height());
    Some((w, h, drawn.take_demultiplied()))
}

/// A line that hasn't been refreshed yet.
fn nothing_yet(c: &mut Pen, line: &Account, widget: &Widget) {
    note(c, Some(line), widget, pick(widget.lang, "Not refreshed yet", "لم يُحدّث بعد"));
}

/// A few words in place of figures.
fn note(c: &mut Pen, line: Option<&Account>, widget: &Widget, says: &str) {
    let (w, h) = (c.w, c.h);
    if widget.size.is_lock_screen() {
        c.text(w / 2.0, h / 2.0 + 4.0, says, text(11.0, 650, "#FFFFFF").middle().within(w));
        return;
    }
    let carrier = line.map_or(klue_core::Carrier::We, |l| l.carrier);
    // Several lines belong to no one carrier.
    let look = if line.is_some() { widget.look } else { neutral(widget.look) };
    let (ground, t) = tank::plain(look, carrier);
    c.rect(0.0, 0.0, w, h, 0.0, ground, 1.0);
    if let Some(line) = line {
        c.logo(14.0, 14.0, 20.0, line.carrier, None);
        c.text(41.0, 28.5, &line.display_name(), t.within(w - 55.0));
    }
    // On two lines where it's too long for one.
    let words: Vec<&str> = says.split(' ').collect();
    let whole = width(says, 12.5, 650) <= w - 28.0;
    let split = if whole { words.len() } else { words.len().div_ceil(2) };
    c.text(14.0, h - if whole { 16.0 } else { 33.0 }, &words[..split].join(" "), t.within(w - 28.0));
    if !whole {
        c.text(14.0, h - 16.0, &words[split..].join(" "), t.within(w - 28.0));
    }
}

fn neutral(look: Colours) -> Colours {
    match look {
        Colours::Carrier => Colours::Light,
        Colours::CarrierDark => Colours::Dark,
        look => look,
    }
}

/// A tank for each line: two or three in rows, more in two columns.
fn tanks(c: &mut Pen, lines: &[Account], widget: &Widget, look: &Look) {
    const GAP: f32 = 2.0;
    let (w, h) = (c.w, c.h);
    c.rect(0.0, 0.0, w, h, 0.0, palette::gap(widget.look), 1.0);
    let count = lines.len();
    let half = (w - GAP) / 2.0;
    let rows = if count <= 3 { 2 } else { count.div_ceil(2) };
    let tall = (h - GAP * (rows - 1) as f32) / rows as f32;
    for (i, line) in lines.iter().enumerate() {
        let (column, row, wide) = match (count, i) {
            (2, i) => (0, i, w),
            (3, 0) => (0, 0, w),
            (3, i) => (i - 1, 1, half),
            (n, i) if n % 2 == 1 && i == n - 1 => (0, i / 2, w),
            (_, i) => (i % 2, i / 2, half),
        };
        c.part(column as f32 * (half + GAP), row as f32 * (tall + GAP), wide, tall, |c| match Quota::of(line, look) {
            Some(q) => tank::quota(c, &q, Place::Cell, widget.look),
            None => nothing_yet(c, line, widget),
        });
    }
}

/// A band across for each line.
fn bands(c: &mut Pen, lines: &[Account], widget: &Widget, look: &Look) {
    let (w, h) = (c.w, c.h);
    let tall = h / lines.len() as f32;
    for (i, line) in lines.iter().enumerate() {
        c.part(0.0, i as f32 * tall, w, tall + 0.5, |c| match Quota::of(line, look) {
            Some(q) => poster::band(c, &q, widget.look),
            None => nothing_yet(c, line, widget),
        });
    }
    // Bands of one colour need something between them.
    let ink = palette::poster(lines[0].carrier, neutral(widget.look)).text;
    for i in 1..lines.len() {
        let y = i as f32 * tall;
        match widget.look {
            Colours::Light | Colours::Dark => c.line(15.0, y, w - 15.0, y, stroke(ink, 1.2, 0.3)),
            Colours::CarrierDark => c.line(0.0, y, w, y, stroke("#FFFFFF", 1.0, 0.16)),
            // Two lines on the same carrier.
            Colours::Carrier if lines[i].carrier == lines[i - 1].carrier => c.line(0.0, y, w, y, stroke("#FFFFFF", 1.0, 0.4)),
            Colours::Carrier => {}
        }
    }
}

/// Where the middle one of three columns starts, between `left` and `right`: at `at`, or as near
/// it as the other two leave.
fn middle(widths: [f32; 3], left: f32, right: f32, at: f32) -> f32 {
    at.min(right - widths[2] - widths[1] - 9.0).max(left + widths[0] + 9.0)
}

/// The largest of a few sizes at which three facts' values leave space between them.
fn facts_size(facts: &[(String, String)], room: f32, most: f32) -> f32 {
    let fits = |size: &f32| facts.iter().map(|f| stacked(f, *size)).sum::<f32>() + 22.0 <= room;
    [most, most - 1.0, most - 2.0].into_iter().find(fits).unwrap_or(11.0)
}

/// How wide a small label over a stronger value comes out.
fn stacked((name, value): &(String, String), size: f32) -> f32 {
    width(name, 11.0, 550).max(width(value, size, 750))
}

/// The labels under a usage graph `w` wide from `x`. `few` leaves some out, for narrow ones.
fn axis(c: &mut Pen, u: &Usage, x: f32, w: f32, y: f32, ink: &'static str, few: bool) {
    const SIZE: f32 = 11.0;
    let slot = w / u.slots as f32;
    let ticks: Vec<&figures::Tick> = match (u.columns(), few, u.ticks.len()) {
        (false, true, 4) => vec![&u.ticks[0], &u.ticks[2]],
        (false, true, 3) => vec![&u.ticks[0], &u.ticks[2]],
        _ => u.ticks.iter().collect(),
    };
    let now = u.values.len() - 1;
    let widest = ticks.iter().map(|t| width(&t.text, SIZE, 750)).fold(0.0, f32::max);
    if u.columns() {
        let tight = widest > slot - 2.0;
        for tick in &ticks {
            let says = if tight { &tick.tight } else { &tick.text };
            // Words with no short form: every other one, the last kept.
            if width(says, SIZE, 750) > slot - 1.0 && (now - tick.at) % 2 == 1 {
                continue;
            }
            let t = if tick.at == now { text(SIZE, 750, ink) } else { text(SIZE, 550, ink).faint(0.9) };
            c.text(x + slot * (tick.at as f32 + 0.5), y, says, t.middle());
        }
        return;
    }
    // Along a stretch of time: the ends stay in, and one that would touch another is left out.
    let mut taken: Vec<(f32, f32)> = Vec::new();
    let mut place = |c: &mut Pen, tick: &figures::Tick| {
        let wide = width(&tick.text, SIZE, 600);
        let hours = u.slots == 24 && u.ticks.len() == 4;
        let at = x + slot * (tick.at as f32 + if hours { 0.0 } else { 0.5 });
        let (at, align, from) = if at - wide / 2.0 < x {
            (x, Align::Start, x)
        } else if at + wide / 2.0 > x + w {
            (x + w, Align::End, x + w - wide)
        } else {
            (at, Align::Middle, at - wide / 2.0)
        };
        if taken.iter().any(|(a, b)| from < b + 7.0 && from + wide > a - 7.0) {
            return;
        }
        taken.push((from, from + wide));
        let strong = !hours && tick.at == now && tick.at != 0;
        let t = if strong { text(SIZE, 750, ink) } else { text(SIZE, 550, ink).faint(0.9) };
        c.text(at, y, &tick.text, t.align(align));
    };
    // The first and last before those between them.
    let last = ticks.len() - 1;
    for i in [0, last].into_iter().chain(1..last) {
        if i <= last && (i != last || last > 0 || i == 0) {
            place(c, ticks[i]);
        }
    }
}

#[cfg(test)]
mod tests;
