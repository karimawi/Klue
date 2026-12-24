//! What the app and Klue Server say to each other over HTTPS. Both build on these types, so
//! they can't drift apart. See docs/server.md.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use klue_core::{
    Carrier, LineType, Usage,
    alerts::AlertEvent,
    history::History,
    store::{Account, AlertDefaults, AppData, Clock, Group, Lang, RefreshEvery, Settings},
    widget::Widget,
};
use serde::{Deserialize, Serialize};

/// The port the server listens on unless told otherwise.
pub const PORT: u16 = 8443;

/// Whether a server's version ("0.7.1", "0.8.0-beta.1") is `min` or later.
pub fn at_least(version: &str, min: [u64; 3]) -> bool {
    let v: Vec<u64> = version.split(['.', '-']).take(3).filter_map(|n| n.parse().ok()).collect();
    v.as_slice() >= min.as_slice()
}

/// Whether a server of this version can read `op` (see [`Op::since`](crate::Op::since)).
pub fn understands(version: &str, op: &crate::Op) -> bool {
    op.since().is_none_or(|min| at_least(version, min))
}

/// The first version of the server that draws widgets. One before it would take a widget's key
/// for a sub key, which sees more than a picture.
pub const DRAWS_WIDGETS: [u64; 3] = [0, 9, 0];

/// Where the server gives a widget's picture.
pub const WIDGET_PATH: &str = "/widget.png";

/// Request headers that say which device is asking.
pub const DEVICE_ID: &str = "x-klue-device";
pub const DEVICE_NAME: &str = "x-klue-device-name";
pub const APP_VERSION: &str = "x-klue-version";

/// What a key holds: the secret the app sends, and the fingerprint of the certificate it
/// trusts. Written `<secret>.<fingerprint>`, both base64url, or as
/// `klue://<host>:<port>#<secret>.<fingerprint>` when the server knows its address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub secret: String,
    /// SHA-256 of the certificate, base64url.
    pub fingerprint: String,
    pub address: Option<String>,
}

impl Key {
    pub fn parse(text: &str) -> Option<Key> {
        let text = text.trim();
        let (address, rest) = match text.strip_prefix("klue://") {
            Some(rest) => {
                let (host, key) = rest.split_once('#')?;
                (Some(host.trim_end_matches('/').to_string()).filter(|h| !h.is_empty()), key)
            }
            None => (None, text),
        };
        let (secret, fingerprint) = rest.split_once('.')?;
        let ok = |s: &str| s.len() >= 16 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        (ok(secret) && ok(fingerprint)).then(|| Key { secret: secret.to_string(), fingerprint: fingerprint.to_string(), address })
    }

    pub fn to_text(&self) -> String {
        match &self.address {
            Some(address) => format!("klue://{address}#{}.{}", self.secret, self.fingerprint),
            None => format!("{}.{}", self.secret, self.fingerprint),
        }
    }
}

/// The settings every device shares once a server is connected; the rest of
/// [`Settings`] belongs to each computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SharedSettings {
    pub refresh: RefreshEvery,
    pub carrier_order: Vec<Carrier>,
    pub alerts: AlertDefaults,
    /// Recharge amounts with taxes; the server's messages and reports follow it too.
    #[serde(default)]
    pub vat_included: bool,
    /// Related bundles as one, in the server's pictures, reports and alerts too. Servers
    /// before 0.8 don't have it, and leave each computer's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consolidate: Option<bool>,
}

impl SharedSettings {
    pub fn of(s: &Settings) -> Self {
        Self { refresh: s.refresh, carrier_order: s.carrier_order.clone(), alerts: s.alerts.clone(), vat_included: s.vat_included, consolidate: Some(s.consolidate) }
    }

    pub fn apply_to(&self, s: &mut Settings) {
        s.refresh = self.refresh;
        s.carrier_order = self.carrier_order.clone();
        s.alerts = self.alerts.clone();
        s.vat_included = self.vat_included;
        if let Some(on) = self.consolidate {
            s.consolidate = on;
        }
    }
}

/// What changed since a revision. A full one replaces everything.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sync {
    /// Changes with each start of the server; a revision from another start means a full sync.
    pub epoch: String,
    pub rev: u64,
    pub full: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<SharedSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub groups: Option<Vec<Group>>,
    /// Every line's id in order, when the order changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<Vec<String>>,
    /// Lines that changed. Their history holds only samples recorded since, and their
    /// statistics only the days from the first that changed, unless the line is in
    /// `history_full`.
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub history_full: BTreeSet<String>,
    #[serde(default)]
    pub removed: Vec<String>,
    #[serde(default)]
    pub refreshing: BTreeSet<String>,
    #[serde(default)]
    pub refreshing_all: bool,
}

impl Sync {
    /// Takes this in on a device's copy of the server's data.
    pub fn apply_to(&self, mirror: &mut AppData) {
        if self.full {
            mirror.accounts.clear();
            mirror.groups.clear();
        }
        if let Some(settings) = &self.settings {
            settings.apply_to(&mut mirror.settings);
        }
        if let Some(groups) = &self.groups {
            mirror.groups = groups.clone();
        }
        mirror.accounts.retain(|a| !self.removed.contains(&a.id));
        for incoming in &self.accounts {
            match mirror.accounts.iter_mut().find(|a| a.id == incoming.id) {
                Some(mine) if !self.history_full.contains(&incoming.id) => {
                    let history = std::mem::take(&mut mine.history);
                    let stats = std::mem::take(&mut mine.stats);
                    *mine = incoming.clone();
                    mine.history = history;
                    mine.history.merge(&incoming.history);
                    mine.stats = stats;
                    mine.stats.merge(&incoming.stats);
                }
                Some(mine) => *mine = incoming.clone(),
                None => mirror.accounts.push(incoming.clone()),
            }
        }
        if let Some(order) = &self.order {
            mirror.accounts.sort_by_key(|a| order.iter().position(|id| *id == a.id).unwrap_or(usize::MAX));
        }
    }
}

/// What the event stream sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// Sent first, and whenever something changed: sync from your revision.
    Rev { epoch: String, rev: u64 },
    Refreshing { ids: BTreeSet<String>, all: bool },
    /// An alert for the desktop, worded by the app.
    Alert { event: AlertEvent },
    /// A captcha the server's model couldn't read, during a refresh asked for from an app.
    Captcha { id: String, image: String },
    /// Answered, from somewhere; stop asking.
    CaptchaDone { id: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VerifyRequest {
    pub carrier: Carrier,
    pub line: LineType,
    pub number: String,
    pub password: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OthersRequest {
    pub carrier: Carrier,
    pub line: LineType,
    pub number: String,
    pub own: String,
    pub password: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AddRequest {
    pub carrier: Carrier,
    pub line: LineType,
    pub number: String,
    pub password: String,
    pub nickname: Option<String>,
    pub usage: Usage,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Added {
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefreshRequest {
    /// `None` refreshes everything.
    pub ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptchaAnswer {
    pub code: Option<String>,
}

/// Everything, both ways: up when a computer connects, down when it switches back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Copy {
    pub accounts: Vec<Account>,
    /// By account id.
    pub passwords: BTreeMap<String, String>,
    pub groups: Vec<Group>,
    pub settings: SharedSettings,
}

impl Copy {
    /// The lines, Home tabs and shared settings in `data`, with `passwords`.
    pub fn of(data: &AppData, passwords: BTreeMap<String, String>) -> Self {
        Self { accounts: data.accounts.clone(), passwords, groups: data.groups.clone(), settings: SharedSettings::of(&data.settings) }
    }
}

/// What a copy did on the server.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Copied {
    /// Lines the server didn't have.
    pub added: usize,
    /// Lines it had, merged with the copy's.
    pub merged: usize,
}

/// A reading taken on a computer while the server couldn't be reached.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reading {
    pub id: String,
    pub usage: Usage,
    pub history: History,
    /// Alerts shown on that computer, so the server doesn't send them again.
    pub fired: Vec<String>,
}

/// How the server is doing, for Settings → Server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Health {
    pub name: String,
    pub version: String,
    pub started_at: DateTime<Utc>,
    pub now: DateTime<Utc>,
    pub lines: usize,
    /// Lines whose last check failed.
    pub failing: Vec<String>,
    pub last_refresh: Option<DateTime<Utc>>,
    pub devices: Vec<Device>,
    /// Free space where the server keeps its data.
    pub disk_free: Option<u64>,
    pub problems: Vec<Problem>,
    /// The time zone daily reports go by (`Africa/Cairo`).
    #[serde(default)]
    pub time_zone: Option<String>,
    #[serde(default)]
    pub storage: Option<Storage>,
    /// The machine's CPU and memory, when the server can read them.
    #[serde(default)]
    pub host: Option<Host>,
    /// What this device may do, when it uses a sub key. A device with the server's own key
    /// may do everything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access: Option<Access>,
    /// The server found no internet: its refreshes wait until it's back. A field rather than
    /// a [`Problem`], which older apps couldn't read.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub offline: bool,
}

/// A key that shows a device some of the server's lines and nothing else: no settings, no
/// changes, and refreshes only when allowed. Made in the app by a device with the server's
/// own key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubKey {
    pub id: String,
    /// What the server's owner calls it, "Mom".
    pub name: String,
    /// What its devices send, as the server's own key's secret is.
    pub secret: String,
    pub lines: Lines,
    /// Whether its devices may ask for a refresh.
    pub refresh: bool,
    pub created_at: DateTime<Utc>,
    /// Goes up with each change, so its devices take their lines afresh.
    #[serde(default)]
    pub generation: u64,
    /// For a phone's widget rather than a device: the key gets its picture and nothing else.
    /// What it shows, for the app to write its script again, and for what an address leaves
    /// out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widget: Option<Widget>,
    /// When the widget was last fetched, since the server started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched_at: Option<DateTime<Utc>>,
    /// The Telegram chat a widget was made in, if that's where: it shows only what the chat
    /// may see.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<MadeIn>,
}

/// A Telegram chat, as it was when a widget was made there, and where the phone was told to
/// find the server, to send the script again.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MadeIn {
    pub id: i64,
    pub name: String,
    pub address: String,
    pub own_certificate: bool,
}

impl SubKey {
    /// The key to paste into Klue on another device.
    pub fn key(&self, fingerprint: &str, address: Option<&str>) -> Key {
        Key { secret: self.secret.clone(), fingerprint: fingerprint.to_string(), address: address.map(String::from) }
    }
}

/// A new sub key, or what one becomes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubKeyRequest {
    pub name: String,
    pub lines: Lines,
    pub refresh: bool,
    /// For a widget's key: what it shows. The lines are the widget's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widget: Option<Widget>,
}

/// What a device with a sub key may do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Access {
    /// The sub key's id and name.
    pub key: String,
    pub name: String,
    /// Whether it may ask for a refresh.
    pub refresh: bool,
}

/// The whole machine the server runs on, the VPS, as its container sees it.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Host {
    /// Share of all the cores in use over the last few seconds, 0 to 100. `None` until it's
    /// been measured.
    pub cpu: Option<f32>,
    pub cores: u32,
    pub ram_used: u64,
    pub ram_total: u64,
}

/// What the server keeps in its data folder, in bytes. Pictures and reports are made when
/// they're needed and never kept, and history thins out as it ages, so this stays small.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Storage {
    /// The lines and their history.
    pub lines: u64,
    /// Settings, the key and certificate, the vault, the devices.
    pub settings: u64,
    /// Left behind: unfinished writes, and copies of files that couldn't be read.
    pub leftovers: u64,
    pub disk_total: Option<u64>,
}

/// What Clean up did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Cleaned {
    pub freed: u64,
}

/// A line of the server's own log, for the app's debug console. The key, the vault's
/// contents and anything that looks like a token are hidden before it's kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    pub seq: u64,
    pub at: DateTime<Utc>,
    /// "INFO", "WARN"...
    pub level: String,
    pub target: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LogPage {
    pub lines: Vec<LogLine>,
    /// Where to ask from next time.
    pub next: u64,
}

impl Health {
    pub fn connected(&self) -> usize {
        self.devices.iter().filter(|d| d.connected).count()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    pub first_seen: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
    /// Has the app open and listening now.
    #[serde(default)]
    pub connected: bool,
    /// The sub key it uses, by id; `None` for the server's own key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Problem {
    LinesFailing { count: usize },
    DiskLow { free: u64 },
    /// A channel's last send failed.
    Channel { channel: String, error: String },
}

/// Which alerts a channel sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlertKinds {
    /// A bundle running low.
    pub quota: bool,
    /// A renewal coming up, and renewal day.
    pub renewal: bool,
}

impl Default for AlertKinds {
    fn default() -> Self {
        Self { quota: true, renewal: true }
    }
}

impl AlertKinds {
    pub fn wants(&self, event: &AlertEvent) -> bool {
        match event {
            AlertEvent::QuotaLow { .. } => self.quota,
            AlertEvent::RenewalSoon { .. } | AlertEvent::RenewalToday { .. } => self.renewal,
        }
    }
}

/// The server's own settings, edited from the app. Secrets (tokens, passwords, webhook
/// addresses) aren't here: they're set one by one with [`SecretUpdate`] and never sent
/// back; `secrets` lists which are set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerSettings {
    pub name: String,
    /// The language of messages and reports.
    pub lang: Lang,
    pub clock: Clock,
    pub proxy: ProxySettings,
    pub telegram: TelegramSettings,
    pub email: EmailSettings,
    pub webhooks: Vec<Webhook>,
    pub report: ReportSettings,
    /// Which secrets are set, by name (see [`secret`]).
    pub secrets: BTreeSet<String>,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            name: "Klue Server".into(),
            lang: Lang::En,
            clock: Clock::H24,
            proxy: ProxySettings::default(),
            telegram: TelegramSettings::default(),
            email: EmailSettings::default(),
            webhooks: Vec::new(),
            report: ReportSettings::default(),
            secrets: BTreeSet::new(),
        }
    }
}

/// Names of the secrets settings refer to.
pub mod secret {
    pub const TELEGRAM_TOKEN: &str = "telegram.token";
    pub const SMTP_PASSWORD: &str = "email.password";
    pub const PROXY_PASSWORD: &str = "proxy.password";

    pub fn webhook_url(id: &str) -> String {
        format!("webhook.{id}.url")
    }

    /// Signs generic webhooks.
    pub fn webhook_signing(id: &str) -> String {
        format!("webhook.{id}.signing")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretUpdate {
    pub name: String,
    /// `None` removes it.
    pub value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProxySettings {
    pub enabled: bool,
    /// `socks5://host:1080`, `http://host:3128` or `https://…`; the password is a secret.
    pub url: String,
    pub username: String,
    /// Empty: every carrier.
    pub carriers: Vec<Carrier>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxyTest {
    pub carrier: Carrier,
    /// How long reaching the carrier took, or why it failed.
    pub millis: Option<u64>,
    pub error: Option<String>,
}

/// The lines a chat, an email destination or a webhook gets: every line, new ones too
/// (`None`), or the ones picked. Alerts and reports only ever cover these.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Lines(pub Option<Vec<String>>);

impl Lines {
    pub fn covers(&self, id: &str) -> bool {
        self.0.as_ref().is_none_or(|ids| ids.iter().any(|i| i == id))
    }

    pub fn all(&self) -> bool {
        self.0.is_none()
    }

    /// Every line, or back to picking (none picked yet).
    pub fn toggle_all(&mut self) {
        self.0 = match self.0 {
            None => Some(Vec::new()),
            Some(_) => None,
        };
    }

    pub fn toggle(&mut self, id: &str) {
        let ids = self.0.get_or_insert_with(Vec::new);
        match ids.iter().position(|i| i == id) {
            Some(at) => {
                ids.remove(at);
            }
            None => ids.push(id.to_string()),
        }
    }

    /// The lines covered, archived ones left out, in the order given.
    pub fn pick<'a>(&self, accounts: &'a [Account]) -> Vec<&'a Account> {
        accounts.iter().filter(|a| !a.archived && self.covers(&a.id)).collect()
    }

    /// Forgets lines that aren't there any more.
    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        if let Some(ids) = &mut self.0 {
            ids.retain(|id| keep(id));
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TelegramSettings {
    /// The bot's @name, once the token is checked.
    pub bot: Option<String>,
    pub chats: Vec<TelegramChat>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramChat {
    pub id: i64,
    /// The person's or group's name, as Telegram gives it.
    pub name: String,
    /// What the chat sees and hears about: the bot's answers, alerts and reports.
    #[serde(default)]
    pub lines: Lines,
    #[serde(default)]
    pub alerts: AlertKinds,
    #[serde(default)]
    pub daily_report: bool,
}

/// A link that, opened in Telegram, links that chat to the bot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramLink {
    pub url: String,
    pub expires: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmtpSecurity {
    /// TLS from the start (usually port 465).
    #[default]
    Tls,
    /// Plain, then STARTTLS (usually 587).
    StartTls,
    /// No encryption, for a relay on the same network.
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EmailSettings {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub security: SmtpSecurity,
    pub username: String,
    /// "Klue <klue@example.com>".
    pub from: String,
    /// Who gets what: each with its own addresses and lines.
    pub destinations: Vec<EmailDestination>,
}

impl Default for EmailSettings {
    fn default() -> Self {
        Self { enabled: false, host: String::new(), port: 465, security: SmtpSecurity::Tls, username: String::new(), from: String::new(), destinations: Vec::new() }
    }
}

/// Addresses that get the same lines' alerts and reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmailDestination {
    pub id: String,
    /// What Settings calls it, "Family"; without one it shows the addresses.
    #[serde(default)]
    pub name: String,
    pub to: Vec<String>,
    #[serde(default)]
    pub lines: Lines,
    #[serde(default)]
    pub alerts: AlertKinds,
    #[serde(default)]
    pub daily_report: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebhookKind {
    Discord,
    Slack,
    GoogleChat,
    Teams,
    Ntfy,
    /// Any address: Klue's own JSON, signed if there's a signing secret.
    Json,
}

impl WebhookKind {
    pub const ALL: [WebhookKind; 6] = [WebhookKind::Discord, WebhookKind::Slack, WebhookKind::GoogleChat, WebhookKind::Teams, WebhookKind::Ntfy, WebhookKind::Json];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Webhook {
    pub id: String,
    pub name: String,
    pub kind: WebhookKind,
    #[serde(default)]
    pub alerts: AlertKinds,
    #[serde(default)]
    pub daily_report: bool,
    #[serde(default)]
    pub lines: Lines,
}

/// How reports are made. Which lines they cover is each destination's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportSettings {
    pub period: ReportPeriod,
    /// When the daily report goes out, "21:30", in the server's time zone.
    pub daily_at: String,
}

impl Default for ReportSettings {
    fn default() -> Self {
        Self { period: ReportPeriod::Cycle, daily_at: "21:30".into() }
    }
}

/// How far back reports look (the same as klue-report's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportPeriod {
    #[default]
    Cycle,
    Week,
    Month,
}

/// A test message's result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    pub ok: bool,
    pub error: Option<String>,
}

/// What the server says when a sub key asks for what only the server's own key may do.
/// Apps before 0.8 show it as it is.
pub const NOT_FOR_SUB_KEYS: &str = "this key only shows some lines: it can't change anything or see the server's settings";

/// The server's answer when a request fails: what went wrong, for the app to word.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "error", rename_all = "snake_case")]
pub enum Failure {
    /// Signing in to the carrier failed.
    Fetch { detail: klue_core::FetchError },
    BadRequest { detail: String },
    NotFound,
    Internal { detail: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_read_with_or_without_an_address() {
        let key = Key { secret: "s3cr3t-abcdefghijklmnop".into(), fingerprint: "fp_0123456789abcdefghij".into(), address: None };
        assert_eq!(Key::parse(&key.to_text()), Some(key.clone()));
        let with = Key { address: Some("203.0.113.7:8443".into()), ..key.clone() };
        assert_eq!(with.to_text(), "klue://203.0.113.7:8443#s3cr3t-abcdefghijklmnop.fp_0123456789abcdefghij");
        assert_eq!(Key::parse(&format!("  {}\n", with.to_text())), Some(with));
        assert_eq!(Key::parse("not a key"), None);
        assert_eq!(Key::parse("short.key"), None);
    }

    #[test]
    fn older_servers_dont_get_changes_they_cant_read() {
        use crate::Op;
        assert!(at_least("0.8.0", [0, 8, 0]) && at_least("0.8.0-beta.1", [0, 8, 0]) && at_least("0.10.2", [0, 8, 0]));
        assert!(!at_least("0.7.1", [0, 8, 0]) && !at_least("", [0, 8, 0]));
        assert!(!understands("0.7.1", &Op::SetConsolidate { on: false }));
        assert!(understands("0.8.0", &Op::SetConsolidate { on: false }));
        assert!(understands("0.7.1", &Op::SetVat { included: true }) && !understands("0.6.0", &Op::SetVat { included: true }));
        // Changes every server knows go to any of them.
        assert!(understands("0.6.0", &Op::Rename { id: "a".into(), nickname: "b".into() }));
    }
}
