//! Poster: one big number on the look's own ground, a bar split into the package, add-ons and
//! gifts, and the money underneath. Usage is a row of bars.

use klue_core::widget::{Colours, Size};

use super::{
    axis,
    figures::{Mark, Quota, Row, Usage},
    palette::{self, Poster},
    pen::{Pen, fitting, stroke, text, width},
};
use crate::svg::Align;

/// The big number, up to `wide` by `tall`: its decimal is small, at the top. Says how wide it
/// came out.
pub(super) fn number(c: &mut Pen, s: &str, x: f32, y: f32, wide: f32, tall: f32, colour: &'static str) -> f32 {
    let (whole, decimal) = s.split_once('.').map_or((s, String::new()), |(w, d)| (w, format!(".{d}")));
    let whole = whole.replace(',', "");
    let letters = whole.chars().count() as f32;
    let small = |z: f32| if decimal.is_empty() { 0.0 } else { width(&decimal, z * 0.36, 800) };
    let measure = |z: f32| width(&whole, z, 800) - z * 0.03 * letters - z * 0.05 + if decimal.is_empty() { 0.0 } else { small(z) + z * 0.03 };
    let mut z = tall / 0.70;
    let full = measure(z);
    if full > wide {
        z = (z * wide / full * 2.0).floor() / 2.0;
    }
    let spacing = -z * 0.03;
    let body = width(&whole, z, 800) + spacing * letters;
    let rest = small(z);
    // Figures read left to right in Arabic too, the decimal after them.
    let rtl = std::mem::replace(&mut c.rtl, false);
    let start = if rtl { c.w - x - body - rest - z * 0.02 } else { x - z * 0.05 };
    c.text(start, y, &whole, text(z, 800, colour).spaced(spacing));
    if !decimal.is_empty() {
        c.text(start + body + z * 0.03, y - z * 0.7 + z * 0.36 * 0.7, &decimal, text(z * 0.36, 800, colour));
    }
    c.rtl = rtl;
    measure(z)
}

/// A bar as long as the total, with each part's share of what's left.
pub(super) fn split_bar(c: &mut Pen, shares: &[f32], (x, y, w, h): (f32, f32, f32, f32), track: &str, parts: &[(&'static str, f32)]) {
    c.rect(x, y, w, h, h / 2.0, track, 0.2);
    let last = shares.iter().rposition(|s| *s > 0.0);
    let mut at = x;
    c.clip_box(x, y, w, h, h / 2.0);
    for (i, share) in shares.iter().enumerate().filter(|(_, s)| **s > 0.0) {
        let wide = (w * share).max(3.0);
        let (colour, opacity) = parts[i.min(parts.len() - 1)];
        c.rect(at, y, wide - if Some(i) == last { 0.0 } else { 1.5 }, h, 0.0, colour, opacity);
        at += wide;
    }
    c.close();
}

/// What's written on a poster.
struct Face<'a> {
    q: &'a Quota,
    p: Poster,
    look: Colours,
}

impl Face<'_> {
    fn logo(&self, c: &mut Pen, x: f32, y: f32, z: f32) {
        logo(c, self.q.carrier, self.look, x, y, z);
    }

    fn sign(&self, c: &mut Pen, x: f32, y: f32, z: f32) {
        match self.q.mark {
            Some(Mark::Warning) => c.warning(x, y, z, self.p.text, self.p.ground),
            Some(Mark::Old) => c.clock(x, y + 0.5, z, self.p.text),
            None => {}
        }
    }

    fn bar(&self, c: &mut Pen, x: f32, y: f32, w: f32, h: f32) {
        split_bar(c, &self.q.shares, (x, y, w, h), self.p.text, &self.p.parts);
    }

    fn swatch(&self, c: &mut Pen, x: f32, y: f32, shade: usize) {
        let (colour, opacity) = self.p.parts[shade.min(self.p.parts.len() - 1)];
        c.dot(x + 3.5, y - 4.0, 3.6, colour, opacity, None);
    }

    fn foot(&self, c: &mut Pen, x: f32, y: f32, max: f32, size: f32, align: Align, says: &str) {
        let sign = if self.q.mark.is_some() { 15.0 } else { 0.0 };
        let x = if align == Align::End { x - width(says, size, 650).min(max - sign) - sign } else { x };
        self.sign(c, x, y, 11.0);
        c.text(x + sign, y, says, text(size, 650, self.p.text).within(max - sign));
    }

    /// Rows with lines between them: the parts, the line's other bundles, then the money.
    fn table(&self, c: &mut Pen, (x, y, w, gap): (f32, f32, f32, f32), size: f32, of: bool, rows: &[(Row, Kind)]) {
        let tx = self.p.text;
        for (i, (row, kind)) in rows.iter().enumerate() {
            let y = y + i as f32 * gap;
            let money = *kind == Kind::Money;
            if i > 0 {
                c.line(x, y - gap * 0.65, x + w, y - gap * 0.65, stroke(tx, if money { 1.4 } else { 1.0 }, if money { 0.7 } else { 0.24 }));
            }
            let mut at = x;
            if *kind == Kind::Part {
                self.swatch(c, x, y + 0.3, row.shade);
                at += 12.0;
            }
            let mut wide = 0.0;
            if let Some(of) = self.q.of_total(row).filter(|_| of) {
                wide = c.text(x + w, y, &of, text(size - 0.3, 500, tx).end().faint(0.8)) + if c.rtl { 8.0 } else { 4.0 };
            }
            wide += c.text(x + w - wide, y, &row.left, text(size + if money { 1.5 } else { 0.5 }, 750, tx).end());
            let name = if w < 115.0 { row.name.trim_end_matches(" GB") } else { &row.name };
            c.text(at, y, name, text(size, 550, tx).faint(0.9).within(w - wide - (at - x) - 6.0));
        }
    }

    fn chips(&self, c: &mut Pen, x: f32, y: f32, room: f32, size: f32, apart: f32, plus: bool) -> f32 {
        if self.q.ended {
            return x + c.text(x, y, &self.q.foot, text(size, 650, self.p.text).within(room));
        }
        let (amounts, size) = self.q.amounts(room, size, apart, plus);
        let mut at = x;
        for (shade, says) in amounts {
            self.swatch(c, at, y, shade);
            at += 10.5 + c.text(at + 10.5, y, &says, text(size, 650, self.p.text)) + apart;
        }
        at
    }

    fn days(&self, c: &mut Pen, right: f32, y: f32, room: f32) {
        let wide = c.text(right, y, &self.q.days_short, text(11.5, 600, self.p.text).end().faint(0.92));
        if wide + 18.0 < room && !self.q.stopped {
            self.sign(c, right - wide - 15.0, y, 11.0);
        }
    }

    /// The money where it stands alone, or what stops the internet instead. Returns its width.
    fn alone(&self, c: &mut Pen, x: f32, y: f32, max: f32, size: f32) -> f32 {
        if self.q.stopped {
            // Smaller before it's cut short.
            let size = [size, 12.0, 11.0, 10.5].into_iter().find(|s| *s <= size && width(&self.q.foot, *s, 650) <= max - 15.0).unwrap_or(10.5);
            self.foot(c, x, y, max, size, Align::Start, &self.q.foot);
            return max;
        }
        c.text(x, y, &self.q.money_alone, text(size, 750, self.p.text).within(max))
    }

    /// The money and the days to the renewal, or what stops the internet instead.
    fn last_row(&self, c: &mut Pen, x: f32, right: f32, y: f32) {
        let room = right - x;
        if self.q.stopped {
            self.alone(c, x, y, room, 12.0);
            return;
        }
        let (says, size, days) = self.q.money_and_days(room);
        let wide = c.text(x, y, says, text(size, 750, self.p.text).within(room));
        if days {
            self.days(c, right, y, room - 4.0 - wide);
        }
    }

    fn money(&self) -> Option<(Row, Kind)> {
        let q = self.q;
        q.money.clone().map(|m| (Row { name: q.money_label.into(), left: m, total: None, shade: 0 }, Kind::Money))
    }
}

/// What a row of a table is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Part,
    Other,
    Money,
    Plain,
}

fn parts(rows: Vec<Row>) -> Vec<(Row, Kind)> {
    rows.into_iter().map(|r| (r, Kind::Part)).collect()
}

/// On the carrier's own colour its logo needs no tile.
fn logo(c: &mut Pen, carrier: klue_core::Carrier, look: Colours, x: f32, y: f32, z: f32) {
    if look == Colours::Carrier { c.plain_logo(x, y, z, carrier) } else { c.logo(x, y, z, carrier, None) }
}

/// What's left on a line.
pub(super) fn quota(c: &mut Pen, q: &Quota, size: Size, look: Colours) {
    let f = Face { q, p: palette::poster(q.carrier, look), look };
    let (w, h, tx, big) = (c.w, c.h, f.p.text, f.p.number);
    c.rect(0.0, 0.0, w, h, 0.0, f.p.ground, 1.0);
    let of = |size: f32| text(size, 600, tx).faint(0.92);
    match size {
        Size::Small => {
            c.text(14.0, 27.5, &q.name, text(12.5, 650, tx).within(100.0));
            f.logo(c, 124.0, 13.0, 20.0);
            number(c, &q.left, 14.0, 92.0, 130.0, 52.0, big);
            f.bar(c, 14.0, 102.0, 130.0, 6.0);
            f.chips(c, 14.0, 124.0, 130.0, 11.5, 8.0, true);
            f.last_row(c, 14.0, 144.0, 145.0);
        }
        Size::W2x2 => {
            c.text(13.0, 28.0, &q.name, text(12.5, 650, tx).within(78.0));
            f.logo(c, 97.0, 13.0, 20.0);
            number(c, &q.left, 13.0, 92.0, 104.0, 54.0, big);
            c.text(13.0, 110.0, fitting(&[&q.of, &q.of_short], 11.5, 600, 104.0), of(11.5).within(104.0));
            f.bar(c, 13.0, 119.0, 104.0, 6.0);
            f.table(c, (13.0, 145.0, 104.0, 17.5), 11.0, false, &parts(q.rows(3)));
            f.last_row(c, 13.0, 117.0, 206.0);
        }
        Size::W4x2 => {
            c.text(15.0, 29.0, &q.name, text(13.0, 650, tx).within(190.0));
            f.logo(c, 239.0, 14.0, 22.0);
            number(c, &q.left, 15.0, 96.0, 190.0, 54.0, big);
            let wide = c.text(15.0, 115.0, &q.of, of(12.0));
            f.foot(c, 261.0, 115.0, (238.0 - wide).min(130.0), 12.0, Align::End, &q.foot);
            f.bar(c, 15.0, 125.0, 246.0, 7.0);
            let mut rows = parts(q.rows(3));
            let gap = (55.0 / rows.len() as f32).min(23.0);
            rows.extend(f.money());
            f.table(c, (15.0, 206.0 - gap * (rows.len() - 1) as f32, 246.0, gap), 12.0, true, &rows);
        }
        Size::W4x1 => {
            c.text(13.0, 26.0, &q.name, text(12.0, 650, tx).within(112.0));
            number(c, &q.left, 13.0, 70.0, 112.0, 36.0, big);
            f.bar(c, 13.0, 79.0, 112.0, 5.0);
            c.text(13.0, 95.5, fitting(&[&q.of, &q.of_short], 11.0, 600, 112.0), of(11.0).within(112.0));
            let wide = f.alone(c, 144.0, 26.0, 96.0, 13.0);
            if wide < 80.0 && !q.stopped {
                f.sign(c, 149.0 + wide, 26.0, 11.0);
            }
            f.logo(c, 245.0, 12.0, 18.0);
            let rows = parts(q.rows(3));
            let gap = [0.0, 24.0, 22.0, 19.0][rows.len().min(3)];
            f.table(c, (144.0, 91.0 - gap * (rows.len() - 1) as f32, 119.0, gap), 11.5, false, &rows);
        }
        Size::Large | Size::W4x3 => {
            let iphone = size == Size::Large;
            let side = if iphone { 17.0 } else { 15.0 };
            let wide = w - 2.0 * side;
            c.text(side, 34.0, &q.name, text(14.5, 650, tx).within(wide - 40.0));
            f.logo(c, w - side - 26.0, 16.0, 26.0);
            let (rows, others) = q.all_rows();
            let mut rows = parts(rows);
            rows.extend(others.into_iter().map(|r| (r, Kind::Other)));
            rows.extend(f.money());
            rows.extend(q.needs.clone().map(|(name, left)| (Row { name, left, total: None, shade: 0 }, Kind::Plain)));
            rows.extend(q.fee_rows(rows.len()).into_iter().map(|r| (r, Kind::Plain)));
            let count = rows.len();
            let gap = if count < 6 {
                24.0
            } else if count < 8 {
                21.0
            } else {
                18.5
            };
            let table = h - 18.0 - gap * (count - 1) as f32;
            let tall = (table - 110.0).min(118.0);
            let y = 50.0 + tall;
            number(c, &q.left, side, y, wide, tall, big);
            let left = c.text(side, y + 22.0, &q.of, of(13.0));
            f.foot(c, w - side, y + 22.0, (wide - left - 10.0).min(150.0), 13.0, Align::End, if q.mark.is_some() { &q.foot } else { &q.renews });
            f.bar(c, side, y + 33.0, wide, 8.0);
            f.table(c, (side, table, wide, gap), if count < 8 { 12.5 } else { 12.0 }, true, &rows);
        }
        _ => {
            c.text(15.0, 28.0, &q.name, text(12.5, 650, tx).within(140.0));
            number(c, &q.left, 15.0, 98.0, 144.0, 58.0, big);
            f.bar(c, 15.0, 109.0, 144.0, 6.0);
            c.text(15.0, 130.0, &q.of, of(12.0).within(144.0));
            f.foot(c, 15.0, 146.0, 144.0, 11.5, Align::Start, &q.foot);
            f.logo(c, 303.0, 13.0, 20.0);
            let mut rows = parts(q.rows(4));
            let gap = [30.0, 30.0, 30.0, 28.0, 24.0][rows.len().min(4)];
            rows.extend(f.money());
            f.table(c, (186.0, 146.0 - gap * (rows.len() - 1) as f32, 137.0, gap), 12.0, false, &rows);
        }
    }
}

/// One line among several: a band, its number at the start, what makes it up at the end.
pub(super) fn band(c: &mut Pen, q: &Quota, look: Colours) {
    let f = Face { q, p: palette::poster(q.carrier, look), look };
    let (w, h, tx) = (c.w, c.h, f.p.text);
    c.rect(0.0, 0.0, w, h, 0.0, f.p.ground, 1.0);
    let side = 15.0;
    let half = w * 0.5;
    let right = w - side;
    // What the name has, and what it leaves when the days go beside it.
    let room = half - side - 12.0;
    let days = if q.days_short.is_empty() { 0.0 } else { width(&q.days_short, 11.5, 600) + 7.0 };
    if h < 75.0 {
        let wide = number(c, &q.left, side, 49.0, 104.0, 23.0, f.p.number);
        c.text(side + wide + 4.0, 49.0, q.unit_name, text(11.0, 650, tx).faint(0.92));
        f.alone(c, half, 19.0, right - half - 22.0, 12.0);
        f.logo(c, right - 16.0, 7.0, 16.0);
        f.bar(c, half, 27.5, right - half, 5.0);
        let end = f.chips(c, half, 49.0, right - half, 11.0, 5.5, false) - 5.5;
        let after = end + days <= right;
        let name = c.text(side, 18.0, &q.name, text(11.5, 650, tx).within(if after { room } else { room - days }));
        if after {
            f.days(c, right, 49.0, right - end);
        } else {
            f.days(c, half - 12.0, 18.0, room - 12.0 - name);
        }
        return;
    }
    let big = h > 95.0;
    let tall = if big {
        48.0
    } else if h > 84.0 {
        33.0
    } else {
        24.0
    };
    let y = h - if big { 30.0 } else { 25.0 };
    number(c, &q.left, side, y, f32::min(128.0, half - side - 12.0), f32::min(tall, y - if big { 32.0 } else { 27.0 }), f.p.number);
    let low = h - if big { 12.0 } else { 9.0 };
    c.text(side, low, &q.of, text(11.0, 600, tx).faint(0.92).within(half - side - 8.0));
    f.logo(c, right - 18.0, 11.0, 18.0);
    f.alone(c, half, if big { 25.0 } else { 24.0 }, right - half - 24.0, 13.0);
    f.bar(c, half, h * 0.5 + if big { 2.0 } else { 1.0 }, right - half, 6.0);
    let y = h - if big { 14.0 } else { 11.0 };
    let narrow = w < 300.0;
    let end = f.chips(c, half, y, right - half - if narrow { 0.0 } else { days }, 11.0, 7.0, false);
    // On a narrow phone widget the days stay by the name, out of the amounts' way. A long name
    // keeps its row where the amounts leave them room.
    let beside = narrow && (width(&q.name, 11.0, 650) + days <= room || end - 7.0 + days > right);
    let name = text(12.5, 650, tx).within(if beside { room - days } else { room.min(130.0) });
    let top = if big { 25.0 } else { 21.0 };
    let wide = c.text(side, top, &q.name, name);
    if beside {
        f.days(c, half - 12.0, top, room - 12.0 - wide);
    } else {
        f.days(c, right, y, right - end + 6.0);
    }
}

/// The bars of a usage graph. Behind each is the day or hour before's, or the cycle's quota.
pub(super) fn bars(c: &mut Pen, u: &Usage, x: f32, mut y: f32, w: f32, mut h: f32, p: &Poster, labelled: bool) {
    let slot = w / u.slots as f32;
    let bar = f32::min(24.0, slot * if u.slots < 10 { 0.72 } else { 0.68 });
    let roomy = u.values.iter().map(|v| width(&u.figure(*v), 11.0, 550)).fold(0.0, f32::max) < slot - 2.0;
    if labelled {
        y += 14.0;
        h -= 14.0;
    }
    let tall = |v: f64| h * (v / u.top) as f32;
    let round = f32::min(3.0, bar / 3.0);
    for i in 0..u.slots {
        let x = x + slot * i as f32 + (slot - bar) / 2.0;
        if let Some(before) = u.before.as_ref().and_then(|b| b.get(i)) {
            let t = tall(*before).max(1.5);
            c.rect(x, y + h - t, bar, t, round.min(t / 2.0), p.text, 0.24);
        }
        let Some(v) = u.values.get(i) else { continue };
        let now = i == u.values.len() - 1;
        let quota = u.quotas.as_ref().and_then(|q| q[i]).map_or(0.0, tall);
        if quota > 0.0 {
            c.rect(x, y + h - quota, bar, quota, round, p.text, 0.2);
        }
        let t = tall(*v).max(1.5);
        let strong = now || !u.columns();
        c.rect(x, y + h - t, bar, t, round.min(t / 2.0), if now { p.now } else if strong { p.number } else { p.text }, if strong { 1.0 } else { 0.5 });
        if labelled && (roomy || now || i == u.busiest) {
            let kind = if now { text(11.0, 750, p.text) } else { text(11.0, 550, p.text).faint(0.85) };
            c.text(x + bar / 2.0, y + h - t.max(quota) - 5.0, &u.figure(*v), kind.middle());
        }
    }
}

/// What was used.
pub(super) fn usage(c: &mut Pen, line: &Quota, u: &Usage, size: Size, look: Colours) {
    let p = palette::poster(line.carrier, look);
    let (w, h, tx, big) = (c.w, c.h, p.text, p.number);
    c.rect(0.0, 0.0, w, h, 0.0, p.ground, 1.0);
    let columns = u.columns();
    let label = |c: &mut Pen, x: f32, y: f32, size: f32, max: f32| c.text(x, y, fitting(&[&u.label, &u.brief], size, 650, max), text(size, 650, tx).within(max));
    match size {
        Size::Small => {
            c.text(14.0, 27.5, &line.name, text(12.5, 650, tx).within(100.0));
            logo(c, line.carrier, look, 124.0, 13.0, 20.0);
            number(c, &u.used, 14.0, 82.0, 130.0, 44.0, big);
            label(c, 14.0, 100.0, 12.0, 130.0);
            bars(c, u, 14.0, 109.0, 130.0, if columns { 22.0 } else { 35.0 }, &p, false);
            if columns {
                axis(c, u, 14.0, 130.0, 147.0, tx, false);
            }
        }
        Size::W2x2 => {
            c.text(13.0, 28.0, &line.name, text(12.5, 650, tx).within(78.0));
            logo(c, line.carrier, look, 97.0, 13.0, 20.0);
            number(c, &u.used, 13.0, 90.0, 104.0, 50.0, big);
            label(c, 13.0, 108.0, 11.5, 104.0);
            c.text(13.0, 124.0, &u.short, text(11.5, 550, tx).faint(0.88).within(104.0));
            bars(c, u, 13.0, 136.0, 104.0, 53.0, &p, false);
            axis(c, u, 13.0, 104.0, 206.0, tx, true);
        }
        Size::W4x2 => {
            c.text(15.0, 29.0, &line.name, text(13.0, 650, tx).within(190.0));
            logo(c, line.carrier, look, 239.0, 14.0, 22.0);
            number(c, &u.used, 15.0, 94.0, 190.0, 52.0, big);
            let wide = label(c, 15.0, 114.0, 12.5, 160.0);
            c.text(261.0, 114.0, &u.short, text(12.0, 550, tx).end().faint(0.9).within(236.0 - wide));
            bars(c, u, 15.0, 126.0, 246.0, 64.0, &p, columns);
            axis(c, u, 15.0, 246.0, 206.0, tx, false);
        }
        Size::W4x1 => {
            c.text(13.0, 26.0, &line.name, text(12.0, 650, tx).within(112.0));
            number(c, &u.used, 13.0, 70.0, 108.0, 36.0, big);
            label(c, 13.0, 90.0, 11.0, 114.0);
            logo(c, line.carrier, look, 245.0, 12.0, 18.0);
            bars(c, u, 140.0, 37.0, 123.0, 39.0, &p, false);
            axis(c, u, 140.0, 123.0, 90.0, tx, true);
        }
        Size::Large | Size::W4x3 => {
            let iphone = size == Size::Large;
            let side = if iphone { 17.0 } else { 15.0 };
            let wide = w - 2.0 * side;
            let (y, tall) = if iphone { (142.0, 92.0) } else { (132.0, 82.0) };
            c.text(side, 34.0, &line.name, text(14.5, 650, tx).within(wide - 40.0));
            logo(c, line.carrier, look, w - side - 26.0, 16.0, 26.0);
            number(c, &u.used, side, y, wide, tall, big);
            let left = c.text(side, y + 22.0, &u.label, text(13.0, 650, tx).within(wide - 60.0));
            c.text(w - side, y + 22.0, &u.short, text(12.5, 550, tx).end().faint(0.92).within((wide - left - 10.0).max(50.0)));
            let under = h - 88.0;
            bars(c, u, side, y + 34.0, wide, under - 14.0 - y - 34.0, &p, columns);
            axis(c, u, side, wide, under, tx, false);
            for (i, (name, value)) in u.facts.iter().enumerate() {
                let y = h - 59.0 + i as f32 * 21.0;
                c.line(side, y - 14.5, w - side, y - 14.5, stroke(tx, 1.0, 0.26));
                let at = c.text(side, y, name, text(12.0, 550, tx).faint(0.9));
                c.text(w - side, y, value, text(12.5, 750, tx).end());
                // Which bars these are.
                if u.before.is_some() && i == u.fact_before() {
                    c.rect(side + at + 7.0, y - 8.5, 9.0, 9.0, 2.0, tx, 0.3);
                }
            }
        }
        _ => {
            c.text(15.0, 28.0, &line.name, text(12.5, 650, tx).within(140.0));
            number(c, &u.used, 15.0, 98.0, 140.0, 58.0, big);
            label(c, 15.0, 119.0, 12.5, 142.0);
            c.text(15.0, 145.0, &u.short, text(11.5, 550, tx).faint(0.9).within(146.0));
            logo(c, line.carrier, look, 303.0, 13.0, 20.0);
            bars(c, u, 178.0, 42.0, 145.0, 86.0, &p, columns);
            axis(c, u, 178.0, 145.0, 145.0, tx, false);
        }
    }
}
