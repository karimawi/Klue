//! Settings, in sections down the side: this computer's (General, Alerts, Data), phone
//! widgets (Widgets), the connection to Klue Server (Server) and, once one is connected, what
//! the server sends (Telegram, Email, Webhooks, Reports) and who else sees its lines (Sub
//! keys). A computer with a sub key has General and Server alone. See docs/server.md.

mod channels;
mod connection;
mod keys;
mod widgets;
pub mod words;

use std::collections::{BTreeMap, BTreeSet};

use iced::{
    Alignment, Border, Color, Length, Task,
    border::Radius,
    font::Weight,
    widget::{Space, button, column, container, row, scrollable, text_input},
};
use klue_core::{
    Carrier, Unit, format,
    store::{Clock, Lang, LeadUnit, RefreshEvery, Theme},
};
use klue_engine::{
    Op,
    remote::{Health, ProxyTest, ReportPeriod, Sent, ServerSettings, SmtpSecurity, TelegramLink, secret},
};

use super::{Ctx, El, gap, hline, vline};
use crate::{
    app::{self, App, Message},
    assets::Icon,
    i18n,
    server::{self, Connected, Error},
    shared::Snapshot,
    theme,
};

pub use connection::UPDATE;
pub use words::words;

/// The scrolling side of the dialog.
const BODY: &str = "settings-body";
/// Green for "it works": the accent changes with the carrier and may be red.
pub(super) const OK: Color = Color::from_rgb(0.18, 0.62, 0.36);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Alerts,
    Data,
    Widgets,
    Server,
    Telegram,
    Email,
    Webhooks,
    Reports,
    Keys,
}

impl Section {
    const MINE: [Section; 5] = [Section::General, Section::Alerts, Section::Data, Section::Widgets, Section::Server];
    const SERVERS: [Section; 5] = [Section::Telegram, Section::Email, Section::Webhooks, Section::Reports, Section::Keys];

    fn icon(self) -> Icon {
        match self {
            Section::General => Icon::Sliders,
            Section::Alerts => Icon::Bell,
            Section::Data => Icon::Swap,
            Section::Widgets => Icon::Widgets,
            Section::Server => Icon::Server,
            Section::Telegram => Icon::Send,
            Section::Email => Icon::Mail,
            Section::Webhooks => Icon::Webhook,
            Section::Reports => Icon::FileText,
            Section::Keys => Icon::Key,
        }
    }

    fn name(self, w: &words::Words, lang: Lang) -> &'static str {
        match self {
            Section::General => w.general,
            Section::Alerts => w.alerts,
            Section::Data => w.data,
            Section::Widgets => super::widgets::words(lang).widgets,
            Section::Server => w.server,
            Section::Telegram => w.telegram,
            Section::Email => w.email,
            Section::Webhooks => w.webhooks,
            Section::Reports => w.reports,
            Section::Keys => w.sub_keys,
        }
    }

    /// Kept on the server, so only there while one is connected.
    fn on_server(self) -> bool {
        Section::SERVERS.contains(&self)
    }

    /// Whether a computer with a sub key has it: it changes nothing anywhere, so it keeps how
    /// Klue looks here and the connection alone.
    fn for_sub_key(self) -> bool {
        matches!(self, Section::General | Section::Server)
    }
}

/// Whether this computer follows a server with a sub key.
fn limited() -> bool {
    server::current().is_some_and(|s| s.access().is_some())
}

pub struct SettingsForm {
    pub section: Section,
    /// Text in the all-numbers threshold and lead-time fields.
    percent: String,
    /// Text in the fields for the shares alerted at after the first.
    more: Vec<String>,
    lead: String,
    /// "Apply to all numbers" was pressed and nothing changed since.
    applied: bool,
    connect: connection::ConnectForm,
    remote: Remote,
    /// The copy button pressed last reads "Copied".
    copied: Option<String>,
}

/// What a test from the app came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Test {
    Running,
    Done(Result<Sent, Error>),
}

/// The server's settings while connected: as saved there, and as edited here. Everything
/// edited waits for Save, which sends the secrets typed, then the rest.
#[derive(Default)]
pub struct Remote {
    saved: Option<ServerSettings>,
    draft: Option<ServerSettings>,
    loading: bool,
    load_error: Option<Error>,
    saving: bool,
    save_error: Option<Error>,
    just_saved: bool,
    /// Secrets typed and not sent yet, by name, and secrets to remove.
    secrets: BTreeMap<String, String>,
    cleared: BTreeSet<String>,
    /// Email fields kept as typed.
    port: String,
    /// Each email destination's addresses, by id.
    to: BTreeMap<String, String>,
    /// The chat, destination or webhook whose lines are being picked.
    open_lines: Option<Target>,
    tests: BTreeMap<String, Test>,
    /// A test asked for while there were changes: it runs once they're saved.
    test_after_save: Option<String>,
    proxy_tests: Option<Result<Vec<ProxyTest>, Error>>,
    testing_proxy: bool,
    link: Option<Result<TelegramLink, Error>>,
    /// The link as a QR code, made once.
    link_qr: Option<iced::widget::svg::Handle>,
    linking: bool,
    hook: channels::NewHook,
    back: Option<connection::BackForm>,
    new_key: String,
    report: Option<Result<String, String>>,
    making_report: bool,
    cleaning: bool,
    /// What Clean up freed, or why it couldn't.
    cleaned: Option<Result<u64, Error>>,
    keys: keys::Keys,
}

impl Remote {
    fn dirty(&self) -> bool {
        self.draft != self.saved || !self.secrets.is_empty() || !self.cleared.is_empty()
    }

    fn take(&mut self, settings: ServerSettings) {
        self.port = settings.email.port.to_string();
        self.to = settings.email.destinations.iter().map(|d| (d.id.clone(), d.to.join(", "))).collect();
        self.saved = Some(settings.clone());
        self.draft = Some(settings);
        self.secrets.clear();
        self.cleared.clear();
    }

    /// Whether a secret is saved there, and not about to be removed.
    fn has_secret(&self, name: &str) -> bool {
        !self.cleared.contains(name) && (self.secrets.contains_key(name) || self.saved.as_ref().is_some_and(|s| s.secrets.contains(name)))
    }
}

impl SettingsForm {
    pub fn new(section: Section, snap: &Snapshot) -> Self {
        let alerts = &snap.data.settings.alerts;
        let mut remote = Remote::default();
        if let Some(settings) = server::current().and_then(|s| s.status().settings) {
            remote.take(settings);
        }
        let section = if section.on_server() && server::current().is_none() {
            Section::Server
        } else if limited() && !section.for_sub_key() {
            Section::General
        } else {
            section
        };
        Self {
            section,
            percent: format::amount_short(alerts.percent_or_default(), Unit::Gb),
            more: alerts.more.iter().map(|&n| format::amount_short(n, Unit::Gb)).collect(),
            lead: alerts.renewal.value.to_string(),
            applied: false,
            connect: connection::ConnectForm::new(),
            remote,
            copied: None,
        }
    }
}

/// Which kind of alert a switch is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Quota,
    Renewal,
}

/// Whose lines and alerts: a Telegram chat, an email destination or a webhook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Chat(i64),
    Mail(String),
    Hook(String),
}

/// A change to the server's settings, kept until Save.
#[derive(Debug, Clone)]
pub enum Edit {
    Name(String),
    Lang(Lang),
    ProxyOn,
    ProxyUrl(String),
    ProxyUser(String),
    /// `None` is every carrier.
    ProxyCarrier(Option<Carrier>),
    Unlink(i64),
    /// A chat's, destination's or webhook's lines: every line, or one ticked or unticked.
    AllLines(Target),
    Line(Target, String),
    Alert(Target, Kind),
    Daily(Target),
    MailOn,
    MailHost(String),
    MailPort(String),
    MailSecurity(SmtpSecurity),
    MailUser(String),
    MailFrom(String),
    MailAdd,
    MailName(String, String),
    MailTo(String, String),
    MailDelete(String),
    HookDelete(String),
    ReportPeriod(ReportPeriod),
    ReportTime(String),
}

#[derive(Debug, Clone)]
pub enum Msg {
    Section(Section),
    /// Reads the server's settings again.
    Load,
    Loaded(Result<ServerSettings, Error>),
    Copy(String),

    // This computer
    Startup,
    KeepInTray,
    RefreshEvery(RefreshEvery),
    Clock(Clock),
    Vat(bool),
    Consolidate(bool),
    /// Alerts for all numbers: saved as they change, applied to every number on AllApply.
    AllMain,
    AllOthers,
    AllPercent(String),
    /// The shares alerted at after the first: one changed, one more, one less.
    AllMore(usize, String),
    AllMoreAdd,
    AllMoreRemove(usize),
    AllReminder,
    AllLead(String),
    AllLeadUnit(LeadUnit),
    AllRenewalDay,
    AllApply,

    // Connecting
    Address(String),
    Key(String),
    Name(String),
    Keep,
    Check,
    Checked(Result<Health, Error>),
    Connect,
    Connected(Result<Connected, Error>),
    ConnectBack,

    // Connected
    TryNow,
    CleanUp,
    CleanedUp(Result<klue_engine::remote::Cleaned, Error>),
    NewKey(String),
    UseKey,
    KeepHere,
    Edit(Edit),
    Secret(String, String),
    ClearSecret(String),
    Save,
    Saved(Result<ServerSettings, Error>),
    Discard,
    Test(String),
    Tested(String, Result<Sent, Error>),
    TestProxy,
    ProxyTested(Result<Vec<ProxyTest>, Error>),
    Link,
    Linked(Result<TelegramLink, Error>),
    Hook(channels::HookMsg),
    /// Opens or closes a lines picker.
    PickLines(Target),
    SaveReport,
    ReportMade(Result<Vec<u8>, Error>),
    ReportSaved(Option<Result<String, String>>),
    Back(connection::BackMsg),
    SwitchedBack(Result<(), Error>),
    Keys(keys::KeyMsg),
}

/// A chat link is out: the settings are read again every few seconds, so the chat shows
/// up once it's linked.
pub fn waiting_for_chat(app: &App) -> bool {
    matches!(&app.modal, super::modals::Modal::Settings(f) if f.section == Section::Telegram && matches!(&f.remote.link, Some(Ok(link)) if link.expires > app.now))
}

pub fn wrap(msg: Msg) -> Message {
    Message::Modal(super::modals::Msg::Settings(Box::new(msg)))
}

/// Runs `f` with the server's client, on the server's threads.
fn call<T, F>(f: impl FnOnce(server::Client) -> F + Send + 'static, done: impl Fn(Result<T, Error>) -> Msg + Send + 'static) -> Task<Message>
where
    T: Send + 'static,
    F: std::future::Future<Output = Result<T, Error>> + Send + 'static,
{
    let Some(current) = server::current() else {
        return Task::none();
    };
    let client = current.client.clone();
    Task::perform(async move { server::RUNTIME.spawn(async move { f(client).await }).await.unwrap_or_else(|e| Err(Error::Unreachable(e.to_string()))) }, move |r| wrap(done(r)))
}

pub fn update(app: &mut App, msg: Msg) -> Task<Message> {
    let shared = app.shared.clone();
    let lang = app.snap.data.settings.lang;
    let clock = app.snap.data.settings.clock;
    let super::modals::Modal::Settings(f) = &mut app.modal else {
        return Task::none();
    };
    match msg {
        Msg::Section(section) => {
            f.section = section;
            f.copied = None;
            return update(app, Msg::Load);
        }
        Msg::Load => {
            // The sub keys too: the devices using them are named after them.
            let keys = keys::update(&mut f.remote.keys, keys::KeyMsg::Load, lang);
            // A sub key can't see the server's settings.
            if server::current().is_none() || limited() || f.remote.loading || f.remote.dirty() {
                return keys;
            }
            f.remote.loading = true;
            return Task::batch([keys, call(|c| async move { c.settings().await }, Msg::Loaded)]);
        }
        Msg::Loaded(result) => {
            f.remote.loading = false;
            match result {
                Ok(settings) => {
                    if let Some(s) = server::current() {
                        s.set_settings(settings.clone());
                    }
                    // A chat was linked with the link shown: it's done its job.
                    let chats = |s: &ServerSettings| s.telegram.chats.len();
                    if f.remote.saved.as_ref().is_some_and(|old| chats(&settings) > chats(old)) {
                        f.remote.link = None;
                    }
                    if !f.remote.dirty() {
                        f.remote.take(settings);
                    }
                    f.remote.load_error = None;
                }
                Err(e) => f.remote.load_error = Some(e),
            }
        }
        Msg::Copy(text) => {
            f.copied = Some(text.clone());
            return iced::clipboard::write(text);
        }

        Msg::Startup => {
            let on = !shared.settings().launch_at_startup;
            app::set_launch_at_startup(&shared, on);
        }
        Msg::KeepInTray => shared.update(|d| d.settings.keep_in_tray = !d.settings.keep_in_tray),
        Msg::RefreshEvery(r) => shared.apply(Op::SetRefreshAll { every: r }),
        Msg::Clock(c) => shared.update(|d| d.settings.clock = c),
        Msg::Vat(included) => shared.apply(Op::SetVat { included }),
        Msg::Consolidate(on) => shared.apply(Op::SetConsolidate { on }),
        msg @ (Msg::AllMain
        | Msg::AllOthers
        | Msg::AllPercent(_)
        | Msg::AllMore(..)
        | Msg::AllMoreAdd
        | Msg::AllMoreRemove(_)
        | Msg::AllReminder
        | Msg::AllLead(_)
        | Msg::AllLeadUnit(_)
        | Msg::AllRenewalDay) => {
            f.applied = false;
            let mut alerts = shared.settings().alerts;
            match msg {
                Msg::AllMain => alerts.main_quota = !alerts.main_quota,
                Msg::AllOthers => alerts.other_bundles = !alerts.other_bundles,
                Msg::AllPercent(text) => {
                    let text: String = text.chars().filter(|c| c.is_ascii_digit() || *c == '.').take(5).collect();
                    if let Ok(n) = text.parse::<f64>() {
                        alerts.percent = Some(n.clamp(0.0, 100.0));
                    }
                    f.percent = text;
                }
                Msg::AllMore(i, text) => {
                    let text: String = text.chars().filter(|c| c.is_ascii_digit() || *c == '.').take(5).collect();
                    if let Ok(n) = text.parse::<f64>()
                        && let Some(slot) = alerts.more.get_mut(i)
                    {
                        *slot = n.clamp(0.0, 100.0);
                    }
                    if let Some(slot) = f.more.get_mut(i) {
                        *slot = text;
                    }
                }
                Msg::AllMoreAdd if alerts.more.len() + 1 < super::modals::MAX_THRESHOLDS => {
                    let last = alerts.more.last().copied().unwrap_or(alerts.percent_or_default());
                    let half = last / 2.0;
                    let n = if half >= 2.0 { half.round() } else { (half * 10.0).round() / 10.0 };
                    alerts.more.push(n);
                    f.more.push(format::amount_short(n, Unit::Gb));
                }
                Msg::AllMoreRemove(i) if i < alerts.more.len() => {
                    alerts.more.remove(i);
                    if i < f.more.len() {
                        f.more.remove(i);
                    }
                }
                Msg::AllReminder => alerts.renewal.enabled = !alerts.renewal.enabled,
                Msg::AllLead(text) => {
                    let text: String = text.chars().filter(char::is_ascii_digit).take(3).collect();
                    if let Ok(n) = text.parse::<u32>() {
                        alerts.renewal.value = n.max(1);
                    }
                    f.lead = text;
                }
                Msg::AllLeadUnit(u) => alerts.renewal.unit = u,
                Msg::AllRenewalDay => alerts.renewal_day = !alerts.renewal_day,
                _ => {}
            }
            shared.apply(Op::SetAlertDefaults { alerts });
        }
        Msg::AllApply => {
            // Every number gets what the fields show.
            shared.apply(Op::ApplyAlertDefaults);
            f.applied = true;
        }

        msg @ (Msg::Address(_) | Msg::Key(_) | Msg::Name(_) | Msg::Keep | Msg::Check | Msg::Checked(_) | Msg::Connect | Msg::Connected(_) | Msg::ConnectBack) => {
            return connection::update_connect(f, msg, &shared, lang, clock);
        }
        msg @ (Msg::TryNow | Msg::CleanUp | Msg::CleanedUp(_) | Msg::NewKey(_) | Msg::UseKey | Msg::KeepHere | Msg::Back(_) | Msg::SwitchedBack(_)) => {
            return connection::update_connected(f, msg, &shared);
        }

        Msg::Edit(edit) => {
            if let Some(draft) = &mut f.remote.draft {
                channels::apply(draft, &mut f.remote.port, &mut f.remote.to, &mut f.remote.cleared, edit);
            }
            f.remote.just_saved = false;
        }
        Msg::Secret(name, value) => {
            f.remote.cleared.remove(&name);
            if value.is_empty() {
                f.remote.secrets.remove(&name);
            } else {
                f.remote.secrets.insert(name, value);
            }
            f.remote.just_saved = false;
        }
        Msg::ClearSecret(name) => {
            f.remote.secrets.remove(&name);
            f.remote.cleared.insert(name);
            f.remote.just_saved = false;
        }
        Msg::Discard => {
            if let Some(saved) = f.remote.saved.clone() {
                f.remote.take(saved);
            }
            f.remote.hook = channels::NewHook::default();
        }
        Msg::Save => return save(&mut f.remote),
        Msg::Saved(result) => {
            f.remote.saving = false;
            match result {
                Ok(settings) => {
                    if let Some(s) = server::current() {
                        s.set_settings(settings.clone());
                        s.update_link(|l| l.name = settings.name.clone());
                    }
                    f.remote.take(settings);
                    f.remote.save_error = None;
                    f.remote.just_saved = true;
                    if let Some(channel) = f.remote.test_after_save.take() {
                        return update(app, Msg::Test(channel));
                    }
                }
                Err(e) => {
                    f.remote.test_after_save = None;
                    f.remote.save_error = Some(e);
                }
            }
        }
        Msg::Test(channel) => {
            // The server tests what it has, so changes go first.
            if f.remote.dirty() {
                f.remote.test_after_save = Some(channel.clone());
                f.remote.tests.insert(channel, Test::Running);
                return save(&mut f.remote);
            }
            f.remote.tests.insert(channel.clone(), Test::Running);
            let c = channel.clone();
            return call(move |client| async move { client.test(&c).await }, move |r| Msg::Tested(channel.clone(), r));
        }
        Msg::Tested(channel, result) => {
            f.remote.tests.insert(channel, Test::Done(result));
        }
        Msg::TestProxy => {
            let Some(proxy) = f.remote.draft.as_ref().map(|d| d.proxy.clone()) else {
                return Task::none();
            };
            f.remote.testing_proxy = true;
            f.remote.proxy_tests = None;
            // A password typed here goes first, so the test uses it.
            let password = f.remote.secrets.get(secret::PROXY_PASSWORD).cloned();
            return call(
                move |client| async move {
                    if let Some(password) = password {
                        client.secret(secret::PROXY_PASSWORD, Some(password)).await?;
                    }
                    client.test_proxy(&proxy).await
                },
                Msg::ProxyTested,
            );
        }
        Msg::ProxyTested(result) => {
            f.remote.testing_proxy = false;
            if result.is_ok() {
                f.remote.secrets.remove(secret::PROXY_PASSWORD);
                if let Some(saved) = &mut f.remote.saved {
                    saved.secrets.insert(secret::PROXY_PASSWORD.into());
                }
            }
            f.remote.proxy_tests = Some(result);
        }
        Msg::Link => {
            f.remote.linking = true;
            return call(|c| async move { c.telegram_link().await }, Msg::Linked);
        }
        Msg::Linked(result) => {
            f.remote.linking = false;
            f.remote.link_qr = result.as_ref().ok().and_then(|link| qr(&link.url));
            f.remote.link = Some(result);
        }
        Msg::Hook(m) => return channels::update_hook(&mut f.remote, m),
        Msg::PickLines(target) => {
            f.remote.open_lines = if f.remote.open_lines.as_ref() == Some(&target) { None } else { Some(target) };
        }
        Msg::SaveReport => {
            let Some(settings) = f.remote.saved.clone() else {
                return Task::none();
            };
            f.remote.making_report = true;
            f.remote.report = None;
            return call(move |c| async move { c.report(settings.lang, settings.report.period).await }, Msg::ReportMade);
        }
        Msg::ReportMade(result) => match result {
            Ok(pdf) => {
                let name = format!("klue-report-{}.pdf", chrono::Local::now().format("%Y-%m-%d"));
                return Task::perform(
                    async move {
                        let handle = rfd::AsyncFileDialog::new().set_file_name(&name).add_filter("PDF", &["pdf"]).save_file().await?;
                        let path = handle.path().display().to_string();
                        Some(std::fs::write(handle.path(), pdf).map(|_| path).map_err(|e| e.to_string()))
                    },
                    |r| wrap(Msg::ReportSaved(r)),
                );
            }
            Err(e) => {
                f.remote.making_report = false;
                f.remote.report = Some(Err(server::describe(&e, lang)));
            }
        },
        Msg::ReportSaved(result) => {
            f.remote.making_report = false;
            f.remote.report = result;
        }
        Msg::Keys(m) => return keys::update(&mut f.remote.keys, m, lang),
    }
    Task::none()
}

/// A link as a QR code, dark on white, to scan with a phone.
pub fn qr(text: &str) -> Option<iced::widget::svg::Handle> {
    use qrcode::render::svg;
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    let image = code.render::<svg::Color>().min_dimensions(200, 200).dark_color(svg::Color("#111111")).light_color(svg::Color("#ffffff")).build();
    Some(iced::widget::svg::Handle::from_memory(image.into_bytes()))
}

/// Sends the secrets typed, then the settings.
fn save(remote: &mut Remote) -> Task<Message> {
    let Some(draft) = remote.draft.clone() else {
        return Task::none();
    };
    remote.saving = true;
    remote.save_error = None;
    let secrets: Vec<(String, Option<String>)> = remote.secrets.iter().map(|(k, v)| (k.clone(), Some(v.clone()))).chain(remote.cleared.iter().map(|k| (k.clone(), None))).collect();
    call(
        move |client| async move {
            for (name, value) in secrets {
                client.secret(&name, value).await?;
            }
            client.put_settings(&draft).await
        },
        Msg::Saved,
    )
}

// ---------------------------------------------------------------------------------------
// Frame

pub fn view<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm) -> El<'a> {
    let p = ctx.p;
    let s = ctx.s;
    let w = words(ctx.lang);
    let connected = server::current().is_some();

    let item = |section: Section| -> El<'a> {
        let on = f.section == section;
        let color = if on { p.ac_tx } else { p.tx };
        let label = ctx
            .row(vec![ctx.icon(section.icon(), 16.0, color), ctx.text(section.name(w, ctx.lang), 13.5, if on { Weight::Semibold } else { Weight::Normal }, color).into()])
            .spacing(10)
            .align_y(Alignment::Center);
        button(container(label).width(Length::Fill).align_x(ctx.start()))
            .width(Length::Fill)
            .padding([9, 12])
            .style(move |_, status| {
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                let fill = if on {
                    Some(theme::fade(p.ac, 0.14))
                } else if hovered {
                    Some(p.sf)
                } else {
                    None
                };
                button::Style { background: fill.map(iced::Background::Color), border: theme::border(Color::TRANSPARENT, 0.0, 9.0), ..Default::default() }
            })
            .on_press(wrap(Msg::Section(section)))
            .into()
    };
    let limited = !ctx.may_change();
    let mut nav: Vec<El<'a>> = Section::MINE.into_iter().filter(|s| !limited || s.for_sub_key()).map(item).collect();
    if connected && !limited {
        nav.push(gap(10.0));
        nav.push(container(ctx.caps(w.on_server)).padding(ctx.pad(0.0, 0.0, 4.0, 12.0)).width(Length::Fill).align_x(ctx.start()).into());
        nav.extend(Section::SERVERS.into_iter().map(item));
    }
    let nav = container(column(nav).spacing(2)).width(190).padding(ctx.pad(14.0, 12.0, 14.0, 14.0));

    let page = match f.section {
        Section::General => general(ctx, connected),
        Section::Alerts => alerts(ctx, f),
        Section::Data => super::transfer::settings_section(ctx),
        Section::Widgets => widgets::view(ctx, f),
        Section::Server => connection::view(ctx, f),
        Section::Telegram => channels::telegram(ctx, f),
        Section::Email => channels::email(ctx, f),
        Section::Webhooks => channels::webhooks(ctx, f),
        Section::Reports => channels::reports(ctx, f),
        Section::Keys => keys::view(ctx, f),
    };
    // Keyed by section, so each one opens at its top with a scroll of its own.
    let body = super::smooth::smooth(scrollable(container(page).padding([20, 24]).width(Length::Fill)).id(BODY).style(theme::scroller(p)).height(Length::Fill));
    let body = iced::widget::keyed_column([(f.section as u8, body)]).width(Length::Fill).height(Length::Fill);
    let sides = if ctx.rtl() { row![body, vline(p.dv, 2.0), nav] } else { row![nav, vline(p.dv, 2.0), body] };

    let close = button(container(ctx.icon(Icon::Close, 16.0, p.tx)).center(Length::Fill)).width(32).height(32).padding(0).style(theme::ghost(p.tx, p.sf, 9.0)).on_press(Message::CloseModal);
    let head = ctx
        .row(vec![container(column![ctx.kicker(s.app), ctx.bold(s.settings_title, 21.0)].spacing(2).align_x(ctx.start())).width(Length::Fill).align_x(ctx.start()).into(), close.into()])
        .align_y(Alignment::Start)
        .spacing(16);

    let width = (ctx.app.main_size.width - 80.0).clamp(720.0, 900.0);
    let height = (ctx.app.main_size.height - 48.0 - 40.0 - 60.0).clamp(420.0, 680.0);
    container(column![
        container(head).padding(super::pad4(18.0, 22.0, 14.0, 22.0)),
        hline(p.dv, 2.0),
        container(sides).height(Length::Fill),
        hline(p.dv, 2.0),
        container(foot(ctx, f)).padding([12, 22])
    ])
    .width(width)
    .height(height)
    .style(move |_| theme::panel(p, 16.0))
    .clip(true)
    .into()
}

/// Done, or Save while there are changes for the server.
fn foot<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm) -> El<'a> {
    let s = ctx.s;
    let w = words(ctx.lang);
    let r = &f.remote;
    if server::current().is_some() && (r.dirty() || r.saving || r.save_error.is_some()) {
        let note = match &r.save_error {
            Some(e) => ctx.text(server::describe(e, ctx.lang), 12.5, Weight::Semibold, ctx.p.danger),
            None => ctx.semi(w.unsaved, 13.0),
        };
        return ctx
            .row(vec![
                container(note).width(Length::Fill).align_x(ctx.start()).into(),
                ctx.outline(w.discard, (!r.saving).then(|| wrap(Msg::Discard))).into(),
                ctx.primary(if r.saving { w.saving } else { s.save }, (!r.saving && r.dirty()).then(|| wrap(Msg::Save))).into(),
            ])
            .spacing(8)
            .into();
    }
    let note: El<'a> =
        if r.just_saved { ctx.row(vec![ctx.icon(Icon::Check, 14.0, OK), ctx.text(w.saved, 12.5, Weight::Semibold, OK).into()]).spacing(6).into() } else { ctx.muted(s.disclaimer, 11.5).into() };
    ctx.row(vec![container(note).width(Length::Fill).align_x(ctx.start()).into(), ctx.primary(s.done, Some(Message::CloseModal)).into()]).spacing(12).into()
}

// ---------------------------------------------------------------------------------------
// Pieces the sections share

/// A section's title and what it's for.
fn heading<'a>(ctx: &Ctx<'a>, title: &str, intro: &str) -> El<'a> {
    column![ctx.bold(title.to_string(), 18.0), ctx.muted(intro.to_string(), 13.0).line_height(1.45)].spacing(4).align_x(ctx.start()).width(Length::Fill).into()
}

/// A group of rows under a small heading.
fn group<'a>(ctx: &Ctx<'a>, title: &str, rows: Vec<El<'a>>) -> El<'a> {
    let p = ctx.p;
    let mut items = vec![ctx.caps(title).into(), gap(6.0), hline(p.dv, 2.0)];
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            items.push(hline(p.dvs, 1.0));
        }
        items.push(r);
    }
    column(items).align_x(ctx.start()).width(Length::Fill).into()
}

/// A setting: what it is, a hint under it, and its control at the end.
fn line<'a>(ctx: &Ctx<'a>, title: &str, hint: Option<&str>, control: El<'a>) -> El<'a> {
    let mut text = column![ctx.semi(title.to_string(), 13.5)].spacing(2).align_x(ctx.start());
    if let Some(hint) = hint {
        text = text.push(ctx.muted(hint.to_string(), 12.0).line_height(1.4));
    }
    container(ctx.row(vec![container(text).width(Length::Fill).align_x(ctx.start()).into(), control]).spacing(14)).padding([10, 0]).into()
}

/// A switch with its label, for lists of switches.
fn switch<'a>(ctx: &Ctx<'a>, label: &str, on: bool, msg: Message) -> El<'a> {
    container(ctx.row(vec![ctx.toggle(on, msg), ctx.body(label.to_string(), 13.5).into()]).spacing(10)).padding([8, 0]).into()
}

/// A labelled field.
fn field<'a>(ctx: &Ctx<'a>, label: &str, input: impl Into<El<'a>>) -> El<'a> {
    column![super::modals::label(ctx, label), gap(6.0), input.into()].align_x(ctx.start()).width(Length::Fill).into()
}

fn input<'a>(ctx: &Ctx<'a>, placeholder: &str, value: &str, on_input: impl Fn(String) -> Message + 'a) -> text_input::TextInput<'a, Message> {
    super::window::field(ctx, placeholder, value, on_input, false)
}

/// A command to run on the server, with Copy.
fn command<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm, cmd: &'a str) -> El<'a> {
    command_box(ctx, cmd, f.copied.as_deref() == Some(cmd), wrap(Msg::Copy(cmd.to_string())))
}

pub(super) fn command_box<'a>(ctx: &Ctx<'a>, cmd: &'a str, copied: bool, on_copy: Message) -> El<'a> {
    let p = ctx.p;
    let w = words(ctx.lang);
    let copy = button(
        ctx.row(vec![
            ctx.icon(if copied { Icon::Check } else { Icon::Copy }, 13.0, if copied { OK } else { p.tx }),
            ctx.text(if copied { w.copied } else { w.copy }, 12.0, Weight::Semibold, p.tx).into(),
        ])
        .spacing(6),
    )
    .padding([5, 10])
    .style(theme::outline(p, 7.0))
    .on_press(on_copy);
    // Commands read left to right in both languages.
    // An address longer than the line breaks where it must.
    let text = container(iced::widget::text(cmd).size(12.5).font(crate::assets::numbers(Weight::Normal)).color(p.tx).wrapping(iced::widget::text::Wrapping::WordOrGlyph))
        .width(Length::Fill)
        .align_x(iced::alignment::Horizontal::Left);
    container(row![text, copy].spacing(10).align_y(Alignment::Center)).padding([8, 8]).style(move |_| theme::outlined(p.sf, p.dvs, 9.0)).into()
}

/// A line of result: a check in green, or what went wrong in red.
fn outcome<'a>(ctx: &Ctx<'a>, ok: bool, text: String) -> El<'a> {
    let color = if ok { OK } else { ctx.p.danger };
    ctx.row(vec![ctx.icon(if ok { Icon::Check } else { Icon::Warning }, 14.0, color), ctx.text(text, 12.5, Weight::Semibold, color).into()]).spacing(6).align_y(Alignment::Center).into()
}

/// Shown on the server's sections while their settings load.
fn waiting<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm) -> Option<El<'a>> {
    let w = words(ctx.lang);
    if f.remote.draft.is_some() {
        return None;
    }
    Some(match &f.remote.load_error {
        Some(e) => column![outcome(ctx, false, format!("{} {}", w.load_failed, server::describe(e, ctx.lang))), gap(10.0), ctx.outline(w.try_again, Some(wrap(Msg::Load)))].align_x(ctx.start()).into(),
        None => ctx.muted(w.loading, 13.0).into(),
    })
}

// ---------------------------------------------------------------------------------------
// General

fn general<'a>(ctx: &Ctx<'a>, connected: bool) -> El<'a> {
    let p = ctx.p;
    let s = ctx.s;
    let w = words(ctx.lang);
    let settings = &ctx.app.snap.data.settings;
    let cards: Vec<El<'a>> = [(Theme::Light, s.light), (Theme::Dark, s.dark), (Theme::Match, s.match_long), (Theme::MatchDark, s.match_dark)]
        .into_iter()
        .map(|(t, name)| {
            let on = settings.theme() == t;
            let swatches = row(theme::swatches(t).into_iter().enumerate().map(|(i, c)| {
                // The outer two follow the card's rounded corners.
                let corners = Radius::default().top_left(if i == 0 { 10.0 } else { 0.0 }).top_right(if i == 3 { 10.0 } else { 0.0 });
                container(Space::new()).width(Length::Fill).height(46).style(move |_| container::Style { background: Some(c.into()), border: Border { radius: corners, ..Border::default() }, ..Default::default() }).into()
            }))
            .width(Length::Fill);
            let card = column![swatches, container(ctx.text(name, 13.0, if on { Weight::ExtraBold } else { Weight::Normal }, p.tx)).padding([8, 10]).width(Length::Fill).align_x(ctx.start())];
            button(card)
                .padding(2)
                .width(Length::FillPortion(1))
                .style(move |_, _| button::Style { border: theme::border(if on { p.ac } else { p.dv }, 2.0, 12.0), ..Default::default() })
                .on_press(Message::SetTheme(t))
                .into()
        })
        .collect();
    let langs = ctx.segmented(
        vec![("English".to_string(), settings.lang == Lang::En, Some(Message::SetLang(Lang::En))), ("العربية".to_string(), settings.lang == Lang::Ar, Some(Message::SetLang(Lang::Ar)))],
        36.0,
        13.5,
    );
    let every = ctx.segmented(RefreshEvery::ALL.into_iter().map(|r| (i18n::every_label(r, ctx.lang).to_string(), settings.refresh == r, Some(wrap(Msg::RefreshEvery(r))))).collect(), 36.0, 13.0);
    // Each format shown with the time now.
    let clocks = ctx.segmented([Clock::H24, Clock::H12].into_iter().map(|c| (i18n::clock(ctx.now, c, ctx.lang), settings.clock == c, Some(wrap(Msg::Clock(c))))).collect(), 36.0, 13.0);
    let check_hint = if connected { w.check_every_server } else { s.check_every_hint };
    let vat = ctx.segmented(
        [(false, w.without_vat), (true, w.with_vat)].into_iter().map(|(on, label)| (label.to_string(), settings.vat_included == on, Some(wrap(Msg::Vat(on))))).collect(),
        36.0,
        13.0,
    );
    let related = ctx.segmented(
        [(true, w.together), (false, w.apart)].into_iter().map(|(on, label)| (label.to_string(), settings.consolidate == on, Some(wrap(Msg::Consolidate(on))))).collect(),
        36.0,
        13.0,
    );
    let mut page = column![
        column![super::modals::label(ctx, s.theme), gap(8.0), ctx.row(cards).spacing(8), gap(8.0), ctx.muted(s.match_hint, 12.0)].align_x(ctx.start()),
        ctx.row(vec![
            column![super::modals::label(ctx, s.language), gap(6.0), langs].width(Length::FillPortion(1)).into(),
            column![super::modals::label(ctx, s.time_format), gap(6.0), clocks].width(Length::FillPortion(1)).into(),
        ])
        .spacing(12)
        .align_y(Alignment::Start),
    ]
    .spacing(18);
    // With a sub key the server checks the lines on its own schedule.
    if ctx.may_change() {
        page = page.push(column![super::modals::label(ctx, s.check_every), gap(6.0), every, gap(6.0), ctx.muted(check_hint, 12.0)].align_x(ctx.start()));
    }
    page.push(column![super::modals::label(ctx, w.recharge_amounts), gap(6.0), vat, gap(6.0), ctx.muted(w.vat_hint, 12.0)].align_x(ctx.start()))
        .push(column![super::modals::label(ctx, w.related_bundles), gap(6.0), related, gap(6.0), ctx.muted(w.related_hint, 12.0)].align_x(ctx.start()))
        .push(column![
            hline(p.dv, 2.0),
            line(ctx, s.startup, None, ctx.toggle(settings.launch_at_startup, wrap(Msg::Startup))),
            hline(p.dvs, 1.0),
            line(ctx, s.tray, None, ctx.toggle(settings.keep_in_tray, wrap(Msg::KeepInTray))),
            hline(p.dvs, 1.0)
        ])
        .push(about(ctx))
        .into()
}

/// Version, author, links and the update check.
fn about<'a>(ctx: &Ctx<'a>) -> El<'a> {
    let p = ctx.p;
    let s = ctx.s;
    let link = |label: &'a str, url: &'static str| -> El<'a> {
        button(ctx.row(vec![ctx.text(label, 13.0, Weight::Semibold, p.ac_tx).into(), ctx.icon(Icon::Link, 13.0, p.ac_tx)]).spacing(6).align_y(Alignment::Center))
            .padding([6, 10])
            .style(theme::ghost(p.ac_tx, p.sf, 8.0))
            .on_press(Message::OpenUrl(url))
            .into()
    };
    let (status, action): (String, El<'a>) = match &ctx.app.update {
        app::UpdateState::Checking => (s.checking_updates.into(), ctx.outline(s.check_updates, None).into()),
        app::UpdateState::UpToDate => (s.up_to_date.into(), ctx.outline(s.check_updates, Some(Message::CheckUpdates { manual: true })).into()),
        app::UpdateState::CheckFailed => (s.update_check_failed.into(), ctx.outline(s.check_updates, Some(Message::CheckUpdates { manual: true })).into()),
        update @ (app::UpdateState::Available { .. } | app::UpdateState::Failed { .. } | app::UpdateState::Opened { .. }) => {
            (update.release().map(|r| i18n::update_available(&r.version.to_string(), ctx.lang)).unwrap_or_default(), ctx.primary(s.view_update, Some(Message::ShowUpdate)).into())
        }
        app::UpdateState::Downloading { .. } | app::UpdateState::Installing { .. } => (s.update_downloading.into(), ctx.outline(s.check_updates, None).into()),
        app::UpdateState::Idle => (String::new(), ctx.outline(s.check_updates, Some(Message::CheckUpdates { manual: true })).into()),
    };
    // The author's name opens their website.
    let author = button(ctx.text(crate::about::AUTHOR, 13.0, Weight::Semibold, p.ac_tx)).padding([1, 4]).style(theme::link(p)).on_press(Message::OpenUrl(crate::about::AUTHOR_SITE));
    let who = column![
        ctx.row(vec![super::logo(18.0), ctx.bold("Klue", 16.0).into(), ctx.muted(i18n::version_label(crate::about::VERSION, ctx.lang), 12.5).into()]).spacing(8).align_y(Alignment::Center),
        ctx.row(vec![ctx.muted(s.made_by, 13.0).into(), author.into()]).spacing(1).align_y(Alignment::Center),
    ]
    .spacing(4)
    .align_x(ctx.start());
    let mut links = vec![container(who).width(Length::Fill).align_x(ctx.start()).into(), link(s.repo_link, crate::about::REPO), link(s.website_link, crate::about::WEBSITE)];
    // Donate: the FUNDING.yml's link, or its links to pick from.
    let funding = &ctx.app.funding;
    if !funding.is_empty() {
        let open = ctx.app.donate_open;
        links.push(
            button(ctx.row(vec![ctx.icon(Icon::Heart, 13.0, p.ac_tx), ctx.text(s.donate, 13.0, Weight::Semibold, p.ac_tx).into()]).spacing(6).align_y(Alignment::Center))
                .padding([6, 10])
                .style(move |t, status| if open { theme::ghost(p.ac_tx, p.sf, 8.0)(t, button::Status::Hovered) } else { theme::ghost(p.ac_tx, p.sf, 8.0)(t, status) })
                .on_press(Message::Donate)
                .into(),
        );
    }
    let mut about = column![ctx.caps(s.about), gap(6.0), hline(p.dv, 2.0), gap(10.0), ctx.row(links).spacing(6).align_y(Alignment::Center)];
    if ctx.app.donate_open && funding.len() > 1 {
        let ways: Vec<El<'a>> = funding
            .iter()
            .map(|f| {
                button(ctx.row(vec![ctx.text(&f.name, 13.0, Weight::Semibold, p.ac_tx).into(), ctx.icon(Icon::Link, 13.0, p.ac_tx)]).spacing(6).align_y(Alignment::Center))
                    .padding([6, 10])
                    .style(theme::outline(p, 8.0))
                    .on_press(Message::OpenUrlOwned(f.url.clone()))
                    .into()
            })
            .collect();
        about = about.push(gap(6.0)).push(container(ctx.row(ways).spacing(6)).width(Length::Fill).align_x(ctx.end()));
    }
    about
        .push(gap(10.0))
        .push(ctx.row(vec![container(ctx.muted(status, 12.5)).width(Length::Fill).align_x(ctx.start()).into(), action]).spacing(12).align_y(Alignment::Center))
        .align_x(ctx.start())
        .into()
}

// ---------------------------------------------------------------------------------------
// Alerts

fn alerts<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm) -> El<'a> {
    let p = ctx.p;
    let s = ctx.s;
    let a = &ctx.app.snap.data.settings.alerts;
    let row_of = |items: Vec<El<'a>>| -> El<'a> { container(ctx.row(items).spacing(10).align_y(Alignment::Center)).padding([10, 0]).into() };
    let percent = super::modals::number_field(ctx, &f.percent, |t| wrap(Msg::AllPercent(t)), 52.0, !(a.main_quota || a.other_bundles));
    // The first share, and any others alerted at after it.
    let dim = !(a.main_quota || a.other_bundles);
    let room = a.more.len() + 1 < super::modals::MAX_THRESHOLDS;
    let first = ctx.row(vec![
        ctx.toggle(a.main_quota, wrap(Msg::AllMain)),
        container(ctx.semi(s.all_low_quota, 13.5)).width(Length::Fill).align_x(ctx.start()).into(),
        percent,
        ctx.muted(s.percent_left, 13.5).into(),
        super::modals::side_button(ctx, Icon::Plus, s.add_alert, room.then(|| wrap(Msg::AllMoreAdd))),
    ]);
    let mut more = column![first.spacing(10).align_y(Alignment::Center)].spacing(6);
    for (i, text) in f.more.iter().enumerate() {
        more = more.push(
            ctx.row(vec![
                Space::new().width(36).into(),
                container(ctx.muted(s.also_at, 12.5)).width(Length::Fill).align_x(ctx.start()).into(),
                super::modals::number_field(ctx, text, move |t| wrap(Msg::AllMore(i, t)), 52.0, dim),
                ctx.muted(s.percent_left, 13.5).into(),
                super::modals::side_button(ctx, Icon::Close, s.remove_alert, Some(wrap(Msg::AllMoreRemove(i)))),
            ])
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }
    let more = container(more).padding([10, 0]);
    let lead = super::modals::number_field(ctx, &f.lead, |t| wrap(Msg::AllLead(t)), 52.0, !a.renewal.enabled);
    let units = ctx.segmented(
        [(LeadUnit::Days, s.days), (LeadUnit::Hours, s.hours)].into_iter().map(|(u, label)| (label.to_string(), a.renewal.unit == u, Some(wrap(Msg::AllLeadUnit(u))))).collect(),
        32.0,
        12.5,
    );
    let apply = ctx
        .row(vec![
            container(ctx.muted(if f.applied { s.applied_all } else { s.all_alerts_hint }, 12.0)).width(Length::Fill).align_x(ctx.start()).into(),
            ctx.outline(s.apply_all, (!ctx.app.snap.data.accounts.is_empty()).then(|| wrap(Msg::AllApply))).into(),
        ])
        .spacing(12)
        .align_y(Alignment::Center);
    let defaults = column![
        ctx.caps(s.all_alerts),
        gap(6.0),
        hline(p.dv, 2.0),
        more,
        hline(p.dvs, 1.0),
        row_of(vec![ctx.toggle(a.other_bundles, wrap(Msg::AllOthers)), ctx.body(s.all_other_bundles, 13.5).into()]),
        hline(p.dvs, 1.0),
        row_of(vec![ctx.toggle(a.renewal.enabled, wrap(Msg::AllReminder)), ctx.semi(s.remind_me, 13.5).into(), lead, units, ctx.muted(s.before_renewal, 13.5).into()]),
        hline(p.dvs, 1.0),
        row_of(vec![ctx.toggle(a.renewal_day, wrap(Msg::AllRenewalDay)), ctx.body(s.renew_day, 13.5).into()]),
        hline(p.dvs, 1.0),
        gap(10.0),
        apply,
    ]
    .align_x(ctx.start());
    let mut page = column![defaults].spacing(26);
    if server::current().is_some() {
        page = page.push(channels::where_alerts_go(ctx, f));
    }
    page.into()
}
