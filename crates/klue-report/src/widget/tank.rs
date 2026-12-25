//! Tank: the widget is a tank filled up to what's left. The package is at the bottom, with
//! each add-on or gift as a layer on it. Text is drawn twice, clipped at the waterline, so
//! it reads both in the air and in the liquid.

use klue_core::widget::{Colours, Size};

use super::{
    axis, facts_size,
    figures::{Mark, Quota, Row, Usage},
    palette,
    pen::{Pen, Stroke, Type, above, below, fit_figure, fitting, stroke, text, waves, width},
    middle, stacked,
};
use crate::svg::Align;

/// Where a tank goes: a widget of its own, or one of several in a large one.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Place {
    Whole(Size),
    Cell,
}

/// Baselines from the bottom up: a row the waterline would cut goes above it. Also where the
/// next row would be.
fn flow(mut b: f32, rows: &[(f32, f32)], level: f32, pad: f32) -> (Vec<f32>, f32) {
    let mut out = Vec::with_capacity(rows.len());
    for (size, pitch) in rows {
        let (up, down) = (size * 0.76, size * 0.24);
        if b - up < level + pad && b + down > level - pad {
            b = level - pad - down;
        }
        out.push(b);
        b -= pitch;
    }
    (out, b)
}

/// The text of a tank in one of its two inks.
struct Face<'a> {
    q: &'a Quota,
    layers: &'static [&'static str],
    /// The waterline.
    level: f32,
    ink: &'static str,
    /// What the ink is on, for marks with holes.
    ground: &'static str,
    /// Around logos and dots in the liquid.
    ring: Option<&'static str>,
    w: f32,
    h: f32,
}

impl Face<'_> {
    fn shade(&self, i: usize) -> &'static str {
        self.layers[i.min(self.layers.len() - 1)]
    }

    fn head(&self, c: &mut Pen, x: f32, y: f32, z: f32, size: f32, max: f32) {
        c.logo(x, y, z, self.q.carrier, self.ring);
        c.text(x + z + 7.0, y + z / 2.0 + size * 0.35, &self.q.name, text(size, 650, self.ink).within(max));
    }

    fn sign(&self, c: &mut Pen, x: f32, y: f32, z: f32) {
        match self.q.mark {
            Some(Mark::Warning) => c.warning(x, y, z, self.ink, self.ground),
            Some(Mark::Old) => c.clock(x, y + 0.5, z, self.ink),
            None => {}
        }
    }

    fn swatch(&self, c: &mut Pen, x: f32, y: f32, shade: usize) {
        c.dot(x + 3.5, y - 4.0, 3.6, self.shade(shade), 1.0, self.ring.map(|r| (r, 1.1)));
    }

    /// The balance under its label, moved below the waterline if it would be cut.
    fn money(&self, c: &mut Pen, right: f32, mut y: f32, size: f32) -> f32 {
        let Some(money) = &self.q.money else { return y - 9.0 };
        if self.level + 7.0 > y - 9.0 && self.level - 7.0 < y + 20.0 {
            y = self.level + 17.0;
        }
        c.text(right, y, self.q.money_label, text(11.0, 550, self.ink).end().faint(0.82));
        c.text(right, y + size + 2.0, money, text(size, 750, self.ink).end());
        y + size + 6.0
    }

    /// A part: its colour, its name, and what's left of it.
    fn part(&self, c: &mut Pen, x: f32, right: f32, y: f32, row: &Row, size: f32, of: bool) {
        self.swatch(c, x, y, row.shade);
        self.row(c, x, right, y, row, size, of);
    }

    fn row(&self, c: &mut Pen, x: f32, right: f32, y: f32, row: &Row, size: f32, of: bool) {
        let mut wide = 0.0;
        if let Some(of) = self.q.of_total(row).filter(|_| of) {
            wide = c.text(right, y, &of, text(size - 0.3, 500, self.ink).end().faint(0.8)) + if c.rtl { 8.0 } else { 4.0 };
        }
        wide += c.text(right - wide, y, &row.left, text(size + 0.5, 750, self.ink).end());
        let name = if right - x < 115.0 { row.name.trim_end_matches(" GB") } else { &row.name };
        c.text(x + 12.0, y, name, text(size, 550, self.ink).faint(0.92).within(right - x - 18.0 - wide));
    }

    /// The parts' amounts in a row, or what's wrong when there's nothing left.
    fn chips(&self, c: &mut Pen, x: f32, right: f32, y: f32) {
        if self.q.ended {
            c.text(x, y, &self.q.foot, text(11.5, 650, self.ink).within(right - x));
            return;
        }
        let (amounts, size) = self.q.amounts(right - x, 11.5, 8.0, true);
        let mut at = x;
        for (shade, says) in amounts {
            self.swatch(c, at, y, shade);
            at += 18.5 + c.text(at + 10.5, y, &says, text(size, 650, self.ink));
        }
    }

    /// The renewal, or what's wrong with a sign.
    fn foot(&self, c: &mut Pen, x: f32, y: f32, max: f32) {
        let sign = if self.q.mark.is_some() { 15.0 } else { 0.0 };
        self.sign(c, x, y, 11.0);
        c.text(x + sign, y, &self.q.foot, text(12.0, 650, self.ink).within(max - sign));
    }

    /// The number, as large as there's room for between `top` and the baseline.
    fn hero(&self, c: &mut Pen, x: f32, mut b: f32, top: f32, most: f32, max: f32) {
        let size = fit_figure(&self.q.left, max, most).min((b - top) / 0.74);
        // A comma hangs below.
        if self.q.left.contains(',') {
            b -= size * 0.07;
        }
        c.text(x - 1.0, b, &self.q.left, text(size, 800, self.ink).spaced(-size * 0.025));
    }

    /// "GB left of 175", or as much of it as fits.
    fn of(&self, c: &mut Pen, x: f32, y: f32, size: f32, max: f32) {
        c.text(x, y, fitting(&[&self.q.of, &self.q.of_short], size, 600, max), text(size, 600, self.ink).faint(0.9).within(max));
    }

    /// The header's height, below the waterline if it would be cut.
    fn head_y(&self, y: f32, z: f32) -> f32 {
        if y - 4.0 < self.level && self.level < y + z - 2.0 { self.level + 8.0 } else { y }
    }

    /// The days to the renewal at the end of a row, with the sign before them.
    fn days(&self, c: &mut Pen, right: f32, y: f32, room: f32) {
        let wide = c.text(right, y, &self.q.days_short, text(11.5, 600, self.ink).end().faint(0.9));
        if wide + 18.0 < room {
            self.sign(c, right - wide - 15.0, y, 11.0);
        }
    }

    /// The money and the days to the renewal, or what stops the internet instead.
    fn last_row(&self, c: &mut Pen, x: f32, right: f32, y: f32) {
        if self.q.stopped {
            return self.foot(c, x, y, right - x);
        }
        let (says, size, days) = self.q.money_and_days(right - x);
        let wide = c.text(x, y, says, text(size, 750, self.ink).within(right - x));
        if days {
            self.days(c, right, y, right - x - 4.0 - wide);
        }
    }

    fn draw(&self, c: &mut Pen, place: Place) {
        let (w, h, q, tx, level) = (self.w, self.h, self.q, self.ink, self.level);
        match place {
            Place::Whole(Size::Small) => {
                let top = self.head_y(14.0, 20.0);
                self.head(c, 14.0, top, 20.0, 12.5, w - 55.0);
                let (ys, rest) = flow(h - 14.0, &[(12.0, 19.0), (11.5, 18.0), (12.0, 16.0)], level, 6.5);
                self.last_row(c, 14.0, w - 14.0, ys[0]);
                self.chips(c, 14.0, w - 14.0, ys[1]);
                self.of(c, 14.0, ys[2], 12.0, w - 28.0);
                self.hero(c, 14.0, rest, top + 26.0, 48.0, w - 28.0);
            }
            Place::Whole(Size::W2x2) => {
                let top = self.head_y(14.0, 20.0);
                self.head(c, 13.0, top, 20.0, 12.5, w - 53.0);
                let rows = q.rows(3);
                let mut lines = vec![(12.0, 20.0)];
                lines.extend(rows.iter().map(|_| (11.5, 18.0)));
                lines.push((12.0, 17.0));
                let (ys, rest) = flow(h - 15.0, &lines, level, 6.5);
                self.last_row(c, 13.0, w - 13.0, ys[0]);
                for (row, y) in rows.iter().rev().zip(&ys[1..]) {
                    self.part(c, 13.0, w - 13.0, *y, row, 11.0, false);
                }
                self.of(c, 13.0, ys[ys.len() - 1], 11.5, w - 26.0);
                self.hero(c, 13.0, rest, top + 28.0, 46.0, w - 26.0);
            }
            Place::Whole(Size::W4x2) => {
                let top = self.head_y(14.0, 20.0);
                self.head(c, 14.0, top, 20.0, 12.5, 120.0);
                self.money(c, w - 15.0, 24.0, 15.0);
                let rows = q.rows(4);
                let mut lines: Vec<(f32, f32)> = rows.iter().map(|_| (11.5, 19.0)).collect();
                lines.push((12.0, 18.0));
                let (ys, rest) = flow(h - 16.0, &lines, level, 6.5);
                for (row, y) in rows.iter().rev().zip(&ys) {
                    self.part(c, 15.0, w - 15.0, *y, row, 11.5, true);
                }
                let y = ys[ys.len() - 1];
                c.text(15.0, y, &q.of, text(12.0, 600, tx).faint(0.9));
                let wide = c.text(w - 15.0, y, &q.foot, text(12.0, 650, tx).end());
                self.sign(c, w - 32.0 - wide, y, 11.0);
                self.hero(c, 15.0, rest, top + 34.0, 66.0, 190.0);
            }
            Place::Whole(Size::W4x1) => {
                let top = self.head_y(12.0, 18.0);
                self.head(c, 12.0, top, 18.0, 12.0, 88.0);
                let (ys, rest) = flow(h - 13.0, &[(11.5, 16.0)], level, 4.5);
                self.of(c, 13.0, ys[0], 11.5, 122.0);
                self.hero(c, 13.0, rest, top + 20.0, 42.0, 116.0);
                let rows = q.rows(3);
                let mut lines: Vec<(f32, f32)> = rows.iter().map(|_| (11.5, 17.0)).collect();
                lines.push((13.0, 17.0));
                let (ys, _) = flow(h - 13.0, &lines, level, 4.2);
                for (row, y) in rows.iter().rev().zip(&ys) {
                    self.part(c, 150.0, w - 15.0, *y, row, 11.0, false);
                }
                let y = if rows.len() < 3 || ys[ys.len() - 2] > top + 26.0 { top + 13.4 } else { ys[ys.len() - 1].min(26.0) };
                let wide = c.text(w - 15.0, y, q.alone(), text(13.0, 750, tx).end().within(126.0));
                self.sign(c, w - 32.0 - wide, y, 11.0);
            }
            Place::Whole(Size::Large | Size::W4x3) => self.large(c, place == Place::Whole(Size::Large)),
            Place::Whole(_) => {
                let top = self.head_y(14.0, 20.0);
                self.head(c, 14.0, top, 20.0, 12.5, 150.0);
                let (ys, rest) = flow(h - 14.0, &[(12.0, 20.0), (12.0, 17.0)], level, 6.5);
                self.foot(c, 15.0, ys[0], 150.0);
                self.of(c, 15.0, ys[1], 12.0, 158.0);
                self.hero(c, 15.0, rest, top + 26.0, 60.0, 152.0);
                let under = self.money(c, w - 16.0, 24.0, 15.0);
                let room = ((h - 14.0 - under - 9.0) / 19.0).floor() as i32 + 1;
                let rows = q.rows(room.clamp(1, 4) as usize);
                let lines: Vec<(f32, f32)> = rows.iter().map(|_| (11.5, 19.0)).collect();
                let (ys, _) = flow(h - 14.0, &lines, level, 6.5);
                for (row, y) in rows.iter().rev().zip(&ys) {
                    self.part(c, 190.0, w - 16.0, *y, row, 11.5, false);
                }
            }
            Place::Cell => {
                let big = h > 150.0;
                // Above the waterline while there's room, so the number keeps its own.
                let z = if big { 19.0 } else { 17.0 };
                let top = match self.head_y(12.0, z) {
                    y if y > 12.0 && self.level - z - 3.0 >= 4.5 => self.level - z - 3.0,
                    y => y,
                };
                self.head(c, 12.0, top, z, if big { 12.5 } else { 12.0 }, w - 50.0);
                let lines: &[(f32, f32)] = if big { &[(12.0, 18.0), (11.5, 18.0), (11.5, 16.0)] } else { &[(11.5, 17.0), (11.5, 15.0)] };
                let (ys, rest) = flow(h - if big { 14.0 } else { 11.0 }, lines, level, 6.5);
                self.last_row(c, 12.0, w - 12.0, ys[0]);
                if big {
                    self.chips(c, 12.0, w - 12.0, ys[1]);
                }
                self.of(c, 12.0, ys[ys.len() - 1], 11.5, w - 24.0);
                self.hero(c, 12.0, rest, top + 25.0, if big { 50.0 } else { 34.0 }, w - 24.0);
            }
        }
    }

    fn large(&self, c: &mut Pen, iphone: bool) {
        let (w, h, q, tx) = (self.w, self.h, self.q, self.ink);
        let side = if iphone { 16.0 } else { 14.0 };
        let top = self.head_y(16.0, 22.0);
        self.head(c, side, top, 22.0, 13.5, if iphone { 170.0 } else { 120.0 });
        self.money(c, w - side, 27.0, 17.0);
        let (rows, mut others) = q.all_rows();
        others.extend(q.fee_rows(rows.len() + others.len()));
        let count = rows.len() + others.len();
        let pitch = if count < 5 {
            21.0
        } else if count < 7 {
            19.0
        } else {
            17.0
        };
        let mut lines = vec![(14.0, 17.0), (11.0, 25.0)];
        lines.extend(std::iter::repeat_n((12.0, pitch), count));
        lines.push((13.5, 20.0));
        let (ys, rest) = flow(h - 17.0, &lines, self.level, 6.5);
        let facts = q.facts();
        let last = facts.len().saturating_sub(1);
        let size = facts_size(&facts, w - 2.0 * side, if iphone { 14.0 } else { 12.5 });
        let wide = |i: usize| facts.get(i).map_or(0.0, |f| stacked(f, size));
        let middle = middle([wide(0), wide(1), wide(2)], side, w - side, side + if iphone { 88.0 } else { 66.0 });
        for (i, (label, value)) in facts.iter().enumerate() {
            let (x, align) = match i {
                0 => (side, Align::Start),
                _ if i == last => (w - side, Align::End),
                _ => (middle, Align::Start),
            };
            c.text(x, ys[1], label, text(11.0, 550, tx).align(align).faint(0.84));
            c.text(x, ys[0], value, text(size, 750, tx).align(align));
        }
        for ((row, part), y) in rows.iter().map(|r| (r, true)).chain(others.iter().map(|r| (r, false))).rev().zip(&ys[2..]) {
            if part { self.part(c, side, w - side, *y, row, 12.0, true) } else { self.row(c, side, w - side, *y, row, 12.0, true) }
        }
        let y = ys[ys.len() - 1];
        c.text(side, y, &q.of, text(13.5, 600, tx).faint(0.92));
        let wide = c.text(w - side, y, if q.mark.is_some() { &q.foot } else { &q.days }, text(13.0, 650, tx).end());
        self.sign(c, w - side - 18.0 - wide, y, 13.0);
        self.hero(c, side, rest, top + 40.0, 96.0, w - 2.0 * side - 40.0);
    }
}

/// What's left on a line.
pub(super) fn quota(c: &mut Pen, q: &Quota, place: Place, look: Colours) {
    let p = palette::tank(q.carrier, look);
    let (layers, on) = if q.low { (p.low, p.on_low) } else { (p.layers, p.on) };
    let (w, h) = (c.w, c.h);
    let shade = |i: usize| layers[i.min(layers.len() - 1)];
    c.rect(0.0, 0.0, w, h, 0.0, p.air, 1.0);
    let face = |level, ink, ground, ring| Face { q, layers, level, ink, ground, ring, w, h };
    // Nothing to stand on: no waterline.
    if q.full <= 0.0 {
        face(f32::INFINITY, p.text, p.air, None).draw(c, place);
        return;
    }
    let level = h * (1.0 - q.full);
    let height = (w / 90.0).clamp(1.6, 3.0);
    let length = w / 1.1;
    let last = q.shares.len() - 1;
    c.path(&below(&waves(-6.0, w + 6.0, level - 2.5, height, w / 1.3, 2.4), h + 4.0), shade(last), 0.36);
    let surface = waves(-6.0, w + 6.0, level, height, length, 0.0);
    let mut share = q.full;
    for i in (0..=last).rev() {
        let wave = if i == last { surface.clone() } else { waves(-6.0, w + 6.0, h * (1.0 - share), height * 0.8, length * (0.9 + 0.13 * i as f32), 1.7 * (i + 1) as f32) };
        c.path(&below(&wave, h + 4.0), shade(i), 1.0);
        share -= q.shares[i];
    }
    c.clip(&above(&surface));
    face(level, p.text, p.air, None).draw(c, place);
    c.close();
    c.clip(&below(&surface, h + 4.0));
    face(level, on, shade(0), Some(on)).draw(c, place);
    c.close();
}

/// What was used, as the surface of the liquid, or as columns of it.
pub(super) fn usage(c: &mut Pen, line: &Quota, u: &Usage, size: Size, look: Colours) {
    let p = palette::tank(line.carrier, look);
    let (w, h, tx, on) = (c.w, c.h, p.text, p.on);
    let dark = matches!(look, Colours::Dark | Colours::CarrierDark);
    let liquid = p.layers[0];
    let columns = u.columns();
    let large = matches!(size, Size::Large | Size::W4x3);
    c.rect(0.0, 0.0, w, h, 0.0, p.air, 1.0);

    // The still water everything stands in, the graph above it, and the text's margin.
    let (base, mut top, side) = match size {
        Size::Small => (27.0, 100.0, 14.0),
        Size::W2x2 => (30.0, 122.0, 13.0),
        Size::W4x2 => (30.0, 126.0, 15.0),
        Size::W4x1 => (24.0, 22.0, 13.0),
        Size::Large => (76.0, 168.0, 17.0),
        Size::W4x3 => (76.0, 164.0, 15.0),
        _ => (27.0, 88.0, 15.0),
    };
    let floor = h - base;
    let (x0, x1) = match size {
        Size::Medium if columns => {
            top = 30.0;
            (164.0, w - 14.0)
        }
        Size::W4x1 => (128.0, if columns { w - 13.0 } else { w }),
        _ if columns => (side, w - side),
        _ => (0.0, w),
    };
    let slot = (x1 - x0) / u.slots as f32;
    // Each column's figure on it, where they fit.
    let labelled = columns && slot >= 24.0 && !matches!(size, Size::Small | Size::W2x2 | Size::W4x1);
    if labelled {
        top += 13.0;
    }
    let tall = floor - top;
    let mut now = None;
    let at_y = |v: f64| floor - tall * (v / u.top) as f32;
    if columns {
        let bar = if slot < 30.0 { slot - 3.0 } else { slot * 0.78 }.min(46.0);
        let roomy = u.values.iter().map(|v| width(&u.figure(*v), 11.0, 550)).fold(0.0, f32::max) < slot - 3.0;
        for (i, v) in u.values.iter().enumerate() {
            let now = i == u.values.len() - 1;
            let x = x0 + slot * i as f32 + (slot - bar) / 2.0;
            let quota = u.quotas.as_ref().and_then(|q| q[i]);
            if let Some(quota) = quota {
                let y = at_y(quota);
                c.rect(x, y, bar, floor - y + 8.0, (bar / 4.0).min(5.0), tx, 0.1);
                c.line(x + 2.0, y, x + bar - 2.0, y, stroke(tx, 1.5, 0.55));
            }
            let surface = (0..7).map(|j| (x + bar * j as f32 / 6.0, at_y(*v) + (bar / 16.0).min(1.5) * (j as f32 / 6.0 * std::f32::consts::TAU + i as f32 * 1.3).sin())).collect();
            let surface = c.mirrored(surface);
            c.path(&below(&surface, floor + 1.0), liquid, if now { 1.0 } else if dark { 0.5 } else { 0.42 });
            if labelled && (roomy || now || i == u.busiest) {
                let t = if now { text(11.0, 750, tx) } else { text(11.0, 550, tx).faint(0.8) };
                c.text(x + bar / 2.0, at_y(v.max(quota.unwrap_or(0.0))) - 5.0, &u.figure(*v), t.middle());
            }
        }
    } else {
        let points = |values: &[f64]| {
            let mut out: Vec<(f32, f32)> = vec![if x0 > 0.0 { (x0 - 14.0, floor) } else { (-4.0, at_y(values[0])) }];
            out.extend(values.iter().enumerate().map(|(i, v)| (x0 + slot * (i as f32 + 0.5), at_y(*v))));
            out
        };
        if let Some(before) = &u.before {
            let mut line = points(before);
            line.push((x1 + 4.0, at_y(before[before.len() - 1])));
            let line = c.mirrored(line);
            c.path(&below(&line, floor + 1.0), liquid, if dark { 0.34 } else { 0.28 });
        }
        let line = points(&u.values);
        let (x, y) = line[line.len() - 1];
        let line = c.mirrored(line);
        c.path(&below(&line, floor + 1.0), liquid, 1.0);
        // What can be used a day from here on.
        if let Some(safe) = u.safe.filter(|s| *s < u.top * 1.05 && !matches!(size, Size::Small | Size::W2x2 | Size::W4x1)) {
            let ys = at_y(safe);
            let end = x1 - if x0 > 0.0 { 12.0 } else { side };
            if end - x > 12.0 {
                c.line(x + 7.0, ys, end, ys, Stroke { dotted: true, ..stroke(tx, 1.6, 0.85) });
            }
            let says = if c.rtl { format!("المتاح {}", u.figure(safe)) } else { format!("{} a day is safe", u.figure(safe)) };
            if large && end - width(&says, 11.0, 650) > x + 8.0 {
                c.text(end, ys - 7.0, &says, text(11.0, 650, tx).end());
            }
        }
        now = Some((x, y));
    }
    c.rect(0.0, floor, w, base + 1.0, 0.0, liquid, 1.0);
    c.line(0.0, floor, w, floor, stroke(on, 1.0, 0.3));
    if let Some((x, y)) = now {
        c.dot(x, y, 4.2, liquid, 1.0, Some((p.air, 2.0)));
    }

    let head = |c: &mut Pen, x: f32, y: f32, z: f32, size: f32, max: f32| {
        c.logo(x, y, z, line.carrier, None);
        c.text(x + z + 7.0, y + z / 2.0 + size * 0.35, &line.name, text(size, 650, tx).within(max));
    };
    let hero = |c: &mut Pen, x: f32, y: f32, most: f32, max: f32| {
        let z = fit_figure(&u.used, max, most);
        c.text(x, y, &u.used, text(z, 800, tx).spaced(-z * 0.025))
    };
    let label = |c: &mut Pen, x: f32, y: f32, size: f32, max: f32| {
        c.text(x, y, fitting(&[&u.label, &u.brief], size, 600, max), text(size, 600, tx).faint(0.9).within(max));
    };
    // Labels run as wide as the graph; from a small margin where that's the whole widget.
    let (ax, aw) = if x0 > 0.0 { (x0, x1 - x0) } else { (12.0, w - 24.0) };
    match size {
        Size::Small => {
            head(c, 14.0, 14.0, 20.0, 12.5, 103.0);
            hero(c, 13.0, 70.0, 38.0, 130.0);
            label(c, 14.0, 86.0, 12.0, 130.0);
            if columns {
                axis(c, u, ax, aw, h - 10.0, on, false);
            } else {
                c.text(14.0, h - 10.0, &u.short, text(11.5, 650, on).within(130.0));
            }
        }
        Size::W2x2 => {
            head(c, 13.0, 14.0, 20.0, 12.5, 77.0);
            hero(c, 12.0, 74.0, 42.0, 104.0);
            label(c, 13.0, 92.0, 11.5, 104.0);
            c.text(13.0, 109.0, &u.short, text(11.5, 550, tx).faint(0.8).within(104.0));
            axis(c, u, ax, aw, h - 11.0, on, true);
        }
        Size::W4x2 => {
            head(c, 14.0, 14.0, 20.0, 12.5, 200.0);
            hero(c, 14.0, 84.0, 56.0, 190.0);
            label(c, 15.0, 104.0, 12.5, 150.0);
            c.text(w - 15.0, 104.0, &u.short, text(12.0, 650, tx).end().within(98.0_f32.max(w - 40.0 - width(&u.label, 12.5, 600))));
            axis(c, u, ax, aw, h - 11.0, on, false);
        }
        Size::W4x1 => {
            head(c, 12.0, 11.0, 18.0, 12.0, 86.0);
            hero(c, 12.0, 57.0, 32.0, 106.0);
            label(c, 13.0, 71.5, 11.0, 104.0);
            c.text(13.0, h - 8.5, &u.short, text(11.0, 650, on).within(108.0));
            axis(c, u, x0, x1 - x0 - if columns { 0.0 } else { 10.0 }, h - 8.5, on, !columns);
        }
        Size::Large | Size::W4x3 => {
            head(c, side - 1.0, 16.0, 22.0, 13.5, 220.0);
            hero(c, side - 2.0, 114.0, 84.0, 250.0);
            c.text(side, 136.0, &u.label, text(13.5, 600, tx).faint(0.92).within(w - 2.0 * side - 60.0));
            c.text(w - side, 136.0, &u.short, text(13.0, 650, tx).end().within((w - 2.0 * side - 10.0 - width(&u.label, 13.5, 600)).max(50.0)));
            let (ax, aw) = if x0 > 0.0 { (x0, x1 - x0) } else { (14.0, w - 28.0) };
            axis(c, u, ax, aw, floor + 16.0, on, false);
            let size = facts_size(&u.facts, w - 2.0 * side, 13.5);
            let wide = |i: usize| stacked(&u.facts[i], size);
            let middle = middle([wide(0), wide(1), wide(2)], side, w - side, w * 0.41);
            let places = [(side, Align::Start), (middle, Align::Start), (w - side, Align::End)];
            for ((name, value), (x, align)) in u.facts.iter().zip(places) {
                c.text(x, h - 33.0, name, text(11.0, 550, on).align(align).faint(0.92));
                c.text(x, h - 15.0, value, text(size, 750, on).align(align));
            }
            if u.before.is_some() {
                c.rect(w - side - width(u.key, 11.0, 550) - 15.0, 142.0, 10.0, 8.0, 2.0, liquid, 0.34);
                c.text(w - side, 150.0, u.key, text(11.0, 550, tx).end().faint(0.85));
            }
        }
        _ if columns => {
            head(c, 14.0, 14.0, 20.0, 12.5, 130.0);
            hero(c, 14.0, 83.0, 52.0, 140.0);
            label(c, 15.0, 102.0, 12.0, 140.0);
            c.text(15.0, h - 10.0, &u.short, text(11.5, 650, on).within(146.0));
            axis(c, u, x0, x1 - x0, h - 10.0, on, false);
        }
        _ => {
            head(c, 14.0, 14.0, 20.0, 12.5, 130.0);
            let wide = hero(c, 14.0, 73.0, 42.0, 150.0);
            label(c, 21.0 + wide, 73.0, 12.5, w - 36.0 - wide);
            let (name, value) = &u.facts[u.beside];
            let wide = c.text(w - 15.0, 27.5, value, text(12.5, 750, tx).end());
            c.text(w - 20.0 - wide, 27.5, name, text(11.0, 550, tx).end().faint(0.82).within(150.0));
            axis(c, u, 12.0, w - 24.0, h - 10.0, on, false);
        }
    }
}

/// Text that says a line has nothing to show yet.
pub(super) fn plain(look: Colours, carrier: klue_core::Carrier) -> (&'static str, Type) {
    let p = palette::tank(carrier, look);
    (p.air, text(12.5, 650, p.text))
}
