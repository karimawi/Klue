//! Settings for what Klue Server sends: Telegram, email, webhooks, the PDF report, and
//! where each kind of alert goes.

use std::collections::{BTreeMap, BTreeSet};

use iced::{
    Alignment, Length, Task,
    widget::{button, column, container},
};
use klue_core::{Carrier, store::Lang};
use klue_engine::remote::{AlertKinds, EmailDestination, Lines, ReportPeriod, ServerSettings, SmtpSecurity, Webhook, WebhookKind, secret};

use super::{Edit, Kind, Msg, OK, Remote, SettingsForm, Target, Test, field, group, heading, input, line, outcome, switch, waiting, words, wrap};
use crate::{
    app::Message,
    assets::Icon,
    i18n, server, theme,
    ui::{Ctx, El, gap, hline},
};

/// The form for a new webhook.
#[derive(Default)]
pub struct NewHook {
    open: bool,
    name: String,
    kind: Option<WebhookKind>,
    url: String,
    signing: String,
    error: bool,
}

#[derive(Debug, Clone)]
pub enum HookMsg {
    Open,
    Name(String),
    Kind(WebhookKind),
    Url(String),
    Signing(String),
    Add,
    Cancel,
}

fn kinds_mut<'a>(d: &'a mut ServerSettings, target: &Target) -> Option<(&'a mut Lines, &'a mut AlertKinds, &'a mut bool)> {
    match target {
        Target::Chat(id) => d.telegram.chats.iter_mut().find(|c| c.id == *id).map(|c| (&mut c.lines, &mut c.alerts, &mut c.daily_report)),
        Target::Mail(id) => d.email.destinations.iter_mut().find(|m| &m.id == id).map(|m| (&mut m.lines, &mut m.alerts, &mut m.daily_report)),
        Target::Hook(id) => d.webhooks.iter_mut().find(|h| &h.id == id).map(|h| (&mut h.lines, &mut h.alerts, &mut h.daily_report)),
    }
}

/// Makes an edit on the draft. The email port and each destination's addresses are kept as
/// typed.
pub fn apply(d: &mut ServerSettings, port: &mut String, to: &mut BTreeMap<String, String>, cleared: &mut BTreeSet<String>, edit: Edit) {
    match edit {
        Edit::Name(name) => d.name = name.chars().take(40).collect(),
        Edit::Lang(lang) => d.lang = lang,
        Edit::ProxyOn => d.proxy.enabled = !d.proxy.enabled,
        Edit::ProxyUrl(url) => d.proxy.url = url.trim().to_string(),
        Edit::ProxyUser(user) => d.proxy.username = user,
        Edit::ProxyCarrier(None) => d.proxy.carriers.clear(),
        Edit::ProxyCarrier(Some(c)) => {
            if let Some(i) = d.proxy.carriers.iter().position(|x| *x == c) {
                d.proxy.carriers.remove(i);
            } else {
                d.proxy.carriers.push(c);
                // Every carrier picked is all of them.
                if Carrier::ALL.iter().all(|c| d.proxy.carriers.contains(c)) {
                    d.proxy.carriers.clear();
                }
            }
        }
        Edit::Unlink(id) => d.telegram.chats.retain(|c| c.id != id),
        Edit::AllLines(target) => {
            if let Some((lines, _, _)) = kinds_mut(d, &target) {
                lines.toggle_all();
            }
        }
        Edit::Line(target, id) => {
            if let Some((lines, _, _)) = kinds_mut(d, &target) {
                lines.toggle(&id);
            }
        }
        Edit::Alert(target, kind) => {
            if let Some((_, alerts, _)) = kinds_mut(d, &target) {
                match kind {
                    Kind::Quota => alerts.quota = !alerts.quota,
                    Kind::Renewal => alerts.renewal = !alerts.renewal,
                }
            }
        }
        Edit::Daily(target) => {
            if let Some((_, _, daily)) = kinds_mut(d, &target) {
                *daily = !*daily;
            }
        }
        Edit::MailOn => d.email.enabled = !d.email.enabled,
        Edit::MailHost(host) => d.email.host = host.trim().to_string(),
        Edit::MailPort(text) => {
            let text: String = text.chars().filter(char::is_ascii_digit).take(5).collect();
            if let Ok(n) = text.parse::<u16>() {
                d.email.port = n;
            }
            *port = text;
        }
        Edit::MailSecurity(security) => {
            // The usual port for each, unless one was typed.
            let usual = [465, 587, 25];
            if usual.contains(&d.email.port) {
                d.email.port = match security {
                    SmtpSecurity::Tls => 465,
                    SmtpSecurity::StartTls => 587,
                    SmtpSecurity::None => 25,
                };
                *port = d.email.port.to_string();
            }
            d.email.security = security;
        }
        Edit::MailUser(user) => d.email.username = user.trim().to_string(),
        Edit::MailFrom(from) => d.email.from = from.trim().to_string(),
        Edit::MailAdd => {
            let id = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
            to.insert(id.clone(), String::new());
            d.email.destinations.push(EmailDestination { id, name: String::new(), to: Vec::new(), lines: Lines::default(), alerts: AlertKinds::default(), daily_report: true });
        }
        Edit::MailName(id, name) => {
            if let Some(m) = d.email.destinations.iter_mut().find(|m| m.id == id) {
                m.name = name.chars().take(40).collect();
            }
        }
        Edit::MailTo(id, text) => {
            if let Some(m) = d.email.destinations.iter_mut().find(|m| m.id == id) {
                m.to = text.split([',', ';', ' ']).map(str::trim).filter(|a| !a.is_empty()).map(String::from).collect();
            }
            to.insert(id, text);
        }
        Edit::MailDelete(id) => {
            d.email.destinations.retain(|m| m.id != id);
            to.remove(&id);
        }
        Edit::HookDelete(id) => {
            d.webhooks.retain(|h| h.id != id);
            cleared.insert(secret::webhook_url(&id));
            cleared.insert(secret::webhook_signing(&id));
        }
        Edit::ReportPeriod(period) => d.report.period = period,
        Edit::ReportTime(text) => d.report.daily_at = text.chars().filter(|c| c.is_ascii_digit() || *c == ':').take(5).collect(),
    }
}

pub fn update_hook(remote: &mut Remote, msg: HookMsg) -> Task<Message> {
    let hook = &mut remote.hook;
    match msg {
        HookMsg::Open => *hook = NewHook { open: true, kind: Some(WebhookKind::Discord), ..NewHook::default() },
        HookMsg::Name(name) => hook.name = name,
        HookMsg::Kind(kind) => hook.kind = Some(kind),
        HookMsg::Url(url) => {
            hook.url = url.trim().to_string();
            hook.error = false;
        }
        HookMsg::Signing(text) => hook.signing = text,
        HookMsg::Cancel => *hook = NewHook::default(),
        HookMsg::Add => {
            let Some(kind) = hook.kind else {
                return Task::none();
            };
            if !(hook.url.starts_with("https://") || hook.url.starts_with("http://")) {
                hook.error = true;
                return Task::none();
            }
            let id = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
            let name = if hook.name.trim().is_empty() { kind_name(kind, Lang::En).to_string() } else { hook.name.trim().to_string() };
            remote.secrets.insert(secret::webhook_url(&id), hook.url.clone());
            if !hook.signing.trim().is_empty() && kind == WebhookKind::Json {
                remote.secrets.insert(secret::webhook_signing(&id), hook.signing.trim().to_string());
            }
            if let Some(d) = &mut remote.draft {
                d.webhooks.push(Webhook { id, name, kind, alerts: AlertKinds::default(), daily_report: true, lines: Lines::default() });
            }
            remote.hook = NewHook::default();
            remote.just_saved = false;
        }
    }
    Task::none()
}

fn kind_name(kind: WebhookKind, lang: Lang) -> &'static str {
    match kind {
        WebhookKind::Discord => "Discord",
        WebhookKind::Slack => "Slack",
        WebhookKind::GoogleChat => "Google Chat",
        WebhookKind::Teams => "Microsoft Teams",
        WebhookKind::Ntfy => "ntfy",
        WebhookKind::Json => words(lang).any_url,
    }
}

/// Send a test, and how it went.
fn test<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm, channel: &str, ready: bool) -> El<'a> {
    let w = words(ctx.lang);
    let state = f.remote.tests.get(channel);
    let running = matches!(state, Some(Test::Running));
    let mut items = vec![ctx.outline(if running { w.testing } else { w.send_test }, (ready && !running).then(|| wrap(Msg::Test(channel.to_string())))).into()];
    match state {
        Some(Test::Done(Ok(sent))) if sent.ok => items.push(outcome(ctx, true, w.sent.into())),
        Some(Test::Done(Ok(sent))) => items.push(outcome(ctx, false, words::not_sent(sent.error.as_deref().unwrap_or_default(), ctx.lang))),
        Some(Test::Done(Err(e))) => items.push(outcome(ctx, false, server::describe(e, ctx.lang))),
        _ => {}
    }
    ctx.row(items).spacing(14).align_y(Alignment::Center).into()
}

/// What a chat, an email destination or a webhook gets: its lines (with a picker that
/// opens in place), and the switches for each kind of alert and the daily report.
fn options<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm, target: Target, lines: &'a Lines, alerts: AlertKinds, daily: bool) -> El<'a> {
    let w = words(ctx.lang);
    let data = &ctx.app.snap.data;
    let total = data.accounts.iter().filter(|a| !a.archived).count();
    let picked = data.accounts.iter().filter(|a| !a.archived && lines.covers(&a.id)).count();
    let open = f.remote.open_lines.as_ref() == Some(&target);
    let summary = ctx.row(vec![
        ctx.icon(Icon::Mobile, 14.0, ctx.p.mu),
        ctx.body(words::lines_summary(lines.all(), picked, total, ctx.lang), 13.0).into(),
        ctx.link(if open { w.done_picking } else { w.change }, wrap(Msg::PickLines(target.clone()))).into(),
    ]).spacing(8);
    let mut items: Vec<El<'a>> = vec![summary.into()];
    if open {
        items.push(lines_picker(ctx, target.clone(), lines));
    }
    items.push(
        ctx.row(vec![
            switch(ctx, w.low_quota, alerts.quota, wrap(Msg::Edit(Edit::Alert(target.clone(), Kind::Quota)))),
            switch(ctx, w.renewals, alerts.renewal, wrap(Msg::Edit(Edit::Alert(target.clone(), Kind::Renewal)))),
            switch(ctx, w.daily_report, daily, wrap(Msg::Edit(Edit::Daily(target)))),
        ])
        .spacing(18)
        .wrap()
        .into(),
    );
    column(items).spacing(6).align_x(ctx.start()).into()
}

/// Every line, or the ones ticked.
fn lines_picker<'a>(ctx: &Ctx<'a>, target: Target, lines: &'a Lines) -> El<'a> {
    let p = ctx.p;
    let w = words(ctx.lang);
    let data = &ctx.app.snap.data;
    let mut rows: Vec<El<'a>> = vec![switch(ctx, w.all_lines, lines.all(), wrap(Msg::Edit(Edit::AllLines(target.clone()))))];
    if !lines.all() {
        for account in data.carriers().into_iter().flat_map(|c| data.accounts_for(c)) {
            let on = lines.covers(&account.id);
            let what = format!("{} · {}", i18n::carrier_name(account.carrier, ctx.lang), account.pretty_number());
            let check = container(if on { ctx.icon(Icon::Check, 13.0, p.on) } else { gap(0.0) })
                .center(20)
                .style(move |_| theme::outlined(if on { p.ac } else { iced::Color::TRANSPARENT }, if on { p.ac } else { p.dv }, 6.0));
            rows.push(
                button(ctx.row(vec![check.into(), column![ctx.semi(account.display_name(), 13.0), ctx.muted(what, 11.5)].spacing(1).width(Length::Fill).align_x(ctx.start()).into()]).spacing(12))
                    .width(Length::Fill)
                    .padding([6, 4])
                    .style(theme::ghost(p.tx, p.sf, 8.0))
                    .on_press(wrap(Msg::Edit(Edit::Line(target.clone(), account.id.clone()))))
                    .into(),
            );
        }
    }
    container(column(rows).spacing(2)).padding(10).width(Length::Fill).style(move |_| theme::outlined(p.sf, p.dvs, 10.0)).into()
}

/// A chat, destination or webhook, in a box of its own.
fn card<'a>(ctx: &Ctx<'a>, content: El<'a>) -> El<'a> {
    let p = ctx.p;
    container(content).padding(14).width(Length::Fill).style(move |_| theme::outlined(p.bg, p.dv, 12.0)).into()
}

/// A secret's field: shows that one is saved, with Remove.
fn secret_field<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm, label: &str, name: &'static str, placeholder: &str) -> El<'a> {
    let w = words(ctx.lang);
    let saved = f.remote.saved.as_ref().is_some_and(|s| s.secrets.contains(name)) && !f.remote.cleared.contains(name);
    let typed = f.remote.secrets.get(name).map(String::as_str).unwrap_or_default();
    let field_input = input(ctx, if saved { w.saved_on_server } else { placeholder }, typed, move |t| wrap(Msg::Secret(name.into(), t))).secure(true);
    let mut items = vec![container(field_input).width(Length::Fill).into()];
    if saved {
        items.push(ctx.link(w.remove, wrap(Msg::ClearSecret(name.into()))).into());
    }
    field(ctx, label, ctx.row(items).spacing(8))
}

// ---------------------------------------------------------------------------------------
// Telegram

pub fn telegram<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm) -> El<'a> {
    let p = ctx.p;
    let w = words(ctx.lang);
    let mut page = column![heading(ctx, w.telegram, w.telegram_intro)].spacing(20).align_x(ctx.start());
    if let Some(wait) = waiting(ctx, f) {
        return page.push(wait).into();
    }
    let Some(d) = &f.remote.draft else {
        return page.into();
    };
    let saved = f.remote.saved.as_ref();
    let bot = saved.and_then(|s| s.telegram.bot.clone());

    let mut token = vec![
        container(ctx.body(w.botfather, 13.0).line_height(1.45)).padding([10, 0]).into(),
        container(secret_field(ctx, f, w.token, secret::TELEGRAM_TOKEN, w.token_placeholder)).padding(crate::ui::pad4(4.0, 0.0, 12.0, 0.0)).into(),
    ];
    if let Some(bot) = &bot {
        token.push(container(outcome(ctx, true, words::bot(bot, ctx.lang))).padding([10, 0]).into());
    }
    page = page.push(group(ctx, w.your_bot, token));

    // Linking chats.
    let mut chats: Vec<El<'a>> = Vec::new();
    if d.telegram.chats.is_empty() {
        chats.push(container(ctx.muted(w.no_chats, 13.0)).padding([10, 0]).into());
    }
    for chat in &d.telegram.chats {
        let head = ctx.row(vec![
            ctx.icon(Icon::Send, 16.0, p.ac_tx),
            container(ctx.semi(chat.name.clone(), 14.0)).width(Length::Fill).align_x(ctx.start()).into(),
            ctx.link(w.remove, wrap(Msg::Edit(Edit::Unlink(chat.id)))).into(),
        ]).spacing(10);
        chats.push(container(card(ctx, column![head, options(ctx, f, Target::Chat(chat.id), &chat.lines, chat.alerts, chat.daily_report)].spacing(10).into())).padding(crate::ui::pad4(10.0, 0.0, 0.0, 0.0)).into());
    }
    let link_button = ctx.outline(if f.remote.linking { w.checking } else { w.link_chat }, (bot.is_some() && !f.remote.linking).then(|| wrap(Msg::Link)));
    let mut linking = vec![link_button.into()];
    if bot.is_none() {
        linking.push(ctx.muted(w.save_token_first, 12.5).into());
    }
    chats.push(container(ctx.row(linking).spacing(12)).padding(crate::ui::pad4(12.0, 0.0, 4.0, 0.0)).into());
    match &f.remote.link {
        Some(Ok(link)) => {
            let until = i18n::clock(link.expires, ctx.clock, ctx.lang);
            let details = column![
                ctx.muted(w.link_hint, 12.5).line_height(1.45),
                super::command(ctx, f, &link.url),
                ctx.row(vec![ctx.primary(w.open, Some(Message::OpenUrlOwned(link.url.clone()))).into(), ctx.muted(words::link_works_until(&until, ctx.lang), 12.0).into()]).spacing(12),
            ]
            .spacing(10)
            .width(Length::Fill)
            .align_x(ctx.start());
            // Scanned with a phone, it opens the bot there.
            let mut items: Vec<El<'a>> = vec![details.into()];
            if let Some(code) = &f.remote.link_qr {
                let p = ctx.p;
                items.push(container(iced::widget::svg(code.clone()).width(132).height(132)).padding(6).style(move |_| theme::outlined(iced::Color::WHITE, p.dv, 10.0)).into());
            }
            chats.push(container(ctx.row(items).spacing(16).align_y(Alignment::Start)).padding([8, 0]).into());
        }
        Some(Err(e)) => chats.push(container(outcome(ctx, false, server::describe(e, ctx.lang))).padding([8, 0]).into()),
        None => {}
    }
    page = page.push(group(ctx, w.chats, chats));
    page.push(test(ctx, f, "telegram", bot.is_some() && !d.telegram.chats.is_empty())).into()
}

// ---------------------------------------------------------------------------------------
// Email

pub fn email<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm) -> El<'a> {
    let p = ctx.p;
    let w = words(ctx.lang);
    let mut page = column![heading(ctx, w.email, w.email_intro)].spacing(20).align_x(ctx.start());
    if let Some(wait) = waiting(ctx, f) {
        return page.push(wait).into();
    }
    let Some(d) = &f.remote.draft else { return page.into() };
    let m = &d.email;
    page = page.push(line(ctx, w.send_email, None, ctx.toggle(m.enabled, wrap(Msg::Edit(Edit::MailOn)))));
    if !m.enabled {
        return page.into();
    }
    let security = ctx.segmented(
        [(SmtpSecurity::Tls, "TLS"), (SmtpSecurity::StartTls, "STARTTLS"), (SmtpSecurity::None, w.no_security)]
            .into_iter()
            .map(|(sec, label)| (label.to_string(), m.security == sec, Some(wrap(Msg::Edit(Edit::MailSecurity(sec))))))
            .collect(),
        36.0,
        12.5,
    );
    let server_fields = column![
        ctx.row(vec![
            container(field(ctx, w.address, input(ctx, "smtp.example.com", &m.host, |t| wrap(Msg::Edit(Edit::MailHost(t)))))).width(Length::FillPortion(3)).into(),
            container(field(ctx, w.port, input(ctx, "465", &f.remote.port, |t| wrap(Msg::Edit(Edit::MailPort(t)))))).width(Length::FillPortion(1)).into(),
        ])
        .spacing(12)
        .align_y(Alignment::Start),
        column![super::super::modals::label(ctx, w.security), gap(6.0), security].align_x(ctx.start()),
        ctx.row(vec![field(ctx, w.username, input(ctx, w.username, &m.username, |t| wrap(Msg::Edit(Edit::MailUser(t))))), secret_field(ctx, f, w.password, secret::SMTP_PASSWORD, w.password)])
            .spacing(12)
            .align_y(Alignment::Start),
        field(ctx, w.from, input(ctx, "Klue <klue@example.com>", &m.from, |t| wrap(Msg::Edit(Edit::MailFrom(t))))),
    ]
    .spacing(12);
    page = page.push(group(ctx, w.mail_server, vec![container(server_fields).padding([12, 0]).into()]));

    // Who gets what.
    let at = f.remote.saved.as_ref().map_or_else(|| "21:30".into(), |s| s.report.daily_at.clone());
    let mut destinations: Vec<El<'a>> = vec![container(ctx.muted(words::email_daily(&at, ctx.lang), 12.5).line_height(1.45)).padding([10, 0]).into()];
    if m.destinations.is_empty() {
        destinations.push(container(ctx.muted(w.no_destinations, 13.0)).padding([4, 0]).into());
    }
    for dest in &m.destinations {
        let id = dest.id.clone();
        let typed = f.remote.to.get(&dest.id).map(String::as_str).unwrap_or_default();
        let head = ctx.row(vec![
            ctx.icon(Icon::Mail, 16.0, p.ac_tx),
            container(input(ctx, w.destination_name, &dest.name, { let id = id.clone(); move |t| wrap(Msg::Edit(Edit::MailName(id.clone(), t))) })).width(Length::Fill).into(),
            ctx.link(w.delete, wrap(Msg::Edit(Edit::MailDelete(id.clone())))).into(),
        ]).spacing(10);
        let addresses = column![input(ctx, "you@example.com, family@example.com", typed, { let id = id.clone(); move |t| wrap(Msg::Edit(Edit::MailTo(id.clone(), t))) }), ctx.muted(w.to_hint, 11.5)].spacing(4).align_x(ctx.start());
        let ready = !m.host.is_empty() && !dest.to.is_empty();
        let body = column![head, addresses, options(ctx, f, Target::Mail(id.clone()), &dest.lines, dest.alerts, dest.daily_report), test(ctx, f, &format!("email-{id}"), ready)].spacing(10).align_x(ctx.start());
        destinations.push(container(card(ctx, body.into())).padding(crate::ui::pad4(10.0, 0.0, 0.0, 0.0)).into());
    }
    destinations.push(container(ctx.outline(w.add_destination, Some(wrap(Msg::Edit(Edit::MailAdd))))).padding(crate::ui::pad4(12.0, 0.0, 0.0, 0.0)).into());
    page.push(group(ctx, w.destinations, destinations)).into()
}

// ---------------------------------------------------------------------------------------
// Webhooks

pub fn webhooks<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm) -> El<'a> {
    let p = ctx.p;
    let s = ctx.s;
    let w = words(ctx.lang);
    let mut page = column![heading(ctx, w.webhooks, w.webhooks_intro)].spacing(20).align_x(ctx.start());
    if let Some(wait) = waiting(ctx, f) {
        return page.push(wait).into();
    }
    let Some(d) = &f.remote.draft else {
        return page.into();
    };
    if d.webhooks.is_empty() && !f.remote.hook.open {
        page = page.push(ctx.muted(w.no_webhooks, 13.0));
    }
    for hook in &d.webhooks {
        let saved = f.remote.saved.as_ref().is_some_and(|s| s.webhooks.iter().any(|h| h.id == hook.id));
        let title = ctx.row(vec![
            ctx.icon(Icon::Webhook, 18.0, p.ac_tx),
            column![ctx.semi(hook.name.clone(), 14.0), ctx.muted(kind_name(hook.kind, ctx.lang), 12.0)].spacing(1).width(Length::Fill).align_x(ctx.start()).into(),
            ctx.link(w.delete, wrap(Msg::Edit(Edit::HookDelete(hook.id.clone())))).into(),
        ]);
        let body = column![title.spacing(12), options(ctx, f, Target::Hook(hook.id.clone()), &hook.lines, hook.alerts, hook.daily_report), test(ctx, f, &format!("webhook-{}", hook.id), true)].spacing(10).align_x(ctx.start());
        let _ = saved;
        page = page.push(card(ctx, body.into()));
    }

    let h = &f.remote.hook;
    if h.open {
        let kinds = ctx.segmented(WebhookKind::ALL.into_iter().map(|k| (kind_name(k, ctx.lang).to_string(), h.kind == Some(k), Some(wrap(Msg::Hook(HookMsg::Kind(k)))))).collect(), 34.0, 12.0);
        let mut form = column![
            ctx.semi(w.add_webhook, 14.0),
            column![super::super::modals::label(ctx, w.kind), gap(6.0), kinds].align_x(ctx.start()),
            field(ctx, w.webhook_name, input(ctx, h.kind.map_or(w.webhook_name, |k| kind_name(k, ctx.lang)), &h.name, |t| wrap(Msg::Hook(HookMsg::Name(t))))),
            field(ctx, w.webhook_url, super::super::window::field(ctx, "https://…", &h.url, |t| wrap(Msg::Hook(HookMsg::Url(t))), h.error).secure(true)),
        ]
        .spacing(12)
        .align_x(ctx.start());
        if h.kind == Some(WebhookKind::Json) {
            form = form.push(field(ctx, &format!("{} · {}", w.signing, w.optional), input(ctx, w.signing, &h.signing, |t| wrap(Msg::Hook(HookMsg::Signing(t)))).secure(true)));
            form = form.push(ctx.muted(w.signing_hint, 12.0));
        }
        form = form.push(
            ctx.row(vec![
                super::super::fill_x(),
                ctx.outline(s.cancel, Some(wrap(Msg::Hook(HookMsg::Cancel)))).into(),
                ctx.primary(w.add, (!h.url.is_empty()).then(|| wrap(Msg::Hook(HookMsg::Add)))).into(),
            ])
            .spacing(8),
        );
        page = page.push(container(form).padding(14).width(Length::Fill).style(move |_| theme::outlined(p.sf, p.dv, 12.0)));
    } else {
        page = page.push(ctx.outline(w.add_webhook, Some(wrap(Msg::Hook(HookMsg::Open)))));
    }
    page.into()
}

// ---------------------------------------------------------------------------------------
// Reports

pub fn reports<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm) -> El<'a> {
    let p = ctx.p;
    let w = words(ctx.lang);
    let mut page = column![heading(ctx, w.reports, w.reports_intro)].spacing(20).align_x(ctx.start());
    if let Some(wait) = waiting(ctx, f) {
        return page.push(wait).into();
    }
    let Some(d) = &f.remote.draft else {
        return page.into();
    };
    let r = &d.report;

    // Which lines each report covers is up to whoever gets it.
    page = page.push(ctx.row(vec![ctx.icon(Icon::Info, 15.0, p.mu), ctx.muted(w.reports_own_lines, 12.5).line_height(1.45).into()]).spacing(10).align_y(Alignment::Start));

    let periods = ctx.segmented(
        [(ReportPeriod::Cycle, w.this_cycle), (ReportPeriod::Week, w.week), (ReportPeriod::Month, w.month)]
            .into_iter()
            .map(|(period, label)| (label.to_string(), r.period == period, Some(wrap(Msg::Edit(Edit::ReportPeriod(period))))))
            .collect(),
        36.0,
        12.5,
    );
    let valid_time = r.daily_at.split_once(':').is_some_and(|(h, m)| h.parse::<u32>().is_ok_and(|h| h < 24) && m.len() == 2 && m.parse::<u32>().is_ok_and(|m| m < 60));
    let tz = server::current().and_then(|s| s.status().health).and_then(|h| h.time_zone).unwrap_or_else(|| "UTC".into());
    let langs = ctx.segmented(
        vec![("English".to_string(), d.lang == Lang::En, Some(wrap(Msg::Edit(Edit::Lang(Lang::En))))), ("العربية".to_string(), d.lang == Lang::Ar, Some(wrap(Msg::Edit(Edit::Lang(Lang::Ar)))))],
        36.0,
        13.0,
    );
    let how = column![
        column![super::super::modals::label(ctx, w.period), gap(6.0), periods].align_x(ctx.start()),
        ctx.row(vec![
            column![
                super::super::modals::label(ctx, w.daily_time),
                gap(6.0),
                container(super::super::window::field(ctx, "21:30", &r.daily_at, |t| wrap(Msg::Edit(Edit::ReportTime(t))), !valid_time)).width(110),
                gap(6.0),
                ctx.muted(words::time_zone(&tz, ctx.lang), 12.0),
            ]
            .width(Length::FillPortion(1))
            .align_x(ctx.start())
            .into(),
            column![super::super::modals::label(ctx, w.server_language), gap(6.0), langs, gap(6.0), ctx.muted(w.server_language_hint, 12.0)].width(Length::FillPortion(1)).align_x(ctx.start()).into(),
        ])
        .spacing(12)
        .align_y(Alignment::Start),
    ]
    .spacing(14);
    page = page.push(group(ctx, w.options, vec![container(how).padding([12, 0]).into()]));

    let mut save = vec![ctx.primary(if f.remote.making_report { w.making_report } else { w.save_report }, (!f.remote.making_report && !f.remote.dirty()).then(|| wrap(Msg::SaveReport))).into()];
    match &f.remote.report {
        Some(Ok(path)) => save.push(outcome(ctx, true, i18n::saved_to(path, ctx.lang))),
        Some(Err(e)) => save.push(outcome(ctx, false, e.clone())),
        None => {}
    }
    page.push(ctx.row(save).spacing(14).align_y(Alignment::Center)).into()
}

// ---------------------------------------------------------------------------------------
// Alerts

/// Each channel, with a switch for each kind of alert.
pub fn where_alerts_go<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm) -> El<'a> {
    let p = ctx.p;
    let w = words(ctx.lang);
    let mut rows: Vec<El<'a>> = vec![container(ctx.muted(w.where_alerts_hint, 12.5).line_height(1.45)).padding([10, 0]).into()];
    let Some(d) = &f.remote.draft else {
        rows.push(waiting(ctx, f).unwrap_or_else(|| gap(0.0)));
        return group(ctx, w.where_alerts_go, rows);
    };
    let head = ctx.row(vec![
        container(gap(0.0)).width(Length::Fill).into(),
        container(ctx.muted(w.low_quota, 12.0)).width(110).center_x(110).into(),
        container(ctx.muted(w.renewals, 12.0)).width(110).center_x(110).into(),
    ]);
    rows.push(container(head).padding([6, 0]).into());
    let row_for = |icon: Icon, name: String, kinds: AlertKinds, quota: Edit, renewal: Edit| -> El<'a> {
        container(ctx.row(vec![
            ctx.row(vec![ctx.icon(icon, 16.0, p.ac_tx), ctx.semi(name, 13.5).into()]).spacing(10).width(Length::Fill).into(),
            container(ctx.toggle(kinds.quota, wrap(Msg::Edit(quota)))).width(110).center_x(110).into(),
            container(ctx.toggle(kinds.renewal, wrap(Msg::Edit(renewal)))).width(110).center_x(110).into(),
        ]))
        .padding([8, 0])
        .into()
    };
    for chat in &d.telegram.chats {
        let name = format!("{} · {}", w.telegram, chat.name);
        rows.push(row_for(Icon::Send, name, chat.alerts, Edit::Alert(Target::Chat(chat.id), Kind::Quota), Edit::Alert(Target::Chat(chat.id), Kind::Renewal)));
    }
    if d.email.enabled {
        for dest in &d.email.destinations {
            let who = if dest.name.trim().is_empty() { dest.to.join(", ") } else { dest.name.clone() };
            let name = format!("{} · {who}", w.email);
            rows.push(row_for(Icon::Mail, name, dest.alerts, Edit::Alert(Target::Mail(dest.id.clone()), Kind::Quota), Edit::Alert(Target::Mail(dest.id.clone()), Kind::Renewal)));
        }
    }
    for hook in &d.webhooks {
        rows.push(row_for(Icon::Webhook, hook.name.clone(), hook.alerts, Edit::Alert(Target::Hook(hook.id.clone()), Kind::Quota), Edit::Alert(Target::Hook(hook.id.clone()), Kind::Renewal)));
    }
    rows.push(container(ctx.row(vec![ctx.icon(Icon::Monitor, 16.0, p.mu), ctx.muted(w.desktop_always, 12.5).into()]).spacing(10)).padding([10, 0]).into());
    let _ = hline;
    let _ = OK;
    group(ctx, w.where_alerts_go, rows)
}
