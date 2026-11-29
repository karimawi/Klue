//! Where alerts and reports go besides the apps: Telegram, email and webhooks.

pub mod email;
pub mod telegram;
pub mod text;
pub mod webhooks;

use std::{collections::HashMap, path::Path, sync::Arc};

use axum::{
    Json, Router,
    extract::{Path as UrlPath, State as Axum},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::post,
};
use chrono::{Local, NaiveDate, NaiveTime, Utc};
use klue_core::{
    alerts::AlertEvent,
    store::{Account, Lang},
};
use klue_engine::remote::{EmailDestination, Failure, ReportPeriod, Sent, ServerSettings, secret};
use klue_report::{Look, Period};
use serde::{Deserialize, Serialize};

use crate::state::State;

/// The channels' own routes: test messages, and links to add Telegram chats.
pub fn routes() -> Router<Arc<State>> {
    Router::new().route("/v1/test/{channel}", post(test)).route("/v1/telegram/link", post(telegram_link))
}

/// Starts what runs on its own: the Telegram bot.
pub fn start(state: &Arc<State>) {
    tokio::spawn(telegram::run(state.clone()));
}

/// Settings changed: the bot picks them up.
pub fn restart(state: &Arc<State>) {
    state.telegram.restart.notify_one();
}

pub async fn secret_changed(state: &Arc<State>, name: &str) {
    if name == secret::TELEGRAM_TOKEN {
        if state.vault.get(secret::TELEGRAM_TOKEN).is_none() {
            state.update_settings(|s| {
                s.telegram.bot = None;
                s.telegram.chats.clear();
            });
        }
        restart(state);
    }
}

/// An alert, to each chat, email destination and webhook that gets its kind and covers its
/// line. Sent in the background, so a slow mail server doesn't hold up the next check.
pub async fn alert(state: &Arc<State>, account: &Account, event: &AlertEvent) {
    let settings = state.settings();
    let (state, account, event) = (state.clone(), account.clone(), event.clone());
    tokio::spawn(async move {
        let look = look(&state, None);
        let chats: Vec<i64> = settings.telegram.chats.iter().filter(|c| c.alerts.wants(&event) && c.lines.covers(&account.id)).map(|c| c.id).collect();
        let mails = if settings.email.enabled { settings.email.destinations.iter().filter(|d| d.alerts.wants(&event) && d.lines.covers(&account.id)).count() } else { 0 };
        let hooks = settings.webhooks.iter().filter(|h| h.alerts.wants(&event) && h.lines.covers(&account.id)).count();
        tracing::info!("alert {} for {}: {} chat(s), {mails} email destination(s), {hooks} webhook(s)", event.key(), account.id, chats.len());
        if !chats.is_empty() {
            let result = telegram::alert(&state, &chats, &account, &event).await;
            state.channel_result("Telegram", result);
        }
        if settings.email.enabled {
            for dest in settings.email.destinations.iter().filter(|d| d.alerts.wants(&event) && d.lines.covers(&account.id)) {
                let result = email::send(&state, &dest.to, email::alert_mail(&account, &event, &look)).await;
                state.channel_result(&email_channel(dest), result);
            }
        }
        for hook in settings.webhooks.iter().filter(|h| h.alerts.wants(&event) && h.lines.covers(&account.id)) {
            let content = webhooks::alert_content(&account, &event, &look);
            let result = webhooks::send(&state, hook, &content, None).await;
            state.channel_result(&format!("Webhook {}", hook.name), result);
        }
    });
}

/// How a destination's failures are named in Settings → Server → Health.
fn email_channel(dest: &EmailDestination) -> String {
    let name = if dest.name.trim().is_empty() { dest.to.join(", ") } else { dest.name.clone() };
    format!("Email · {name}")
}

/// When the daily report last went out, kept so a restart doesn't send it twice.
#[derive(Default, Serialize, Deserialize)]
struct Schedule {
    daily: Option<NaiveDate>,
}

const SCHEDULE_FILE: &str = "schedule.json";

fn schedule(dir: &Path) -> Schedule {
    std::fs::read(dir.join(SCHEDULE_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Sends the daily report once a day, at its time in the server's time zone, to each chat,
/// email destination and webhook it's turned on for, with only that one's lines.
pub async fn daily_report_if_due(state: &Arc<State>) {
    let settings = state.settings();
    let wanted = (settings.email.enabled && settings.email.destinations.iter().any(|d| d.daily_report))
        || settings.telegram.chats.iter().any(|c| c.daily_report)
        || settings.webhooks.iter().any(|h| h.daily_report);
    let at = NaiveTime::parse_from_str(settings.report.daily_at.trim(), "%H:%M").unwrap_or(NaiveTime::from_hms_opt(21, 30, 0).expect("a time"));
    let now = Local::now();
    let today = now.date_naive();
    if !wanted || now.time() < at || schedule(&state.data_dir).daily == Some(today) {
        return;
    }
    if let Ok(bytes) = serde_json::to_vec(&Schedule { daily: Some(today) }) {
        let _ = std::fs::write(state.data_dir.join(SCHEDULE_FILE), bytes);
    }
    tracing::info!("sending the daily report");
    send_daily(state, &settings).await;
}

/// The daily report, now. Destinations that share their lines share one PDF.
async fn send_daily(state: &Arc<State>, settings: &ServerSettings) {
    let accounts = state.engine.snapshot().data.accounts;
    let look = look(state, None);
    let file = text::report_file(&look);
    let mut made: HashMap<Vec<String>, Option<Vec<u8>>> = HashMap::new();
    let mut pdf_for = async |lines: &[Account]| -> Option<Vec<u8>> {
        let key: Vec<String> = lines.iter().map(|a| a.id.clone()).collect();
        if let Some(pdf) = made.get(&key) {
            return pdf.clone();
        }
        let pdf = report_pdf(state, lines.to_vec(), None, None).await;
        made.insert(key, pdf.clone());
        pdf
    };
    let owned = |lines: &klue_engine::remote::Lines| -> Vec<Account> { lines.pick(&accounts).into_iter().cloned().collect() };

    for chat in settings.telegram.chats.iter().filter(|c| c.daily_report) {
        let lines = owned(&chat.lines);
        tracing::debug!("daily report for Telegram · {}: {} line(s)", chat.name, lines.len());
        if lines.is_empty() {
            continue;
        }
        let result = match pdf_for(&lines).await {
            Some(pdf) => telegram::daily(state, chat.id, &pdf, &lines).await,
            None => Err("couldn't make the report".into()),
        };
        state.channel_result("Telegram", result);
    }
    if settings.email.enabled {
        for dest in settings.email.destinations.iter().filter(|d| d.daily_report) {
            let lines = owned(&dest.lines);
            tracing::debug!("daily report for {}: {} line(s)", email_channel(dest), lines.len());
            if lines.is_empty() {
                continue;
            }
            let result = match pdf_for(&lines).await {
                Some(pdf) => email::send(state, &dest.to, email::report_mail(&lines, &look, pdf)).await,
                None => Err("couldn't make the report".into()),
            };
            state.channel_result(&email_channel(dest), result);
        }
    }
    for hook in settings.webhooks.iter().filter(|h| h.daily_report) {
        let lines = owned(&hook.lines);
        tracing::debug!("daily report for Webhook {}: {} line(s)", hook.name, lines.len());
        if lines.is_empty() {
            continue;
        }
        let result = match pdf_for(&lines).await {
            Some(pdf) => webhooks::send(state, hook, &webhooks::report_content(&lines, &look), Some((&file, &pdf))).await,
            None => Err("couldn't make the report".into()),
        };
        state.channel_result(&format!("Webhook {}", hook.name), result);
    }
}

pub async fn captcha(state: &Arc<State>, id: &str, image: &[u8]) {
    telegram::captcha(state, id, image).await;
}

/// How messages and pictures look: the server's language and clock, now, its name.
pub fn look(state: &State, lang: Option<Lang>) -> Look {
    let s = state.settings();
    let vat_included = state.engine.snapshot().data.settings.vat_included;
    Look { lang: lang.unwrap_or(s.lang), clock: s.clock, now: Utc::now(), server: Some(s.name), vat_included }
}

/// Every line that isn't archived: what a report saved from the app covers.
pub fn all_lines(state: &State) -> Vec<Account> {
    state.engine.snapshot().data.accounts.into_iter().filter(|a| !a.archived).collect()
}

/// The PDF report of these lines, made off the async threads since drawing it takes a moment.
pub async fn report_pdf(state: &Arc<State>, lines: Vec<Account>, lang: Option<Lang>, period: Option<ReportPeriod>) -> Option<Vec<u8>> {
    let look = look(state, lang);
    let period = match period.unwrap_or(state.settings().report.period) {
        ReportPeriod::Cycle => Period::Cycle,
        ReportPeriod::Week => Period::Week,
        ReportPeriod::Month => Period::Month,
    };
    tokio::task::spawn_blocking(move || {
        let refs: Vec<&Account> = lines.iter().collect();
        klue_report::report_pdf(&refs, period, &look)
    })
    .await
    .ok()
    .flatten()
}

/// Settings → Send a test: `telegram`, `email-<id>` (one destination), `webhook-<id>`, or
/// `report` (the daily report, now, wherever it's on).
async fn test(Axum(state): Axum<Arc<State>>, UrlPath(channel): UrlPath<String>) -> Json<Sent> {
    let look = look(&state, None);
    let settings = state.settings();
    let mut name = channel.clone();
    let result = match channel.as_str() {
        "telegram" => {
            name = "Telegram".into();
            telegram::test(&state).await
        }
        "report" => {
            send_daily(&state, &settings).await;
            Ok(())
        }
        other => {
            if let Some(dest) = other.strip_prefix("email-").and_then(|id| settings.email.destinations.iter().find(|d| d.id == id)) {
                name = email_channel(dest);
                email::send(&state, &dest.to, email::test_mail(&look)).await
            } else if let Some(hook) = other.strip_prefix("webhook-").and_then(|id| settings.webhooks.iter().find(|h| h.id == id)) {
                name = format!("Webhook {}", hook.name);
                webhooks::send(&state, hook, &webhooks::test_content(&look), None).await
            } else {
                Err(format!("no channel {other}"))
            }
        }
    };
    state.channel_result(&name, result.clone());
    Json(match result {
        Ok(()) => Sent { ok: true, error: None },
        Err(e) => Sent { ok: false, error: Some(e) },
    })
}

async fn telegram_link(Axum(state): Axum<Arc<State>>) -> Response {
    match telegram::link(&state) {
        Some(link) => Json(link).into_response(),
        None => (StatusCode::CONFLICT, Json(Failure::BadRequest { detail: "set the bot's token first".into() })).into_response(),
    }
}
