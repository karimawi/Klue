//! Keeps this computer's copy of the server's data in step: syncs when the server says
//! something changed, sends the changes made here, and holds them while the server can't be
//! reached.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::PathBuf,
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use klue_core::{FetchError, LineType, Usage, alerts::AlertEvent, captcha::BoxFuture};
use klue_engine::{
    Engine, Op, Remote,
    remote::{Copy, Event, Health, OthersRequest, ServerSettings, VerifyRequest},
};
use serde::{Deserialize, Serialize};
use tokio::sync::{Notify, mpsc, watch};
use tracing::Instrument;

use super::{
    Link, QUEUE_FILE,
    client::{Client, Error},
};

/// The server's own threads, apart from the windows', for as long as Klue runs.
pub static RUNTIME: LazyLock<tokio::runtime::Runtime> =
    LazyLock::new(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("klue-server").enable_all().build().expect("the server runtime starts"));

/// What the windows hear about, besides the data.
#[derive(Debug, Clone)]
pub enum Note {
    /// An alert for the desktop, decided on the server.
    Alert(AlertEvent),
    /// A captcha the server couldn't read, while refreshing.
    Captcha { id: String, image: Vec<u8> },
    /// Answered somewhere else (another computer, Telegram).
    CaptchaDone { id: String },
}

/// Where the worker sends notes, and the receiving end until the windows take it.
type Notes = (mpsc::UnboundedSender<Note>, Mutex<Option<mpsc::UnboundedReceiver<Note>>>);

static NOTES: LazyLock<Notes> = LazyLock::new(|| {
    let (tx, rx) = mpsc::unbounded_channel();
    (tx, Mutex::new(Some(rx)))
});

/// For the windows' subscription; there's only the one.
pub fn take_notes() -> Option<mpsc::UnboundedReceiver<Note>> {
    NOTES.1.lock().ok().and_then(|mut rx| rx.take())
}

#[derive(Debug, Clone, Default)]
pub struct Status {
    pub online: bool,
    /// Why not, when it isn't.
    pub problem: Option<Error>,
    pub health: Option<Health>,
    pub settings: Option<ServerSettings>,
    /// When the last sync came in.
    pub synced_at: Option<DateTime<Utc>>,
}

/// A change made here that the server hasn't got yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Pending {
    Ops {
        ops: Vec<Op>,
    },
    /// Lines added or imported here.
    Lines {
        ids: Vec<String>,
    },
    /// Lines refreshed here while the server was away.
    Readings {
        ids: Vec<String>,
    },
}

pub struct Server {
    pub client: Client,
    dir: PathBuf,
    link: Mutex<Link>,
    status: Mutex<Status>,
    queue: Mutex<VecDeque<Pending>>,
    /// Passwords typed here, until the server has the line.
    typed: Mutex<BTreeMap<String, String>>,
    /// Lines whose password this computer has, or asked the server for.
    checked: Mutex<BTreeSet<String>>,
    /// A sync of everything is due: lines added here were merged into the server's.
    full_sync: AtomicBool,
    /// Something was queued.
    wake: Notify,
    /// Try now, not after the wait.
    retry: Notify,
    stop: watch::Sender<bool>,
}

impl Server {
    pub fn new(client: Client, link: Link, dir: PathBuf) -> Arc<Server> {
        let queue = std::fs::read(dir.join(QUEUE_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Arc::new(Server {
            client,
            dir,
            link: Mutex::new(link),
            status: Mutex::new(Status::default()),
            queue: Mutex::new(queue),
            typed: Mutex::new(BTreeMap::new()),
            checked: Mutex::new(BTreeSet::new()),
            full_sync: AtomicBool::new(false),
            wake: Notify::new(),
            retry: Notify::new(),
            stop: watch::channel(false).0,
        })
    }

    /// Starts keeping `engine` in step.
    pub fn start(self: &Arc<Self>, engine: Arc<Engine>) {
        let server = self.clone();
        RUNTIME.spawn(async move { run(server, engine).await });
        if crate::console::enabled() {
            let server = self.clone();
            RUNTIME.spawn(async move { follow_log(server).await }.instrument(tracing::info_span!(crate::console::QUIET)));
        }
    }

    pub fn stop(&self) {
        let _ = self.stop.send(true);
    }

    /// This computer's id, as the server lists it.
    pub fn device_id(&self) -> String {
        self.client.device().id.clone()
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn link(&self) -> Link {
        self.link.lock().expect("link lock").clone()
    }

    pub fn update_link(&self, f: impl FnOnce(&mut Link)) {
        let mut link = self.link.lock().expect("link lock");
        f(&mut link);
        link.save(&self.dir);
    }

    /// Changes made here and not on the server yet.
    pub fn pending(&self) -> usize {
        self.queue.lock().map(|q| q.len()).unwrap_or(0)
    }

    /// Skips the wait before trying again.
    pub fn try_now(&self) {
        self.retry.notify_one();
    }

    /// Settings saved from this computer: shown at once.
    pub fn set_settings(&self, settings: ServerSettings) {
        if let Ok(mut s) = self.status.lock() {
            s.settings = Some(settings);
        }
    }

    pub fn set_health(&self, health: Health) {
        if let Ok(mut s) = self.status.lock() {
            s.health = Some(health);
        }
    }

    /// Sends a captcha's answer, or `None` to give up on it.
    pub fn answer_captcha(self: &Arc<Self>, id: String, code: Option<String>) {
        let client = self.client.clone();
        RUNTIME.spawn(async move {
            if let Err(e) = client.captcha(&id, code).await {
                tracing::debug!("couldn't send the captcha's answer: {e}");
            }
        });
    }

    fn push(&self, item: Pending) {
        if let Ok(mut q) = self.queue.lock() {
            q.push_back(item);
            self.save_queue(&q);
        }
        self.wake.notify_one();
    }

    fn save_queue(&self, queue: &VecDeque<Pending>) {
        let path = self.dir.join(QUEUE_FILE);
        if queue.is_empty() {
            let _ = std::fs::remove_file(path);
        } else if let Ok(json) = serde_json::to_vec(queue) {
            let _ = std::fs::write(path, json);
        }
    }

    fn set_online(&self, online: bool, problem: Option<Error>) {
        if let Ok(mut s) = self.status.lock() {
            s.online = online;
            s.problem = problem;
        }
    }

    /// Sends what's queued, oldest first. Stops at the first that fails; it's sent again
    /// next time.
    async fn flush(&self, engine: &Engine) -> Result<(), Error> {
        loop {
            let Some(next) = self.queue.lock().ok().and_then(|q| q.front().cloned()) else {
                return Ok(());
            };
            match &next {
                Pending::Ops { ops } => {
                    // A server from before 0.7 refuses a batch with a change it doesn't know.
                    let ops: Vec<Op> = ops.iter().filter(|op| self.understands(op)).cloned().collect();
                    if !ops.is_empty() {
                        self.client.ops(&ops).await?;
                    }
                }
                Pending::Lines { ids } => {
                    let typed = self.typed.lock().map(|t| t.clone()).unwrap_or_default();
                    let copy = engine.copy_of(ids, &typed);
                    if !copy.accounts.is_empty() {
                        let copied = self.client.copy_in(&copy).await?;
                        // A line the server had already: it keeps its own id, so this
                        // computer takes the server's lines afresh.
                        if copied.merged > 0 {
                            self.full_sync.store(true, Ordering::Relaxed);
                        }
                    }
                    if let Ok(mut t) = self.typed.lock() {
                        t.retain(|id, _| !ids.contains(id));
                    }
                }
                Pending::Readings { ids } => {
                    let readings = engine.readings(ids);
                    if !readings.is_empty() {
                        self.client.readings(&readings).await?;
                    }
                }
            }
            if let Ok(mut q) = self.queue.lock() {
                q.pop_front();
                self.save_queue(&q);
            }
        }
    }

    /// Whether the server knows `op`. Changes added in later versions are listed here.
    fn understands(&self, op: &Op) -> bool {
        let at_least = |min: [u64; 3]| {
            self.status().health.is_none_or(|h| {
                let v: Vec<u64> = h.version.split(['.', '-']).take(3).filter_map(|n| n.parse().ok()).collect();
                v.as_slice() >= min.as_slice()
            })
        };
        match op {
            Op::SetVat { .. } => at_least([0, 7, 0]),
            _ => true,
        }
    }

    async fn sync(&self, engine: &Engine) -> Result<(), Error> {
        let full = self.full_sync.swap(false, Ordering::Relaxed);
        let (epoch, rev) = {
            let link = self.link.lock().expect("link lock");
            (if full { None } else { link.epoch.clone() }, link.rev)
        };
        let sync = match self.client.sync(epoch.as_deref(), rev).await {
            Ok(sync) => sync,
            Err(e) => {
                self.full_sync.fetch_or(full, Ordering::Relaxed);
                return Err(e);
            }
        };
        engine.apply_sync(&sync);
        engine.show_refreshing(sync.refreshing.clone(), sync.refreshing_all);
        let now = Utc::now();
        self.update_link(|l| {
            l.epoch = Some(sync.epoch.clone());
            l.rev = sync.rev;
            l.last_seen = Some(now);
        });
        if let Ok(mut s) = self.status.lock() {
            s.synced_at = Some(now);
        }
        Ok(())
    }

    /// Whether the server is past this computer's copy.
    fn behind(&self, epoch: &str, rev: u64) -> bool {
        let link = self.link.lock().expect("link lock");
        link.epoch.as_deref() != Some(epoch) || link.rev != rev
    }

    /// Keeps the passwords of lines this computer has none for, when it keeps them.
    async fn fetch_passwords(&self, engine: &Engine) {
        if !self.link().keep_passwords {
            return;
        }
        let ids: Vec<String> = engine.snapshot().data.accounts.iter().map(|a| a.id.clone()).collect();
        let new: Vec<String> = {
            let checked = self.checked.lock().expect("checked lock");
            ids.into_iter().filter(|id| !checked.contains(id)).collect()
        };
        if new.is_empty() {
            return;
        }
        let missing = engine.missing_passwords_among(&new);
        if !missing.is_empty() {
            match self.client.passwords(&missing).await {
                Ok(passwords) => engine.store_passwords(&passwords),
                Err(e) => {
                    tracing::debug!("couldn't get the passwords from the server: {e}");
                    return;
                }
            }
        }
        if let Ok(mut checked) = self.checked.lock() {
            checked.extend(new);
        }
    }

    /// Asks again for every line's password, after "Keep passwords" was turned on.
    pub fn recheck_passwords(&self) {
        if let Ok(mut c) = self.checked.lock() {
            c.clear();
        }
        self.wake.notify_one();
    }
}

impl Remote for Server {
    fn online(&self) -> bool {
        self.status.lock().is_ok_and(|s| s.online)
    }

    fn keep_passwords(&self) -> bool {
        self.link().keep_passwords
    }

    fn ops(&self, ops: Vec<Op>) {
        self.push(Pending::Ops { ops });
    }

    fn copy_up(&self, copy: Copy) {
        if let Ok(mut t) = self.typed.lock() {
            t.extend(copy.passwords);
        }
        self.push(Pending::Lines { ids: copy.accounts.into_iter().map(|a| a.id).collect() });
    }

    fn refresh(&self, ids: Option<Vec<String>>) -> bool {
        if !self.online() {
            return false;
        }
        let client = self.client.clone();
        RUNTIME.spawn(async move {
            if let Err(e) = client.refresh(ids).await {
                tracing::warn!("couldn't ask the server to refresh: {e}");
            }
        });
        true
    }

    fn refreshed_here(&self, id: &str) {
        self.push(Pending::Readings { ids: vec![id.to_string()] });
    }

    fn verify(&self, request: VerifyRequest) -> BoxFuture<'_, Result<Usage, FetchError>> {
        let client = self.client.clone();
        Box::pin(async move {
            match RUNTIME.spawn(async move { client.verify(&request).await }).await {
                Ok(Ok(usage)) => Ok(usage),
                Ok(Err(Error::Fetch(e))) => Err(e),
                Ok(Err(e)) => Err(FetchError::Network(e.to_string())),
                Err(e) => Err(FetchError::Network(e.to_string())),
            }
        })
    }

    fn others(&self, request: OthersRequest) -> BoxFuture<'_, Vec<(LineType, Usage)>> {
        let client = self.client.clone();
        Box::pin(async move { RUNTIME.spawn(async move { client.others(&request).await.unwrap_or_default() }).await.unwrap_or_default() })
    }
}

/// Connects, syncs, listens; when the server goes away, waits a little longer each time and
/// tries again.
async fn run(server: Arc<Server>, engine: Arc<Engine>) {
    let mut stop = server.stop.subscribe();
    let mut wait = Duration::from_secs(2);
    loop {
        if *stop.borrow() {
            break;
        }
        let mut reached = false;
        let result = tokio::select! {
            r = session(&server, &engine, &mut reached) => r,
            _ = stop.changed() => break,
        };
        if reached {
            wait = Duration::from_secs(2);
        }
        tracing::info!("Klue Server: {result}");
        server.set_online(false, Some(result));
        engine.touch();
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = server.retry.notified() => {}
            _ = stop.changed() => break,
        }
        wait = (wait * 2).min(Duration::from_secs(60));
    }
    tracing::info!("stopped following Klue Server");
}

/// Puts the server's own log in the debug console, every two seconds while connected.
async fn follow_log(server: Arc<Server>) {
    let mut stop = server.stop.subscribe();
    let mut every = tokio::time::interval(Duration::from_secs(2));
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut after = 0;
    loop {
        tokio::select! {
            _ = every.tick() => {}
            _ = stop.changed() => break,
        }
        if !server.online() {
            continue;
        }
        match server.client.logs(after).await {
            Ok(Some(page)) => {
                after = page.next;
                let lines = page
                    .lines
                    .into_iter()
                    .map(|l| crate::console::Line {
                        at: l.at.with_timezone(&chrono::Local),
                        level: l.level.parse().unwrap_or(tracing::Level::INFO),
                        target: l.target,
                        text: l.text,
                        server: true,
                    })
                    .collect();
                crate::console::push_server(lines);
            }
            // A server from before 0.7 keeps its log to itself.
            Ok(None) => break,
            Err(_) => {}
        }
    }
}

/// One connection, for as long as it lasts. Ends with why it ended.
async fn session(server: &Server, engine: &Engine, reached: &mut bool) -> Error {
    match session_inner(server, engine, reached).await {
        Ok(()) => Error::Unreachable("the server closed the connection".into()),
        Err(e) => e,
    }
}

async fn session_inner(server: &Server, engine: &Engine, reached: &mut bool) -> Result<(), Error> {
    let client = &server.client;
    let health = client.health().await?;
    // Changes made while away go first, so the sync after has them.
    server.flush(engine).await?;
    server.sync(engine).await?;
    let settings = client.settings().await.ok();
    if let Ok(mut s) = server.status.lock() {
        s.health = Some(health);
        if settings.is_some() {
            s.settings = settings;
        }
    }
    let events = client.events().await?;
    *reached = true;
    server.set_online(true, None);
    // Counted as connected now that the stream is open.
    if let Ok(health) = client.health().await {
        server.set_health(health);
    }
    engine.touch();
    server.fetch_passwords(engine).await;
    tokio::pin!(events);
    let mut health_every = tokio::time::interval(Duration::from_secs(60));
    health_every.tick().await;
    loop {
        tokio::select! {
            event = events.next() => match event {
                Some(Ok(Event::Rev { epoch, rev })) => {
                    if server.behind(&epoch, rev) || server.full_sync.load(Ordering::Relaxed) {
                        server.sync(engine).await?;
                        server.fetch_passwords(engine).await;
                    }
                }
                Some(Ok(Event::Refreshing { ids, all })) => engine.show_refreshing(ids, all),
                Some(Ok(Event::Alert { event })) => {
                    let _ = NOTES.0.send(Note::Alert(event));
                }
                Some(Ok(Event::Captcha { id, image })) => {
                    if let Ok(image) = B64.decode(image) {
                        let _ = NOTES.0.send(Note::Captcha { id, image });
                    }
                }
                Some(Ok(Event::CaptchaDone { id })) => {
                    let _ = NOTES.0.send(Note::CaptchaDone { id });
                }
                Some(Err(e)) => return Err(e),
                None => return Ok(()),
            },
            _ = server.wake.notified() => {
                server.flush(engine).await?;
                if server.full_sync.load(Ordering::Relaxed) {
                    server.sync(engine).await?;
                }
                server.fetch_passwords(engine).await;
            }
            _ = health_every.tick() => {
                if let Ok(health) = client.health().await {
                    server.set_health(health);
                    engine.touch();
                }
            }
        }
    }
}
