//! The HTTPS API the app talks to. Everything but `/v1/ping` needs the key: the server's own,
//! or a sub key, which sees its lines and nothing else.

use std::{convert::Infallible, sync::Arc, time::Duration};

use axum::{
    Extension, Json, Router,
    extract::{Path, Query, Request, State as Axum},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{
        IntoResponse, Response,
        sse::{Event as Sse, KeepAlive, Sse as SseBody},
    },
    routing::{get, post, put},
};
use std::future::ready;
use chrono::Utc;
use futures_util::{Stream, StreamExt, stream};
use klue_core::{
    Carrier, LineType, Usage,
    store::{Account, Lang},
    widget::{MOST_LINES, Widget},
};
use klue_engine::{
    Op,
    remote::{
        APP_VERSION, Access, AddRequest, Added, CaptchaAnswer, Copy, DEVICE_ID, DEVICE_NAME, Event, Failure, Health, NOT_FOR_SUB_KEYS, OthersRequest, Problem, ProxySettings, ProxyTest,
        Reading, RefreshRequest, ReportPeriod, SecretUpdate, ServerSettings, SubKey, SubKeyRequest, VerifyRequest, WIDGET_PATH, secret,
    },
};
use serde::Deserialize;
use tokio_stream::wrappers::BroadcastStream;
use tower_http::compression::CompressionLayer;

use crate::{
    keys::Caller,
    state::{self, State},
};

type Shared = Axum<Arc<State>>;

pub fn router(state: Arc<State>) -> Router {
    // What only the server's own key may do: change anything, add lines, see the settings.
    let owner = Router::new()
        .route("/v1/ops", post(ops))
        .route("/v1/lines/verify", post(verify))
        .route("/v1/lines/others", post(others))
        .route("/v1/lines", post(add_line))
        .route("/v1/copy", get(copy_out).post(copy_in))
        .route("/v1/passwords", post(passwords))
        .route("/v1/readings", post(readings))
        .route("/v1/erase", post(erase))
        .route("/v1/settings", get(get_settings).put(put_settings))
        .route("/v1/secrets", put(put_secret))
        .route("/v1/proxy/test", post(test_proxy))
        .route("/v1/captcha/{id}", post(captcha))
        .route("/v1/logs", get(logs))
        .route("/v1/storage/clean", post(clean_storage))
        .route("/v1/keys", get(list_keys).post(add_key))
        .route("/v1/keys/{id}", put(change_key).delete(remove_key))
        .merge(crate::channels::routes())
        .route_layer(middleware::from_fn(owner_only));
    // What a sub key may do too, on its own lines.
    let keyed = Router::new()
        .route("/v1/health", get(health))
        .route("/v1/sync", get(sync))
        .route("/v1/events", get(events))
        .route("/v1/refresh", post(refresh))
        .route("/v1/report", get(report))
        .merge(owner)
        .layer(middleware::from_fn_with_state(state.clone(), key));
    Router::new().route("/v1/ping", get(|| async { "ok" })).route(WIDGET_PATH, get(widget)).merge(keyed).layer(CompressionLayer::new()).with_state(state)
}

/// The device a request came from, for the log.
#[derive(Clone)]
struct Who(String);

impl std::fmt::Display for Who {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Lets in requests with the server's key or a sub key, and notes which device sent them.
async fn key(Axum(state): Shared, mut request: Request, next: Next) -> Response {
    let headers = request.headers();
    let given = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or_default();
    let secret = state.secret.read().map(|s| s.clone()).unwrap_or_default();
    let owner = !secret.is_empty() && same(given.as_bytes(), secret.as_bytes());
    // Looked for either way, so a refusal takes as long as an answer.
    let sub = state.keys.find(given);
    let caller = match (owner, sub) {
        (true, _) => Caller::Owner,
        // A widget's key is for its picture alone.
        (false, Some(key)) if key.widget.is_some() => return not_for_sub_keys(),
        (false, Some(key)) => Caller::Sub(key.into()),
        (false, None) => return (StatusCode::UNAUTHORIZED, Json(Failure::BadRequest { detail: "wrong key".into() })).into_response(),
    };
    if matches!(caller, Caller::Owner)
        && let Some(at) = text(headers, header::HOST.as_str()).and_then(|h| klue_engine::script::address(&h))
        && let Ok(mut reached) = state.reached_at.write()
    {
        *reached = Some(at);
    }
    let mut who = Who("A device".into());
    if let Some(id) = text(headers, DEVICE_ID) {
        let name = text(headers, DEVICE_NAME).map(|n| percent_decoded(&n)).unwrap_or_else(|| "Klue".into());
        let key = match &caller {
            Caller::Owner => None,
            Caller::Sub(key) => Some(key.id.as_str()),
        };
        state.devices.seen(&id, &name, text(headers, APP_VERSION).as_deref(), key);
        who = Who(name);
    }
    request.extensions_mut().insert(who);
    request.extensions_mut().insert(caller);
    next.run(request).await
}

/// Refuses sub keys.
async fn owner_only(Extension(caller): Extension<Caller>, request: Request, next: Next) -> Response {
    match caller {
        Caller::Owner => next.run(request).await,
        Caller::Sub(_) => not_for_sub_keys(),
    }
}

fn not_for_sub_keys() -> Response {
    failure(StatusCode::FORBIDDEN, Failure::BadRequest { detail: NOT_FOR_SUB_KEYS.into() })
}

fn text(headers: &HeaderMap, name: &str) -> Option<String> {
    headers.get(name).and_then(|v| v.to_str().ok()).map(|s| s.chars().take(80).collect::<String>()).filter(|s| !s.trim().is_empty())
}

/// Device names come percent-encoded when they aren't ASCII.
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Compares in constant time, so the key can't be guessed from how long a refusal takes.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn failure(status: StatusCode, failure: Failure) -> Response {
    (status, Json(failure)).into_response()
}

fn fetch_failure(e: klue_core::FetchError) -> Response {
    failure(StatusCode::UNPROCESSABLE_ENTITY, Failure::Fetch { detail: e })
}

async fn health(Axum(state): Shared, Extension(caller): Extension<Caller>) -> Json<Health> {
    let snap = state.engine.snapshot();
    // A sub key's devices hear about its lines, and nothing of the server or its devices.
    if let Caller::Sub(key) = caller {
        let lines = key.lines.pick(&snap.data.accounts);
        let failing: Vec<String> = lines.iter().filter(|a| a.last_error.is_some()).map(|a| a.id.clone()).collect();
        let problems = if failing.is_empty() { Vec::new() } else { vec![Problem::LinesFailing { count: failing.len() }] };
        return Json(Health {
            name: state.settings().name,
            version: crate::VERSION.into(),
            started_at: state.started_at,
            now: Utc::now(),
            lines: lines.len(),
            last_refresh: lines.iter().filter_map(|a| a.usage.as_ref().map(|u| u.fetched_at)).max(),
            failing,
            devices: Vec::new(),
            disk_free: None,
            problems,
            time_zone: std::env::var("TZ").ok().filter(|tz| !tz.is_empty()),
            storage: None,
            host: None,
            access: Some(Access { key: key.id, name: key.name, refresh: key.refresh }),
            offline: snap.offline,
        });
    }
    let failing: Vec<String> = snap.data.accounts.iter().filter(|a| !a.archived && a.last_error.is_some()).map(|a| a.id.clone()).collect();
    let disk_free = fs4::available_space(&state.data_dir).ok();
    let mut problems = Vec::new();
    if !failing.is_empty() {
        problems.push(Problem::LinesFailing { count: failing.len() });
    }
    if let Some(free) = disk_free.filter(|f| *f < 200 * 1024 * 1024) {
        problems.push(Problem::DiskLow { free });
    }
    if let Ok(errors) = state.channel_errors.lock() {
        problems.extend(errors.iter().map(|(channel, error)| Problem::Channel { channel: channel.clone(), error: error.clone() }));
    }
    Json(Health {
        name: state.settings().name,
        version: crate::VERSION.into(),
        started_at: state.started_at,
        now: Utc::now(),
        lines: snap.data.accounts.iter().filter(|a| !a.archived).count(),
        failing,
        last_refresh: snap.data.last_sync(),
        devices: state.devices.list(),
        disk_free,
        problems,
        time_zone: std::env::var("TZ").ok().filter(|tz| !tz.is_empty()),
        storage: Some(crate::storage::usage(&state)),
        host: crate::host::now(),
        access: None,
        offline: snap.offline,
    })
}

#[derive(Deserialize)]
struct Since {
    epoch: Option<String>,
    rev: Option<u64>,
}

async fn sync(Axum(state): Shared, Extension(caller): Extension<Caller>, Query(since): Query<Since>) -> Response {
    let data = state.engine.snapshot().data;
    let Ok(t) = state.tracker.lock() else {
        return failure(StatusCode::INTERNAL_SERVER_ERROR, Failure::Internal { detail: "tracker".into() });
    };
    let rev = since.rev.unwrap_or(0);
    match caller {
        Caller::Owner => Json(t.since(&data, since.epoch.as_deref(), rev)).into_response(),
        Caller::Sub(key) => {
            let epoch = since.epoch.as_deref().and_then(|held| crate::sync::server_epoch(held, &key));
            Json(crate::sync::limited(t.since(&data, epoch, rev), &key, &data)).into_response()
        }
    }
}

/// The event stream: where the server is first, then whatever happens.
async fn events(Axum(state): Shared, Extension(caller): Extension<Caller>, headers: HeaderMap) -> SseBody<impl Stream<Item = Result<Sse, Infallible>>> {
    let listening = text(&headers, DEVICE_ID).map(|id| state.devices.listening(&id));
    let (epoch, rev) = state.tracker.lock().map(|t| (t.epoch().to_string(), t.rev())).unwrap_or_default();
    let snap = state.engine.snapshot();
    let first = stream::iter([Event::Rev { epoch, rev }, Event::Refreshing { ids: snap.refreshing, all: snap.refreshing_all }]);
    let rest = BroadcastStream::new(state.events.subscribe()).filter_map(|e| async move { e.ok() });
    let shaper = state.clone();
    let body = first
        .chain(rest)
        .map(move |event| shape(&shaper, &caller, event))
        .take_while(|shaped| ready(shaped.is_some()))
        .filter_map(|shaped| ready(shaped.flatten()))
        .map(move |event| {
            // Kept alive with the stream, so the device counts as listening until it closes.
            let _listening = &listening;
            Ok(Sse::default().json_data(&event).unwrap_or_default())
        });
    let mut closing = state.closing.subscribe();
    let body = body.take_until(async move {
        let _ = closing.wait_for(|c| *c).await;
    });
    SseBody::new(body).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
}

/// What a caller hears of an event, if anything. `None` ends the stream: its sub key was
/// revoked. A sub key's devices hear of its lines alone, and answer no captchas.
fn shape(state: &State, caller: &Caller, event: Event) -> Option<Option<Event>> {
    let Caller::Sub(key) = caller else { return Some(Some(event)) };
    // As the key is now: it may have changed since the stream opened.
    let key = state.keys.get(&key.id)?;
    Some(match event {
        Event::Rev { epoch, rev } => Some(Event::Rev { epoch: crate::sync::sub_epoch(&epoch, &key), rev }),
        Event::Refreshing { mut ids, all } => {
            ids.retain(|id| key.lines.covers(id));
            Some(Event::Refreshing { ids, all })
        }
        Event::Alert { event } => key.lines.covers(event.account_id()).then_some(Event::Alert { event }),
        Event::Captcha { .. } | Event::CaptchaDone { .. } => None,
    })
}

async fn ops(Axum(state): Shared, Extension(who): Extension<Who>, Json(ops): Json<Vec<serde_json::Value>>) -> StatusCode {
    // A change from a newer app that this server doesn't know is skipped, so the ones after
    // it aren't held up.
    let ops: Vec<Op> = ops
        .into_iter()
        .filter_map(|v| match serde_json::from_value::<Op>(v) {
            Ok(op) => Some(op),
            Err(e) => {
                tracing::warn!("skipped a change from {who} that this server doesn't know: {e}");
                None
            }
        })
        .collect();
    let kinds: Vec<String> = ops.iter().filter_map(|op| serde_json::to_value(op).ok()?.get("op")?.as_str().map(String::from)).collect();
    tracing::debug!("changes from {who}: {}", kinds.join(", "));
    for op in ops {
        state.engine.apply(op);
    }
    StatusCode::NO_CONTENT
}

async fn refresh(Axum(state): Shared, Extension(who): Extension<Who>, Extension(caller): Extension<Caller>, Json(r): Json<RefreshRequest>) -> Response {
    // A sub key refreshes its own lines, one by one, when it may refresh at all.
    if let Caller::Sub(key) = caller {
        if !key.refresh {
            return not_for_sub_keys();
        }
        let data = state.engine.snapshot().data;
        let mut ids: Vec<String> = key.lines.pick(&data.accounts).into_iter().map(|a| a.id.clone()).collect();
        if let Some(asked) = &r.ids {
            ids.retain(|id| asked.contains(id));
        }
        tracing::info!("{who} asked to refresh {} line(s), with sub key {}", ids.len(), key.name);
        tokio::spawn(async move {
            for id in ids {
                state.engine.refresh(&id, true).await;
            }
        });
        return StatusCode::ACCEPTED.into_response();
    }
    match &r.ids {
        None => tracing::info!("{who} asked to refresh every line"),
        Some(ids) => tracing::info!("{who} asked to refresh {} line(s)", ids.len()),
    }
    tokio::spawn(async move {
        match r.ids {
            None => state.engine.refresh_all().await,
            Some(ids) => {
                for id in ids {
                    state.engine.refresh(&id, true).await;
                }
            }
        }
    });
    StatusCode::ACCEPTED.into_response()
}

async fn verify(Axum(state): Shared, Json(r): Json<VerifyRequest>) -> Response {
    match state.engine.verify(r.carrier, r.line, &r.number, &r.password).await {
        Ok(usage) => Json(usage).into_response(),
        Err(e) => fetch_failure(e),
    }
}

async fn others(Axum(state): Shared, Json(r): Json<OthersRequest>) -> Json<Vec<(LineType, Usage)>> {
    Json(state.engine.other_lines(r.carrier, r.line, &r.number, &r.own, &r.password).await)
}

async fn add_line(Axum(state): Shared, Extension(who): Extension<Who>, Json(r): Json<AddRequest>) -> Response {
    match state.engine.add_account(r.carrier, r.line, &r.number, &r.password, r.nickname, r.usage) {
        Ok(id) => {
            tracing::info!("{who} added a line, {id}");
            Json(Added { id }).into_response()
        }
        Err(e) => fetch_failure(e),
    }
}

async fn copy_out(Axum(state): Shared) -> Json<Copy> {
    Json(state.engine.copy_out())
}

async fn copy_in(Axum(state): Shared, Extension(who): Extension<Who>, Json(copy): Json<Copy>) -> Response {
    tracing::info!("{who} brought {} line(s) over", copy.accounts.len());
    Json(state.engine.take_copy(copy)).into_response()
}

/// The passwords of these lines, for a computer that keeps them to refresh by itself
/// while the server is away.
async fn passwords(Axum(state): Shared, Json(ids): Json<Vec<String>>) -> Json<std::collections::BTreeMap<String, String>> {
    let data = state.engine.snapshot().data;
    Json(ids.iter().filter_map(|id| data.account(id)).filter_map(|a| state.engine.password(a).map(|p| (a.id.clone(), p))).collect())
}

async fn readings(Axum(state): Shared, Json(readings): Json<Vec<Reading>>) -> StatusCode {
    state.engine.take_readings(readings);
    StatusCode::NO_CONTENT
}

/// Deletes the lines, passwords and the channels' settings and secrets. The name stays.
async fn erase(Axum(state): Shared, Extension(who): Extension<Who>) -> StatusCode {
    tracing::warn!("{who} erased the lines, passwords and channels");
    state.engine.erase();
    for name in state.vault.names() {
        state.vault.set(&name, None);
    }
    let name = state.settings().name;
    state.set_settings(ServerSettings { name, ..ServerSettings::default() });
    crate::channels::restart(&state);
    StatusCode::NO_CONTENT
}

async fn get_settings(Axum(state): Shared) -> Json<ServerSettings> {
    Json(state.settings())
}

async fn put_settings(Axum(state): Shared, Extension(who): Extension<Who>, Json(settings): Json<ServerSettings>) -> Json<ServerSettings> {
    tracing::info!("settings saved from {who}");
    state.set_settings(settings);
    crate::channels::restart(&state);
    Json(state.settings())
}

/// Secrets are named after what they're for; anything else is refused.
fn known_secret(name: &str) -> bool {
    [secret::TELEGRAM_TOKEN, secret::SMTP_PASSWORD, secret::PROXY_PASSWORD].contains(&name)
        || name.strip_prefix("webhook.").is_some_and(|rest| rest.ends_with(".url") || rest.ends_with(".signing"))
}

async fn put_secret(Axum(state): Shared, Extension(who): Extension<Who>, Json(update): Json<SecretUpdate>) -> Response {
    if !known_secret(&update.name) {
        return failure(StatusCode::BAD_REQUEST, Failure::BadRequest { detail: format!("unknown secret {}", update.name) });
    }
    let value = update.value.as_deref().map(str::trim).filter(|v| !v.is_empty());
    // A bot token is checked with Telegram first, so a wrong one is refused here and the
    // bot's name comes back with the answer.
    if update.name == secret::TELEGRAM_TOKEN
        && let Some(token) = value
    {
        match crate::channels::telegram::check_token(token).await {
            Ok(bot) => {
                let other = state.settings().telegram.bot.is_some_and(|old| old != bot);
                state.update_settings(|s| {
                    // Chats linked to another bot don't hear from this one.
                    if other {
                        s.telegram.chats.clear();
                    }
                    s.telegram.bot = Some(bot);
                });
            }
            Err(e) => {
                return failure(StatusCode::BAD_REQUEST, Failure::BadRequest { detail: format!("Telegram didn't take this token: {e}") });
            }
        }
    }
    if !state.vault.set(&update.name, value) {
        return failure(StatusCode::INTERNAL_SERVER_ERROR, Failure::Internal { detail: "couldn't save the vault".into() });
    }
    // The name only: the value never goes in the log.
    tracing::info!("{} {} from {who}", update.name, if value.is_some() { "saved" } else { "removed" });
    if update.name == secret::PROXY_PASSWORD {
        state.apply_proxy();
    }
    crate::channels::secret_changed(&state, &update.name).await;
    Json(state.settings()).into_response()
}

/// Reaches each carrier through the proxy given (with the saved password).
async fn test_proxy(Axum(state): Shared, Json(proxy): Json<ProxySettings>) -> Json<Vec<ProxyTest>> {
    let url = state::proxy_url(&proxy.url, &proxy.username, state.vault.get(secret::PROXY_PASSWORD).as_deref());
    let carriers = if proxy.carriers.is_empty() { Carrier::ALL.to_vec() } else { proxy.carriers };
    let tests = carriers.into_iter().map(|carrier| {
        let url = url.clone();
        async move {
            match klue_core::try_proxy(&url, carrier).await {
                Ok(took) => ProxyTest { carrier, millis: Some(took.as_millis() as u64), error: None },
                Err(e) => ProxyTest { carrier, millis: None, error: Some(e.to_string()) },
            }
        }
    });
    Json(futures_util::future::join_all(tests).await)
}

async fn captcha(Axum(state): Shared, Path(id): Path<String>, Json(answer): Json<CaptchaAnswer>) -> StatusCode {
    if state::answer_captcha(&state, &id, answer.code) { StatusCode::NO_CONTENT } else { StatusCode::NOT_FOUND }
}

#[derive(Deserialize)]
struct ReportQuery {
    lang: Option<Lang>,
    period: Option<ReportPeriod>,
}

async fn report(Axum(state): Shared, Extension(who): Extension<Who>, Extension(caller): Extension<Caller>, Query(q): Query<ReportQuery>) -> Response {
    tracing::info!("{who} asked for the report");
    let lines = crate::channels::all_lines(&state).into_iter().filter(|a| caller.covers(&a.id)).collect();
    match crate::channels::report_pdf(&state, lines, q.lang, q.period).await {
        Some(pdf) => ([(header::CONTENT_TYPE, "application/pdf"), (header::CONTENT_DISPOSITION, "attachment; filename=\"klue-report.pdf\"")], pdf).into_response(),
        None => failure(StatusCode::INTERNAL_SERVER_ERROR, Failure::Internal { detail: "couldn't make the report".into() }),
    }
}

/// A picture for a phone's widget. The key comes in a header or, for apps that take nothing
/// but an address, in the address: there only a widget's key or a sub key will do, as an
/// address gets around. What the address leaves out is as the widget was made.
async fn widget(Axum(state): Shared, headers: HeaderMap, Query(asked): Query<Vec<(String, String)>>) -> Response {
    // Read by a person setting a widget up, so in words.
    let refuse = |status: StatusCode, says: String| (status, says).into_response();
    let find = |name: &str| asked.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
    let bearer = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    let secret = state.secret.read().map(|s| s.clone()).unwrap_or_default();
    let owner = !secret.is_empty() && bearer.is_some_and(|b| same(b.as_bytes(), secret.as_bytes()));
    let caller = match (owner, state.keys.find(bearer.or(find("key")).unwrap_or_default()).and_then(|key| within_chat(&state, key))) {
        (true, _) => Caller::Owner,
        (false, Some(key)) => Caller::Sub(key.into()),
        (false, None) => return refuse(StatusCode::UNAUTHORIZED, "This widget's key isn't one of the server's. It may have been revoked.".into()),
    };
    let mut widget = match &caller {
        Caller::Sub(key) => key.widget.clone().unwrap_or_default(),
        Caller::Owner => Widget::default(),
    };
    for (option, value) in &asked {
        if let Err(e) = widget.set(option, value) {
            return refuse(StatusCode::BAD_REQUEST, format!("{e}."));
        }
    }
    // Drawn sharp for any phone, and never huge.
    let scale = match find("scale").map(str::parse::<f32>) {
        None => 3.0,
        Some(Ok(s)) if (1.0..=6.0).contains(&s) => s,
        Some(_) => return refuse(StatusCode::BAD_REQUEST, "scale takes a number from 1 to 6.".into()),
    };
    // For apps that round the picture themselves, or show what's behind its corners.
    let corner = match find("corner").map(str::parse::<f32>) {
        None => klue_report::widget::corner(widget.size),
        Some(Ok(c)) if (0.0..=60.0).contains(&c) => c,
        Some(_) => return refuse(StatusCode::BAD_REQUEST, "corner takes a number from 0 to 60.".into()),
    };
    let lines: Vec<Account> = crate::channels::all_lines(&state).into_iter().filter(|a| caller.covers(&a.id)).collect();
    // By id, as scripts have them, or by name or number, as a person would.
    let mut shown = Vec::new();
    for asked in &widget.lines {
        let same = |a: &&Account| a.id == *asked || a.number == *asked || a.nickname.as_deref().is_some_and(|n| n.trim().to_lowercase() == asked.to_lowercase());
        match lines.iter().find(same) {
            Some(line) => shown.push(line),
            None => return refuse(StatusCode::NOT_FOUND, format!("There's no line {asked} for this key.")),
        }
    }
    if widget.lines.is_empty() {
        shown.extend(lines.first());
    }
    if shown.is_empty() {
        return refuse(StatusCode::NOT_FOUND, "This widget's lines aren't on the server any more.".into());
    }
    if let Caller::Sub(key) = &caller {
        state.keys.fetched(&key.id);
        crate::channels::telegram::widgets::fetched(&state, key);
    }
    let look = crate::channels::look(&state, Some(widget.lang));
    let shown: Vec<Account> = shown.into_iter().cloned().collect();
    let png = tokio::task::spawn_blocking(move || klue_report::widget::png(&widget, &shown.iter().collect::<Vec<_>>(), &look, corner, scale)).await;
    match png {
        Ok(Some(png)) => ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "no-store")], png).into_response(),
        _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "The picture couldn't be drawn.".into()),
    }
}

/// Narrows the key of a widget made in a Telegram chat to what the chat may see now: `None`
/// once that's nothing, or the chat isn't linked any more. Every other key is as it is.
fn within_chat(state: &State, mut key: SubKey) -> Option<SubKey> {
    let Some(chat) = &key.chat else { return Some(key) };
    let shared = state.settings().telegram.chats.into_iter().find(|c| c.id == chat.id)?.lines;
    key.lines.retain(|id| shared.covers(id));
    if let Some(widget) = &mut key.widget {
        widget.lines.retain(|id| shared.covers(id));
    }
    (!key.lines.0.as_ref().is_some_and(Vec::is_empty)).then_some(key)
}

#[derive(Deserialize)]
struct After {
    after: Option<u64>,
}

/// The server's log, for a debug console: the lines after `after`, secrets hidden.
async fn logs(Query(q): Query<After>) -> Json<klue_engine::remote::LogPage> {
    Json(crate::logs::since(q.after.unwrap_or(0)))
}

async fn clean_storage(Axum(state): Shared, Extension(who): Extension<Who>) -> Json<klue_engine::remote::Cleaned> {
    tracing::info!("{who} asked to clean up");
    Json(crate::storage::clean(&state))
}

/// The sub keys, with their secrets, for their owner to copy again.
async fn list_keys(Axum(state): Shared) -> Json<Vec<SubKey>> {
    Json(state.keys.list())
}

/// Only lines the server has: a key can't be made for lines that may come later by id.
fn known_lines(state: &State, mut request: SubKeyRequest) -> SubKeyRequest {
    let data = state.engine.snapshot().data;
    request.lines.retain(|id| data.account(id).is_some());
    if let Some(widget) = &mut request.widget {
        widget.lines.retain(|id| data.account(id).is_some());
        widget.lines.truncate(MOST_LINES);
    }
    request
}

/// What the log calls a key.
fn kind(key: &SubKey) -> &'static str {
    if key.widget.is_some() { "the widget" } else { "sub key" }
}

async fn add_key(Axum(state): Shared, Extension(who): Extension<Who>, Json(request): Json<SubKeyRequest>) -> Response {
    match state.keys.add(known_lines(&state, request)) {
        Ok(key) => {
            tracing::info!("{who} made {} {}", kind(&key), key.name);
            Json(key).into_response()
        }
        Err(e) => failure(StatusCode::INTERNAL_SERVER_ERROR, Failure::Internal { detail: format!("couldn't save the keys: {e}") }),
    }
}

async fn change_key(Axum(state): Shared, Extension(who): Extension<Who>, Path(id): Path<String>, Json(request): Json<SubKeyRequest>) -> Response {
    match state.keys.change(&id, known_lines(&state, request)) {
        Some(Ok(key)) => {
            tracing::info!("{who} changed {} {}", kind(&key), key.name);
            state.keys_changed();
            Json(key).into_response()
        }
        Some(Err(e)) => failure(StatusCode::INTERNAL_SERVER_ERROR, Failure::Internal { detail: format!("couldn't save the keys: {e}") }),
        None => failure(StatusCode::NOT_FOUND, Failure::NotFound),
    }
}

async fn remove_key(Axum(state): Shared, Extension(who): Extension<Who>, Path(id): Path<String>) -> Response {
    let revoked = state.keys.get(&id).map(|k| format!("{} {}", kind(&k), k.name));
    match state.keys.remove(&id) {
        Ok(true) => {
            tracing::info!("{who} revoked {}", revoked.unwrap_or_default());
            state.devices.forget_key(&id);
            state.keys_changed();
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => failure(StatusCode::NOT_FOUND, Failure::NotFound),
        Err(e) => failure(StatusCode::INTERNAL_SERVER_ERROR, Failure::Internal { detail: format!("couldn't save the keys: {e}") }),
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use klue_engine::remote::{Lines, Sync};
    use tower::ServiceExt as _;

    use super::*;

    /// A demo server in a folder of its own, and its key.
    fn server(name: &str) -> (Arc<State>, String, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("klue-api-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let vault = Arc::new(crate::vault::Vault::open(&dir).unwrap());
        let store = klue_core::store::Store::open(&dir).unwrap();
        let engine = klue_engine::Engine::new(store, Box::new(crate::vault::Passwords(vault.clone())), true, crate::VERSION);
        let secret = "owner-secret-0123456789abcdef".to_string();
        (State::new(engine, vault, secret.clone(), dir.clone()), secret, dir)
    }

    /// Asks the router, as device `device` with `key`. The status and the body as JSON.
    async fn ask(state: &Arc<State>, key: &str, device: &str, method: &str, path: &str, body: Option<serde_json::Value>) -> (StatusCode, serde_json::Value) {
        let mut request = axum::http::Request::builder().method(method).uri(path).header("authorization", format!("Bearer {key}")).header(DEVICE_ID, device).header(DEVICE_NAME, device);
        let body = match body {
            Some(json) => {
                request = request.header("content-type", "application/json");
                Body::from(json.to_string())
            }
            None => Body::empty(),
        };
        let response = router(state.clone()).oneshot(request.body(body).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null))
    }

    #[tokio::test]
    async fn a_sub_key_sees_its_lines_and_changes_nothing() {
        let (state, owner, dir) = server("sub");
        let data = state.engine.snapshot().data;
        let (mine, other) = (data.accounts[0].id.clone(), data.accounts[1].id.clone());

        // The owner makes a key for one line, and a line that isn't there is dropped.
        let request = serde_json::json!({ "name": "Mom", "lines": [mine, "gone"], "refresh": false });
        let (status, made) = ask(&state, &owner, "admin", "POST", "/v1/keys", Some(request)).await;
        assert_eq!(status, StatusCode::OK);
        let made: SubKey = serde_json::from_value(made).unwrap();
        assert_eq!(made.lines, Lines(Some(vec![mine.clone()])));
        let sub = made.secret.clone();

        // Its device hears about its line alone, and nothing of the server.
        let (status, health) = ask(&state, &sub, "phone", "GET", "/v1/health", None).await;
        assert_eq!(status, StatusCode::OK);
        let health: Health = serde_json::from_value(health).unwrap();
        assert_eq!(health.access, Some(Access { key: made.id.clone(), name: "Mom".into(), refresh: false }));
        assert_eq!(health.lines, 1);
        assert!(health.devices.is_empty() && health.storage.is_none() && health.host.is_none() && health.disk_free.is_none());
        let (_, sync) = ask(&state, &sub, "phone", "GET", "/v1/sync", None).await;
        let sync: Sync = serde_json::from_value(sync).unwrap();
        assert!(sync.full && sync.epoch.ends_with(".1"));
        assert_eq!(sync.accounts.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), [mine.as_str()]);
        let (_, report) = ask(&state, &sub, "phone", "GET", "/v1/report", None).await;
        assert_eq!(report, serde_json::Value::Null, "a PDF, not JSON");

        // Everything else is the owner's.
        for (method, path, body) in [
            ("GET", "/v1/settings", None),
            ("PUT", "/v1/settings", Some(serde_json::to_value(ServerSettings::default()).unwrap())),
            ("POST", "/v1/ops", Some(serde_json::json!([{ "op": "rename", "id": mine, "nickname": "x" }]))),
            ("GET", "/v1/copy", None),
            ("POST", "/v1/passwords", Some(serde_json::json!([mine]))),
            ("POST", "/v1/erase", None),
            ("GET", "/v1/keys", None),
            ("GET", "/v1/logs", None),
            ("POST", "/v1/test/telegram", None),
            ("POST", "/v1/refresh", Some(serde_json::json!({ "ids": null }))),
        ] {
            let (status, answer) = ask(&state, &sub, "phone", method, path, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
            assert_eq!(answer["detail"], NOT_FOR_SUB_KEYS);
        }
        assert_eq!(state.engine.snapshot().data.accounts[0].nickname, data.accounts[0].nickname);

        // The owner lets it refresh: it refreshes its own line, not another.
        let change = serde_json::json!({ "name": "Mom", "lines": [mine], "refresh": true });
        let (status, changed) = ask(&state, &owner, "admin", "PUT", &format!("/v1/keys/{}", made.id), Some(change)).await;
        assert_eq!((status, changed["generation"].as_u64()), (StatusCode::OK, Some(2)));
        let (status, _) = ask(&state, &sub, "phone", "POST", "/v1/refresh", Some(serde_json::json!({ "ids": [other] }))).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        // What its device holds is from before the change.
        let (_, again) = ask(&state, &sub, "phone", "GET", &format!("/v1/sync?epoch={}&rev={}", sync.epoch, sync.rev), None).await;
        assert!(again["full"].as_bool().unwrap());

        // The owner sees the device and which key it uses.
        let (_, health) = ask(&state, &owner, "admin", "GET", "/v1/health", None).await;
        let health: Health = serde_json::from_value(health).unwrap();
        assert!(health.access.is_none());
        let phone = health.devices.iter().find(|d| d.id == "phone").unwrap();
        assert_eq!(phone.key.as_deref(), Some(made.id.as_str()));
        assert!(health.devices.iter().any(|d| d.id == "admin" && d.key.is_none()));

        // A wrong key, and a revoked one, are refused; its devices are forgotten.
        assert_eq!(ask(&state, "not-a-key-0123456789", "x", "GET", "/v1/health", None).await.0, StatusCode::UNAUTHORIZED);
        assert_eq!(ask(&state, &owner, "admin", "DELETE", &format!("/v1/keys/{}", made.id), None).await.0, StatusCode::NO_CONTENT);
        assert_eq!(ask(&state, &sub, "phone", "GET", "/v1/health", None).await.0, StatusCode::UNAUTHORIZED);
        assert!(state.devices.list().iter().all(|d| d.id != "phone"));
        assert_eq!(ask(&state, &owner, "admin", "DELETE", &format!("/v1/keys/{}", made.id), None).await.0, StatusCode::NOT_FOUND);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_sub_keys_stream_has_its_lines_alone_and_ends_when_its_revoked() {
        let (state, _, dir) = server("events");
        let data = state.engine.snapshot().data;
        let (mine, other) = (data.accounts[0].id.clone(), data.accounts[1].id.clone());
        let key = state.keys.add(SubKeyRequest { name: "Mom".into(), lines: Lines(Some(vec![mine.clone()])), refresh: false, widget: None }).unwrap();
        let caller = Caller::Sub(key.clone().into());
        let at = Utc::now();
        let renewal = |id: &str| Event::Alert { event: klue_core::alerts::AlertEvent::RenewalToday { account_id: id.into(), renews_at: at } };

        assert_eq!(shape(&state, &caller, Event::Rev { epoch: "e".into(), rev: 3 }), Some(Some(Event::Rev { epoch: format!("e.{}.1", key.id), rev: 3 })));
        assert_eq!(shape(&state, &caller, renewal(&mine)), Some(Some(renewal(&mine))));
        assert_eq!(shape(&state, &caller, renewal(&other)), Some(None));
        assert_eq!(shape(&state, &caller, Event::Captcha { id: "c".into(), image: String::new() }), Some(None));
        let ids = [mine.clone(), other.clone()].into_iter().collect();
        assert_eq!(shape(&state, &caller, Event::Refreshing { ids, all: false }), Some(Some(Event::Refreshing { ids: [mine.clone()].into_iter().collect(), all: false })));
        // The owner hears everything.
        assert_eq!(shape(&state, &Caller::Owner, renewal(&other)), Some(Some(renewal(&other))));

        // Changed, the key's devices see another epoch; revoked, their stream ends.
        state.keys.change(&key.id, SubKeyRequest { name: "Mom".into(), lines: Lines(None), refresh: false, widget: None }).unwrap().unwrap();
        assert_eq!(shape(&state, &caller, Event::Rev { epoch: "e".into(), rev: 3 }), Some(Some(Event::Rev { epoch: format!("e.{}.2", key.id), rev: 3 })));
        assert!(state.keys.remove(&key.id).unwrap());
        assert_eq!(shape(&state, &caller, Event::Rev { epoch: "e".into(), rev: 3 }), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Fetches a widget. The status, what kind of answer it is, and the answer.
    async fn fetch(state: &Arc<State>, key: Option<&str>, query: &str) -> (StatusCode, String, Vec<u8>) {
        let mut request = axum::http::Request::builder().uri(format!("/widget.png{query}"));
        if let Some(key) = key {
            request = request.header("authorization", format!("Bearer {key}"));
        }
        let response = router(state.clone()).oneshot(request.body(Body::empty()).unwrap()).await.unwrap();
        let kind = response.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
        (response.status(), kind, axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap().to_vec())
    }

    /// A PNG's width and height.
    fn size(png: &[u8]) -> (u32, u32) {
        assert_eq!(&png[1..4], b"PNG");
        let at = |i: usize| u32::from_be_bytes(png[i..i + 4].try_into().unwrap());
        (at(16), at(20))
    }

    #[tokio::test]
    async fn a_widgets_key_gets_its_picture_and_nothing_else() {
        let (state, owner, dir) = server("widget");
        let data = state.engine.snapshot().data;
        let (mine, other) = (data.accounts[0].clone(), data.accounts[1].clone());
        let request = serde_json::json!({ "name": "iPhone", "lines": null, "refresh": true, "widget": { "lines": [mine.id, "gone"], "type": "quota", "style": "poster", "look": "dark", "size": "small", "lang": "en" } });
        let (status, made) = ask(&state, &owner, "admin", "POST", "/v1/keys", Some(request)).await;
        assert_eq!(status, StatusCode::OK);
        let made: SubKey = serde_json::from_value(made).unwrap();
        assert_eq!(made.lines, Lines(Some(vec![mine.id.clone()])));
        assert!(!made.refresh && made.fetched_at.is_none());

        // The picture, as it was made or as the address asks, by header or in the address.
        let (status, kind, png) = fetch(&state, Some(&made.secret), "").await;
        assert_eq!((status, kind.as_str(), size(&png)), (StatusCode::OK, "image/png", (474, 474)));
        let (status, _, png) = fetch(&state, None, &format!("?key={}&type=usage&by=week&style=tank&look=carrier&size=medium&scale=2", made.secret)).await;
        assert_eq!((status, size(&png)), (StatusCode::OK, (676, 316)));
        let listed: Vec<SubKey> = serde_json::from_value(ask(&state, &owner, "admin", "GET", "/v1/keys", None).await.1).unwrap();
        assert!(listed[0].fetched_at.is_some());

        // Its line by number too; another line isn't there for it.
        assert_eq!(fetch(&state, Some(&made.secret), &format!("?line={}", mine.number)).await.0, StatusCode::OK);
        let (status, _, says) = fetch(&state, Some(&made.secret), &format!("?line={}", other.id)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(String::from_utf8(says).unwrap().starts_with("There's no line"));
        let (status, _, says) = fetch(&state, Some(&made.secret), "?style=neon").await;
        assert_eq!((status, String::from_utf8(says).unwrap().as_str()), (StatusCode::BAD_REQUEST, "style=neon isn't one of: tank, poster."));
        assert_eq!(fetch(&state, Some(&made.secret), "?scale=50").await.0, StatusCode::BAD_REQUEST);
        assert_eq!(fetch(&state, Some(&made.secret), "?corner=0").await.0, StatusCode::OK);
        assert_eq!(fetch(&state, Some(&made.secret), "?corner=round").await.0, StatusCode::BAD_REQUEST);
        // What a later version may add is no reason to refuse.
        assert_eq!(fetch(&state, Some(&made.secret), "?shine=1").await.0, StatusCode::OK);

        // Nothing else is the widget's, not even what sub keys see.
        for (method, path) in [("GET", "/v1/health"), ("GET", "/v1/sync"), ("GET", "/v1/events"), ("POST", "/v1/refresh"), ("GET", "/v1/report"), ("GET", "/v1/keys"), ("GET", "/v1/copy")] {
            assert_eq!(ask(&state, &made.secret, "phone", method, path, None).await.0, StatusCode::FORBIDDEN, "{method} {path}");
        }
        assert!(state.devices.list().iter().all(|d| d.id != "phone"));

        // The server's own key works in the header, never in an address. A sub key draws its
        // own lines.
        assert_eq!(fetch(&state, Some(&owner), &format!("?line={}", other.id)).await.0, StatusCode::OK);
        assert_eq!(fetch(&state, None, &format!("?key={owner}")).await.0, StatusCode::UNAUTHORIZED);
        let sub = state.keys.add(SubKeyRequest { name: "Mom".into(), lines: Lines(Some(vec![other.id.clone()])), refresh: false, widget: None }).unwrap();
        assert_eq!(fetch(&state, None, &format!("?key={}&line={}", sub.secret, other.id)).await.0, StatusCode::OK);
        assert_eq!(fetch(&state, None, &format!("?key={}&line={}", sub.secret, mine.id)).await.0, StatusCode::NOT_FOUND);

        // Several lines on a large one; none, and revoked.
        let (status, _, png) = fetch(&state, Some(&owner), &format!("?line={},{}&size=4x3&scale=1", mine.id, other.id)).await;
        assert_eq!((status, size(&png)), (StatusCode::OK, (276, 338)));
        assert_eq!(fetch(&state, None, "").await.0, StatusCode::UNAUTHORIZED);
        assert!(state.keys.remove(&made.id).unwrap());
        assert_eq!(fetch(&state, Some(&made.secret), "").await.0, StatusCode::UNAUTHORIZED);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_widget_made_in_a_chat_shows_what_the_chat_may_see() {
        use klue_engine::remote::{MadeIn, TelegramChat};

        let (state, owner, dir) = server("widget-chat");
        let data = state.engine.snapshot().data;
        let (one, two) = (data.accounts[0].id.clone(), data.accounts[1].id.clone());
        let share = |lines: Option<Vec<String>>| state.update_settings(|s| s.telegram.chats = vec![TelegramChat { id: 7, name: "Mom".into(), lines: Lines(lines), alerts: Default::default(), daily_report: false }]);
        share(None);
        let widget = Widget { lines: vec![one.clone(), two.clone()], size: klue_core::widget::Size::W4x3, ..Widget::default() };
        let made = state.keys.add_from(SubKeyRequest { name: String::new(), lines: Lines(None), refresh: false, widget: Some(widget) }, Some(MadeIn { id: 7, name: "Mom".into(), ..MadeIn::default() })).unwrap();

        let (status, _, both) = fetch(&state, Some(&made.secret), "").await;
        assert_eq!((status, size(&both)), (StatusCode::OK, (828, 1014)));
        // With one line left to it, the chat's widget has that one, whatever its link asks for.
        share(Some(vec![two.clone()]));
        let (status, _, left) = fetch(&state, Some(&made.secret), "").await;
        assert!(status == StatusCode::OK && left != both);
        assert_eq!(fetch(&state, Some(&made.secret), &format!("?line={one}")).await.0, StatusCode::NOT_FOUND);
        // Without any, or unlinked, it stops.
        share(Some(Vec::new()));
        assert_eq!(fetch(&state, Some(&made.secret), "").await.0, StatusCode::UNAUTHORIZED);
        share(None);
        assert_eq!(fetch(&state, Some(&made.secret), "").await.0, StatusCode::OK);
        state.update_settings(|s| s.telegram.chats.clear());
        assert_eq!(fetch(&state, Some(&made.secret), "").await.0, StatusCode::UNAUTHORIZED);
        // The owner's own list says where it was made.
        let listed: Vec<SubKey> = serde_json::from_value(ask(&state, &owner, "admin", "GET", "/v1/keys", None).await.1).unwrap();
        assert_eq!(listed[0].chat.as_ref().map(|c| c.name.as_str()), Some("Mom"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn only_known_secrets_are_kept() {
        assert!(known_secret("telegram.token") && known_secret("webhook.abc.url") && known_secret("webhook.abc.signing"));
        assert!(!known_secret("line:we:0223584417") && !known_secret("webhook.abc") && !known_secret("anything"));
        assert!(same(b"abc", b"abc") && !same(b"abc", b"abd") && !same(b"abc", b"ab"));
        assert_eq!(percent_decoded("%D8%AC%D9%87%D8%A7%D8%B2 2"), "جهاز 2");
        assert_eq!(percent_decoded("100% sure"), "100% sure");
    }
}
