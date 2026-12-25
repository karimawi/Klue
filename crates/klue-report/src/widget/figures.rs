//! What a widget says about a line: what's left with everything that adds to it, the balance,
//! and what was used over each stretch, in words short enough for a phone's Home Screen.

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Timelike, Utc};
use klue_core::{
    Bundle, BundleState, Carrier, Unit, format,
    stats::{Ledger, day_start, local_date, local_time},
    store::{Account, Clock, Lang},
    widget::By,
};

use super::pen::width;
use crate::{
    Look,
    chart::{self, Period},
    words::{self, Span, pick},
};

/// What a sign beside a line's figures says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mark {
    /// It runs out early, or its package ended.
    Warning,
    /// The last refresh failed, so the figures are from a while ago.
    Old,
}

/// A part of what's left: the package, an add-on, a gift, or several of them added up.
#[derive(Debug, Clone)]
pub(super) struct Row {
    pub name: String,
    pub left: String,
    /// `None` when it's several added up.
    pub total: Option<String>,
    /// Which part's colour it gets.
    pub shade: usize,
}

pub(super) struct Quota {
    pub carrier: Carrier,
    lang: Lang,
    unit: Unit,
    pub name: String,
    pub unit_name: &'static str,
    /// What's left, "88.2".
    pub left: String,
    /// "GB left of 175".
    pub of: String,
    /// "of 175", where that doesn't fit.
    pub of_short: String,
    /// The share of the total that's left.
    pub full: f32,
    /// Each part's share of the total that's left, and its amount.
    pub shares: Vec<f32>,
    parts: Vec<(String, f64, f64)>,
    /// Other bundles on the line, in units of their own: name, left, total.
    others: Vec<(String, String, String)>,
    /// "214.35 EGP", if the carrier says.
    pub money: Option<String>,
    pub money_label: &'static str,
    /// The money where it stands alone: "Owed 70.00 EGP". When it isn't known, the renewal.
    pub money_alone: String,
    /// The same where that doesn't fit: "Owed 70.00", or a balance in whole pounds from a
    /// thousand up.
    money_short: String,
    /// "Renews 5 Dec".
    pub renews: String,
    renews_on: Option<String>,
    /// "14d", or "14 days" with more room.
    pub days_short: String,
    pub days: String,
    /// What the next renewal takes: a label and an amount.
    pub needs: Option<(String, String)>,
    /// What the line pays for besides its package, and how much.
    pub fees: Vec<(String, String)>,
    safe: Option<String>,
    average: Option<String>,
    /// The line at the bottom: the renewal, or what's wrong.
    pub foot: String,
    pub mark: Option<Mark>,
    /// Below one of the line's alert limits: drawn in the warning colours, as in the app.
    /// What else is wrong is said in words, with a sign.
    pub low: bool,
    pub ended: bool,
    /// The internet won't work until its landline is back. Said even where there's no room
    /// for `foot` otherwise, in place of the money.
    pub stopped: bool,
}

/// "88.2", "1,470": a decimal only where there's room for it.
fn figure(v: f64, unit: Unit) -> String {
    match unit {
        Unit::Gb if v >= 99.95 => format::grouped(v.round(), 0),
        Unit::Gb if v <= 0.0 => "0".into(),
        Unit::Egp => format::grouped(v, if v >= 1000.0 { 0 } else { 2 }),
        _ => format::amount(v, unit),
    }
}

/// `v` with its unit.
fn with_unit(v: f64, unit: Unit, lang: Lang) -> String {
    format!("{} {}", figure(v, unit), words::unit_name(unit, lang))
}

fn egp(v: f64, lang: Lang) -> String {
    format!("{} {}", format::money(v), words::unit_name(Unit::Egp, lang))
}

/// "3 hours old", from when the figures are.
fn age(from: DateTime<Utc>, now: DateTime<Utc>, lang: Lang) -> String {
    let passed = now - from;
    let long = if passed.num_hours() < 1 {
        let minutes = passed.num_minutes().max(1);
        match (words::ar(lang), minutes) {
            (false, n) => format!("{n} min"),
            (true, 1) => "دقيقة".into(),
            (true, 2) => "دقيقتين".into(),
            (true, n @ 3..=10) => format!("{n} دقائق"),
            (true, n) => format!("{n} دقيقة"),
        }
    } else if passed.num_hours() < 48 {
        words::count(passed.num_hours(), Span::Hour, lang)
    } else {
        words::count(passed.num_days(), Span::Day, lang)
    };
    if words::ar(lang) { format!("منذ {long}") } else { format!("{long} old") }
}

/// The figures behind both kinds of widget. `account` has its related bundles as one.
struct Numbers {
    renews: Option<DateTime<Utc>>,
    per_day: Option<f64>,
    runs_out: Option<DateTime<Utc>>,
    /// What can be used a day until the renewal.
    safe: Option<f64>,
}

fn numbers(account: &Account, b: &Bundle, now: DateTime<Utc>) -> Numbers {
    let renews = account.usage.as_ref().and_then(|u| u.renews_at).or(b.expires_at);
    let estimate = chart::usage(account, b, Period::Cycle, now).analysis.estimate;
    let days = renews.map(|r| (r - now).num_minutes() as f64 / 1440.0).filter(|d| *d > 0.0);
    Numbers { renews, per_day: estimate.map(|e| e.per_day), runs_out: estimate.and_then(|e| e.runs_out), safe: days.map(|d| b.remaining.max(0.0) / d.max(1.0)) }
}

impl Quota {
    /// `None` until the line's first refresh.
    pub fn of(account: &Account, look: &Look) -> Option<Quota> {
        let (lang, now) = (look.lang, look.now);
        let ar = words::ar(lang);
        let usage = account.usage.as_ref()?;
        let b = account.main_bundle()?;
        let unit = b.unit;
        let Numbers { renews, per_day, runs_out, safe } = numbers(account, b, now);

        // The carrier has nothing for the line any more, after its date: the package ended.
        let expired = renews.is_some_and(|r| r <= now);
        let gone = account.last_error.as_ref().is_some_and(|e| e.no_quota().is_some());
        let ended = expired && gone;
        let remaining = if ended { 0.0 } else { b.remaining.max(0.0) };
        // Some bundles come without a size: what's left is all there is.
        let total = if b.total > 0.0 { b.total } else { remaining };
        let share = |v: f64| if total > 0.0 { (v / total).clamp(0.0, 1.0) as f32 } else { 0.0 };

        let mut parts: Vec<(String, f64, f64)> = match b.parts.len() {
            0 => vec![(b.name_in(lang).to_string(), remaining, total)],
            _ => b.parts.iter().map(|p| (p.name_in(lang).to_string(), p.remaining.max(0.0), p.total)).collect(),
        };
        if ended {
            for part in &mut parts {
                part.1 = 0.0;
            }
        }
        // Used-up add-ons say nothing on a widget; the package itself always shows.
        let mut first = true;
        parts.retain(|p| std::mem::take(&mut first) || p.1 > 0.0);

        let others = usage
            .bundles
            .iter()
            .filter(|o| o.key != b.key && o.state != BundleState::Inactive && o.remaining > 0.0)
            .map(|o| (o.name_in(lang).to_string(), with_unit(o.remaining, o.unit, lang), format::amount_short(o.total, o.unit)))
            .collect();

        let owed = usage.owed(look.vat_included);
        let money = owed.or(usage.balance_egp).map(|v| egp(v, lang));
        let money_label = if owed.is_some() { pick(lang, "Owed", "مستحق") } else { pick(lang, "Balance", "الرصيد") };

        let date = renews.map(|r| words::date_short(r, lang));
        let renews_text = match &date {
            Some(d) if ar => format!("يتجدد {d}"),
            Some(d) => format!("Renews {d}"),
            None => String::new(),
        };
        let left = renews.map(|r| r - now).filter(|d| *d > Duration::zero());
        let (days_short, days) = match left {
            Some(d) if d.num_days() >= 1 => {
                let n = d.num_days();
                (if ar { words::count(n, Span::Day, lang) } else { format!("{n}d") }, words::count(n, Span::Day, lang))
            }
            Some(d) => {
                let n = d.num_hours().max(1);
                (if ar { words::count(n, Span::Hour, lang) } else { format!("{n}h") }, words::count(n, Span::Hour, lang))
            }
            None => (String::new(), String::new()),
        };

        let needs = account.recharge().map(|r| {
            let (package, fees) = r.split(look.vat_included);
            if package <= 0.0 {
                (pick(lang, "Next renewal", "الرصيد يكفي").to_string(), pick(lang, "Covered", "للتجديد").to_string())
            } else {
                let label = if look.vat_included { pick(lang, "Recharge", "اشحن") } else { pick(lang, "Recharge + taxes", "اشحن + ضرائب") };
                (label.to_string(), match fees {
                    Some(fees) => format!("{} + {}", format::money(package), egp(fees, lang)),
                    None => egp(package, lang),
                })
            }
        });
        let fees = usage.fees.iter().map(|f| (f.name_in(lang).to_string(), egp(f.amount(account.line, look.vat_included), lang))).collect();

        // A day early or more: a carrier's own rounding can say less.
        let early = runs_out.filter(|out| renews.is_none_or(|r| r - *out >= Duration::hours(24)));
        let mut mark = None;
        let mut foot = renews_text.clone();
        let low = account.alert_for(b, true).is_triggered(b);
        let mut warn = |text: String| {
            foot = text;
            mark = Some(Mark::Warning);
        };
        let stopped = usage.landline_stopped().filter(|_| !expired && !gone);
        if expired {
            let day = date.clone().unwrap_or_default();
            warn(if ar { format!("انتهت {day}") } else { format!("Ended {day}") });
        } else if gone {
            warn(pick(lang, "May have ended", "ربما انتهت").into());
        } else if let Some(landline) = stopped {
            // The internet has quota, and won't work.
            warn(words::landline_short(landline, lang).into());
        } else if let Some(state) = words::state_name(b.state, lang).filter(|_| matches!(b.state, BundleState::Frozen | BundleState::Inactive)) {
            warn(state.into());
        } else if remaining <= 0.0 {
            warn(pick(lang, "Used up", "نفدت").into());
        } else if account.last_error.is_some() {
            foot = age(usage.fetched_at, now, lang);
            mark = Some(Mark::Old);
        } else if let Some(out) = early {
            let day = words::date_short(out, lang);
            warn(if ar { format!("تنفد {day}") } else { format!("Runs out {day}") });
        }

        let stopped = stopped.is_some();
        let size = (b.total > 0.0).then(|| format::amount_short(if total >= 1000.0 { total.round() } else { total }, unit));
        let left_of = |t: &String| if ar { format!("من {t}") } else { format!("of {t}") };
        let of_short = size.as_ref().map(left_of);

        Some(Quota {
            carrier: account.carrier,
            lang,
            unit,
            name: account.display_name(),
            unit_name: words::unit_name(unit, lang),
            left: figure(remaining, unit),
            of: of_short.as_ref().map_or_else(|| words::left(unit, lang), |of| format!("{} {of}", words::left(unit, lang))),
            of_short: of_short.unwrap_or_else(|| words::left(unit, lang)),
            full: share(remaining),
            shares: parts.iter().map(|p| share(p.1)).collect(),
            parts,
            others,
            money_alone: match (&money, owed) {
                (Some(m), Some(_)) => format!("{money_label} {m}"),
                (Some(m), None) => m.clone(),
                (None, _) => renews_text.clone(),
            },
            money_short: match (owed, usage.balance_egp) {
                (Some(v), _) => format!("{money_label} {}", format::money(v)),
                (None, Some(v)) => with_unit(v, Unit::Egp, lang),
                (None, None) => renews_text.clone(),
            },
            money,
            money_label,
            renews: renews_text,
            renews_on: date,
            days_short: if ended { String::new() } else { days_short },
            days,
            needs,
            fees,
            safe: safe.filter(|_| !ended).map(|s| with_unit(s, unit, lang)),
            average: per_day.map(|a| with_unit(a, unit, lang)),
            foot,
            mark,
            low,
            ended,
            stopped,
        })
    }

    /// Every part, or as many as fit in `most` rows with the rest added up in the last.
    pub fn rows(&self, most: usize) -> Vec<Row> {
        let row = |(i, (name, left, total)): (usize, &(String, f64, f64))| Row {
            name: name.clone(),
            left: figure(*left, self.unit),
            total: Some(format::amount_short(*total, self.unit)),
            shade: i,
        };
        if self.parts.len() <= most {
            return self.parts.iter().enumerate().map(row).collect();
        }
        let most = most.max(1);
        let mut out: Vec<Row> = self.parts[..most - 1].iter().enumerate().map(row).collect();
        let rest = &self.parts[most - 1..];
        let name = if words::ar(self.lang) { format!("{} إضافات أخرى", rest.len()) } else { format!("{} more", rest.len()) };
        out.push(Row { name, left: figure(rest.iter().map(|r| r.1).sum(), self.unit), total: None, shade: most - 1 });
        out
    }

    /// Rows for a large widget: the parts, then the line's other bundles, eight in all.
    pub fn all_rows(&self) -> (Vec<Row>, Vec<Row>) {
        let others = self.others.len().min(8 - self.parts.len().min(5));
        let rows = self.rows(8 - others);
        let others = self.others[..others].iter().map(|(name, left, total)| Row { name: name.clone(), left: left.clone(), total: Some(total.clone()), shade: 0 }).collect();
        (rows, others)
    }

    /// Rows for the other payments, where a large widget with `count` rows has the room.
    pub fn fee_rows(&self, count: usize) -> Vec<Row> {
        let room = 8usize.saturating_sub(count);
        self.fees.iter().take(room).map(|(name, left)| Row { name: name.clone(), left: left.clone(), total: None, shade: 0 }).collect()
    }

    /// The money where it stands alone, or what stops the internet instead.
    pub fn alone(&self) -> &str {
        if self.stopped { &self.foot } else { &self.money_alone }
    }

    /// The money on a row `room` wide that ends with the days to the renewal: what it says,
    /// its size up to 12, and whether the days fit after it.
    pub fn money_and_days(&self, room: f32) -> (&str, f32, bool) {
        let days = if self.days_short.is_empty() { 0.0 } else { width(&self.days_short, 11.5, 600) + 7.0 };
        for says in [&self.money_alone, &self.money_short] {
            if let Some(size) = [12.0, 11.5, 11.0].into_iter().find(|s| width(says, *s, 750) + days <= room) {
                return (says, size, true);
            }
        }
        (&self.money_alone, 12.0, false)
    }

    /// The parts' amounts for a row `room` wide with `apart` between them, each with its
    /// colour, and their size, up to `most`. Three, or as many as fit with the rest added up
    /// in the last, after a plus if `plus`.
    pub fn amounts(&self, room: f32, most: f32, apart: f32, plus: bool) -> (Vec<(usize, String)>, f32) {
        let row = |count| -> Vec<(usize, String)> { self.rows(count).into_iter().map(|r| (r.shade, format!("{}{}", if plus && r.total.is_none() { "+" } else { "" }, r.left))).collect() };
        for count in [3, 2] {
            let row = row(count);
            let fits = |size: &f32| row.iter().map(|(_, says)| 10.5 + width(says, *size, 650) + apart).sum::<f32>() - apart <= room;
            if let Some(size) = [most, 11.0].into_iter().find(fits) {
                return (row, size);
            }
        }
        (row(1), 11.0)
    }

    /// "of 140", beside a row's amount.
    pub fn of_total(&self, row: &Row) -> Option<String> {
        row.total.as_ref().map(|t| if words::ar(self.lang) { format!("من {t}") } else { format!("of {t}") })
    }

    /// The three facts under a large tank: the renewal, what it takes, and what can be used a
    /// day. The average stands in for what isn't known.
    pub fn facts(&self) -> Vec<(String, String)> {
        let label = |en, ar| pick(self.lang, en, ar).to_string();
        let mut out = Vec::new();
        out.extend(self.renews_on.clone().map(|d| (label("Renews", "يتجدد"), d)));
        out.extend(self.needs.clone());
        out.extend(self.safe.clone().map(|s| (label("Safe a day", "المتاح في اليوم"), s)));
        if out.len() < 3 {
            out.extend(self.average.clone().map(|a| (label("Used a day", "المستخدم في اليوم"), a)));
        }
        out
    }
}

/// A label under a usage graph.
#[derive(Debug, Clone)]
pub(super) struct Tick {
    /// The bar or point it's under.
    pub at: usize,
    pub text: String,
    /// For narrow bars.
    pub tight: String,
}

/// What was used over a stretch, as a graph and in words.
#[derive(Clone)]
pub(super) struct Usage {
    pub by: By,
    unit: Unit,
    pub values: Vec<f64>,
    /// How many places the graph has; the values may stop at today.
    pub slots: usize,
    /// Yesterday, or the cycle before.
    pub before: Option<Vec<f64>>,
    /// Each cycle's quota, where it's known.
    pub quotas: Option<Vec<Option<f64>>>,
    /// The graph's highest value.
    pub top: f64,
    /// What was used, "5.8".
    pub used: String,
    /// "GB used today".
    pub label: String,
    /// "GB today", where that doesn't fit.
    pub brief: String,
    /// "+3.0 vs yesterday", "5.2 GB a day".
    pub short: String,
    pub facts: Vec<(String, String)>,
    pub ticks: Vec<Tick>,
    /// What [`Usage::before`] is called.
    pub key: &'static str,
    /// What can be used a day until the renewal.
    pub safe: Option<f64>,
    /// Which fact stands beside the name on a medium widget.
    pub beside: usize,
    pub busiest: usize,
}

const WEEKDAYS: [[&str; 2]; 7] = [["Mon", "الاثنين"], ["Tue", "الثلاثاء"], ["Wed", "الأربعاء"], ["Thu", "الخميس"], ["Fri", "الجمعة"], ["Sat", "السبت"], ["Sun", "الأحد"]];
const WEEKDAY_LETTERS: [[&str; 2]; 7] = [["M", "ن"], ["T", "ث"], ["W", "ر"], ["T", "خ"], ["F", "ج"], ["S", "س"], ["S", "ح"]];

/// "8 pm", or "20:00".
fn hour(h: u32, clock: Clock, lang: Lang) -> String {
    match clock {
        Clock::H24 => format!("{h:02}:00"),
        Clock::H12 => format!("{} {}", if h.is_multiple_of(12) { 12 } else { h % 12 }, if h < 12 { pick(lang, "am", "ص") } else { pick(lang, "pm", "م") }),
    }
}

/// Where the largest value is.
fn largest(values: &[f64]) -> usize {
    values.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(&a.0))).map_or(0, |(i, _)| i)
}

fn month(at: DateTime<Utc>, lang: Lang) -> String {
    words::month_short(at, lang)
}

impl Usage {
    pub fn of(account: &Account, by: By, look: &Look) -> Option<Usage> {
        let (lang, now) = (look.lang, look.now);
        let ar = words::ar(lang);
        let b = account.main_bundle()?;
        let unit = b.unit;
        let u = words::unit_name(unit, lang);
        let none = Ledger::default();
        let ledger = account.stats.ledger(&b.key).unwrap_or(&none);
        let today = local_date(now);
        let amount = |v: f64| with_unit(v, unit, lang);
        let known = |v: Option<f64>| v.map_or("–".to_string(), amount);
        let a_day = |v: f64| if ar { format!("{} في اليوم", amount(v)) } else { format!("{} a day", amount(v)) };
        let label = |en: &str, arabic: &str| if ar { format!("{u} {arabic}") } else { format!("{u} {en}") };
        let fact = |en, arabic, value: String| (pick(lang, en, arabic).to_string(), value);
        let used_days = |from: NaiveDate, to: NaiveDate| -> Vec<f64> { ledger.days(from, to).iter().map(|d| d.used).collect() };
        let Numbers { renews, per_day, safe, .. } = numbers(account, b, now);
        let cycle = b.starts_at.or(account.usage.as_ref().and_then(|u| u.cycle_start())).filter(|c| *c < now);

        let mut out = Usage {
            by,
            unit,
            values: Vec::new(),
            slots: 1,
            before: None,
            quotas: None,
            top: 0.0,
            used: String::new(),
            label: String::new(),
            brief: String::new(),
            short: String::new(),
            facts: Vec::new(),
            ticks: Vec::new(),
            key: "",
            safe: None,
            beside: 0,
            busiest: 0,
        };
        let sum;
        match by {
            By::Today => {
                let at = now.with_timezone(&Local).hour() as usize;
                let hours = |d| ledger.hours(d).unwrap_or([0.0; 24]);
                out.values = hours(today)[..=at].to_vec();
                out.slots = 24;
                let yesterday = today - Duration::days(1);
                let seen = ledger.first_day().is_some_and(|d| d <= yesterday);
                out.before = seen.then(|| hours(yesterday).to_vec());
                sum = out.values.iter().sum::<f64>();
                // Yesterday up to the same time.
                let same = local_time(yesterday, at as u32).map_or(now - Duration::hours(24), |h| h + Duration::minutes(i64::from(now.with_timezone(&Local).minute())));
                let by_now = seen.then(|| ledger.between(day_start(yesterday), same));
                out.label = label("used today", "مستخدمة اليوم");
                out.brief = label("today", "اليوم");
                out.short = match by_now {
                    Some(then) if figure(sum, unit) == figure(then, unit) => pick(lang, "Same as yesterday", "مثل أمس").into(),
                    Some(then) => {
                        let (more, by) = (sum >= then, figure((sum - then).abs(), unit));
                        if ar { format!("{} من أمس بـ {by}", if more { "أكثر" } else { "أقل" }) } else { format!("{}{by} vs yesterday", if more { "+" } else { "−" }) }
                    }
                    None => safe.map(|s| if ar { format!("المتاح {}", amount(s)) } else { format!("{} is safe", amount(s)) }).unwrap_or_default(),
                };
                out.busiest = largest(&out.values);
                let busiest = if sum > 0.0 { hour(out.busiest as u32, look.clock, lang) } else { "–".into() };
                out.facts = vec![
                    fact("Yesterday by now", "أمس حتى الآن", known(by_now)),
                    fact("Busiest hour", "أعلى ساعة", busiest),
                    fact("Safe a day", "المتاح في اليوم", known(safe)),
                ];
                out.ticks = [0u32, 6, 12, 18].map(|h| Tick { at: h as usize, text: hour(h, look.clock, lang), tight: String::new() }).into();
                out.key = pick(lang, "Yesterday", "أمس");
            }
            By::Week => {
                let from = today - Duration::days(6);
                out.values = used_days(from, today);
                out.slots = 7;
                sum = out.values.iter().sum::<f64>();
                out.label = label("in 7 days", "في 7 أيام");
                out.brief = out.label.clone();
                // Today counts for the part of it that's passed, and days before Klue had the
                // line don't.
                let since = ledger.first_day().map_or(day_start(from), |d| day_start(d.max(from)));
                let days = ((now - since).num_minutes() as f64 / 1440.0).max(1.0);
                out.short = a_day(sum / days);
                let day = |i: usize| (from + Duration::days(i as i64)).weekday().num_days_from_monday() as usize;
                out.busiest = largest(&out.values);
                let last_week = from - Duration::days(7);
                let before = ledger.first_day().is_some_and(|d| d <= last_week).then(|| used_days(last_week, from - Duration::days(1)).iter().sum());
                let busiest = if sum > 0.0 { format!("{}{} {}", WEEKDAYS[day(out.busiest)][usize::from(ar)], if ar { "،" } else { "," }, figure(out.values[out.busiest], unit)) } else { "–".into() };
                out.facts = vec![
                    fact("A day", "في اليوم", amount(sum / days)),
                    fact("Busiest", "الأعلى", busiest),
                    fact("Week before", "الأسبوع السابق", known(before)),
                ];
                out.ticks = (0..7).map(|i| Tick { at: i, text: WEEKDAYS[day(i)][usize::from(ar)].into(), tight: WEEKDAY_LETTERS[day(i)][usize::from(ar)].into() }).collect();
            }
            By::Cycle => {
                let start = cycle.unwrap_or(now - Duration::days(29));
                let first = local_date(start);
                let length = renews.map_or(30, |r| (local_date(r) - first).num_days()).clamp((today - first).num_days() + 1, 400) as usize;
                let last = ledger.cycles(cycle, now);
                let before = last.len().checked_sub(2).and_then(|i| last.get(i)).filter(|c| c.used > 0.0 && c.end - c.start > Duration::days(6));
                let mut values = used_days(first, today);
                let mut previous = before.map(|c| {
                    let from = local_date(c.start);
                    let to = local_date(c.end - Duration::seconds(1)).min(from + Duration::days(length as i64 - 1));
                    used_days(from, to)
                });
                // A quarter's days are too thin to see: weeks instead.
                let mut slots = length;
                if length > 45 {
                    let weeks = |v: &[f64]| v.chunks(7).map(|w| w.iter().sum()).collect::<Vec<f64>>();
                    values = weeks(&values);
                    previous = previous.map(|v| weeks(&v));
                    slots = length.div_ceil(7);
                } else {
                    out.safe = safe;
                }
                out.values = values;
                out.slots = slots.max(out.values.len());
                if let Some(v) = &mut previous {
                    v.resize(out.slots, 0.0);
                }
                out.before = previous;
                sum = b.used();
                out.label = label("used this cycle", "مستخدمة هذه الدورة");
                out.brief = label("this cycle", "هذه الدورة");
                let days = ((now - start).num_minutes() as f64 / 1440.0).max(1.0);
                let average = per_day.unwrap_or(sum / days);
                out.short = a_day(average);
                let then = before.map(|c| ledger.between(c.start, (c.start + (now - start)).min(c.end)));
                out.facts = vec![
                    fact("A day so far", "في اليوم", amount(average)),
                    fact("Safe a day", "المتاح في اليوم", known(safe)),
                    fact("Last cycle by now", "الدورة السابقة حتى الآن", known(then)),
                ];
                out.busiest = largest(&out.values);
                let tick = |at, text: String| Tick { at, tight: text.clone(), text };
                out.ticks = vec![tick(0, words::date_short(start, lang)), tick(out.values.len() - 1, pick(lang, "Today", "اليوم").into())];
                if let Some(r) = renews.filter(|r| *r > now) {
                    out.ticks.push(tick(out.slots - 1, words::date_short(r, lang)));
                }
                out.key = pick(lang, "Last cycle", "الدورة السابقة");
                out.beside = 1;
            }
            By::Cycles => {
                let mut cycles = ledger.cycles(cycle, now);
                cycles.drain(..cycles.len().saturating_sub(6));
                out.values = cycles.iter().map(|c| c.used).collect();
                let mut quotas: Vec<Option<f64>> = cycles.iter().map(|c| c.total.filter(|t| *t > 0.0)).collect();
                // The carrier's own figure, for the cycle under way.
                match out.values.last_mut() {
                    Some(last) => *last = b.used(),
                    None => out.values.push(b.used()),
                }
                quotas.resize(out.values.len(), None);
                if let Some(last) = quotas.last_mut() {
                    *last = Some(b.total).filter(|t| *t > 0.0);
                }
                out.quotas = Some(quotas);
                sum = b.used();
                out.label = label("used this cycle", "مستخدمة هذه الدورة");
                out.brief = label("this cycle", "هذه الدورة");
                let starts: Vec<DateTime<Utc>> = if cycles.is_empty() { vec![cycle.unwrap_or(now)] } else { cycles.iter().map(|c| c.start).collect() };
                // Months tell cycles apart, unless they're shorter.
                let short = starts.windows(2).any(|w| w[1] - w[0] < Duration::days(25));
                // Thirty days from the 1st end in the same month: two weeks in, they've parted.
                let same = starts.windows(2).any(|w| month(w[0], lang) == month(w[1], lang));
                let name = |at: DateTime<Utc>| {
                    let d = at.with_timezone(&Local);
                    if short { format!("{}/{}", d.day(), d.month()) } else { month(if same { at + Duration::days(14) } else { at }, lang) }
                };
                out.ticks = starts.iter().enumerate().map(|(i, at)| Tick { at: i, text: name(*at), tight: tight_month(&name(*at)) }).collect();
                usually(&mut out, sum, lang, &known);
                out.facts.push(fact("Quota now", "الباقة الآن", if b.total > 0.0 { format!("{} {u}", format::amount_short(b.total, unit)) } else { "–".into() }));
                out.key = pick(lang, "Quota", "الباقة");
            }
            By::Months => {
                let mut months = ledger.months(now);
                months.drain(..months.len().saturating_sub(6));
                out.values = months.iter().map(|m| m.used).collect();
                if out.values.is_empty() {
                    out.values.push(0.0);
                }
                sum = out.values[out.values.len() - 1];
                out.label = if ar { format!("{u} في {}", month(now, lang)) } else { format!("{u} in {}", words::month_long(now, lang)) };
                out.brief = label(&format!("in {}", month(now, lang)), &format!("في {}", month(now, lang)));
                let starts: Vec<DateTime<Utc>> = if months.is_empty() { vec![now] } else { months.iter().map(|m| m.start).collect() };
                out.ticks = starts.iter().enumerate().map(|(i, at)| Tick { at: i, text: month(*at, lang), tight: tight_month(&month(*at, lang)) }).collect();
                usually(&mut out, sum, lang, &known);
                let total = amount(out.values.iter().sum());
                let count = out.values.len();
                let all = if ar { format!("{count} شهور") } else { format!("{count} months") };
                out.facts.push(if count > 2 { (all, total) } else { fact("Safe a day", "المتاح في اليوم", known(safe)) });
            }
        }
        if out.columns() && out.by != By::Week {
            out.slots = out.values.len().max(3);
        }
        out.used = figure(sum, unit);
        let values = out.values.iter().chain(out.before.iter().flatten()).copied().chain(out.quotas.iter().flatten().filter_map(|q| *q));
        out.top = values.fold(0.0, f64::max).max(1e-6);
        Some(out)
    }

    /// Whether it's a few wide columns rather than a stretch of time.
    pub fn columns(&self) -> bool {
        matches!(self.by, By::Week | By::Cycles | By::Months)
    }

    pub fn figure(&self, v: f64) -> String {
        figure(v, self.unit)
    }

    /// The same in no more than `most` bars, each adding up its neighbours.
    pub fn fewer(&self, most: usize) -> Usage {
        let each = self.slots.div_ceil(most).max(1);
        let sum = |v: &[f64]| v.chunks(each).map(|c| c.iter().sum()).collect::<Vec<f64>>();
        let values = sum(&self.values);
        let before = self.before.as_deref().map(sum);
        let quotas = self.quotas.clone().filter(|_| each == 1);
        let top = values.iter().chain(before.iter().flatten()).copied().chain(quotas.iter().flatten().filter_map(|q| *q)).fold(1e-6, f64::max);
        Usage { values, before, quotas, top, slots: self.slots.div_ceil(each), ..self.clone() }
    }

    /// Which fact is about [`Usage::before`].
    pub fn fact_before(&self) -> usize {
        if self.by == By::Today { 0 } else { 2 }
    }
}

/// An English month's first letter; Arabic months stay whole, with every other left out.
fn tight_month(name: &str) -> String {
    if name.chars().any(|c| c.is_ascii_alphabetic()) { name.chars().take(1).collect() } else { name.to_string() }
}

/// The average before the one under way, and the largest: said the same of cycles and months.
fn usually(out: &mut Usage, sum: f64, lang: Lang, known: &dyn Fn(Option<f64>) -> String) {
    let ar = words::ar(lang);
    let past = &out.values[..out.values.len() - 1];
    let average = (!past.is_empty()).then(|| past.iter().sum::<f64>() / past.len() as f64);
    out.busiest = largest(&out.values);
    out.short = match average {
        Some(a) if ar => format!("عادةً {}", figure(a, out.unit)),
        Some(a) => format!("Usually {}", figure(a, out.unit)),
        None => String::new(),
    };
    let most = if sum > 0.0 || average.is_some() { format!("{}{} {}", out.ticks[out.busiest].text, if ar { "،" } else { "," }, figure(out.values[out.busiest], out.unit)) } else { "–".into() };
    out.facts = vec![(pick(lang, "Usually", "عادةً").to_string(), known(average)), (pick(lang, "Most", "الأعلى").to_string(), most)];
}
