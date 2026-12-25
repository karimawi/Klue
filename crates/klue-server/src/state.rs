//! Everything the server keeps while it runs, and the background work: following the
//! engine's changes, refreshing on schedule, and passing captchas to whoever can answer.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock, RwLock},
};

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use chrono::{DateTime, Utc};
use klue_core::{Carrier, ProxyConfig, alerts::AlertEvent, store::Account};
use klue_engine::{
    Engine,
    remote::{Event, ServerSettings, secret},
};
use tokio::sync::{broadcast, oneshot};

use crate::{devices::Devices, keys::Keys, sync::Tracker, tls::Certificates, vault::Vault};

const SETTINGS_FILE: &str = "server.json";
/// How long a captcha waits for someone to type it.
const CAPTCHA_WAIT: std::time::Duration = std::time::Duration::from_secs(180);

pub struct State {
    pub engine: Arc<Engine>,
    pub vault: Arc<Vault>,
    pub settings: RwLock<ServerSettings>,
    pub tracker: Mutex<Tracker>,
    pub events: broadcast::Sender<Event>,
    pub devices: Devices,
    /// Keys that show a device some of the lines.
    pub keys: Keys,
    pub captchas: Mutex<HashMap<String, oneshot::Sender<Option<String>>>>,
    /// The last error of each channel that failed, by channel name.
    pub channel_errors: Mutex<HashMap<String, String>>,
    pub telegram: crate::channels::telegram::Telegram,
    pub secret: RwLock<String>,
    pub started_at: DateTime<Utc>,
    pub data_dir: PathBuf,
    /// Where an app with the server's own key last reached it, as [`klue_engine::script::address`]
    /// writes it: the address a phone may use too.
    pub reached_at: RwLock<Option<String>>,
    /// What HTTPS answers with, once it's up.
    pub certificates: OnceLock<Arc<Certificates>>,
    /// Set when the server is stopping: event streams end, so they don't hold it up.
    pub closing: tokio::sync::watch::Sender<bool>,
}

impl State {
    pub fn new(engine: Arc<Engine>, vault: Arc<Vault>, secret: String, data_dir: PathBuf) -> Arc<Self> {
        let settings = load_settings(&data_dir.join(SETTINGS_FILE));
        let mut tracker = Tracker::new();
        tracker.observe(&engine.snapshot().data);
        let state = Arc::new(Self {
            engine,
            vault,
            settings: RwLock::new(settings),
            tracker: Mutex::new(tracker),
            events: broadcast::channel(256).0,
            devices: Devices::open(data_dir.join("devices.json")),
            keys: Keys::open(data_dir.join("keys.json")),
            captchas: Mutex::new(HashMap::new()),
            channel_errors: Mutex::new(HashMap::new()),
            telegram: Default::default(),
            secret: RwLock::new(secret),
            started_at: Utc::now(),
            data_dir,
            reached_at: RwLock::new(None),
            certificates: OnceLock::new(),
            closing: tokio::sync::watch::channel(false).0,
        });
        state.apply_proxy();
        state
    }

    pub fn settings(&self) -> ServerSettings {
        let mut s = self.settings.read().map(|s| s.clone()).unwrap_or_default();
        s.secrets = self.vault.names();
        s
    }

    /// Saves new settings (their `secrets` list is ignored: secrets are set on their own).
    pub fn set_settings(&self, mut new: ServerSettings) {
        new.secrets.clear();
        // Chats are linked from Telegram, not from the app: a list sent back can drop some and
        // change what they get, but not add any or rename them.
        if let Ok(current) = self.settings.read() {
            new.telegram.chats.retain(|c| current.telegram.chats.iter().any(|x| x.id == c.id));
            for chat in &mut new.telegram.chats {
                if let Some(theirs) = current.telegram.chats.iter().find(|x| x.id == chat.id) {
                    chat.name = theirs.name.clone();
                }
            }
            new.telegram.bot = current.telegram.bot.clone().or(new.telegram.bot);
        }
        // Lines removed since they were picked go from the lists.
        let ids: Vec<String> = self.engine.snapshot().data.accounts.iter().map(|a| a.id.clone()).collect();
        let known = |id: &str| ids.iter().any(|i| i == id);
        new.telegram.chats.iter_mut().for_each(|c| c.lines.retain(known));
        new.email.destinations.iter_mut().for_each(|d| d.lines.retain(known));
        new.webhooks.iter_mut().for_each(|h| h.lines.retain(known));
        if let Ok(mut s) = self.settings.write() {
            *s = new;
        }
        self.save_settings();
        self.apply_proxy();
    }

    pub fn update_settings(&self, f: impl FnOnce(&mut ServerSettings)) {
        if let Ok(mut s) = self.settings.write() {
            f(&mut s);
        }
        self.save_settings();
    }


    fn save_settings(&self) {
        let Ok(s) = self.settings.read() else { return };
        let path = self.data_dir.join(SETTINGS_FILE);
        if let Ok(bytes) = serde_json::to_vec_pretty(&*s)
            && let Err(e) = std::fs::write(&path, bytes)
        {
            tracing::error!("couldn't save {}: {e}", path.display());
        }
    }

    /// Hands the carrier proxy to the carriers' clients, or takes it away.
    pub fn apply_proxy(&self) {
        let proxy = self.settings.read().ok().map(|s| s.proxy.clone()).filter(|p| p.enabled && !p.url.trim().is_empty());
        let config = proxy.map(|p| ProxyConfig {
            url: proxy_url(&p.url, &p.username, self.vault.get(secret::PROXY_PASSWORD).as_deref()),
            carriers: if p.carriers.is_empty() { Carrier::ALL.to_vec() } else { p.carriers },
        });
        // Said when it changes, not each time settings are saved.
        static WAS_ON: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);
        let on = config.is_some();
        if let Ok(mut was) = WAS_ON.lock()
            && was.replace(on) != Some(on)
        {
            tracing::info!("carrier proxy: {}", if on { "on" } else { "off" });
        }
        klue_core::set_proxy(config);
    }

    pub fn send(&self, event: Event) {
        // No one listening is fine.
        let _ = self.events.send(event);
    }

    /// Tells the devices where the server is again. A sub key's devices see another epoch
    /// once their key changed, and take their lines afresh; the devices of a revoked key are
    /// let go.
    pub fn keys_changed(&self) {
        if let Ok(t) = self.tracker.lock() {
            self.send(Event::Rev { epoch: t.epoch().to_string(), rev: t.rev() });
        }
    }

    /// An alert that came due: to the desktops listening, then to the channels.
    pub async fn alert(self: &Arc<Self>, account: &Account, event: AlertEvent) {
        self.send(Event::Alert { event: event.clone() });
        crate::channels::alert(self, account, &event).await;
    }

    pub fn channel_result(&self, channel: &str, result: Result<(), String>) {
        if let Ok(mut errors) = self.channel_errors.lock() {
            match result {
                Ok(()) => {
                    tracing::debug!("{channel}: sent");
                    errors.remove(channel)
                }
                Err(e) => {
                    tracing::warn!("{channel}: {e}");
                    errors.insert(channel.to_string(), e)
                }
            };
        }
    }
}

/// The settings file, in today's shape whatever version wrote it.
fn load_settings(path: &std::path::Path) -> ServerSettings {
    let Some(mut value) = std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { return ServerSettings::default() };
    upgrade(&mut value);
    serde_json::from_value(value).unwrap_or_default()
}

/// 0.6 kept which lines reports cover, and what Telegram and email get, once for all; each chat,
/// email destination and webhook has its own now. They start from what was set.
fn upgrade(v: &mut serde_json::Value) {
    use serde_json::{Value, json};
    let Some(root) = v.as_object_mut() else { return };
    let report_lines = root.get_mut("report").and_then(Value::as_object_mut).and_then(|r| r.remove("lines")).filter(Value::is_array);
    if let Some(telegram) = root.get_mut("telegram").and_then(Value::as_object_mut) {
        let alerts = telegram.remove("alerts");
        let daily = telegram.remove("daily_report");
        for chat in telegram.get_mut("chats").and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
            for (key, old) in [("alerts", &alerts), ("daily_report", &daily), ("lines", &report_lines)] {
                if let Some(old) = old.clone().filter(|_| !chat.contains_key(key)) {
                    chat.insert(key.into(), old);
                }
            }
        }
    }
    if let Some(email) = root.get_mut("email").and_then(Value::as_object_mut)
        && !email.contains_key("destinations")
    {
        let to = email.remove("to").filter(|t| t.as_array().is_some_and(|a| !a.is_empty()));
        let alerts = email.remove("alerts").unwrap_or_else(|| json!({}));
        let daily = email.remove("daily_report").unwrap_or(Value::Bool(true));
        let destinations = match to {
            Some(to) => json!([{ "id": "1", "to": to, "alerts": alerts, "daily_report": daily, "lines": report_lines.clone().unwrap_or(Value::Null) }]),
            None => json!([]),
        };
        email.insert("destinations".into(), destinations);
    }
    if let Some(lines) = &report_lines {
        for hook in root.get_mut("webhooks").and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
            hook.entry("lines").or_insert_with(|| lines.clone());
        }
    }
}

/// The proxy's address with its sign-in put in, as clients take it.
pub fn proxy_url(url: &str, username: &str, password: Option<&str>) -> String {
    let url = url.trim();
    if username.is_empty() {
        return url.to_string();
    }
    let encode = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    let auth = match password {
        Some(p) => format!("{}:{}@", encode(username), encode(p)),
        None => format!("{}@", encode(username)),
    };
    match url.split_once("://") {
        Some((scheme, rest)) => format!("{scheme}://{auth}{rest}"),
        None => format!("http://{auth}{url}"),
    }
}

/// Follows the engine: each change becomes a revision for the devices, and refreshes in
/// flight are passed on.
pub async fn follow(state: Arc<State>) {
    let mut changes = state.engine.subscribe();
    while changes.changed().await.is_ok() {
        let snap = state.engine.snapshot();
        let (rev, refreshing) = {
            let Ok(mut t) = state.tracker.lock() else { continue };
            let changed = t.observe(&snap.data);
            let refreshing = t.refreshing(&snap.refreshing, snap.refreshing_all);
            (changed.then(|| (t.epoch().to_string(), t.rev())), refreshing)
        };
        if let Some((epoch, rev)) = rev {
            // Lines removed go from the sub keys that showed them.
            let ids: std::collections::HashSet<&str> = snap.data.accounts.iter().map(|a| a.id.as_str()).collect();
            state.keys.retain_lines(|id| ids.contains(id));
            state.send(Event::Rev { epoch, rev });
        }
        if refreshing {
            state.send(Event::Refreshing { ids: snap.refreshing.clone(), all: snap.refreshing_all });
        }
    }
}

/// Refreshes what's due, sends the alerts that came due, and the daily report when it's
/// time.
pub async fn schedule(state: Arc<State>) {
    let mut tick = tokio::time::interval(klue_engine::TICK);
    // Files left behind go at start-up, then once a day.
    let mut cleaned: Option<std::time::Instant> = None;
    loop {
        tick.tick().await;
        if cleaned.is_none_or(|at| at.elapsed() > std::time::Duration::from_secs(24 * 3600)) {
            crate::storage::clean(&state);
            cleaned = Some(std::time::Instant::now());
        }
        state.engine.refresh_due().await;
        for (account, event) in state.engine.take_due_alerts(Utc::now()) {
            state.alert(&account, event).await;
        }
        crate::channels::daily_report_if_due(&state).await;
    }
}

/// Captchas the model couldn't read, during refreshes asked for from an app: shown to the
/// apps listening (and the Telegram chats), and answered by whoever's first.
pub async fn relay_captchas(state: Arc<State>) {
    let Some(mut requests) = state.engine.take_captcha_requests() else { return };
    while let Some(request) = requests.recv().await {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let (tx, rx) = oneshot::channel();
        if let Ok(mut pending) = state.captchas.lock() {
            pending.insert(id.clone(), tx);
        }
        state.send(Event::Captcha { id: id.clone(), image: B64.encode(&request.image) });
        crate::channels::captcha(&state, &id, &request.image).await;
        let state = state.clone();
        tokio::spawn(async move {
            let answer = tokio::time::timeout(CAPTCHA_WAIT, rx).await.ok().and_then(Result::ok).flatten();
            if let Ok(mut pending) = state.captchas.lock() {
                pending.remove(&id);
            }
            state.send(Event::CaptchaDone { id });
            let _ = request.reply.send(answer);
        });
    }
}

/// Answers a captcha. `false` if it's no longer waiting.
pub fn answer_captcha(state: &State, id: &str, code: Option<String>) -> bool {
    let Some(tx) = state.captchas.lock().ok().and_then(|mut p| p.remove(id)) else { return false };
    tx.send(code).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_sign_ins_are_put_in_the_address() {
        assert_eq!(proxy_url("socks5://10.0.0.2:1080", "", None), "socks5://10.0.0.2:1080");
        assert_eq!(proxy_url("http://proxy.example:3128", "me", Some("p@ss:word")), "http://me:p%40ss%3Aword@proxy.example:3128");
        assert_eq!(proxy_url("proxy.example:3128", "me", None), "http://me@proxy.example:3128");
    }

    #[test]
    fn settings_from_0_6_give_each_destination_what_was_set_for_all() {
        let old = serde_json::json!({
            "name": "Home VPS",
            "telegram": { "bot": "MyLinesBot", "chats": [{ "id": 42, "name": "Family" }], "alerts": { "quota": true, "renewal": false }, "daily_report": true },
            "email": { "enabled": true, "host": "smtp.example.com", "port": 465, "to": ["me@example.com"], "alerts": { "quota": false, "renewal": true }, "daily_report": false },
            "webhooks": [{ "id": "h1", "name": "Discord", "kind": "discord" }],
            "report": { "lines": ["a", "b"], "period": "week", "daily_at": "20:00" }
        });
        let dir = std::env::temp_dir().join(format!("klue-settings-upgrade-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(SETTINGS_FILE), serde_json::to_vec(&old).unwrap()).unwrap();
        let s = load_settings(&dir.join(SETTINGS_FILE));
        let chat = &s.telegram.chats[0];
        assert_eq!((chat.alerts.quota, chat.alerts.renewal, chat.daily_report), (true, false, true));
        assert!(chat.lines.covers("a") && !chat.lines.covers("c"));
        let mail = &s.email.destinations[0];
        assert_eq!(mail.to, vec!["me@example.com".to_string()]);
        assert_eq!((mail.alerts.quota, mail.alerts.renewal, mail.daily_report), (false, true, false));
        assert!(mail.lines.covers("b") && !mail.lines.covers("c"));
        assert!(s.webhooks[0].lines.covers("a") && !s.webhooks[0].lines.covers("z"));
        assert_eq!((s.report.period, s.report.daily_at.as_str()), (klue_engine::remote::ReportPeriod::Week, "20:00"));

        // Settings that never had a report filter cover every line.
        let fresh = serde_json::json!({ "telegram": { "chats": [{ "id": 7, "name": "Me" }] }, "email": { "to": [] } });
        std::fs::write(dir.join(SETTINGS_FILE), serde_json::to_vec(&fresh).unwrap()).unwrap();
        let s = load_settings(&dir.join(SETTINGS_FILE));
        assert!(s.telegram.chats[0].lines.all() && s.email.destinations.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
