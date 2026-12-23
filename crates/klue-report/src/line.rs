//! One line in full, as on its page in the app: its main bundle, renewal, balance and the
//! other bundles. Also the top of each line's page in the report.

use klue_core::{
    Unit, format,
    store::{Account, Lang},
};

use crate::{
    Look,
    cards::{self, shown},
    look::{CARD, DANGER, DANGER_TINT, GREY_BAR, HAIRLINE, INK, MUTED, PAPER, SURFACE, YELLOW, YELLOW_INK},
    svg::{Align, Svg, area, font},
    words,
};

/// Name, number and kind of line, `w` wide from (`x`, `y`). Returns the height used.
pub(crate) fn header(svg: &mut Svg, x: f32, y: f32, w: f32, account: &Account, lang: Lang) -> f32 {
    svg.tile(x, y, 52.0, account.carrier);
    let tx = x + 52.0 + 14.0;
    let name = font(23.0, 800, INK);
    let failing = account.needs_attention();
    let title = svg.fit(&account.display_name(), name, w - (tx - x) - 120.0 - if failing { 30.0 } else { 0.0 });
    svg.text(tx, y + 24.0, &title, name, Align::Start);
    if failing {
        svg.caution(tx + svg.width(&title, name) + 9.0, y + 5.0, 21.0);
    }
    svg.line_icon(tx, y + 32.0, 14.0, account.line, MUTED);
    let mut sub = vec![words::ltr(&account.pretty_number()), words::carrier_name(account.carrier, lang).to_string(), words::line_name(account.line, lang).to_string()];
    if let Some(owner) = account.owner_name.as_ref().filter(|o| Some(o.as_str()) != account.nickname.as_deref()) {
        sub.push(owner.clone());
    }
    let quiet = font(13.5, 400, MUTED);
    let sub = svg.fit(&sub.join(" · "), quiet, w - (tx - x) - 20.0);
    svg.text(tx + 20.0, y + 44.5, &sub, quiet, Align::Start);

    let s = shown(account, None);
    let pill = if s.low {
        Some((words::pick(lang, "Below alert", "أقل من التنبيه"), DANGER))
    } else if let Some(state) = s.bundle.and_then(|b| words::state_name(b.state, lang)) {
        Some((state, MUTED))
    } else if account.last_error.is_some() {
        Some((words::pick(lang, "Last check failed", "فشل آخر تحديث"), DANGER))
    } else {
        None
    };
    if let Some((label, color)) = pill {
        let f = font(11.5, 700, "#FFFFFF");
        let pw = svg.width(label, f) + 22.0;
        svg.rect(x + w - pw, y + 8.0, pw, 24.0, 12.0, color);
        svg.text(x + w - pw / 2.0, y + 24.5, label, f, Align::Middle);
    }
    60.0
}

/// What went wrong the last time the line was checked, and a landline that has to be renewed
/// for the internet to work, each in a tinted strip. Returns their height, 0 when there are
/// none.
pub(crate) fn notice(svg: &mut Svg, x: f32, y: f32, w: f32, account: &Account, look: &Look) -> f32 {
    let (h, gap) = (40.0, 8.0);
    let landline = account.usage.as_ref().and_then(|u| u.landline_stopped()).map(|l| words::landline(l, look.vat_included, look.lang));
    let failed = account.last_error.as_ref().map(|e| words::refresh_failed(e, account.last_attempt, look.now, look.clock, look.lang));
    let mut at = y;
    for says in landline.into_iter().chain(failed) {
        svg.frame(area(x, at, w, h), 12.0, DANGER_TINT, "none", 0.0);
        svg.caution(x + 14.0, at + 11.0, 18.0);
        // Smaller before it's cut short.
        let f = [13.0, 12.0, 11.0].into_iter().map(|size| font(size, 600, DANGER)).find(|f| svg.width(&says, *f) <= w - 60.0).unwrap_or(font(11.0, 600, DANGER));
        svg.text(x + 42.0, at + 25.0, &svg.fit(&says, f, w - 60.0), f, Align::Start);
        at += h + gap;
    }
    (at - y - gap).max(0.0)
}

/// What the line pays for besides its package, and when. Returns the height, 0 when there's
/// nothing.
pub(crate) fn fees(svg: &mut Svg, x: f32, y: f32, w: f32, account: &Account, look: &Look) -> f32 {
    let lang = look.lang;
    let fees = account.usage.as_ref().map(|u| u.fees.as_slice()).unwrap_or_default();
    if fees.is_empty() {
        return 0.0;
    }
    let row = 34.0;
    let h = 46.0 + row * fees.len() as f32 + 6.0;
    svg.frame(area(x, y, w, h), 18.0, CARD, HAIRLINE, 1.5);
    let pad = 22.0;
    let label = words::other_payments(lang).to_uppercase();
    let taxes = if look.vat_included { words::pick(lang, "taxes included", "شاملة الضرائب") } else { words::pick(lang, "before taxes", "قبل الضرائب") };
    svg.text(x + pad, y + 30.0, &label, font(11.0, 700, MUTED), Align::Start);
    svg.text(x + w - pad, y + 30.0, taxes, font(11.5, 400, MUTED), Align::End);
    for (i, fee) in fees.iter().enumerate() {
        let ry = y + 46.0 + row * i as f32;
        if i > 0 {
            svg.line(x + pad, ry, x + w - pad, ry, HAIRLINE, 1.0);
        }
        let strong = font(14.0, 700, INK);
        let amount = words::egp(fee.amount(account.line, look.vat_included), lang);
        svg.text(x + w - pad, ry + 21.0, &amount, font(14.0, 800, INK), Align::End);
        let name = svg.fit(fee.name_in(lang), strong, w * 0.5);
        svg.text(x + pad, ry + 21.0, &name, strong, Align::Start);
        if let Some(due) = words::due(fee, look.now, lang) {
            let color = if fee.is_late(look.now) { DANGER } else { MUTED };
            svg.text(x + pad + svg.width(&name, strong) + 10.0, ry + 21.0, &due, font(12.0, 400, color), Align::Start);
        }
    }
    h
}

/// The main bundle's panel. Returns its height.
pub(crate) fn main_panel(svg: &mut Svg, x: f32, y: f32, w: f32, account: &Account, look: &Look) -> f32 {
    let lang = look.lang;
    let h = 210.0;
    svg.frame(area(x, y, w, h), 18.0, CARD, HAIRLINE, 1.5);
    let pad = 22.0;
    let usage = account.usage.as_ref();
    let s = shown(account, None);
    let Some(b) = s.bundle else {
        let note = if usage.is_some() { "—" } else { words::pick(lang, "Waiting for the first check", "في انتظار أول تحديث") };
        svg.text(x + pad, y + 50.0, note, font(15.0, 400, MUTED), Align::Start);
        return h;
    };
    let caps = font(11.0, 700, MUTED);
    svg.text(x + pad, y + 30.0, words::pick(lang, "PACKAGE", "الباقة"), caps, Align::Start);
    let package = usage.and_then(|u| u.package_in(lang)).unwrap_or(b.name_in(lang)).to_string();
    svg.text(x + pad, y + 54.0, &svg.fit(&package, font(19.0, 800, INK), w * 0.6), font(19.0, 800, INK), Align::Start);
    let mut under = Vec::new();
    if b.name_in(lang) != package {
        under.push(b.name_in(lang).to_string());
    }
    if let Some(speed) = usage.and_then(|u| u.info.speed.as_ref()) {
        under.push(words::speed(speed.down_kbps, lang));
    }
    // What a consolidated bundle adds up.
    if b.parts.len() > 1 {
        under.push(format!("+ {}", b.parts[1..].iter().map(|p| p.name_in(lang)).collect::<Vec<_>>().join(" + ")));
    }
    if !under.is_empty() {
        let f = font(13.0, 400, MUTED);
        svg.text(x + pad, y + 74.0, &svg.fit(&under.join(" · "), f, w - pad * 2.0), f, Align::Start);
    }

    let color = if s.dim { MUTED } else if s.low { DANGER } else { INK };
    let big = font(64.0, 800, color);
    let amount = format::amount(b.remaining, b.unit);
    let base = y + 142.0;
    svg.text(x + pad, base, &amount, big, Align::Start);
    let ux = x + pad + svg.width(&amount, big) + 10.0;
    svg.text(ux, base - 22.0, &words::left(b.unit, lang), font(16.0, 700, INK), Align::Start);
    let of = if lang == Lang::Ar { format!("من {} {}", format::amount_short(b.total, b.unit), words::unit_name(b.unit, lang)) } else { format!("of {} {}", format::amount_short(b.total, b.unit), words::unit_name(b.unit, lang)) };
    svg.text(ux, base - 3.0, &of, font(13.0, 400, MUTED), Align::Start);
    svg.text(x + w - pad, base - 20.0, &format!("{:.1}%", b.remaining_pct()), font(32.0, 800, INK), Align::End);
    svg.text(x + w - pad, base - 2.0, words::pick(lang, "remaining", "متبقية"), font(12.0, 400, MUTED), Align::End);

    let bar_y = base + 16.0;
    let bar_w = w - pad * 2.0;
    let fill = if s.dim { GREY_BAR } else if s.low { DANGER } else { YELLOW };
    svg.bundle_bar(area(x + pad, bar_y, bar_w, 10.0), b, fill, SURFACE);
    let alert = account.alert_for(b, true);
    let levels = alert.highest_first(b);
    if alert.enabled && b.total > 0.0 {
        for t in &levels {
            let at = (t.in_units(b) / b.total).clamp(0.0, 1.0) as f32;
            let mx = x + pad + bar_w * at;
            svg.rect(mx - 1.5, bar_y - 4.0, 3.0, 18.0, 1.5, INK);
        }
    }
    let small = font(12.0, 400, MUTED);
    let used = if lang == Lang::Ar { format!("استُخدم {} {}", format::amount(b.used(), b.unit), words::unit_name(b.unit, lang)) } else { format!("{} {} used", format::amount(b.used(), b.unit), words::unit_name(b.unit, lang)) };
    svg.text(x + pad, bar_y + 30.0, &used, small, Align::Start);
    if alert.enabled {
        let at = levels.iter().map(|t| format!("{} {}", format::amount_short(t.in_units(b), b.unit), words::unit_name(b.unit, lang))).collect::<Vec<_>>().join(" · ");
        svg.text(x + w - pad, bar_y + 30.0, &if lang == Lang::Ar { format!("تنبيه عند {at}") } else { format!("Alert at {at}") }, small, Align::End);
    }
    h
}

/// Renewal and balance side by side. Returns the height.
pub(crate) fn facts(svg: &mut Svg, x: f32, y: f32, w: f32, account: &Account, look: &Look) -> f32 {
    let lang = look.lang;
    let usage = account.usage.as_ref();
    let owed = usage.and_then(|u| u.owed(look.vat_included));
    let needed = account.recharge();
    let calls = usage.and_then(|u| u.consumption.as_ref()).and_then(|c| words::calls(c, lang));
    // Room for what's owed and what renewing takes under the balance, and the calls under the
    // renewal.
    let h = if (owed.is_some() && needed.is_some()) || calls.is_some() { 110.0 } else { 92.0 };
    let gap = 12.0;
    let half = (w - gap) / 2.0;
    let caps = font(11.0, 700, MUTED);
    let pad = 20.0;

    svg.frame(area(x, y, half, h), 18.0, CARD, HAIRLINE, 1.5);
    svg.text(x + pad, y + 28.0, words::pick(lang, "NEXT RENEWAL", "التجديد القادم"), caps, Align::Start);
    match usage.and_then(|u| u.renews_at) {
        Some(at) => {
            svg.text(x + pad, y + 54.0, &svg.fit(&words::date_long(at, lang), font(16.5, 800, INK), half - pad * 2.0), font(16.5, 800, INK), Align::Start);
            svg.text(x + pad, y + 75.0, &words::in_days(at, look.now, lang), font(13.0, 600, YELLOW_INK), Align::Start);
        }
        None => svg.text(x + pad, y + 56.0, "—", font(16.0, 800, MUTED), Align::Start),
    }
    if let Some(calls) = &calls {
        let f = font(12.0, 600, MUTED);
        svg.text(x + pad, y + 97.0, &svg.fit(calls, f, half - pad * 2.0), f, Align::Start);
    }

    let bx = x + half + gap;
    svg.frame(area(bx, y, half, h), 18.0, CARD, HAIRLINE, 1.5);
    svg.text(bx + pad, y + 28.0, words::pick(lang, "BALANCE", "الرصيد"), caps, Align::Start);
    match usage.and_then(|u| u.balance_egp) {
        Some(egp) => {
            let big = font(26.0, 800, INK);
            let money = format::money(egp);
            svg.text(bx + pad, y + 62.0, &money, big, Align::Start);
            svg.text(bx + pad + svg.width(&money, big) + 6.0, y + 62.0, words::unit_name(Unit::Egp, lang), font(13.0, 700, MUTED), Align::Start);
            if let Some(owed) = owed {
                svg.text(bx + pad, y + 80.0, &words::owed(owed, look.vat_included, false, lang), font(12.0, 600, DANGER), Align::Start);
            }
        }
        None => svg.text(bx + pad, y + 56.0, "—", font(16.0, 800, MUTED), Align::Start),
    }
    if let Some(needed) = needed {
        let f = font(12.0, 600, MUTED);
        let room = half - pad * 2.0;
        let full = words::recharge(needed, look.vat_included, false, lang);
        // Two amounts can take more room than there is.
        let text = if svg.width(&full, f) <= room { full } else { words::recharge(needed, look.vat_included, true, lang) };
        svg.text(bx + pad, y + if owed.is_some() { 97.0 } else { 80.0 }, &svg.fit(&text, f, room), f, Align::Start);
    }
    h
}

/// The other bundles, each with what's left. Returns the height, 0 if there are none.
pub(crate) fn others(svg: &mut Svg, x: f32, y: f32, w: f32, account: &Account, look: &Look) -> f32 {
    let lang = look.lang;
    let Some(usage) = account.usage.as_ref() else { return 0.0 };
    let rest: Vec<_> = usage.ordered(account.main_bundle.as_deref()).into_iter().skip(1).collect();
    if rest.is_empty() {
        return 0.0;
    }
    let row = 50.0;
    let h = 46.0 + row * rest.len() as f32 + 8.0;
    svg.frame(area(x, y, w, h), 18.0, CARD, HAIRLINE, 1.5);
    let pad = 22.0;
    svg.text(x + pad, y + 30.0, words::pick(lang, "OTHER BUNDLES", "باقات أخرى"), font(11.0, 700, MUTED), Align::Start);
    for (i, b) in rest.iter().enumerate() {
        let ry = y + 46.0 + row * i as f32;
        if i > 0 {
            svg.line(x + pad, ry, x + w - pad, ry, HAIRLINE, 1.0);
        }
        let low = account.alert_for(b, false).is_triggered(b);
        let name = font(14.0, 700, INK);
        svg.text(x + pad, ry + 21.0, &svg.fit(b.name_in(lang), name, w * 0.5), name, Align::Start);
        let mut kind = words::kind_name(b.kind, lang).to_string();
        if let Some(state) = words::state_name(b.state, lang) {
            kind = format!("{kind} · {state}");
        }
        svg.text(x + pad, ry + 38.0, &kind, font(11.5, 400, MUTED), Align::Start);
        let left = format!("{} {}", format::amount(b.remaining, b.unit), words::unit_name(b.unit, lang));
        let of = if lang == Lang::Ar { format!(" من {}", format::amount_short(b.total, b.unit)) } else { format!(" of {}", format::amount_short(b.total, b.unit)) };
        let strong = font(14.0, 800, if low { DANGER } else { INK });
        let quiet = font(12.0, 400, MUTED);
        let of_w = svg.width(&of, quiet);
        svg.text(x + w - pad, ry + 21.0, &of, quiet, Align::End);
        svg.text(x + w - pad - of_w, ry + 21.0, &left, strong, Align::End);
        svg.bundle_bar(area(x + w - pad - 150.0, ry + 31.0, 150.0, 5.0), b, if low { DANGER } else { YELLOW }, SURFACE);
    }
    h
}

/// A line as an image.
pub(crate) fn image(account: &Account, look: &Look) -> Svg {
    let w = 640.0;
    let pad = 24.0;
    let inner = w - pad * 2.0;
    // Laid out once to measure, then for real.
    let mut probe = Svg::new(w, 2000.0, look.lang == Lang::Ar);
    let height = layout(&mut probe, account, look, pad, inner);
    let mut svg = Svg::new(w, height, look.lang == Lang::Ar);
    svg.rect(0.0, 0.0, w, height, 0.0, PAPER);
    layout(&mut svg, account, look, pad, inner);
    svg
}

fn layout(svg: &mut Svg, account: &Account, look: &Look, pad: f32, inner: f32) -> f32 {
    let mut y = pad;
    y += header(svg, pad, y, inner, account, look.lang) + 14.0;
    let n = notice(svg, pad, y, inner, account, look);
    if n > 0.0 {
        y += n + 12.0;
    }
    y += main_panel(svg, pad, y, inner, account, look) + 12.0;
    y += facts(svg, pad, y, inner, account, look) + 12.0;
    let f = fees(svg, pad, y, inner, account, look);
    if f > 0.0 {
        y += f + 12.0;
    }
    let o = others(svg, pad, y, inner, account, look);
    if o > 0.0 {
        y += o + 12.0;
    }
    y += 22.0;
    svg.line(pad, y - 22.0, pad + inner, y - 22.0, HAIRLINE, 1.0);
    cards::branding(svg, pad, y, look, 11.5);
    y + 20.0
}
