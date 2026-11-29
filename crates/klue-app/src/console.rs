//! The debug console's log (`--debug`): every tracing event, kept in memory, oldest
//! dropped first, with Klue Server's own log among them while connected to one.

use std::{
    collections::VecDeque,
    fmt::Write as _,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use chrono::{DateTime, Local};
use tracing::{Level, field::Field};
use tracing_subscriber::{layer::Context, registry::LookupSpan};

/// Lines kept.
const CAP: usize = 20_000;
/// Longer messages are cut.
const MAX_TEXT: usize = 4_000;

static LINES: Mutex<VecDeque<Line>> = Mutex::new(VecDeque::new());
/// Bumped on every change, so the console knows when to re-read.
static REVISION: AtomicU64 = AtomicU64::new(0);
static ENABLED: AtomicBool = AtomicBool::new(false);
/// Never shown: the server's secret, which is also in its key.
static HIDDEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Fetching the server's log happens in a span of this name; what's logged inside it (the
/// HTTP client's own lines, every two seconds) is left out.
pub const QUIET: &str = "server_log";

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub at: DateTime<Local>,
    pub level: Level,
    pub target: String,
    pub text: String,
    /// From Klue Server's log.
    pub server: bool,
}

impl Line {
    /// The line as copied to the clipboard.
    pub fn plain(&self) -> String {
        let from = if self.server { "☁ " } else { "" };
        format!("{from}{} {:>5} {}: {}", self.at.format("%H:%M:%S%.3f"), self.level, self.target, self.text)
    }
}

/// Turned on with `--debug`.
pub fn enable() {
    ENABLED.store(true, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Keeps `secret` out of the console from now on.
pub fn hide(secret: &str) {
    if secret.len() >= 6
        && let Ok(mut hidden) = HIDDEN.lock()
        && !hidden.iter().any(|h| h == secret)
    {
        hidden.push(secret.to_string());
    }
}

fn scrub(mut text: String) -> String {
    if let Ok(hidden) = HIDDEN.lock() {
        for secret in hidden.iter() {
            if text.contains(secret.as_str()) {
                text = text.replace(secret.as_str(), "•••");
            }
        }
    }
    text
}

/// A tracing layer that records every event.
pub struct Capture;

impl<S: tracing::Subscriber + for<'a> LookupSpan<'a>> tracing_subscriber::Layer<S> for Capture {
    fn on_event(&self, event: &tracing::Event<'_>, ctx: Context<'_, S>) {
        if ctx.event_scope(event).is_some_and(|mut scope| scope.any(|span| span.name() == QUIET)) {
            return;
        }
        let meta = event.metadata();
        let mut text = Text::default();
        event.record(&mut text);
        // Events from the `log` crate name their real source in a field.
        let target = text.log_target.take().unwrap_or_else(|| meta.target().to_string());
        let mut text = text.finish();
        if text.len() > MAX_TEXT {
            let cut = (0..=MAX_TEXT).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
            let more = text.len() - cut;
            text.truncate(cut);
            let _ = write!(text, "… ({more} more bytes)");
        }
        push(Line { at: Local::now(), level: *meta.level(), target, text: scrub(text), server: false });
    }
}

/// Lines from Klue Server's log, put among this computer's by their time.
pub fn push_server(new: Vec<Line>) {
    if new.is_empty() {
        return;
    }
    if let Ok(mut lines) = LINES.lock() {
        for mut line in new {
            line.text = scrub(line.text);
            let at = lines.partition_point(|l| l.at <= line.at);
            lines.insert(at, line);
            if lines.len() > CAP {
                lines.pop_front();
            }
        }
    }
    REVISION.fetch_add(1, Ordering::Relaxed);
}

fn push(line: Line) {
    if let Ok(mut lines) = LINES.lock() {
        if lines.len() >= CAP {
            lines.pop_front();
        }
        lines.push_back(line);
    }
    REVISION.fetch_add(1, Ordering::Relaxed);
}

pub fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}

/// The last `limit` lines that pass `keep`, oldest first.
pub fn lines(limit: usize, keep: impl Fn(&Line) -> bool) -> Vec<Line> {
    let Ok(lines) = LINES.lock() else { return Vec::new() };
    let mut picked: Vec<Line> = lines.iter().rev().filter(|l| keep(l)).take(limit).cloned().collect();
    picked.reverse();
    picked
}

pub fn clear() {
    if let Ok(mut lines) = LINES.lock() {
        lines.clear();
    }
    REVISION.fetch_add(1, Ordering::Relaxed);
}

/// An event's message followed by its other fields as `name=value`.
#[derive(Default)]
struct Text {
    message: String,
    fields: String,
    log_target: Option<String>,
}

impl Text {
    fn finish(self) -> String {
        if self.fields.is_empty() { self.message } else { format!("{}{}", self.message, self.fields) }
    }
}

impl tracing::field::Visit for Text {
    fn record_str(&mut self, field: &Field, value: &str) {
        match field.name() {
            "message" => self.message.push_str(value),
            "log.target" => self.log_target = Some(value.to_string()),
            "log.module_path" | "log.file" | "log.line" => {}
            name => {
                let _ = write!(self.fields, " {name}={value}");
            }
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        match field.name() {
            "message" => {
                let _ = write!(self.message, "{value:?}");
            }
            "log.target" => self.log_target = Some(format!("{value:?}").trim_matches('"').to_string()),
            "log.module_path" | "log.file" | "log.line" => {}
            name => {
                let _ = write!(self.fields, " {name}={value:?}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use tracing_subscriber::layer::SubscriberExt;

    use super::*;

    #[test]
    fn records_events_with_their_fields_and_keeps_the_newest() {
        let subscriber = tracing_subscriber::registry().with(Capture);
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(count = 3, "background refresh");
            tracing::warn!("couldn't play {}", "negative.wav");
        });
        let mine = lines(10, |l| l.target.contains("console"));
        let texts: Vec<_> = mine.iter().map(|l| (l.level, l.text.as_str())).collect();
        assert!(texts.contains(&(Level::INFO, "background refresh count=3")));
        assert!(texts.contains(&(Level::WARN, "couldn't play negative.wav")));
        // The other test shares the log and may add its line after these.
        let warning = mine.iter().find(|l| l.text.starts_with("couldn't play")).unwrap();
        assert!(warning.plain().contains(" WARN "));
    }

    #[test]
    fn server_lines_go_in_by_time_and_lines_fetching_them_are_left_out() {
        let subscriber = tracing_subscriber::registry().with(Capture);
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!("sorting: first here");
            tracing::info_span!(QUIET).in_scope(|| tracing::debug!("sorting: reuse idle connection"));
            std::thread::sleep(std::time::Duration::from_millis(2));
            tracing::info!("sorting: second here");
        });
        let mine = lines(10, |l| l.text.starts_with("sorting: "));
        assert_eq!(mine.len(), 2);
        let between = mine[0].at + (mine[1].at - mine[0].at) / 2;
        hide("s3cr3t-of-the-server");
        push_server(vec![Line { at: between, level: Level::INFO, target: "klue_server::sync".into(), text: "sorting: on the server s3cr3t-of-the-server".into(), server: true }]);
        let texts: Vec<String> = lines(10, |l| l.text.starts_with("sorting: ")).iter().map(Line::plain).collect();
        assert_eq!(texts.len(), 3);
        assert!(texts[1].starts_with("☁ ") && texts[1].ends_with("klue_server::sync: sorting: on the server •••"), "{texts:?}");
    }

    #[test]
    fn cuts_huge_messages() {
        let subscriber = tracing_subscriber::registry().with(Capture);
        tracing::subscriber::with_default(subscriber, || tracing::info!("huge {}", "é".repeat(10_000)));
        let line = lines(1, |l| l.text.starts_with("huge ")).pop().unwrap();
        assert!(line.text.len() < MAX_TEXT + 40 && line.text.ends_with("more bytes)"), "{}", line.text.len());
    }
}
