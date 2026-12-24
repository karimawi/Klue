//! What images and reports say, in English and Arabic, worded as the app words it.

use chrono::{DateTime, Datelike, Local, Timelike, Utc};
use klue_core::{
    BundleKind, BundleState, Carrier, Consumption, Fee, FetchError, Landline, LandlineState, LineType, Unit,
    store::{Clock, Lang},
};

pub(crate) fn ar(lang: Lang) -> bool {
    lang == Lang::Ar
}

/// Keeps a phone number's groups in order inside Arabic text.
pub fn ltr(s: &str) -> String {
    format!("\u{202A}{s}\u{202C}")
}

/// `(english, arabic)` in the language asked for.
pub fn pick(lang: Lang, en: &'static str, ar_: &'static str) -> &'static str {
    if ar(lang) { ar_ } else { en }
}

pub fn carrier_name(c: Carrier, lang: Lang) -> &'static str {
    match c {
        Carrier::We => pick(lang, "WE", "وي"),
        Carrier::Vodafone => pick(lang, "Vodafone", "فودافون"),
        Carrier::Orange => pick(lang, "Orange", "أورنج"),
        Carrier::Etisalat => pick(lang, "e&", "إي آند"),
    }
}

pub fn line_name(line: LineType, lang: Lang) -> &'static str {
    match line {
        LineType::Mobile => pick(lang, "Mobile", "موبايل"),
        LineType::Landline => pick(lang, "Home internet", "إنترنت منزلي"),
        LineType::Voice => pick(lang, "Landline", "خط أرضي"),
    }
}

pub fn kind_name(kind: BundleKind, lang: Lang) -> &'static str {
    match kind {
        BundleKind::Data => pick(lang, "Data", "إنترنت"),
        BundleKind::Addon => pick(lang, "Add-on", "إضافة"),
        BundleKind::Minutes => pick(lang, "Minutes", "دقائق"),
        BundleKind::Social => pick(lang, "Social data", "سوشيال"),
        BundleKind::Flex => pick(lang, "Flex", "فليكس"),
        BundleKind::Sms => pick(lang, "SMS", "رسائل"),
        BundleKind::Other => pick(lang, "Bundle", "باقة"),
    }
}

pub fn unit_name(unit: Unit, lang: Lang) -> &'static str {
    match unit {
        Unit::Gb => pick(lang, "GB", "جيجا"),
        Unit::Mb => pick(lang, "MB", "ميجا"),
        Unit::Minutes => pick(lang, "min", "دقيقة"),
        Unit::Sms => pick(lang, "SMS", "رسالة"),
        Unit::Flex => pick(lang, "Flex", "فليكس"),
        Unit::Units => pick(lang, "units", "وحدة"),
        Unit::Egp => pick(lang, "EGP", "جنيه"),
    }
}

/// "GB left" beside a figure.
pub fn left(unit: Unit, lang: Lang) -> String {
    if ar(lang) { format!("{} متبقية", unit_name(unit, lang)) } else { format!("{} left", unit_name(unit, lang)) }
}

/// "Frozen" for a bundle that isn't simply usable.
pub fn state_name(state: BundleState, lang: Lang) -> Option<&'static str> {
    match state {
        BundleState::Active => None,
        BundleState::Borrowed => Some(pick(lang, "Borrowed", "سلفة")),
        BundleState::Frozen => Some(pick(lang, "Frozen", "مجمدة")),
        BundleState::Inactive => Some(pick(lang, "Not active", "غير مفعلة")),
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Span {
    Minute,
    Hour,
    Day,
}

/// "13 days" / "13 يوم", with Arabic's dual and plural forms.
pub(crate) fn count(n: i64, span: Span, lang: Lang) -> String {
    if !ar(lang) {
        return match span {
            Span::Minute => format!("{n} min"),
            Span::Hour => format!("{n} {}", if n == 1 { "hour" } else { "hours" }),
            Span::Day => format!("{n} {}", if n == 1 { "day" } else { "days" }),
        };
    }
    let (one, two, few, many) = match span {
        Span::Minute => ("دقيقة", "دقيقتين", "دقائق", "دقيقة"),
        Span::Hour => ("ساعة", "ساعتين", "ساعات", "ساعة"),
        Span::Day => ("يوم", "يومين", "أيام", "يوم"),
    };
    match n {
        1 => one.into(),
        2 => two.into(),
        3..=10 => format!("{n} {few}"),
        _ => format!("{n} {many}"),
    }
}

/// "5 min", "3 hours", "2 days": how long ago, roughly.
pub fn ago(d: chrono::Duration, lang: Lang) -> String {
    let mins = d.num_minutes().max(1);
    if mins < 60 {
        count(mins, Span::Minute, lang)
    } else if mins < 48 * 60 {
        count(mins / 60, Span::Hour, lang)
    } else {
        count(mins / (24 * 60), Span::Day, lang)
    }
}

pub fn renews_in(at: DateTime<Utc>, now: DateTime<Utc>, lang: Lang) -> String {
    match (at - now).num_days().max(0) {
        0 => pick(lang, "Renews today", "يتجدد اليوم").into(),
        days if ar(lang) => format!("يتجدد خلال {}", count(days, Span::Day, lang)),
        days => format!("Renews in {}", count(days, Span::Day, lang)),
    }
}

pub fn ends_in(at: DateTime<Utc>, now: DateTime<Utc>, lang: Lang) -> String {
    match (at - now).num_days().max(0) {
        0 => pick(lang, "Ends today", "تنتهي اليوم").into(),
        days if ar(lang) => format!("تنتهي خلال {}", count(days, Span::Day, lang)),
        days => format!("Ends in {}", count(days, Span::Day, lang)),
    }
}

/// "in 13 days, 4 hrs" under a date.
pub fn in_days(at: DateTime<Utc>, now: DateTime<Utc>, lang: Lang) -> String {
    let left = at - now;
    let (days, hours) = (left.num_days().max(0), (left.num_hours() % 24).max(0));
    match (ar(lang), days) {
        (false, 0) => format!("in {}", count(hours, Span::Hour, lang)),
        (false, _) => format!("in {}", count(days, Span::Day, lang)),
        (true, 0) => format!("بعد {}", count(hours, Span::Hour, lang)),
        (true, _) => format!("بعد {}", count(days, Span::Day, lang)),
    }
}

const MONTHS_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_AR: [&str; 12] = ["يناير", "فبراير", "مارس", "أبريل", "مايو", "يونيو", "يوليو", "أغسطس", "سبتمبر", "أكتوبر", "نوفمبر", "ديسمبر"];
const DAYS_EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const DAYS_AR: [&str; 7] = ["الاثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة", "السبت", "الأحد"];

/// "Thu, 10 December 2026".
pub fn date_long(at: DateTime<Utc>, lang: Lang) -> String {
    let d = at.with_timezone(&Local);
    let (wd, m) = (d.weekday().num_days_from_monday() as usize, d.month0() as usize);
    if ar(lang) {
        format!("{}، {} {} {}", DAYS_AR[wd], d.day(), MONTHS_AR[m], d.year())
    } else {
        format!("{}, {} {} {}", DAYS_EN[wd], d.day(), MONTHS_EN[m], d.year())
    }
}

/// "10 Dec".
pub fn date_short(at: DateTime<Utc>, lang: Lang) -> String {
    let d = at.with_timezone(&Local);
    let m = d.month0() as usize;
    if ar(lang) { format!("{} {}", d.day(), MONTHS_AR[m]) } else { format!("{} {}", d.day(), &MONTHS_EN[m][..3]) }
}

/// "Dec".
pub(crate) fn month_short(at: DateTime<Utc>, lang: Lang) -> String {
    let m = at.with_timezone(&Local).month0() as usize;
    if ar(lang) { MONTHS_AR[m].into() } else { MONTHS_EN[m][..3].into() }
}

/// "December".
pub(crate) fn month_long(at: DateTime<Utc>, lang: Lang) -> String {
    let m = at.with_timezone(&Local).month0() as usize;
    if ar(lang) { MONTHS_AR[m] } else { MONTHS_EN[m] }.into()
}

/// "1 – 28 November 2026", or across months "28 Oct – 28 Nov 2026".
pub fn date_range(from: DateTime<Utc>, to: DateTime<Utc>, lang: Lang) -> String {
    let (a, b) = (from.with_timezone(&Local), to.with_timezone(&Local));
    let months = if ar(lang) { MONTHS_AR } else { MONTHS_EN };
    if a.month() == b.month() && a.year() == b.year() {
        format!("{} – {} {} {}", a.day(), b.day(), months[b.month0() as usize], b.year())
    } else {
        format!("{} – {} {}", date_short(from, lang), date_short(to, lang), b.year())
    }
}

/// "Calls: 187 min", and what they took from the balance when they took anything.
pub fn calls(c: &Consumption, lang: Lang) -> Option<String> {
    let n = klue_core::format::grouped(c.calls?.ceil(), 0);
    let cost = c.calls_egp.filter(|e| *e > 0.0).map(klue_core::format::money);
    Some(match (lang == Lang::Ar, cost) {
        (false, None) => format!("Calls: {n} min"),
        (false, Some(m)) => format!("Calls: {n} min · {m} EGP"),
        (true, None) => format!("المكالمات: {n} دقيقة"),
        (true, Some(m)) => format!("المكالمات: {n} دقيقة · {m} جنيه"),
    })
}

/// "10.00 EGP".
pub fn egp(v: f64, lang: Lang) -> String {
    format!("{} {}", klue_core::format::money(v), pick(lang, "EGP", "جنيه"))
}

/// Under a balance: "Recharge 107.93 EGP + taxes to renew", or with taxes "Recharge 154.19 EGP
/// to renew, taxes included"; "Enough for the next renewal" when the balance covers it. With
/// other payments on the line, "Recharge 395.00 EGP + 10.00 EGP + taxes to renew". `short` is
/// for the report's narrow columns: "Recharge 107.93 + taxes".
pub fn recharge(needed: klue_core::Recharge, with_taxes: bool, short: bool, lang: Lang) -> String {
    let amount = needed.amount(with_taxes);
    if amount <= 0.0 {
        return pick(lang, if short { "Enough to renew" } else { "Enough for the next renewal" }, if short { "يكفي للتجديد" } else { "الرصيد يكفي للتجديد القادم" }).into();
    }
    let one = |v: f64| if short { klue_core::format::money(v) } else { egp(v, lang) };
    let m = match needed.split(with_taxes) {
        (package, Some(fees)) => format!("{} + {}", one(package), one(fees)),
        (all, None) => one(all),
    };
    match (ar(lang), with_taxes, short) {
        (false, false, false) => format!("Recharge {m} + taxes to renew"),
        (false, true, false) => format!("Recharge {m} to renew, taxes included"),
        (true, false, false) => format!("اشحن {m} + الضرائب للتجديد"),
        (true, true, false) => format!("اشحن {m} شاملة الضرائب للتجديد"),
        (false, false, true) => format!("Recharge {m} + taxes"),
        (false, true, true) => format!("Recharge {m} with taxes"),
        (true, false, true) => format!("اشحن {m} + الضرائب"),
        (true, true, true) => format!("اشحن {m} بالضرائب"),
    }
}

/// The recharge in the least room, for where it stands under a balance in a narrow column:
/// the amounts, and the taxes on a line of their own.
pub fn recharge_in_two(needed: klue_core::Recharge, with_taxes: bool, lang: Lang) -> Option<(String, &'static str)> {
    let (package, fees) = needed.split(with_taxes);
    let m = format!("{} + {}", klue_core::format::money(package), klue_core::format::money(fees?));
    Some((if ar(lang) { format!("اشحن {m}") } else { format!("Recharge {m}") }, if with_taxes { pick(lang, "taxes included", "شاملة الضرائب") } else { pick(lang, "+ taxes", "+ الضرائب") }))
}

/// "due 2 Jan", or "was due 17 Dec" when its day passed without the balance covering it.
pub fn due(fee: &Fee, now: DateTime<Utc>, lang: Lang) -> Option<String> {
    let day = date_short(fee.due_at?, lang);
    Some(match (fee.is_late(now), ar(lang)) {
        (true, false) => format!("was due {day}"),
        (true, true) => format!("استُحق في {day}"),
        (false, false) => format!("due {day}"),
        (false, true) => format!("يُستحق في {day}"),
    })
}

/// What else a line pays for: "PREMIUM Router: 10.00 EGP, was due 17 Dec".
pub fn fee(fee: &Fee, line: LineType, with_taxes: bool, now: DateTime<Utc>, lang: Lang) -> String {
    let due = due(fee, now, lang).map(|d| format!("{} {d}", pick(lang, ",", "،"))).unwrap_or_default();
    // Keeps the amount after a Latin name in Arabic, on the name's own side of it.
    let mark = pick(lang, "", "\u{200F}");
    format!("{}{mark}: {}{due}", fee.name_in(lang), egp(fee.amount(line, with_taxes), lang))
}

/// Above them.
pub fn other_payments(lang: Lang) -> &'static str {
    pick(lang, "Other payments", "مدفوعات أخرى")
}

/// On a home internet line whose landline has stopped: "The internet won't work until WE Ardy
/// is renewed".
pub fn landline_stops(landline: &Landline, lang: Lang) -> &'static str {
    match (landline.state, ar(lang)) {
        (LandlineState::Suspended, false) => "The internet won’t work: its landline is suspended",
        (LandlineState::Suspended, true) => "الإنترنت لن يعمل: الخط الأرضي موقوف",
        (_, false) => "The internet won’t work until WE Ardy is renewed",
        (_, true) => "الإنترنت لن يعمل حتى تُجدَّد باقة WE أرضي",
    }
}

/// The same in a line's card or row.
pub fn landline_brief(landline: &Landline, lang: Lang) -> &'static str {
    match landline.state {
        LandlineState::Suspended => pick(lang, "No internet: the landline is suspended", "لا إنترنت: الخط الأرضي موقوف"),
        _ => pick(lang, "No internet until WE Ardy is renewed", "لا إنترنت حتى تُجدَّد باقة WE أرضي"),
    }
}

/// The whole sentence, and what renewing it takes when that's known.
pub fn landline(landline: &Landline, with_taxes: bool, lang: Lang) -> String {
    let says = landline_stops(landline, lang);
    let taxes = if with_taxes { "" } else { pick(lang, " + taxes", " + الضرائب") };
    match landline.recharge.map(|r| r.amount(with_taxes)).filter(|a| *a > 0.0) {
        Some(a) if ar(lang) => format!("{says} (اشحن الخط الأرضي {}{taxes})", egp(a, lang)),
        Some(a) => format!("{says} (recharge the landline {}{taxes})", egp(a, lang)),
        None => says.into(),
    }
}

/// The same in a few words, for widgets and the tray's quick view.
pub fn landline_short(landline: &Landline, lang: Lang) -> &'static str {
    match landline.state {
        LandlineState::Suspended => pick(lang, "Ardy suspended", "الأرضي موقوف"),
        _ => pick(lang, "Renew WE Ardy", "جدّد WE أرضي"),
    }
}

/// "70.00 EGP + taxes owed" without taxes, "79.80 EGP owed" with them. `short` leaves out the
/// pounds, for the report's narrow columns.
pub fn owed(amount: f64, with_taxes: bool, short: bool, lang: Lang) -> String {
    let m = klue_core::format::money(amount);
    let egp = if short { String::new() } else { format!(" {}", pick(lang, "EGP", "جنيه")) };
    let taxes = if with_taxes { "" } else { pick(lang, " + taxes", " + الضرائب") };
    if ar(lang) { format!("مستحق {m}{egp}{taxes}") } else { format!("{m}{egp}{taxes} owed") }
}

/// What went wrong the last time a line was checked, in a few words.
pub fn problem(e: &FetchError, lang: Lang) -> &'static str {
    match e {
        FetchError::BadCredentials => pick(lang, "Password not accepted", "كلمة المرور غير صحيحة"),
        FetchError::CaptchaUnsolved => pick(lang, "Captcha needed", "مطلوب رمز تحقق"),
        FetchError::CaptchaRejected => pick(lang, "Captcha not accepted", "لم يُقبل رمز التحقق"),
        FetchError::CaptchaBlocked(_) => pick(lang, "Sign-ins paused", "تسجيل الدخول متوقف مؤقتاً"),
        FetchError::NoLine(_) => pick(lang, "Line not found", "الخط غير موجود"),
        FetchError::Network(_) => pick(lang, "No connection", "لا يوجد اتصال"),
        FetchError::InvalidNumber(_) => pick(lang, "Check the number", "رقم غير صحيح"),
        FetchError::NoPassword => pick(lang, "Password missing", "كلمة المرور غير محفوظة"),
        FetchError::Unsupported => pick(lang, "Not supported yet", "غير مدعوم بعد"),
        _ if e.no_quota().is_some() => pick(lang, "Package may have expired", "ربما انتهت الباقة"),
        FetchError::Carrier(_) | FetchError::Unexpected(_) | FetchError::AlreadyAdded { .. } => pick(lang, "Carrier error", "خطأ من الشركة"),
    }
}

/// "Last refresh failed: No connection · 09:41", with the day when it wasn't today.
pub fn refresh_failed(e: &FetchError, tried: Option<DateTime<Utc>>, now: DateTime<Utc>, clock: Clock, lang: Lang) -> String {
    let lead = format!("{}: {}", pick(lang, "Last refresh failed", "فشل آخر تحديث"), problem(e, lang));
    match tried {
        Some(at) => {
            let today = at.with_timezone(&Local).date_naive() == now.with_timezone(&Local).date_naive();
            let when = if today { time(at, clock, lang) } else { format!("{} {}", date_short(at, lang), time(at, clock, lang)) };
            format!("{lead} · {when}")
        }
        None => lead,
    }
}

/// "09:42" or "9:42 AM" (ص/م in Arabic).
pub fn time(at: DateTime<Utc>, clock: Clock, lang: Lang) -> String {
    let d = at.with_timezone(&Local);
    match clock {
        Clock::H24 => format!("{:02}:{:02}", d.hour(), d.minute()),
        Clock::H12 => {
            let (pm, h) = d.hour12();
            let mark = match (ar(lang), pm) {
                (false, false) => "AM",
                (false, true) => "PM",
                (true, false) => "ص",
                (true, true) => "م",
            };
            format!("{h}:{:02} {mark}", d.minute())
        }
    }
}

/// "28 November 2026, 09:42".
pub fn stamp(at: DateTime<Utc>, clock: Clock, lang: Lang) -> String {
    let d = at.with_timezone(&Local);
    let months = if ar(lang) { MONTHS_AR } else { MONTHS_EN };
    format!("{} {} {}، {}", d.day(), months[d.month0() as usize], d.year(), time(at, clock, lang)).replace('،', if ar(lang) { "،" } else { "," })
}

/// A line speed: "30 Mbps", "256 Kbps".
pub fn speed(kbps: u32, lang: Lang) -> String {
    let (n, mbps) = klue_core::format::speed(kbps);
    match (ar(lang), mbps) {
        (false, true) => format!("Up to {n} Mbps"),
        (false, false) => format!("Up to {n} Kbps"),
        (true, true) => format!("حتى {n} ميجابت/ث"),
        (true, false) => format!("حتى {n} كيلوبت/ث"),
    }
}

/// "Generated by Klue · Home VPS · 28 November 2026, 09:42", in pieces: what comes before
/// "Klue", then what follows it.
pub fn generated(server: Option<&str>, at: DateTime<Utc>, clock: Clock, lang: Lang) -> (&'static str, Vec<String>) {
    let mut rest: Vec<String> = server.map(String::from).into_iter().collect();
    rest.push(stamp(at, clock, lang));
    (pick(lang, "Generated by", "أُنشئ بواسطة"), rest)
}
