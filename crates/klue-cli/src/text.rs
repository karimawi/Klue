//! How things are written: amounts, times, errors, and tables for the terminal.

use std::io::IsTerminal;

use chrono::{DateTime, Datelike, Local, Utc};
use klue_core::{
    Bundle, BundleKind, BundleState, Carrier, FetchError, LineType, Unit, format,
    store::{Clock, Group, Lang},
};
use klue_report::words;

pub fn carrier(c: Carrier) -> &'static str {
    words::carrier_name(c, Lang::En)
}

/// "Mobile", "Home internet" or "Landline".
pub fn line_kind(l: LineType) -> &'static str {
    words::line_name(l, Lang::En)
}

pub fn bundle_kind(k: BundleKind) -> &'static str {
    words::kind_name(k, Lang::En)
}

pub fn unit(u: Unit) -> &'static str {
    words::unit_name(u, Lang::En)
}

/// "Frozen", for a bundle that isn't simply usable.
pub fn state(s: BundleState) -> Option<&'static str> {
    words::state_name(s, Lang::En)
}

/// "12.5 GB", "300 min", "12.50 EGP".
pub fn quantity(v: f64, u: Unit) -> String {
    format!("{} {}", format::amount(v, u), unit(u))
}

/// "112.4 of 140 GB".
pub fn of(b: &Bundle) -> String {
    format!("{} of {} {}", format::amount(b.remaining, b.unit), format::amount_short(b.total, b.unit), unit(b.unit))
}

/// "80%" left.
pub fn percent(b: &Bundle) -> String {
    if b.total > 0.0 { format!("{:.0}%", b.remaining_pct()) } else { String::new() }
}

pub fn money(v: f64) -> String {
    format!("{} EGP", format::money(v))
}

fn local(t: DateTime<Utc>) -> DateTime<Local> {
    t.with_timezone(&Local)
}

/// "11 Dec 2026".
pub fn date(t: DateTime<Utc>) -> String {
    local(t).format("%-d %b %Y").to_string()
}

/// "Fri 11 Dec", with the year when it isn't this one.
pub fn day(t: DateTime<Utc>) -> String {
    let l = local(t);
    if l.year() == Local::now().year() { l.format("%a %-d %b").to_string() } else { l.format("%a %-d %b %Y").to_string() }
}

/// "14:07", or "2:07 PM".
pub fn time(t: DateTime<Utc>, clock: Clock) -> String {
    let l = local(t);
    match clock {
        Clock::H24 => l.format("%H:%M").to_string(),
        Clock::H12 => l.format("%-I:%M %p").to_string(),
    }
}

/// "Fri 11 Dec, 14:07".
pub fn when(t: DateTime<Utc>, clock: Clock) -> String {
    format!("{}, {}", day(t), time(t, clock))
}

/// An hour of the day and the next: "21:00–22:00", "9–10 PM".
pub fn hour_range(hour: u32, clock: Clock) -> String {
    let next = (hour + 1) % 24;
    match clock {
        Clock::H24 => format!("{hour:02}:00–{next:02}:00"),
        Clock::H12 => {
            let h = |h: u32| if h.is_multiple_of(12) { 12 } else { h % 12 };
            let half = |h: u32| if h < 12 { "AM" } else { "PM" };
            if half(hour) == half(next) { format!("{}–{} {}", h(hour), h(next), half(next)) } else { format!("{} {}–{} {}", h(hour), half(hour), h(next), half(next)) }
        }
    }
}

/// "just now", "5 min ago", "3 h ago", "2 days ago".
pub fn ago(t: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let s = (now - t).num_seconds();
    match s {
        ..60 => "just now".into(),
        60..3600 => format!("{} min ago", s / 60),
        3600..86_400 => format!("{} h ago", s / 3600),
        86_400..172_800 => "yesterday".into(),
        _ => format!("{} days ago", s / 86_400),
    }
}

/// "in 5 min", "in 3 h", "in 2 days".
pub fn until(t: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let s = (t - now).num_seconds();
    match s {
        ..0 => "now".into(),
        0..3600 => format!("in {} min", (s / 60).max(1)),
        3600..86_400 => format!("in {} h", s / 3600),
        86_400..172_800 => "tomorrow".into(),
        _ => format!("in {} days", s / 86_400),
    }
}

/// "3 days", "1 day", "5 hours" for a span of days.
pub fn days(d: f64) -> String {
    if d < 1.0 {
        let h = (d * 24.0).round().max(1.0) as i64;
        if h == 1 { "1 hour".into() } else { format!("{h} hours") }
    } else {
        let n = d.round() as i64;
        if n == 1 { "1 day".into() } else { format!("{n} days") }
    }
}

/// How long something has been going: "3 min", "5 hours", "2 days".
pub fn span(d: chrono::Duration) -> String {
    let minutes = d.num_minutes();
    if minutes < 60 { format!("{} min", minutes.max(1)) } else { days(minutes as f64 / 1440.0) }
}

/// "Home VPS · Klue Server 0.8.0", or "Klue Server 0.8.0" when it has no name of its own.
pub fn server_title(name: &str, version: &str, between: &str) -> String {
    let plain = format!("Klue Server {version}");
    let name = name.trim();
    if name.is_empty() || name.eq_ignore_ascii_case("Klue Server") { plain } else { format!("{name}{between}{plain}") }
}

/// "1.2 MB", "40 KB", "512 B".
pub fn bytes(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 { format!("{n} B") } else if value < 10.0 { format!("{value:.1} {}", UNITS[unit]) } else { format!("{value:.0} {}", UNITS[unit]) }
}

/// What went wrong signing in, in words.
pub fn fetch_error(e: &FetchError) -> String {
    match e {
        FetchError::BadCredentials => "The carrier didn't accept this number and password. Check them in its app, then try again.".into(),
        FetchError::CaptchaUnsolved => "The carrier asked for a captcha and Klue couldn't read it. Refresh to try again; at a terminal, you're asked to type it.".into(),
        FetchError::CaptchaRejected => "The carrier didn't accept the captcha code. Klue tries again with a new captcha at the next refresh.".into(),
        FetchError::CaptchaBlocked(until) => format!("The carrier paused sign-ins after too many attempts. Klue tries again after {}.", when(*until, Clock::H24)),
        FetchError::NoLine(LineType::Mobile) => "This account has no mobile line. If it's for home internet, add it as internet.".into(),
        FetchError::NoLine(LineType::Voice) => "This account has no landline.".into(),
        FetchError::NoLine(LineType::Landline) => "No landline is linked to this account, or it's linked to another one now.".into(),
        FetchError::Carrier(msg) => format!("The carrier said: {msg}"),
        FetchError::Network(_) if e.is_no_internet() => "This computer isn't connected to the internet. Try again once it's back.".into(),
        FetchError::Network(_) if e.is_server_no_internet() => "Klue Server isn't connected to the internet, so it can't reach the carrier now.".into(),
        FetchError::Network(detail) => format!("Couldn't reach the carrier ({detail}). Check the internet connection."),
        _ if e.no_quota().is_some() => format!(
            "{} shows no quota on this line. That usually means its package has expired: renew it{}",
            if e.no_quota() == Some(Carrier::We) { "WE" } else { "Orange" },
            if e.no_quota() == Some(Carrier::We) { " (the internet package, or WE Ardy), or use Salefny for 10 EGP until you do." } else { ", then refresh." },
        ),
        FetchError::Unexpected(detail) => format!("The carrier sent a response Klue didn't understand ({detail})."),
        FetchError::InvalidNumber(n) => format!("\"{n}\" isn't a number this kind of line has."),
        FetchError::Unsupported => "Klue can't read this carrier or kind of line yet.".into(),
        FetchError::AlreadyAdded { archived: false } => "This line is in Klue already.".into(),
        FetchError::AlreadyAdded { archived: true } => "This line is in Klue already, archived: klue-cli unarchive brings it back.".into(),
        FetchError::NoPassword => "The line's saved password is missing: remove the line and add it again.".into(),
    }
}

/// When `n` new lines' passwords didn't reach the credential store; `again` is how to
/// bring them back, "add it" or "import the file".
pub fn passwords_lost(n: usize, again: &str) -> String {
    let (what, lines, them) = if n == 1 { ("The password".to_string(), "the line", "it") } else { (format!("{n} passwords"), "those lines", "them") };
    format!("{what} couldn't be saved: this computer has no credential store Klue can use (on Linux, a Secret Service such as GNOME Keyring or KWallet). Until there's one, {lines} can't refresh; then remove {them} and {again} again.")
}

/// A short word for a failed refresh, for lists.
pub fn fetch_error_short(e: &FetchError) -> &'static str {
    match e {
        FetchError::BadCredentials => "wrong password",
        FetchError::CaptchaUnsolved | FetchError::CaptchaRejected => "captcha",
        FetchError::CaptchaBlocked(_) => "sign-ins paused",
        FetchError::Network(_) if e.is_no_internet() => "no internet",
        FetchError::Network(_) => "no connection",
        FetchError::NoPassword => "no password",
        FetchError::NoLine(_) => "line not found",
        _ if e.no_quota().is_some() => "no quota",
        _ => "failed",
    }
}

/// A Home tab's name: its own, "My lines" for the first until it's named, else "Group 2".
pub fn group_name(g: &Group, index: usize) -> String {
    match &g.name {
        Some(name) => name.clone(),
        None if g.id == Group::FIRST => "My lines".into(),
        None => format!("Group {}", index + 1),
    }
}

/// A bar `width` cells long at most, in eighths: how much `value` is of `max`.
pub fn bar(value: f64, max: f64, width: usize) -> String {
    if max <= 0.0 || value <= 0.0 {
        return String::new();
    }
    let eighths = ((value / max).min(1.0) * (width * 8) as f64).round().max(1.0) as usize;
    let partial = ["", "▏", "▎", "▍", "▌", "▋", "▊", "▉"];
    format!("{}{}", "█".repeat(eighths / 8), partial[eighths % 8])
}

/// A sparkline of hours: one cell each, taller for more.
pub fn spark(values: &[f64], max: f64) -> String {
    let levels = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    values
        .iter()
        .map(|v| {
            if *v <= 0.0 || max <= 0.0 {
                '·'
            } else {
                levels[(((v / max) * 7.0).round() as usize).min(7)]
            }
        })
        .collect()
}

/// How wide `s` shows in a terminal: one cell a character, none for combining marks.
pub fn width(s: &str) -> usize {
    s.chars().filter(|c| !matches!(*c as u32, 0x0300..=0x036F | 0x064B..=0x065F | 0x0670 | 0x200B..=0x200F | 0xFE00..=0xFE0F)).count()
}

/// Styles for the terminal, when it shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Plain,
    Bold,
    Dim,
    Red,
    Yellow,
    Green,
}

/// Whether stdout shows colours: a terminal, and NO_COLOR isn't set.
pub fn colours() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let terminal = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
        // The Windows console shows escape codes as they are, unless it's Windows Terminal.
        terminal && (!cfg!(windows) || std::env::var_os("WT_SESSION").is_some())
    })
}

pub fn paint(text: &str, style: Style) -> String {
    let code = match style {
        Style::Plain => return text.to_string(),
        Style::Bold => "1",
        Style::Dim => "2",
        Style::Red => "31",
        Style::Yellow => "33",
        Style::Green => "32",
    };
    if colours() && !text.is_empty() { format!("\x1b[{code}m{text}\x1b[0m") } else { text.to_string() }
}

/// Columns, lined up.
#[derive(Default)]
pub struct Table {
    rows: Vec<Vec<(String, Style)>>,
    /// Columns lined up on the right, for numbers.
    right: Vec<usize>,
    indent: usize,
}

impl Table {
    pub fn new() -> Table {
        Table::default()
    }

    pub fn indent(mut self, n: usize) -> Table {
        self.indent = n;
        self
    }

    pub fn right(mut self, columns: &[usize]) -> Table {
        self.right = columns.to_vec();
        self
    }

    pub fn head(&mut self, cells: &[&str]) {
        self.rows.push(cells.iter().map(|c| (c.to_string(), Style::Dim)).collect());
    }

    pub fn row(&mut self, cells: Vec<(String, Style)>) {
        self.rows.push(cells);
    }

    pub fn print(&self) {
        let columns = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        let widths: Vec<usize> = (0..columns).map(|i| self.rows.iter().filter_map(|r| r.get(i)).map(|(t, _)| width(t)).max().unwrap_or(0)).collect();
        for row in &self.rows {
            let mut line = " ".repeat(self.indent);
            let last = row.iter().rposition(|(t, _)| !t.is_empty()).unwrap_or(0);
            for (i, (text, style)) in row.iter().enumerate().take(last + 1) {
                let gap = " ".repeat(widths[i].saturating_sub(width(text)));
                if self.right.contains(&i) {
                    line.push_str(&gap);
                    line.push_str(&paint(text, *style));
                } else {
                    line.push_str(&paint(text, *style));
                    if i < last {
                        line.push_str(&gap);
                    }
                }
                if i < last {
                    line.push_str("  ");
                }
            }
            println!("{line}");
        }
    }
}

/// A cell, as it is.
pub fn cell(text: impl Into<String>) -> (String, Style) {
    (text.into(), Style::Plain)
}

pub fn styled(text: impl Into<String>, style: Style) -> (String, Style) {
    (text.into(), style)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_and_sparks_scale_to_the_largest() {
        assert_eq!(bar(10.0, 10.0, 4), "████");
        assert_eq!(bar(5.0, 10.0, 4), "██");
        assert_eq!(bar(0.0, 10.0, 4), "");
        assert_eq!(bar(0.01, 10.0, 4), "▏", "anything used shows");
        assert_eq!(spark(&[0.0, 1.0, 8.0], 8.0), "·▂█");
    }

    #[test]
    fn hours_read_in_either_clock() {
        assert_eq!(hour_range(21, Clock::H24), "21:00–22:00");
        assert_eq!(hour_range(23, Clock::H24), "23:00–00:00");
        assert_eq!(hour_range(21, Clock::H12), "9–10 PM");
        assert_eq!(hour_range(11, Clock::H12), "11 AM–12 PM");
        assert_eq!(hour_range(0, Clock::H12), "12–1 AM");
    }

    #[test]
    fn arabic_marks_take_no_room() {
        assert_eq!(width("Home"), 4);
        assert_eq!(width("مُحَمَّد"), 4);
    }
}
