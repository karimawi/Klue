//! The server's own log, kept in memory for the app's debug console, and printed for
//! `docker logs`. Before a line goes anywhere, the key, every secret in the vault and anything
//! shaped like a token or a password in an address are hidden. The key's banner at start-up
//! is printed on its own, so it's in `docker logs` (that's where it's read from) and nowhere
//! else.

use std::{
    collections::VecDeque,
    fmt::Write as _,
    io::Write as _,
    sync::{
        LazyLock, Mutex, RwLock,
        atomic::{AtomicU64, Ordering},
    },
};

use chrono::Utc;
use klue_engine::remote::{LogLine, LogPage};
use regex::Regex;
use tracing::field::{Field, Visit};
use tracing_subscriber::{Layer, fmt::MakeWriter, layer::Context};

/// Lines kept; the oldest go first.
const CAP: usize = 2_000;
const MAX_TEXT: usize = 2_000;
/// Lines per answer, and what a console that just opened gets.
const PAGE: usize = 500;
const FIRST: usize = 300;
/// Shorter secrets aren't hidden: it would hide ordinary words and numbers too.
const SHORTEST: usize = 6;
const HIDDEN_AS: &str = "•••";

static LINES: Mutex<VecDeque<LogLine>> = Mutex::new(VecDeque::new());
/// Lines are numbered from the time the server started, in microseconds, so a console still
/// asking after a line from before a restart gets every line since.
static NEXT: LazyLock<AtomicU64> = LazyLock::new(|| AtomicU64::new(Utc::now().timestamp_micros().max(1) as u64));
static HIDDEN: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// Shapes of secrets, hidden even before they're in the vault.
static SHAPES: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    [
        // A Telegram bot's token, alone or in its API address.
        (r"(bot)?\d{5,}:[A-Za-z0-9_-]{25,}", "${1}•••"),
        // A password in an address: socks5://me:secret@proxy.
        (r"([a-z][a-z0-9+.-]*://)[^\s/:@]+:[^\s/@]+@", "${1}•••@"),
        (r"(?i)\b(bearer)\s+[A-Za-z0-9._~+/=-]{12,}", "${1} •••"),
        // Webhook addresses carry their own secret.
        (r"(webhooks?/\d+/)[A-Za-z0-9_-]{20,}", "${1}•••"),
        (r"(hooks\.slack\.com/services/)[A-Za-z0-9/]+", "${1}•••"),
    ]
    .into_iter()
    .map(|(pattern, with)| (Regex::new(pattern).expect("a valid pattern"), with))
    .collect()
});

/// Never shows `secret` in the log from now on.
pub fn hide(secret: &str) {
    let secret = secret.trim();
    if secret.chars().count() < SHORTEST {
        return;
    }
    if let Ok(mut hidden) = HIDDEN.write()
        && !hidden.iter().any(|h| h == secret)
    {
        hidden.push(secret.to_string());
        // Longest first, so a secret inside another one is still covered.
        hidden.sort_by_key(|h| std::cmp::Reverse(h.len()));
    }
}

pub fn redact(text: &str) -> String {
    let mut out = text.to_string();
    if let Ok(hidden) = HIDDEN.read() {
        for secret in hidden.iter() {
            if out.contains(secret.as_str()) {
                out = out.replace(secret.as_str(), HIDDEN_AS);
            }
        }
    }
    for (shape, with) in SHAPES.iter() {
        if shape.is_match(&out) {
            out = shape.replace_all(&out, *with).into_owned();
        }
    }
    out
}

/// Keeps every event, hidden, for the consoles.
pub struct Buffer;

impl<S: tracing::Subscriber> Layer<S> for Buffer {
    fn on_event(&self, event: &tracing::Event<'_>, _ctx: Context<'_, S>) {
        let meta = event.metadata();
        let mut text = Text::default();
        event.record(&mut text);
        let mut text = redact(&text.finish());
        if text.len() > MAX_TEXT {
            let cut = (0..=MAX_TEXT).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0);
            text.truncate(cut);
            text.push('…');
        }
        let line = LogLine { seq: NEXT.fetch_add(1, Ordering::Relaxed), at: Utc::now(), level: meta.level().to_string(), target: meta.target().to_string(), text };
        if let Ok(mut lines) = LINES.lock() {
            if lines.len() >= CAP {
                lines.pop_front();
            }
            lines.push_back(line);
        }
    }
}

/// The lines after `after`, oldest first; a console asking from the start gets the latest.
pub fn since(after: u64) -> LogPage {
    let Ok(lines) = LINES.lock() else { return LogPage::default() };
    // Past the last line: the server's clock went back across a restart.
    let after = if after >= NEXT.load(Ordering::Relaxed) { 0 } else { after };
    let picked: Vec<LogLine> = if after == 0 {
        lines.iter().skip(lines.len().saturating_sub(FIRST)).cloned().collect()
    } else {
        lines.iter().filter(|l| l.seq > after).take(PAGE).cloned().collect()
    };
    let next = picked.last().map_or(after, |l| l.seq);
    LogPage { lines: picked, next }
}

/// `docker logs` gets the same hiding: each line is checked before it's written.
pub struct Stdout;

pub struct StdoutLine(Vec<u8>);

impl<'a> MakeWriter<'a> for Stdout {
    type Writer = StdoutLine;

    fn make_writer(&'a self) -> StdoutLine {
        StdoutLine(Vec::new())
    }
}

impl std::io::Write for StdoutLine {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for StdoutLine {
    fn drop(&mut self) {
        let text = redact(&String::from_utf8_lossy(&self.0));
        let _ = std::io::stdout().lock().write_all(text.as_bytes());
    }
}

/// An event's message followed by its other fields as `name=value`.
#[derive(Default)]
struct Text {
    message: String,
    fields: String,
}

impl Text {
    fn finish(self) -> String {
        if self.fields.is_empty() { self.message } else { format!("{}{}", self.message, self.fields) }
    }
}

impl Visit for Text {
    fn record_str(&mut self, field: &Field, value: &str) {
        match field.name() {
            "message" => self.message.push_str(value),
            name if name.starts_with("log.") => {}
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
            name if name.starts_with("log.") => {}
            name => {
                let _ = write!(self.fields, " {name}={value:?}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_and_their_shapes_never_show() {
        hide("s3cr3t-key-abcdefghij");
        hide("abc");
        let line = redact("key s3cr3t-key-abcdefghij from 203.0.113.7, code abc");
        assert_eq!(line, "key ••• from 203.0.113.7, code abc");
        assert_eq!(redact("GET https://api.telegram.org/bot123456789:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw/getUpdates failed"), "GET https://api.telegram.org/bot•••/getUpdates failed");
        assert_eq!(redact("proxy socks5://me:p4ssw0rd@10.0.0.2:1080"), "proxy socks5://•••@10.0.0.2:1080");
        assert_eq!(redact("Authorization: Bearer abcdefghijklmnop.qrst"), "Authorization: Bearer •••");
        assert_eq!(redact("https://discord.com/api/webhooks/123456789012/abcdefghijklmnopqrstuvwxyz0123"), "https://discord.com/api/webhooks/123456789012/•••");
        assert_eq!(redact("refreshing we:0223584417 took 3s"), "refreshing we:0223584417 took 3s");
    }

    #[test]
    fn consoles_get_the_latest_then_whatever_follows() {
        let subscriber = tracing_subscriber::layer::SubscriberExt::with(tracing_subscriber::registry(), Buffer);
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(count = 2, "refreshing every line");
            tracing::warn!("Telegram: https://api.telegram.org/bot123456789:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw/sendMessage timed out");
        });
        let first = since(0);
        let texts: Vec<&str> = first.lines.iter().map(|l| l.text.as_str()).collect();
        assert!(texts.contains(&"refreshing every line count=2"));
        assert!(texts.iter().any(|t| t.contains("bot•••/sendMessage")) && !texts.iter().any(|t| t.contains("AAHdq")));
        assert!(since(first.next).lines.is_empty());
    }
}
