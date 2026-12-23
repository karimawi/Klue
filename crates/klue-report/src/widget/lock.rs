//! The iPhone's Lock Screen: white on nothing, for the phone to tint. Text on white is cut
//! out of it, so the wallpaper shows through.

use klue_core::widget::{Size, Style};

use super::{
    figures::{Quota, Usage},
    palette::{INK, Poster},
    pen::{Pen, Type, above, below, fitting, stroke, text, waves, width},
    poster,
};

const WHITE: &str = "#FFFFFF";
const PARTS: [(&str, f32); 4] = [(WHITE, 1.0), (WHITE, 0.7), (WHITE, 0.5), (WHITE, 0.4)];

fn paint() -> Poster {
    Poster { ground: INK, text: WHITE, number: WHITE, parts: PARTS, now: WHITE }
}

/// "1.5K", for a circle.
fn round(q: &Quota) -> String {
    let whole = q.left.split('.').next().unwrap_or(&q.left).replace(',', "");
    match whole.parse::<f64>() {
        Ok(v) if v >= 1000.0 => format!("{:.1}K", v / 1000.0).replace(".0K", "K"),
        _ => whole,
    }
}

pub(super) fn quota(c: &mut Pen, q: &Quota, style: Style, size: Size) {
    match (size, style) {
        (Size::Circle, Style::Tank) => {
            c.dot(36.0, 36.0, 36.0, WHITE, 0.16, None);
            let surface = waves(-4.0, 76.0, 72.0 * (1.0 - q.full), 1.8, 64.0, 0.0);
            let letters = |c: &mut Pen, t: fn(f32, u16) -> Type| {
                c.text(36.0, 42.0, &q.left, t(if q.left.len() < 5 { 21.0 } else { 19.0 }, 800).middle().spaced(-0.4).within(64.0));
                c.text(36.0, 55.0, q.unit_name, t(11.0, 700).middle().within(48.0));
            };
            if q.full > 0.0 {
                c.clip_box(0.0, 0.0, 72.0, 72.0, 36.0);
                c.cut_out(|c| c.path(&below(&surface, 76.0), WHITE, 1.0), |c| letters(c, |size, weight| text(size, weight, "#000000")));
                c.clip(&above(&surface));
                letters(c, |size, weight| text(size, weight, WHITE));
                c.close();
                c.close();
            } else {
                letters(c, |size, weight| text(size, weight, WHITE));
            }
        }
        (Size::Circle, Style::Poster) => {
            c.dot(36.0, 36.0, 36.0, WHITE, 0.16, None);
            let left = round(q);
            c.text(36.0, 43.0, &left, text(if left.len() < 3 { 32.0 } else { 25.0 }, 800, WHITE).middle().spaced(-1.0).within(58.0));
            poster::split_bar(c, &q.shares, (15.0, 51.0, 42.0, 5.0), WHITE, &PARTS);
        }
        (_, Style::Tank) => {
            let money = c.text(159.0, 13.0, &q.money_alone, text(12.0, 650, WHITE).end().faint(0.9).within(96.0));
            c.text(1.0, 13.0, &q.name, text(12.5, 700, WHITE).within(152.0 - money));
            let level = 160.0 * q.full;
            let letters = |c: &mut Pen, colour: &'static str| {
                c.text(11.0, 57.0, &q.left, text(28.0, 800, colour).spaced(-0.6));
                c.text(149.0, 55.0, &q.days_short, text(13.0, 700, colour).end());
            };
            let filled = |c: &Pen, from: f32, to: f32| format!("M{} 21 H{} V72 H{} Z", c.px(from), c.px(to), c.px(from));
            c.clip_box(0.0, 21.0, 160.0, 51.0, 12.0);
            c.rect(0.0, 21.0, 160.0, 51.0, 0.0, WHITE, 0.18);
            let last = q.shares.len() - 1;
            c.cut_out(
                |c| {
                    let mut x = 0.0;
                    for (i, share) in q.shares.iter().enumerate() {
                        let wide = 160.0 * share;
                        c.rect(x, 21.0, wide - if i < last { 1.0 } else { 0.0 }, 51.0, 0.0, WHITE, [1.0, 0.82, 0.64][i.min(2)]);
                        x += wide;
                    }
                },
                |c| letters(c, "#000000"),
            );
            let path = filled(c, level, 160.0);
            c.clip(&path);
            letters(c, WHITE);
            c.close();
            c.close();
        }
        (_, Style::Poster) => {
            poster::number(c, &q.left, 1.0, 43.0, 116.0, 40.0, WHITE);
            c.text(159.0, 16.0, q.unit_name, text(12.5, 700, WHITE).end());
            c.text(159.0, 33.0, &q.days_short, text(12.5, 600, WHITE).end().faint(0.85));
            poster::split_bar(c, &q.shares, (0.0, 49.0, 160.0, 5.0), WHITE, &PARTS);
            c.text(1.0, 69.0, &q.money_alone, text(12.5, 700, WHITE));
        }
    }
}

pub(super) fn usage(c: &mut Pen, unit: &str, u: &Usage, style: Style, size: Size) {
    let graph = |c: &mut Pen, x0: f32, x1: f32, floor: f32, tall: f32| {
        let slot = (x1 - x0) / u.slots as f32;
        let curve = |c: &Pen, values: &[f64], to_end: bool| {
            let y = |v: f64| floor - tall * (v / u.top) as f32;
            let mut line = vec![(x0, y(values[0]))];
            line.extend(values.iter().enumerate().map(|(i, v)| (x0 + slot * (i as f32 + 0.5), y(*v))));
            if to_end {
                line.push((x1, y(values[values.len() - 1])));
            }
            below(&c.mirrored(line), floor)
        };
        if let Some(before) = &u.before {
            let d = curve(c, before, true);
            c.path(&d, WHITE, 0.3);
        }
        let d = curve(c, &u.values, false);
        c.path(&d, WHITE, 1.0);
        c.line(x0, floor, x1, floor, stroke(WHITE, 1.0, 0.5));
    };
    match (size, style) {
        (Size::Circle, _) => {
            c.dot(36.0, 36.0, 36.0, WHITE, 0.16, None);
            c.text(36.0, 33.0, &u.used, text(20.0, 800, WHITE).middle().spaced(-0.4).within(58.0));
            if style == Style::Tank && !u.columns() { graph(c, 13.0, 59.0, 57.0, 18.0) } else { poster::bars(c, &u.fewer(8), 13.0, 39.0, 46.0, 18.0, &paint(), false) }
        }
        (_, Style::Tank) => {
            let wide = c.text(1.0, 20.0, &u.used, text(25.0, 800, WHITE).spaced(-0.5));
            let room = 154.0 - wide;
            c.text(wide + 5.0, 20.0, fitting(&[&u.label, &u.brief], 12.5, 650, room), text(12.5, 650, WHITE).within(room));
            if u.columns() { poster::bars(c, u, 0.0, 28.0, 160.0, 44.0, &paint(), false) } else { graph(c, 0.0, 160.0, 72.0, 42.0) }
        }
        (_, Style::Poster) => {
            let short = if u.short.is_empty() { unit } else { &u.short };
            // The graph gives way to words a little longer than usual.
            let room = width(short, 11.0, 600).max(width(&u.brief, 11.0, 650)).clamp(80.0, 98.0);
            poster::number(c, &u.used, 1.0, 42.0, 72.0, 40.0, WHITE);
            c.text(1.0, 57.0, fitting(&[&u.label, &u.brief], 12.0, 650, room), text(12.0, 650, WHITE).within(room));
            c.text(1.0, 69.5, short, text(11.0, 600, WHITE).faint(0.85).within(room));
            poster::bars(c, u, room + 6.0, 4.0, 154.0 - room, 68.0, &paint(), false);
        }
    }
}
