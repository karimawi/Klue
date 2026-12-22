//! Where the lines are, and asking for them. In order, klue-cli works with:
//!
//! 1. made-up lines, with `--demo`;
//! 2. Klue Server with the key given (`--key` or `KLUE_KEY`);
//! 3. Klue Server, when klue-cli runs where it does (`KLUE_DATA` holds its key);
//! 4. Klue Server as `klue-cli server connect` saved it;
//! 5. Klue Server as the Klue app on this computer follows it;
//! 6. the Klue app, while it's open on this computer;
//! 7. Klue's data on this computer, while the app is closed.

use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
    io::{BufRead, BufReader, IsTerminal, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use base64::Engine as _;
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use interprocess::local_socket::{GenericNamespaced, Stream as LocalStream, ToNsName, prelude::*};
use klue_client::{Client, Device};
use klue_core::{
    LineType, Usage,
    store::{Account, AppData, Clock, Lang, Secrets, Store, Theme},
    transfer,
};
use klue_engine::{
    Engine, Op,
    control::{self, Reply, Request},
    remote::{Access, AddRequest, Copied, Copy, Event, Key, OthersRequest, PORT, ReportPeriod, SharedSettings, VerifyRequest},
};
use serde::{Deserialize, Serialize};

use crate::{Fail, NOT_ALLOWED, Result, VERSION};

/// The Klue app's link to the server it follows (its `server.json`).
const APP_LINK: &str = "server.json";
/// Where the app keeps the key's secret, in the credential store.
const APP_KEY_ENTRY: &str = "server-key";
/// klue-cli's own link, from `klue-cli server connect`. The app doesn't read it.
const CLI_LINK: &str = "cli-server.json";
const CLI_KEY_ENTRY: &str = "cli-server-key";

/// What chooses the backend: the global flags.
pub struct Pick {
    pub demo: bool,
    pub key: Option<String>,
    pub address: Option<String>,
}

pub enum Backend {
    /// Klue's data on this computer, worked on by klue-cli itself while the app is closed, or
    /// the demo's made-up lines.
    Here { engine: Arc<Engine>, dir: PathBuf },
    /// The Klue app, open on this computer.
    App { dir: PathBuf },
    /// Klue Server.
    Server(Box<Server>),
}

pub struct Server {
    pub client: Client,
    /// `host:port`, as it's reached.
    pub address: String,
    /// The certificate's fingerprint, for the keys made for other devices.
    pub fingerprint: String,
    pub via: Via,
    /// This computer's Klue data, if it has any.
    pub dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Via {
    /// `--key` or `KLUE_KEY`.
    Given,
    /// klue-cli runs where Klue Server does.
    OnServer,
    /// `klue-cli server connect`.
    Cli,
    /// The Klue app on this computer follows it.
    App,
}

/// The lines and settings, as a command sees them.
pub struct View {
    pub data: AppData,
    pub refreshing: BTreeSet<String>,
    /// No internet where the lines are refreshed, the last time it was looked for.
    pub offline: bool,
    pub demo: bool,
    /// What the key may do, when it's a server's sub key.
    pub access: Option<Access>,
    /// The server's name, when the lines are there.
    pub server: Option<String>,
    /// The server's version, when the lines are there.
    pub version: Option<String>,
    /// Shown from this computer's copy since the server can't be reached, and why.
    pub stale: Option<String>,
    /// Whether Klue's notice has been accepted where the signing in happens: always, on a
    /// server (see `notice`).
    pub accepted: bool,
    shown: BTreeMap<String, Account>,
}

impl View {
    fn new(data: AppData, refreshing: BTreeSet<String>, offline: bool, demo: bool) -> View {
        let shown = klue_engine::as_shown(&data);
        View { data, refreshing, offline, demo, access: None, server: None, version: None, stale: None, accepted: true, shown }
    }

    /// A line as the app shows it: its related bundles together, when that's the setting.
    pub fn shown<'a>(&'a self, account: &'a Account) -> &'a Account {
        self.shown.get(&account.id).unwrap_or(account)
    }

    pub fn clock(&self) -> Clock {
        self.data.settings.clock
    }
}

#[cfg(test)]
impl View {
    pub fn for_tests(data: AppData, refreshing: BTreeSet<String>) -> View {
        View::new(data, refreshing, false, false)
    }
}

impl Backend {
    pub async fn pick(p: &Pick) -> Result<Backend> {
        if p.demo || std::env::var_os("KLUE_DEMO").is_some() {
            let dir = std::env::temp_dir().join("klue-demo");
            let store = Store::open(&dir).map_err(|e| Fail::other(format!("Can't use {}: {e}", dir.display())))?;
            let engine = Engine::new(store, Box::new(Secrets::new()), true, VERSION);
            return Ok(Backend::Here { engine, dir });
        }
        let dir = klue_core::store::default_data_dir();
        if let Some(text) = &p.key {
            let key = Key::parse(text).ok_or_else(|| Fail::usage("That isn't a Klue Server key. Keys look like klue://203.0.113.7:8443#… or, without the address, two parts with a dot between."))?;
            let address = match p.address.as_deref().or(key.address.as_deref()) {
                Some(a) => klue_client::address(a).ok_or_else(|| Fail::usage(format!("\"{a}\" isn't an address")))?,
                None => return Err(Fail::usage("This key doesn't say where the server is: give its address with --address.")),
            };
            return Ok(Backend::Server(Box::new(Server::new(&address, &key, Via::Given, dir, None))));
        }
        if let Some(server) = on_server() {
            return Ok(Backend::Server(Box::new(server)));
        }
        let Some(dir) = dir else { return Err(Fail::other("Klue's data folder can't be found: this account has no home folder.")) };
        if let Some(link) = Link::load(&dir, CLI_LINK) {
            let secret = link.secret.clone().or_else(|| Secrets::new().get_named(CLI_KEY_ENTRY)).ok_or_else(|| Fail::other("klue-cli's server key is missing from the credential store: run klue-cli server connect again."))?;
            let key = Key { secret, fingerprint: link.fingerprint.clone(), address: None };
            return Ok(Backend::Server(Box::new(Server::new(&link.address, &key, Via::Cli, Some(dir), None))));
        }
        if let Some(link) = Link::load(&dir, APP_LINK) {
            let secret = link.secret.clone().or_else(|| Secrets::new().get_named(APP_KEY_ENTRY)).ok_or_else(|| Fail::other("Klue follows Klue Server, but its key is missing from this computer's credential store. Connect Klue again in Settings → Server."))?;
            let key = Key { secret, fingerprint: link.fingerprint.clone(), address: None };
            return Ok(Backend::Server(Box::new(Server::new(&link.address, &key, Via::App, Some(dir), None))));
        }
        Backend::local(&dir).await
    }

    /// This computer's own copy: the app while it's open, else Klue's data here.
    async fn local(dir: &Path) -> Result<Backend> {
        match app_answers(dir).await {
            Ok(()) => Ok(Backend::App { dir: dir.to_path_buf() }),
            Err(AppFail::NotRunning) => Ok(Backend::here(dir)?),
            // With no token of this user's, the Klue that answers is someone else's: this
            // user's own would have written one as it started.
            Err(AppFail::Stranger | AppFail::NoToken) => {
                eprintln!("klue-cli: another Klue answers on Klue's socket (another user's, maybe); working on this account's Klue data directly.");
                Ok(Backend::here(dir)?)
            }
            Err(e) => Err(e.into()),
        }
    }

    fn here(dir: &Path) -> Result<Backend> {
        let store = Store::open(dir).map_err(|e| Fail::other(format!("Can't use {}: {e}", dir.display())))?;
        let engine = Engine::new(store, Box::new(Secrets::new()), false, VERSION);
        answer_captchas(&engine);
        Ok(Backend::Here { engine, dir: dir.to_path_buf() })
    }

    /// Where the lines are, in words.
    pub fn describe(&self) -> String {
        match self {
            Backend::Here { engine, .. } if engine.demo => "made-up lines (the demo; nothing is kept)".into(),
            Backend::Here { dir, .. } => format!("Klue's data on this computer, in {} (the app is closed)", dir.display()),
            Backend::App { .. } => "the Klue app, open on this computer".into(),
            Backend::Server(s) => format!(
                "Klue Server at {}{}",
                s.address,
                match s.via {
                    Via::Given => ", with the key given",
                    Via::OnServer => ", on this machine",
                    Via::Cli => ", connected with klue-cli server connect",
                    Via::App => ", which the Klue app on this computer follows",
                }
            ),
        }
    }

    pub fn server(&self) -> Option<&Server> {
        match self {
            Backend::Server(s) => Some(s),
            _ => None,
        }
    }

    /// The server, for what only a server does.
    pub fn need_server(&self) -> Result<&Server> {
        self.server().ok_or_else(|| {
            Fail::usage(
                "klue-cli isn't working with Klue Server: this computer doesn't follow one. Connect the Klue app to it in Settings → Server, run klue-cli server connect, or give a key with --key.",
            )
        })
    }

    async fn ask(&self, request: Request) -> Result<Reply> {
        match self {
            Backend::Here { engine, .. } => Ok(control::answer(engine, request).await),
            Backend::App { dir } => {
                let dir = dir.clone();
                let waiting = matches!(request, Request::Refresh { .. } | Request::Verify { .. } | Request::Others { .. });
                if waiting && std::io::stderr().is_terminal() {
                    eprintln!("Asking the Klue app; a captcha, if the carrier asks for one, shows in its window.");
                }
                tokio::task::spawn_blocking(move || converse(&dir, &request)).await.map_err(|e| Fail::other(e.to_string()))?.map_err(Fail::from)
            }
            Backend::Server(_) => Err(Fail::other("not for a server")),
        }
    }

    pub async fn view(&self) -> Result<View> {
        match self {
            Backend::Server(s) => s.view().await,
            _ => match self.ask(Request::Data).await? {
                Reply::Data { data, refreshing, offline, demo, accepted } => {
                    let mut view = View::new(data, refreshing, offline, demo);
                    view.accepted = accepted;
                    Ok(view)
                }
                other => Err(unexpected(other)),
            },
        }
    }

    /// Changes, as the app's windows make them. A sub key's changes to how this computer
    /// shows things stay on this computer.
    pub async fn ops(&self, view: &View, ops: Vec<Op>) -> Result<()> {
        match self {
            Backend::Server(s) if view.access.is_some() => {
                if !ops.iter().all(Op::personal) {
                    return Err(Fail::NotAllowed(NOT_ALLOWED.into()));
                }
                match (s.via, &s.dir) {
                    (Via::App, Some(dir)) => done(Backend::local(dir).await?.ask(Request::Ops { ops }).await?),
                    _ => Err(Fail::NotAllowed(NOT_ALLOWED.into())),
                }
            }
            Backend::Server(s) => {
                // A server older than a change skips it, and leaves that setting to each
                // computer: as the app does, it goes to the app on this one.
                let old = view.version.as_deref().and_then(|v| ops.iter().find(|op| !klue_engine::remote::understands(v, op)).map(|op| (v, op)));
                let Some((version, op)) = old else { return Ok(s.client.ops(&ops).await?) };
                match (s.via, &s.dir) {
                    (Via::App, Some(dir)) if ops.iter().all(Op::personal) => done(Backend::local(dir).await?.ask(Request::Ops { ops }).await?),
                    _ => Err(Fail::other(too_old(version, op))),
                }
            }
            _ => done(self.ask(Request::Ops { ops }).await?),
        }
    }

    /// Klue's notice was accepted at klue-cli: Klue may sign in from this computer now.
    pub async fn accept(&self) -> Result<()> {
        match self {
            Backend::Server(_) => Ok(()),
            _ => done(self.ask(Request::Accept).await?),
        }
    }

    /// This computer's own settings, which aren't the server's: they go to the app, or to
    /// Klue's data here while it's closed.
    pub async fn personal(&self, theme: Option<Theme>, lang: Option<Lang>, clock: Option<Clock>) -> Result<()> {
        let request = Request::Personal { theme, lang, clock };
        match self {
            Backend::Server(s) => match (&s.dir, s.via) {
                (Some(dir), Via::App | Via::Cli | Via::Given) => done(Backend::local(dir).await?.ask(request).await?),
                _ => Err(Fail::usage("Theme, language and clock are the Klue app's, on each computer: there's none here.")),
            },
            _ => done(self.ask(request).await?),
        }
    }

    /// Refreshes these lines, or every line, and returns once they're done.
    pub async fn refresh(&self, ids: Option<Vec<String>>, view: &View) -> Result<()> {
        match self {
            Backend::Server(s) => {
                if view.access.as_ref().is_some_and(|a| !a.refresh) {
                    return Err(Fail::NotAllowed("This server key is a sub key that can't refresh: its lines refresh on the server's schedule.".into()));
                }
                // A sub key's refresh has no "all": it's its lines, one by one.
                let ids = match ids {
                    None if view.access.is_some() => Some(view.data.accounts.iter().filter(|a| !a.archived).map(|a| a.id.clone()).collect()),
                    ids => ids,
                };
                s.refresh(ids).await
            }
            _ => done(self.ask(Request::Refresh { ids }).await?),
        }
    }

    /// Signs in to the carrier with a new line's number and password.
    pub async fn verify(&self, request: VerifyRequest) -> Result<Usage> {
        match self {
            Backend::Server(s) => s.with_captchas(s.client.verify(&request)).await,
            _ => match self.ask(Request::Verify { request }).await? {
                Reply::Usage { usage } => Ok(*usage),
                Reply::Failed { error } => Err(Fail::fetch(&error)),
                other => Err(unexpected(other)),
            },
        }
    }

    /// The account's other lines that Klue doesn't have yet.
    pub async fn others(&self, request: OthersRequest) -> Result<Vec<(LineType, Usage)>> {
        match self {
            Backend::Server(s) => s.with_captchas(s.client.others(&request)).await,
            _ => match self.ask(Request::Others { request }).await? {
                Reply::Others { lines } => Ok(lines),
                other => Err(unexpected(other)),
            },
        }
    }

    pub async fn add(&self, request: AddRequest) -> Result<String> {
        match self {
            Backend::Server(s) => Ok(s.client.add_line(&request).await?.id),
            _ => match self.ask(Request::Add { request: Box::new(request) }).await? {
                Reply::Added { id } => Ok(id),
                Reply::Failed { error } => Err(Fail::fetch(&error)),
                other => Err(unexpected(other)),
            },
        }
    }

    /// How many of these lines, just added to Klue's data here, have no password in the
    /// credential store. Without a store to use (on Linux, no Secret Service) Klue holds
    /// passwords only while it runs, and klue-cli stops right away.
    pub fn passwords_lost(&self, ids: &[String]) -> usize {
        let Backend::Here { engine, .. } = self else { return 0 };
        if engine.demo {
            return 0;
        }
        let data = engine.snapshot().data;
        let store = Secrets::new();
        ids.iter().filter_map(|id| data.account(id)).filter(|a| store.get(a).is_none()).count()
    }

    /// An export file of these lines, their passwords sealed with `passphrase` if there's one.
    pub async fn export(&self, view: &View, ids: Vec<String>, passphrase: Option<String>) -> Result<Vec<u8>> {
        match self {
            Backend::Server(s) => {
                // A sub key never sees passwords; the lines alone it may take.
                let passwords = match &passphrase {
                    Some(_) if view.access.is_some() => {
                        return Err(Fail::NotAllowed("This server key is a sub key: it can't see the lines' passwords. Export the lines without them, with --no-passwords.".into()));
                    }
                    Some(_) => s.client.passwords(&ids).await?,
                    None => BTreeMap::new(),
                };
                let accounts: Vec<Account> = ids.iter().filter_map(|id| view.data.account(id).cloned()).collect();
                tokio::task::spawn_blocking(move || {
                    let refs: Vec<&Account> = accounts.iter().collect();
                    transfer::Export::new(&refs, VERSION, passphrase.as_deref().map(|p| (p, &passwords))).map(|e| e.to_json())
                })
                .await
                .map_err(|e| Fail::other(e.to_string()))?
                .map_err(|e| Fail::other(format!("The export couldn't be made: {e}.")))
            }
            _ => match self.ask(Request::Export { ids, passphrase }).await? {
                Reply::Export { file } => Ok(file.into_bytes()),
                other => Err(unexpected(other)),
            },
        }
    }

    /// Takes in lines from an export file. Says how many were added, how many were here
    /// already, and how many of the new ones lost their password (see `passwords_lost`).
    pub async fn import(&self, view: &View, lines: Vec<(transfer::Line, Option<String>)>) -> Result<(usize, usize, usize)> {
        let here = |l: &transfer::Line| view.data.accounts.iter().any(|a| l.is(a));
        match self {
            Backend::Server(s) => {
                if view.access.is_some() {
                    return Err(Fail::NotAllowed(NOT_ALLOWED.into()));
                }
                // Lines already there take the file's history; new ones need their password.
                let mut copy = Copy { accounts: Vec::new(), passwords: BTreeMap::new(), groups: view.data.groups.clone(), settings: SharedSettings::of(&view.data.settings) };
                for (line, password) in &lines {
                    if !here(line) && password.is_none() {
                        continue;
                    }
                    let account = line.to_account();
                    if let Some(password) = password {
                        copy.passwords.insert(account.id.clone(), password.clone());
                    }
                    copy.accounts.push(account);
                }
                let Copied { added, merged } = s.client.copy_in(&copy).await?;
                Ok((added, merged, 0))
            }
            _ => {
                let merged = lines.iter().filter(|(l, _)| here(l)).count();
                match self.ask(Request::Import { lines }).await? {
                    Reply::Imported { ids } => {
                        let new: Vec<String> = ids.iter().filter(|id| view.data.account(id).is_none()).cloned().collect();
                        Ok((ids.len().saturating_sub(merged), merged, self.passwords_lost(&new)))
                    }
                    other => Err(unexpected(other)),
                }
            }
        }
    }

    /// The PDF report: the server's, or made here.
    pub async fn report(&self, view: &View, lang: Lang, period: ReportPeriod) -> Result<Vec<u8>> {
        if let Backend::Server(s) = self {
            return Ok(s.client.report(lang, period).await?);
        }
        let accounts: Vec<Account> = view.data.accounts.iter().filter(|a| !a.archived).map(|a| view.shown(a).clone()).collect();
        let look = klue_report::Look { lang, clock: view.clock(), now: Utc::now(), server: None, vat_included: view.data.settings.vat_included };
        let period = match period {
            ReportPeriod::Cycle => klue_report::Period::Cycle,
            ReportPeriod::Week => klue_report::Period::Week,
            ReportPeriod::Month => klue_report::Period::Month,
        };
        tokio::task::spawn_blocking(move || {
            let refs: Vec<&Account> = accounts.iter().collect();
            klue_report::report_pdf(&refs, period, &look)
        })
        .await
        .ok()
        .flatten()
        .ok_or_else(|| Fail::other("The report couldn't be made."))
    }
}

impl Server {
    fn new(address: &str, key: &Key, via: Via, dir: Option<PathBuf>, name: Option<String>) -> Server {
        let device_dir = dir.clone().unwrap_or_else(std::env::temp_dir);
        let _ = std::fs::create_dir_all(&device_dir);
        let mut device = Device::here(&device_dir, VERSION);
        if let Some(name) = name {
            device.name = name;
        }
        Server { client: Client::new(address, &key.secret, &key.fingerprint, device), address: address.to_string(), fingerprint: key.fingerprint.clone(), via, dir }
    }

    /// Where other devices reach the server, for the keys made for them. On the server itself
    /// that's `KLUE_ADDRESS`, as in the key it prints; without it, the key goes without one.
    pub fn public_address(&self) -> Option<String> {
        match self.via {
            Via::OnServer => std::env::var("KLUE_ADDRESS").ok().and_then(|a| klue_client::address(&a)),
            _ => Some(self.address.clone()),
        }
    }

    async fn view(&self) -> Result<View> {
        let (sync, health) = tokio::join!(self.client.sync(None, 0), self.client.health());
        let sync = match sync {
            Ok(sync) => sync,
            // The app keeps a copy of what the server last sent: better than nothing.
            Err(e @ (klue_client::Error::Unreachable(_) | klue_client::Error::Offline)) if self.via == Via::App => {
                let Some(dir) = &self.dir else { return Err(e.into()) };
                let data = Store::open(dir).map_err(|e| Fail::other(e.to_string()))?.load();
                let mut view = View::new(data, BTreeSet::new(), false, false);
                let why = Fail::from(e);
                let synced = view.data.last_sync().map(|t| format!(" (last refreshed {})", crate::text::ago(t, Utc::now()))).unwrap_or_default();
                eprintln!("klue-cli: {} Showing this computer's copy{synced}.", why.text());
                view.stale = Some(why.text().to_string());
                return Ok(view);
            }
            Err(e) => return Err(e.into()),
        };
        let mut data = AppData::default();
        sync.apply_to(&mut data);
        // The app's own settings stay its own, and with a sub key, so does how it shows
        // amounts and related bundles. A server before 0.8 leaves related bundles to each
        // computer too.
        let health = health.ok();
        let access = health.as_ref().and_then(|h| h.access.clone());
        if let (Via::App, Some(dir)) = (self.via, &self.dir) {
            let mine = Store::open(dir).map(|s| s.load().settings).unwrap_or_default();
            data.settings.set_theme(mine.theme());
            data.settings.lang = mine.lang;
            data.settings.clock = mine.clock;
            if access.is_some() {
                data.settings.vat_included = mine.vat_included;
            }
            if access.is_some() || sync.settings.as_ref().is_some_and(|s| s.consolidate.is_none()) {
                data.settings.consolidate = mine.consolidate;
            }
        }
        let mut view = View::new(data, sync.refreshing.clone(), health.as_ref().is_some_and(|h| h.offline), false);
        view.access = access;
        view.version = health.as_ref().map(|h| h.version.clone());
        view.server = health.map(|h| h.name);
        Ok(view)
    }

    /// Asks the server to refresh and follows its events until it's done, answering any
    /// captcha the carrier asks for.
    async fn refresh(&self, ids: Option<Vec<String>>) -> Result<()> {
        // Listening first, so the refresh isn't missed.
        let mut events = Box::pin(self.client.events().await?);
        self.client.refresh(ids.clone()).await?;
        let mut pending: BTreeSet<String> = ids.clone().unwrap_or_default().into_iter().collect();
        let mut started: BTreeSet<String> = BTreeSet::new();
        let mut seen_all = false;
        let mut busy = false;
        let mut quiet = Instant::now();
        // A line that doesn't start this soon isn't going to (refreshed a moment ago, or
        // the carrier is refusing sign-ins for now).
        const START: Duration = Duration::from_secs(8);
        let deadline = Instant::now() + Duration::from_secs(15 * 60);
        loop {
            let wait = if busy { deadline.saturating_duration_since(Instant::now()) } else { START.saturating_sub(quiet.elapsed()) };
            let event = match tokio::time::timeout(wait, events.next()).await {
                Err(_) if busy => return Err(Fail::other("The refresh is taking more than 15 minutes; it carries on, on the server.")),
                Err(_) => return Ok(()),
                Ok(None) => return Err(Fail::Unreachable("Klue Server stopped answering during the refresh.".into())),
                Ok(Some(Err(e))) => return Err(e.into()),
                Ok(Some(Ok(event))) => event,
            };
            match event {
                Event::Refreshing { ids: now, all } => {
                    quiet = Instant::now();
                    if ids.is_none() {
                        seen_all |= all;
                        if seen_all && !all {
                            return Ok(());
                        }
                        busy = all;
                    } else {
                        started.extend(now.iter().filter(|id| pending.contains(*id)).cloned());
                        let finished: Vec<String> = started.iter().filter(|id| !now.contains(*id)).cloned().collect();
                        for id in finished {
                            started.remove(&id);
                            pending.remove(&id);
                        }
                        if pending.is_empty() {
                            return Ok(());
                        }
                        busy = !started.is_empty();
                    }
                }
                Event::Captcha { id, image } => self.answer_captcha(&id, &image).await,
                _ => {}
            }
        }
    }

    /// Runs `work`, answering the captchas the server relays meanwhile.
    async fn with_captchas<T>(&self, work: impl Future<Output = std::result::Result<T, klue_client::Error>>) -> Result<T> {
        let events = if interactive() { self.client.events().await.ok() } else { None };
        let Some(events) = events else { return Ok(work.await?) };
        let mut events = Box::pin(events);
        tokio::pin!(work);
        loop {
            tokio::select! {
                result = &mut work => return Ok(result?),
                Some(Ok(event)) = events.next() => {
                    if let Event::Captcha { id, image } = event {
                        self.answer_captcha(&id, &image).await;
                    }
                }
            }
        }
    }

    async fn answer_captcha(&self, id: &str, image: &str) {
        let Ok(image) = base64::engine::general_purpose::STANDARD.decode(image) else { return };
        let answer = tokio::task::spawn_blocking(move || prompt_captcha(&image)).await.ok().flatten();
        if let Err(e) = self.client.captcha(id, answer).await {
            tracing::debug!("the captcha's answer didn't go through: {e}");
        }
    }
}

/// klue-cli runs where Klue Server does: `KLUE_DATA` holds the server's key and certificate,
/// and the server listens on this machine.
fn on_server() -> Option<Server> {
    let data = PathBuf::from(std::env::var_os("KLUE_DATA")?);
    let secret = std::fs::read_to_string(data.join("key")).ok()?.trim().to_string();
    let pem = std::fs::read_to_string(data.join("cert.pem")).ok()?;
    let der = pem_der(&pem)?;
    let key = Key { secret, fingerprint: klue_client::fingerprint(&der), address: None };
    let port: u16 = std::env::var("KLUE_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(PORT);
    Some(Server::new(&format!("127.0.0.1:{port}"), &key, Via::OnServer, Some(data), Some("klue-cli on the server".into())))
}

/// The first certificate in a PEM file, as DER.
fn pem_der(pem: &str) -> Option<Vec<u8>> {
    let body: String = pem.lines().skip_while(|l| !l.starts_with("-----BEGIN CERTIFICATE")).skip(1).take_while(|l| !l.starts_with("-----END")).collect();
    base64::engine::general_purpose::STANDARD.decode(body.trim()).ok()
}

/// A link to a server, as the app or klue-cli saves it next to Klue's data.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Link {
    pub address: String,
    pub fingerprint: String,
    /// Only when the computer has no credential store to keep it in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default = "Utc::now")]
    pub connected_at: DateTime<Utc>,
}

impl Link {
    fn load(dir: &Path, file: &str) -> Option<Link> {
        serde_json::from_slice(&std::fs::read(dir.join(file)).ok()?).ok()
    }
}

/// Saves klue-cli's own link to a server, with its secret in the credential store when
/// there is one.
pub fn save_cli_link(dir: &Path, address: &str, key: &Key, name: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let secrets = Secrets::new();
    let secret = (!secrets.set_named(CLI_KEY_ENTRY, &key.secret)).then(|| key.secret.clone());
    let link = Link { address: address.to_string(), fingerprint: key.fingerprint.clone(), secret, name: name.to_string(), connected_at: Utc::now() };
    let json = serde_json::to_vec_pretty(&link).map_err(std::io::Error::other)?;
    let tmp = dir.join(format!("{CLI_LINK}.tmp"));
    let _ = std::fs::remove_file(&tmp);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&tmp)?.write_all(&json)?;
    std::fs::rename(tmp, dir.join(CLI_LINK))
}

/// Forgets klue-cli's own link; `None` if there was none.
pub fn forget_cli_link(dir: &Path) -> Option<Link> {
    let link = Link::load(dir, CLI_LINK)?;
    Secrets::new().delete_named(CLI_KEY_ENTRY);
    let _ = std::fs::remove_file(dir.join(CLI_LINK));
    Some(link)
}

/// Asks the server at `address` for its health with `key`, to check both before saving them.
pub async fn check(address: &str, key: &Key, dir: Option<PathBuf>) -> Result<klue_engine::remote::Health> {
    let server = Server::new(address, key, Via::Cli, dir, None);
    server.client.ping().await?;
    Ok(server.client.health().await?)
}

fn done(reply: Reply) -> Result<()> {
    match reply {
        Reply::Done => Ok(()),
        other => Err(unexpected(other)),
    }
}

fn unexpected(reply: Reply) -> Fail {
    match reply {
        Reply::Refused { reason } => Fail::other(format!("The Klue app refused: {reason}")),
        Reply::Failed { error } => Fail::fetch(&error),
        other => Fail::other(format!("Unexpected answer from the Klue app: {other:?}")),
    }
}

/// Why a server older than `op` can't keep it.
fn too_old(version: &str, op: &Op) -> String {
    let since = op.since().map(|[a, b, c]| format!("{a}.{b}.{c}")).unwrap_or_default();
    let what = match op {
        Op::SetVat { .. } => "Recharge amounts",
        Op::SetConsolidate { .. } => "Related bundles",
        _ => return format!("Klue Server {version} can't take this change: it needs {since} or later."),
    };
    format!("Klue Server {version} doesn't keep the {what} setting: until it's {since} or later, each Klue app keeps its own, in Settings → General.")
}

/// What can go wrong asking the open app.
#[derive(Debug)]
enum AppFail {
    NotRunning,
    /// A Klue from before 0.8, which doesn't know klue-cli: it showed its window instead.
    Old,
    /// It's just started; asked again in a moment.
    Starting,
    /// The app is open but its token isn't where klue-cli looks.
    NoToken,
    /// What answered doesn't have the token: not this user's Klue.
    Stranger,
    Broken(String),
}

impl From<AppFail> for Fail {
    fn from(e: AppFail) -> Self {
        match e {
            AppFail::NotRunning => Fail::other("The Klue app closed."),
            AppFail::Old => Fail::other("The Klue app open on this computer is older than klue-cli: update it, or close it and klue-cli works on Klue's data by itself."),
            AppFail::Starting => Fail::other("The Klue app is still starting; try again in a moment."),
            AppFail::NoToken => Fail::other("The Klue app is open, but klue-cli can't read the token it keeps next to its data. Close Klue and open it again."),
            AppFail::Stranger => Fail::other("Something that isn't this computer's Klue answers on Klue's socket."),
            AppFail::Broken(e) => Fail::other(format!("Asking the Klue app failed: {e}")),
        }
    }
}

/// Whether the app is open and answers, waiting a little while it starts.
async fn app_answers(dir: &Path) -> std::result::Result<(), AppFail> {
    let started = Instant::now();
    loop {
        let d = dir.to_path_buf();
        match tokio::task::spawn_blocking(move || converse(&d, &Request::Data)).await.map_err(|e| AppFail::Broken(e.to_string()))? {
            Ok(_) => return Ok(()),
            Err(AppFail::Starting) if started.elapsed() < Duration::from_secs(10) => tokio::time::sleep(Duration::from_millis(300)).await,
            Err(e) => return Err(e),
        }
    }
}

/// One request to the open app: proof both ways (see `klue_engine::control`), then the
/// request and its answer.
fn converse(dir: &Path, request: &Request) -> std::result::Result<Reply, AppFail> {
    let broken = |e: std::io::Error| AppFail::Broken(e.to_string());
    let name = control::SOCKET.to_ns_name::<GenericNamespaced>().map_err(broken)?;
    let Ok(conn) = LocalStream::connect(name) else { return Err(AppFail::NotRunning) };
    let mut conn = BufReader::new(conn);
    let mine = control::nonce();
    conn.get_mut().write_all(control::hello(&mine).as_bytes()).map_err(broken)?;
    let mut line = String::new();
    if conn.read_line(&mut line).map_err(broken)? == 0 {
        return Err(AppFail::Old);
    }
    if line.trim() == "starting" {
        return Err(AppFail::Starting);
    }
    let token = control::token(dir).ok_or(AppFail::NoToken)?;
    let theirs = control::check_greeting(&line, &token, &mine).ok_or(AppFail::Stranger)?;
    conn.get_mut().write_all(control::line(&token, &theirs, request).as_bytes()).map_err(broken)?;
    line.clear();
    if conn.read_line(&mut line).map_err(broken)? == 0 {
        return Err(AppFail::Broken("the app closed before answering".into()));
    }
    serde_json::from_str(&line).map_err(|e| AppFail::Broken(format!("its answer can't be read ({e}); are Klue and klue-cli the same version?")))
}

/// Whether a person is at the terminal to answer.
pub fn interactive() -> bool {
    std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

/// The captchas klue-cli's own engine can't read go to the terminal.
fn answer_captchas(engine: &Arc<Engine>) {
    let Some(mut requests) = engine.take_captcha_requests() else { return };
    tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            let image = request.image;
            let answer = tokio::task::spawn_blocking(move || prompt_captcha(&image)).await.ok().flatten();
            let _ = request.reply.send(answer);
        }
    });
}

/// Asks for a captcha at the terminal: the picture is saved to a file and opened, and what
/// it says is typed. `None` without a terminal, or when it's skipped.
fn prompt_captcha(image: &[u8]) -> Option<String> {
    if !interactive() {
        return None;
    }
    let extension = match image {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, ..] => "jpg",
        [b'G', b'I', b'F', ..] => "gif",
        _ => "png",
    };
    let path = std::env::temp_dir().join(format!("klue-captcha-{}.{extension}", uuid::Uuid::new_v4().simple()));
    std::fs::write(&path, image).ok()?;
    eprintln!("The carrier asks for a captcha: {}", path.display());
    open(&path);
    eprint!("Type what the picture says (Enter skips it): ");
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    let read = std::io::stdin().read_line(&mut answer);
    let _ = std::fs::remove_file(&path);
    read.ok()?;
    Some(answer.trim().to_string()).filter(|a| !a.is_empty())
}

/// Opens a file with what the system opens it with, if it can.
fn open(path: &Path) {
    #[cfg(target_os = "windows")]
    let command = std::process::Command::new("cmd").args(["/C", "start", ""]).arg(path).spawn();
    #[cfg(target_os = "macos")]
    let command = std::process::Command::new("open").arg(path).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let command = std::process::Command::new("xdg-open").arg(path).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
    if command.is_err() {
        tracing::debug!("couldn't open {}", path.display());
    }
}
