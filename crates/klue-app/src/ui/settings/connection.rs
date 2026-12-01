//! Settings → Server: connecting to Klue Server, and once connected, how it's doing, its
//! devices, the carrier proxy, and switching back to this computer.

use std::sync::Arc;

use chrono::Utc;
use iced::{
    Alignment, Length, Task,
    font::Weight,
    widget::{button, column, container},
};
use klue_core::{
    Carrier,
    store::{Clock, Lang},
};
use klue_engine::{
    Engine,
    remote::{Health, Key, Problem, secret},
};

use super::{Edit, Msg, OK, SettingsForm, command, field, group, input, line, outcome, switch, words, wrap};
use crate::{
    app::Message,
    assets::Icon,
    i18n,
    server::{self, Back, Connected, Error, client},
    theme,
    ui::{Ctx, El, gap, hline},
};

pub const RUN: &str = "docker run -d --name klue-server --restart unless-stopped --log-opt max-size=10m --log-opt max-file=3 -p 8443:8443 -v klue-data:/data ghcr.io/karimawi/klue-server:latest";
/// Where Storage's "cap it" link goes.
const STORAGE_DOCS: &str = "https://github.com/karimawi/Klue/blob/main/docs/server.md#storage";
pub const LOGS: &str = "docker logs klue-server";
pub const START: &str = "docker start klue-server";
/// Updates the server where it runs, keeping its data and how it was started.
pub const UPDATE: &str = "curl -fsSL https://raw.githubusercontent.com/karimawi/Klue/main/crates/klue-server/update.sh | sudo bash";

pub struct ConnectForm {
    address: String,
    key: String,
    name: String,
    keep: bool,
    stage: Stage,
    error: Option<String>,
}

enum Stage {
    Form,
    Checking,
    /// The server answered; what's copied is shown before connecting.
    Found(Box<Health>),
    Connecting(Box<Health>),
    Done(Connected),
}

impl ConnectForm {
    pub fn new() -> Self {
        Self { address: String::new(), key: String::new(), name: String::new(), keep: true, stage: Stage::Form, error: None }
    }

    fn parsed(&self) -> Result<(String, Key), &'static str> {
        let key = Key::parse(&self.key).ok_or("key")?;
        let address = client::address(&self.address).or_else(|| key.address.clone()).ok_or("address")?;
        Ok((address, key))
    }
}

pub struct BackForm {
    how: Back,
    erase: bool,
    running: bool,
    error: Option<Error>,
}

#[derive(Debug, Clone)]
pub enum BackMsg {
    Open,
    How(Back),
    Erase,
    Confirm,
    Cancel,
}

fn data_dir(engine: &Engine) -> std::path::PathBuf {
    engine.data_file().parent().map(std::path::Path::to_path_buf).unwrap_or_default()
}

pub fn update_connect(f: &mut SettingsForm, msg: Msg, engine: &Arc<Engine>, lang: Lang, clock: Clock) -> Task<Message> {
    let c = &mut f.connect;
    match msg {
        Msg::Address(text) => {
            c.address = text;
            c.error = None;
        }
        Msg::Key(text) => {
            // A key with the address in it fills the address too.
            if let Some(address) = Key::parse(&text).and_then(|k| k.address)
                && c.address.trim().is_empty()
            {
                c.address = address;
            }
            c.key = text.trim().to_string();
            c.error = None;
        }
        Msg::Name(text) => c.name = text,
        Msg::Keep => c.keep = !c.keep,
        Msg::Check => {
            let w = words(lang);
            let (address, key) = match c.parsed() {
                Ok(parsed) => parsed,
                Err("key") => {
                    c.error = Some(w.bad_key.into());
                    return Task::none();
                }
                Err(_) => {
                    c.error = Some(w.bad_address.into());
                    return Task::none();
                }
            };
            c.address = address.clone();
            c.stage = Stage::Checking;
            c.error = None;
            return Task::perform(server::check(data_dir(engine), address, key), |r| wrap(Msg::Checked(r)));
        }
        Msg::Checked(result) => match result {
            Ok(health) => {
                if c.name.trim().is_empty() {
                    c.name = health.name.clone();
                }
                c.stage = Stage::Found(Box::new(health));
            }
            Err(e) => {
                c.stage = Stage::Form;
                c.error = Some(server::describe(&e, lang));
            }
        },
        Msg::Connect => {
            let (Ok((address, key)), Stage::Found(health)) = (c.parsed(), &c.stage) else {
                return Task::none();
            };
            let request = server::Connect { address, key, name: c.name.clone(), keep_passwords: c.keep, lang, clock };
            c.stage = Stage::Connecting(health.clone());
            c.error = None;
            return Task::perform(server::connect(engine.clone(), request), |r| wrap(Msg::Connected(r)));
        }
        Msg::Connected(result) => match (result, std::mem::replace(&mut c.stage, Stage::Form)) {
            (Ok(done), _) => {
                c.stage = Stage::Done(done);
                return Task::done(wrap(Msg::Load));
            }
            (Err(e), Stage::Connecting(health)) => {
                c.stage = Stage::Found(health);
                c.error = Some(server::describe(&e, lang));
            }
            (Err(e), _) => c.error = Some(server::describe(&e, lang)),
        },
        Msg::ConnectBack => {
            c.stage = Stage::Form;
            c.error = None;
        }
        _ => {}
    }
    Task::none()
}

pub fn update_connected(f: &mut SettingsForm, msg: Msg, engine: &Arc<Engine>) -> Task<Message> {
    let Some(current) = server::current() else {
        return Task::none();
    };
    match msg {
        Msg::TryNow => current.try_now(),
        Msg::CleanUp => {
            f.remote.cleaning = true;
            f.remote.cleaned = None;
            return super::call(|c| async move { c.clean_storage().await }, Msg::CleanedUp);
        }
        Msg::CleanedUp(result) => {
            f.remote.cleaning = false;
            f.remote.cleaned = Some(result.map(|c| c.freed));
            // The figures change: ask again.
            let server = current.clone();
            server::RUNTIME.spawn(async move {
                if let Ok(health) = server.client.health().await {
                    server.set_health(health);
                }
            });
        }
        Msg::NewKey(text) => f.remote.new_key = text.trim().to_string(),
        Msg::UseKey => {
            if let Some(key) = Key::parse(&f.remote.new_key) {
                server::change_key(engine, &key);
                f.remote.new_key.clear();
            }
        }
        Msg::KeepHere => {
            let keep = !current.link().keep_passwords;
            current.update_link(|l| l.keep_passwords = keep);
            if keep {
                current.recheck_passwords();
            } else {
                engine.forget_passwords();
            }
            engine.touch();
        }
        Msg::Back(m) => match m {
            BackMsg::Open => {
                let restore = current.link().has_backup(&data_dir(engine));
                let how = if current.status().online || !restore { Back::BringHere } else { Back::Restore };
                f.remote.back = Some(BackForm { how, erase: false, running: false, error: None });
            }
            BackMsg::How(how) => {
                if let Some(b) = &mut f.remote.back {
                    b.how = how;
                    b.error = None;
                }
            }
            BackMsg::Erase => {
                if let Some(b) = &mut f.remote.back {
                    b.erase = !b.erase;
                }
            }
            BackMsg::Cancel => f.remote.back = None,
            BackMsg::Confirm => {
                let Some(b) = &mut f.remote.back else {
                    return Task::none();
                };
                b.running = true;
                b.error = None;
                return Task::perform(server::switch_back(engine.clone(), b.how, b.erase), |r| wrap(Msg::SwitchedBack(r)));
            }
        },
        Msg::SwitchedBack(result) => match result {
            Ok(()) => {
                f.remote = super::Remote::default();
                f.connect = ConnectForm::new();
            }
            Err(e) => {
                if let Some(b) = &mut f.remote.back {
                    b.running = false;
                    b.error = Some(e);
                }
            }
        },
        _ => {}
    }
    Task::none()
}

pub fn view<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm) -> El<'a> {
    match server::current() {
        None => not_connected(ctx, f),
        Some(current) => connected(ctx, f, &current),
    }
}

// ---------------------------------------------------------------------------------------
// Connecting

fn step<'a>(ctx: &Ctx<'a>, n: &str, text: &str, below: Option<El<'a>>) -> El<'a> {
    let p = ctx.p;
    let bubble = container(ctx.text(n.to_string(), 12.0, Weight::ExtraBold, p.on)).center(22).style(move |_| theme::fill(p.ac, 11.0));
    let mut body = column![container(ctx.semi(text.to_string(), 13.5)).padding(super::super::pad4(2.0, 0.0, 0.0, 0.0))].spacing(8).width(Length::Fill).align_x(ctx.start());
    if let Some(below) = below {
        body = body.push(below);
    }
    ctx.row(vec![bubble.into(), body.into()]).spacing(12).align_y(Alignment::Start).into()
}

fn not_connected<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm) -> El<'a> {
    let w = words(ctx.lang);
    let c = &f.connect;
    let numbers = |n: u8| {
        if ctx.rtl() { ["١", "٢", "٣"][n as usize - 1] } else { ["1", "2", "3"][n as usize - 1] }
    };
    match &c.stage {
        Stage::Found(health) | Stage::Connecting(health) => {
            return confirm(ctx, f, health, matches!(c.stage, Stage::Connecting(_)));
        }
        Stage::Done(_) | Stage::Form | Stage::Checking => {}
    }
    let checking = matches!(c.stage, Stage::Checking);
    let fields = ctx
        .row(vec![
            field(ctx, w.address, input(ctx, w.address_placeholder, &c.address, |t| wrap(Msg::Address(t))).on_submit(wrap(Msg::Check))),
            field(ctx, w.key, input(ctx, w.key_placeholder, &c.key, |t| wrap(Msg::Key(t))).secure(true).on_submit(wrap(Msg::Check))),
        ])
        .spacing(12)
        .align_y(Alignment::Start);
    let mut form = column![fields].spacing(12).align_x(ctx.start());
    if let Some(error) = &c.error {
        form = form.push(outcome(ctx, false, error.clone()));
    }
    let ready = !c.address.trim().is_empty() && !c.key.trim().is_empty() && !checking;
    form = form.push(ctx.primary(if checking { w.checking } else { w.check }, ready.then(|| wrap(Msg::Check))));
    column![
        super::heading(ctx, w.intro_title, w.intro),
        step(ctx, numbers(1), w.step_run, Some(command(ctx, f, RUN))),
        step(ctx, numbers(2), w.step_key, Some(command(ctx, f, LOGS))),
        step(ctx, numbers(3), w.step_connect, Some(form.into())),
    ]
    .spacing(18)
    .into()
}

/// The server answered: its name, what's copied, and Connect.
fn confirm<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm, health: &Health, busy: bool) -> El<'a> {
    let s = ctx.s;
    let w = words(ctx.lang);
    let c = &f.connect;
    let lines = ctx.app.snap.data.accounts.len();
    let mut copied = vec![container(ctx.body(words::copies(lines, ctx.lang), 13.0).line_height(1.45)).padding([10, 0]).into()];
    if health.lines > 0 {
        copied.push(container(ctx.body(words::merges(health.lines, ctx.lang), 13.0).line_height(1.45)).padding([10, 0]).into());
    }
    copied.push(container(ctx.muted(w.nothing_deleted, 12.5).line_height(1.45)).padding([10, 0]).into());
    let mut page = column![
        outcome(ctx, true, words::answered(&health.version, ctx.lang)),
        field(ctx, w.name, input(ctx, w.name, &c.name, |t| wrap(Msg::Name(t)))),
        ctx.muted(w.name_hint, 12.0),
        group(ctx, w.whats_copied, copied),
        line(ctx, w.keep_passwords, Some(if c.keep { w.keep_passwords_hint } else { w.keep_off_note }), ctx.toggle(c.keep, wrap(Msg::Keep))),
    ]
    .spacing(14)
    .align_x(ctx.start());
    if let Some(error) = &c.error {
        page = page.push(outcome(ctx, false, error.clone()));
    }
    let buttons = ctx
        .row(vec![
            super::super::fill_x(),
            ctx.outline(w.back, (!busy).then(|| wrap(Msg::ConnectBack))).into(),
            ctx.primary(if busy { w.connecting } else { w.connect }, (!busy).then(|| wrap(Msg::Connect))).into(),
        ])
        .spacing(8);
    let _ = s;
    page.push(buttons).into()
}

// ---------------------------------------------------------------------------------------
// Connected

fn connected<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm, current: &server::Server) -> El<'a> {
    let p = ctx.p;
    let w = words(ctx.lang);
    let status = current.status();
    let link = current.link();
    let health = status.health.clone();
    let name = health.as_ref().map_or(link.name.clone(), |h| h.name.clone());

    // Who and how it's doing.
    let (state, color) = if status.online {
        (w.online, OK)
    } else if status.problem.is_none() {
        (w.reaching, p.mu)
    } else {
        (w.offline, p.danger)
    };
    let pill = container(
        ctx.row(vec![container(iced::widget::Space::new()).width(8).height(8).style(move |_| theme::fill(color, 4.0)).into(), ctx.text(state, 12.0, Weight::Semibold, color).into()]).spacing(6),
    )
    .padding([4, 10])
    .style(move |_| theme::fill(theme::fade(color, 0.12), 12.0));
    let mut sub = vec![ctx.num(link.address.clone(), 12.5, Weight::Normal, p.mu).into()];
    if let Some(h) = &health {
        sub.push(ctx.muted("·", 12.5).into());
        sub.push(ctx.muted(words::version(&h.version, ctx.lang), 12.5).into());
    }
    let who = column![ctx.bold(name.clone(), 17.0), ctx.row(sub).spacing(6)].spacing(3).align_x(ctx.start());
    let card = container(
        ctx.row(vec![
            container(ctx.icon(if status.online || status.problem.is_none() { Icon::Cloud } else { Icon::CloudOff }, 22.0, p.ac_tx))
                .center(44)
                .style(move |_| theme::fill(theme::fade(p.ac, 0.14), 12.0))
                .into(),
            container(who).width(Length::Fill).align_x(ctx.start()).into(),
            pill.into(),
        ])
        .spacing(14),
    )
    .padding(14)
    .style(move |_| theme::outlined(p.bg, p.dv, 12.0));

    let mut page = column![card].spacing(20).align_x(ctx.start());
    if let Stage::Done(done) = &f.connect.stage {
        page = page
            .push(column![outcome(ctx, true, words::connected_to(&done.name, ctx.lang)), ctx.muted(words::connected_text(done.added, done.merged, ctx.lang), 12.5)].spacing(4).align_x(ctx.start()));
    }
    if let Some(h) = &health
        && older(&h.version)
    {
        page = page.push(column![outcome(ctx, false, words::older_server(&h.version, ctx.lang)), command(ctx, f, UPDATE)].spacing(8).align_x(ctx.start()));
    }

    if !status.online && status.problem.is_some() {
        page = page.push(away(ctx, f, status.problem.as_ref()));
    }

    // What it last said would be stale while it's away.
    if let Some(h) = health.as_ref().filter(|_| status.online) {
        page = page.push(state_of(ctx, h));
        page = page.push(devices(ctx, h));
        if let Some(s) = &h.storage {
            page = page.push(storage(ctx, f, h, s));
        }
    }
    if status.online
        && let Some(draft) = &f.remote.draft
    {
        page = page.push(group(
            ctx,
            w.name,
            vec![container(column![input(ctx, w.name, &draft.name, |t| wrap(Msg::Edit(Edit::Name(t)))), gap(6.0), ctx.muted(w.name_hint, 12.0)].align_x(ctx.start())).padding([10, 0]).into()],
        ));
        page = page.push(proxy(ctx, f));
    }
    let keep = line(ctx, w.keep_passwords, Some(if link.keep_passwords { w.keep_passwords_hint } else { w.keep_off_note }), ctx.toggle(link.keep_passwords, wrap(Msg::KeepHere)));
    page = match &f.remote.back {
        None => page.push(group(ctx, w.this_computer, vec![keep, line(ctx, w.switch_back, Some(w.switch_back_hint), ctx.outline(w.switch_open, Some(wrap(Msg::Back(BackMsg::Open)))).into())])),
        Some(_) => page.push(group(ctx, w.this_computer, vec![keep])).push(switch_back(ctx, f, current, health.as_ref())),
    };
    page.into()
}

/// The server is newer than this app knows or older: older ones get a notice.
fn older(version: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> { v.split(['.', '-']).take(3).filter_map(|n| n.parse().ok()).collect() };
    parse(version) < parse(crate::about::VERSION)
}

/// While the server can't be reached: what to run, and the key again if it was refused.
fn away<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm, problem: Option<&Error>) -> El<'a> {
    let w = words(ctx.lang);
    let mut items = vec![];
    if let Some(problem) = problem {
        items.push(outcome(ctx, false, server::describe(problem, ctx.lang)));
    }
    if matches!(problem, Some(Error::WrongKey | Error::WrongServer)) {
        let ready = Key::parse(&f.remote.new_key).is_some();
        items.push(column![ctx.semi(w.key_again, 13.5), ctx.muted(w.key_again_hint, 12.0)].spacing(2).align_x(ctx.start()).into());
        items.push(
            ctx.row(vec![
                container(input(ctx, w.key_placeholder, &f.remote.new_key, |t| wrap(Msg::NewKey(t))).secure(true)).width(Length::Fill).into(),
                ctx.primary(w.use_key, ready.then(|| wrap(Msg::UseKey))).into(),
            ])
            .spacing(8)
            .into(),
        );
    } else {
        items.push(ctx.muted(w.offline_help, 12.5).into());
        items.push(command(ctx, f, START));
        items.push(ctx.muted(w.logs_help, 12.5).into());
        items.push(command(ctx, f, LOGS));
    }
    items.push(ctx.outline(w.try_again, Some(wrap(Msg::TryNow))).into());
    column(items).spacing(10).align_x(ctx.start()).into()
}

/// Health, uptime and the last refresh.
fn state_of<'a>(ctx: &Ctx<'a>, h: &Health) -> El<'a> {
    let w = words(ctx.lang);
    let mut rows: Vec<El<'a>> = Vec::new();
    if h.problems.is_empty() {
        rows.push(container(outcome(ctx, true, w.all_working.into())).padding([10, 0]).into());
    }
    for problem in &h.problems {
        let text = match problem {
            Problem::LinesFailing { count } => words::lines_failing(*count, ctx.lang),
            Problem::DiskLow { free } => words::disk_low(*free, ctx.lang),
            Problem::Channel { channel, error } => words::channel_failing(channel, error, ctx.lang),
        };
        rows.push(container(outcome(ctx, false, text)).padding([10, 0]).into());
    }
    let up = words::duration(ctx.now - h.started_at, ctx.lang);
    let last = h.last_refresh.map_or_else(|| w.never.to_string(), |t| i18n::moment(t, ctx.clock, ctx.lang));
    let fact = |label: &str, value: String| -> El<'a> { column![ctx.muted(label.to_string(), 12.0), ctx.semi(value, 13.5)].spacing(2).width(Length::FillPortion(1)).align_x(ctx.start()).into() };
    rows.push(container(ctx.row(vec![fact(w.uptime, up), fact(w.last_refresh, last)]).spacing(12).align_y(Alignment::Start)).padding([10, 0]).into());
    // The whole machine, not only Klue Server.
    if let Some(host) = &h.host {
        // A tenth of a percent shows a quiet machine is being measured, not stuck at 0.
        let share = |p: f32| if p < 10.0 { format!("{p:.1}%") } else { format!("{p:.0}%") };
        let cpu = match host.cpu {
            Some(p) if host.cores > 0 => format!("{} · {}", share(p), words::cores(host.cores, ctx.lang)),
            Some(p) => share(p),
            None => w.measuring.to_string(),
        };
        let memory = words::part_of(host.ram_used, host.ram_total, ctx.lang);
        rows.push(container(ctx.row(vec![fact(w.cpu, cpu), fact(w.memory, memory)]).spacing(12).align_y(Alignment::Start)).padding([10, 0]).into());
    }
    group(ctx, w.health, rows)
}

fn devices<'a>(ctx: &Ctx<'a>, h: &Health) -> El<'a> {
    let p = ctx.p;
    let w = words(ctx.lang);
    let me = server::current().map(|s| s.device_id()).unwrap_or_default();
    let mut list: Vec<&klue_engine::remote::Device> = h.devices.iter().filter(|d| h.now - d.last_seen < chrono::Duration::days(30)).collect();
    list.sort_by_key(|d| (!d.connected, std::cmp::Reverse(d.last_seen)));
    let mut rows: Vec<El<'a>> = vec![container(ctx.semi(words::connected_now(h.connected(), ctx.lang), 13.5)).padding([10, 0]).into()];
    for d in list {
        let mut title = vec![ctx.semi(d.name.clone(), 13.5).into()];
        if d.id == me {
            title.push(container(ctx.text(w.this_computer, 11.0, Weight::Semibold, p.ac_tx)).padding([2, 8]).style(move |_| theme::fill(theme::fade(p.ac, 0.14), 9.0)).into());
        }
        let when = if d.connected { w.online.to_string() } else { words::seen(&words::ago(Utc::now() - d.last_seen, ctx.lang), ctx.lang) };
        let detail = match &d.version {
            Some(v) => format!("Klue {v} · {when}"),
            None => when,
        };
        rows.push(
            container(
                ctx.row(vec![
                    ctx.icon(Icon::Monitor, 18.0, if d.connected { OK } else { p.mu }),
                    column![ctx.row(title).spacing(8), ctx.muted(detail, 12.0)].spacing(2).width(Length::Fill).align_x(ctx.start()).into(),
                ])
                .spacing(12),
            )
            .padding([9, 0])
            .into(),
        );
    }
    group(ctx, w.devices, rows)
}

/// What the server keeps, and Clean up.
fn storage<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm, h: &Health, s: &klue_engine::remote::Storage) -> El<'a> {
    let w = words(ctx.lang);
    let fact = |label: &str, value: String| -> El<'a> { column![ctx.muted(label.to_string(), 12.0), ctx.semi(value, 13.5)].spacing(2).width(Length::FillPortion(1)).align_x(ctx.start()).into() };
    let mut facts = vec![fact(w.storage_lines, words::size(s.lines, ctx.lang)), fact(w.storage_settings, words::size(s.settings, ctx.lang)), fact(w.storage_leftovers, words::size(s.leftovers, ctx.lang))];
    if let Some(free) = h.disk_free {
        facts.push(fact(w.storage_free, words::free_of(free, s.disk_total, ctx.lang)));
    }
    let result: El<'a> = match &f.remote.cleaned {
        _ if f.remote.cleaning => ctx.muted(w.cleaning, 12.5).into(),
        Some(Ok(0)) => outcome(ctx, true, w.nothing_to_clean.into()),
        Some(Ok(freed)) => outcome(ctx, true, words::cleaned(*freed, ctx.lang)),
        Some(Err(e)) => outcome(ctx, false, server::describe(e, ctx.lang)),
        None => iced::widget::Space::new().into(),
    };
    let clean = ctx
        .row(vec![container(result).width(Length::Fill).align_x(ctx.start()).into(), ctx.outline(w.clean_up, (!f.remote.cleaning).then(|| wrap(Msg::CleanUp))).into()])
        .spacing(12)
        .align_y(Alignment::Center);
    let docker = column![ctx.muted(w.docker_log_note, 12.0).line_height(1.45), ctx.link(w.docker_log_how, Message::OpenUrl(STORAGE_DOCS))].spacing(4).align_x(ctx.start());
    group(
        ctx,
        w.storage,
        vec![
            container(ctx.row(facts).spacing(12).align_y(Alignment::Start)).padding([10, 0]).into(),
            container(ctx.muted(w.storage_note, 12.0).line_height(1.45)).padding(iced::Padding::ZERO.bottom(10)).into(),
            container(clean).padding([10, 0]).into(),
            container(docker).padding([10, 0]).into(),
        ],
    )
}

/// The carrier proxy, with Test.
fn proxy<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm) -> El<'a> {
    let p = ctx.p;
    let w = words(ctx.lang);
    let Some(draft) = &f.remote.draft else {
        return gap(0.0);
    };
    let proxy = &draft.proxy;
    let mut rows = vec![container(ctx.muted(w.proxy_hint, 12.5).line_height(1.45)).padding([10, 0]).into(), switch(ctx, w.proxy_on, proxy.enabled, wrap(Msg::Edit(Edit::ProxyOn)))];
    if proxy.enabled {
        let saved = f.remote.has_secret(secret::PROXY_PASSWORD);
        let password = f.remote.secrets.get(secret::PROXY_PASSWORD).map(String::as_str).unwrap_or_default();
        let carriers: Vec<(String, bool, Option<Message>)> = std::iter::once((w.all_carriers.to_string(), proxy.carriers.is_empty(), Some(wrap(Msg::Edit(Edit::ProxyCarrier(None))))))
            .chain(Carrier::ALL.into_iter().map(|c| (i18n::carrier_name(c, ctx.lang).to_string(), proxy.carriers.contains(&c), Some(wrap(Msg::Edit(Edit::ProxyCarrier(Some(c))))))))
            .collect();
        let mut fields = column![
            field(ctx, w.proxy_url, input(ctx, w.proxy_url_placeholder, &proxy.url, |t| wrap(Msg::Edit(Edit::ProxyUrl(t))))),
            ctx.row(vec![
                field(ctx, &format!("{} · {}", w.username, w.optional), input(ctx, w.username, &proxy.username, |t| wrap(Msg::Edit(Edit::ProxyUser(t))))),
                field(
                    ctx,
                    &format!("{} · {}", w.password, w.optional),
                    input(ctx, if saved { w.saved_on_server } else { w.password }, password, |t| wrap(Msg::Secret(secret::PROXY_PASSWORD.into(), t))).secure(true)
                ),
            ])
            .spacing(12)
            .align_y(Alignment::Start),
            column![super::super::modals::label(ctx, w.use_for), gap(6.0), ctx.segmented(carriers, 34.0, 12.5)].align_x(ctx.start()),
        ]
        .spacing(12)
        .align_x(ctx.start());
        if saved && f.remote.saved.as_ref().is_some_and(|s| s.secrets.contains(secret::PROXY_PASSWORD)) {
            fields = fields.push(ctx.link(w.remove, wrap(Msg::ClearSecret(secret::PROXY_PASSWORD.into()))));
        }
        let testing = f.remote.testing_proxy;
        let mut test = vec![ctx.outline(if testing { w.testing } else { w.test }, (!testing && !proxy.url.trim().is_empty()).then(|| wrap(Msg::TestProxy))).into()];
        match &f.remote.proxy_tests {
            Some(Ok(results)) => {
                for r in results {
                    let name = i18n::carrier_name(r.carrier, ctx.lang);
                    test.push(match (r.millis, &r.error) {
                        (Some(ms), _) => outcome(ctx, true, format!("{name} · {}", words::millis(ms, ctx.lang))),
                        (None, Some(e)) => outcome(ctx, false, format!("{name} · {e}")),
                        (None, None) => outcome(ctx, false, name.to_string()),
                    });
                }
            }
            Some(Err(e)) => test.push(outcome(ctx, false, server::describe(e, ctx.lang))),
            None => {}
        }
        fields = fields.push(ctx.row(test).spacing(14).wrap());
        rows.push(container(fields).padding([10, 0]).into());
    }
    let _ = p;
    group(ctx, w.proxy, rows)
}

fn radio<'a>(ctx: &Ctx<'a>, on: bool, title: String, hint: &str, msg: Message) -> El<'a> {
    let p = ctx.p;
    let dot = container(container(iced::widget::Space::new()).width(8).height(8).style(move |_| theme::fill(if on { p.ac } else { iced::Color::TRANSPARENT }, 4.0)))
        .center(18)
        .style(move |_| theme::outlined(iced::Color::TRANSPARENT, if on { p.ac } else { p.dv }, 9.0));
    let text = column![ctx.semi(title, 13.5), ctx.muted(hint.to_string(), 12.0).line_height(1.4)].spacing(2).width(Length::Fill).align_x(ctx.start());
    button(ctx.row(vec![dot.into(), text.into()]).spacing(12).align_y(Alignment::Start))
        .width(Length::Fill)
        .padding([10, 12])
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(iced::Background::Color(if on {
                    theme::fade(p.ac, 0.08)
                } else if hovered {
                    p.sf
                } else {
                    iced::Color::TRANSPARENT
                })),
                border: theme::border(if on { p.ac } else { p.dvs }, 1.5, 10.0),
                ..Default::default()
            }
        })
        .on_press(msg)
        .into()
}

fn switch_back<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm, current: &server::Server, health: Option<&Health>) -> El<'a> {
    let p = ctx.p;
    let w = words(ctx.lang);
    let link = current.link();
    let Some(b) = &f.remote.back else {
        return gap(0.0);
    };
    let online = current.status().online;
    let mut items: Vec<El<'a>> =
        vec![gap(4.0), radio(ctx, b.how == Back::BringHere, w.bring_here.into(), if online { w.bring_here_hint } else { w.needs_server }, wrap(Msg::Back(BackMsg::How(Back::BringHere))))];
    if let Some(at) = link.backup_at.filter(|_| link.has_backup(&data_dir(&ctx.app.shared))) {
        items.push(radio(ctx, b.how == Back::Restore, words::restore_to(at, ctx.lang), w.restore_hint, wrap(Msg::Back(BackMsg::How(Back::Restore)))));
    }
    let others = health.map_or(0, |h| h.devices.iter().filter(|d| d.connected && d.id != current.device_id()).count());
    let erase = ctx
        .row(vec![
            ctx.toggle(b.erase, wrap(Msg::Back(BackMsg::Erase))),
            column![ctx.semi(w.erase, 13.5), ctx.muted(words::erase_hint(others, ctx.lang), 12.0).line_height(1.4)].spacing(2).width(Length::Fill).align_x(ctx.start()).into(),
        ])
        .spacing(10)
        .align_y(Alignment::Start);
    if online {
        items.push(container(erase).padding([8, 0]).into());
    }
    if let Some(e) = &b.error {
        items.push(outcome(ctx, false, server::describe(e, ctx.lang)));
    }
    let can = !b.running && (online || b.how == Back::Restore);
    items.push(
        ctx.row(vec![
            super::super::fill_x(),
            ctx.outline(ctx.s.cancel, (!b.running).then(|| wrap(Msg::Back(BackMsg::Cancel)))).into(),
            iced::widget::button(ctx.text(if b.running { w.switching } else { w.switch_confirm }, 14.0, Weight::ExtraBold, iced::Color::WHITE))
                .padding([9, 14])
                .style(move |_, status| {
                    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                    button::Style {
                        background: Some(iced::Background::Color(if hovered { theme::mix(p.danger, iced::Color::BLACK, 0.12) } else { p.danger })),
                        border: theme::border(p.danger, 0.0, 9.0),
                        ..Default::default()
                    }
                })
                .on_press_maybe(can.then(|| wrap(Msg::Back(BackMsg::Confirm))))
                .into(),
        ])
        .spacing(8)
        .into(),
    );
    column![column![ctx.caps(w.switch_back), gap(6.0), hline(p.dv, 2.0)].align_x(ctx.start()), column(items).spacing(8).align_x(ctx.start())].spacing(4).align_x(ctx.start()).into()
}
