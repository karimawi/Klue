//! Settings → Sub keys: keys that show some of the server's lines on other computers, and
//! nothing else. Only the server's own key sees this section (see docs/server.md).

use iced::{
    Alignment, Length, Task,
    font::Weight,
    widget::{button, column, container},
};
use klue_engine::remote::{Device, Lines, SubKey, SubKeyRequest};

use super::{Msg, OK, SettingsForm, call, channels, command, connection::UPDATE, field, group, heading, input, line, outcome, words, wrap};
use crate::{
    app::Message,
    assets::Icon,
    server::{self, Error},
    theme,
    ui::{Ctx, El, gap},
};

/// The sub keys as the server has them, and the one being made or changed.
#[derive(Default)]
pub struct Keys {
    pub(super) list: Option<Vec<SubKey>>,
    loading: bool,
    pub(super) error: Option<Error>,
    form: Option<KeyForm>,
    /// The key whose Revoke was pressed once: it's asked again.
    pub(super) revoke: Option<String>,
    pub(super) revoking: bool,
    revoke_error: Option<Error>,
    /// The key just made, whose row says what to do with it.
    made: Option<String>,
}

pub struct KeyForm {
    /// `None` while making a new one.
    id: Option<String>,
    name: String,
    lines: Lines,
    refresh: bool,
    saving: bool,
    error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum KeyMsg {
    Load,
    Loaded(Result<Vec<SubKey>, Error>),
    New,
    Edit(String),
    Name(String),
    AllLines,
    Line(String),
    Refresh,
    Save,
    Saved(Result<SubKey, Error>),
    Cancel,
    Revoke(String),
    Revoked(String, Result<(), Error>),
}

/// Whether a server of this version has sub keys: 0.8 and later.
pub fn supported(version: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> { v.split(['.', '-']).take(3).filter_map(|n| n.parse().ok()).collect() };
    parse(version) >= vec![0, 8, 0]
}

/// Whether the connected server is one this computer may make sub keys on, as far as it
/// knows: until the server's answered it's asked anyway.
fn ready() -> bool {
    server::current().is_some_and(|s| s.access().is_none() && s.status().health.is_none_or(|h| supported(&h.version)))
}

impl Keys {
    /// A sub key's name, for the devices that use it.
    pub fn name_of(&self, id: &str) -> Option<&str> {
        self.list.iter().flatten().find(|k| k.id == id).map(|k| k.name.as_str())
    }
}

pub fn update(keys: &mut Keys, msg: KeyMsg, lang: klue_core::store::Lang) -> Task<Message> {
    let w = words(lang);
    match msg {
        KeyMsg::Load => {
            if keys.loading || !ready() {
                return Task::none();
            }
            keys.loading = true;
            return call(|c| async move { c.keys().await }, |r| Msg::Keys(KeyMsg::Loaded(r)));
        }
        KeyMsg::Loaded(result) => {
            keys.loading = false;
            match result {
                Ok(list) => {
                    keys.list = Some(list);
                    keys.error = None;
                }
                Err(e) => keys.error = Some(e),
            }
        }
        KeyMsg::New => {
            keys.made = None;
            keys.form = Some(KeyForm { id: None, name: String::new(), lines: Lines(Some(Vec::new())), refresh: false, saving: false, error: None });
            return iced::widget::operation::focus(NAME);
        }
        KeyMsg::Edit(id) => {
            if let Some(key) = keys.list.iter().flatten().find(|k| k.id == id) {
                keys.made = None;
                keys.form = Some(KeyForm { id: Some(key.id.clone()), name: key.name.clone(), lines: key.lines.clone(), refresh: key.refresh, saving: false, error: None });
            }
        }
        KeyMsg::Name(text) => {
            if let Some(form) = &mut keys.form {
                form.name = text.chars().take(40).collect();
            }
        }
        KeyMsg::AllLines => {
            if let Some(form) = &mut keys.form {
                form.lines.toggle_all();
                form.error = None;
            }
        }
        KeyMsg::Line(id) => {
            if let Some(form) = &mut keys.form {
                form.lines.toggle(&id);
                form.error = None;
            }
        }
        KeyMsg::Refresh => {
            if let Some(form) = &mut keys.form {
                form.refresh = !form.refresh;
            }
        }
        KeyMsg::Cancel => {
            keys.form = None;
            keys.revoke = None;
            keys.revoke_error = None;
        }
        KeyMsg::Save => {
            let Some(form) = &mut keys.form else {
                return Task::none();
            };
            if form.lines.0.as_ref().is_some_and(Vec::is_empty) {
                form.error = Some(w.pick_a_line.into());
                return Task::none();
            }
            form.saving = true;
            form.error = None;
            let request = SubKeyRequest { name: form.name.trim().to_string(), lines: form.lines.clone(), refresh: form.refresh, widget: None };
            return match form.id.clone() {
                Some(id) => call(move |c| async move { c.change_key(&id, &request).await }, |r| Msg::Keys(KeyMsg::Saved(r))),
                None => call(move |c| async move { c.add_key(&request).await }, |r| Msg::Keys(KeyMsg::Saved(r))),
            };
        }
        KeyMsg::Saved(result) => match result {
            Ok(key) => {
                let new = keys.form.as_ref().is_some_and(|f| f.id.is_none());
                let list = keys.list.get_or_insert_with(Vec::new);
                match list.iter_mut().find(|k| k.id == key.id) {
                    Some(slot) => *slot = key.clone(),
                    None => list.push(key.clone()),
                }
                keys.form = None;
                keys.made = new.then_some(key.id);
            }
            Err(e) => {
                if let Some(form) = &mut keys.form {
                    form.saving = false;
                    form.error = Some(server::describe(&e, lang));
                }
            }
        },
        KeyMsg::Revoke(id) => {
            if keys.revoke.as_deref() != Some(id.as_str()) {
                keys.revoke = Some(id);
                keys.revoke_error = None;
                return Task::none();
            }
            keys.revoking = true;
            let which = id.clone();
            return call(move |c| async move { c.remove_key(&which).await }, move |r| Msg::Keys(KeyMsg::Revoked(id.clone(), r)));
        }
        KeyMsg::Revoked(id, result) => {
            keys.revoking = false;
            match result {
                Ok(()) => {
                    if let Some(list) = &mut keys.list {
                        list.retain(|k| k.id != id);
                    }
                    keys.revoke = None;
                    if keys.made.as_deref() == Some(id.as_str()) {
                        keys.made = None;
                    }
                    // Its computers go from the list of devices.
                    if let Some(current) = server::current() {
                        server::RUNTIME.spawn(async move {
                            if let Ok(health) = current.client.health().await {
                                current.set_health(health);
                            }
                        });
                    }
                }
                Err(e) => keys.revoke_error = Some(e),
            }
        }
    }
    Task::none()
}

/// The name field, focused when a new key is started.
const NAME: &str = "sub-key-name";

pub fn view<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm) -> El<'a> {
    let w = words(ctx.lang);
    let page = column![heading(ctx, w.sub_keys, w.sub_keys_intro)].spacing(20).align_x(ctx.start());
    let Some(current) = server::current() else {
        return page.into();
    };
    let health = current.status().health;
    if health.as_ref().is_some_and(|h| !supported(&h.version)) {
        return page.push(column![outcome(ctx, false, w.sub_keys_update.into()), command(ctx, f, UPDATE)].spacing(8).align_x(ctx.start())).into();
    }
    let k = &f.remote.keys;
    let Some(list) = &k.list else {
        let waiting: El<'a> = match &k.error {
            Some(e) => column![outcome(ctx, false, format!("{} {}", w.load_failed, server::describe(e, ctx.lang))), gap(10.0), ctx.outline(w.try_again, Some(wrap(Msg::Keys(KeyMsg::Load))))]
                .align_x(ctx.start())
                .into(),
            None => ctx.muted(w.sub_keys_loading, 13.0).into(),
        };
        return page.push(waiting).into();
    };
    let page = match &k.form {
        Some(form) => page.push(form_view(ctx, form)),
        None => page.push(new_button(ctx)),
    };
    let link = current.link();
    let devices = health.map(|h| h.devices).unwrap_or_default();
    let mut rows: Vec<El<'a>> = Vec::new();
    // Widgets have a section of their own.
    let list: Vec<&SubKey> = list.iter().filter(|k| k.widget.is_none()).collect();
    if list.is_empty() {
        rows.push(container(ctx.muted(w.no_sub_keys, 13.0)).padding([10, 0]).into());
    }
    for key in list {
        let text = key.key(&link.fingerprint, Some(&link.address)).to_text();
        let used: Vec<String> = devices.iter().filter(|d: &&Device| d.key.as_deref() == Some(key.id.as_str())).map(|d| d.name.clone()).collect();
        rows.push(key_row(ctx, f, key, text, used));
    }
    page.push(group(ctx, w.sub_keys, rows)).into()
}

fn new_button<'a>(ctx: &Ctx<'a>) -> El<'a> {
    let p = ctx.p;
    let w = words(ctx.lang);
    button(ctx.row(vec![ctx.icon(Icon::Plus, 15.0, p.on), ctx.text(w.new_sub_key, 13.5, Weight::ExtraBold, p.on).into()]).spacing(8).align_y(Alignment::Center))
        .padding([9, 14])
        .style(theme::primary(p))
        .on_press(wrap(Msg::Keys(KeyMsg::New)))
        .into()
}

/// Making a key, or changing one: who it's for, its lines, and whether it may refresh.
fn form_view<'a>(ctx: &Ctx<'a>, form: &'a KeyForm) -> El<'a> {
    let p = ctx.p;
    let w = words(ctx.lang);
    let data = &ctx.app.snap.data;
    let total = data.accounts.iter().filter(|a| !a.archived).count();
    let picked = data.accounts.iter().filter(|a| !a.archived && form.lines.covers(&a.id)).count();
    let name = input(ctx, w.sub_key_for_placeholder, &form.name, |t| wrap(Msg::Keys(KeyMsg::Name(t)))).id(NAME);
    let mut items: Vec<El<'a>> = vec![
        field(ctx, w.sub_key_for, name),
        column![
            ctx.row(vec![
                container(super::super::modals::label(ctx, w.sub_key_lines)).width(Length::Fill).align_x(ctx.start()).into(),
                ctx.muted(words::lines_summary(form.lines.all(), picked, total, ctx.lang), 12.5).into(),
            ])
            .align_y(Alignment::Center),
            gap(6.0),
            channels::lines_picker(ctx, &form.lines, wrap(Msg::Keys(KeyMsg::AllLines)), |id| wrap(Msg::Keys(KeyMsg::Line(id)))),
        ]
        .align_x(ctx.start())
        .into(),
        line(ctx, w.may_refresh, Some(w.may_refresh_hint), ctx.toggle(form.refresh, wrap(Msg::Keys(KeyMsg::Refresh)))),
    ];
    if let Some(error) = &form.error {
        items.push(outcome(ctx, false, error.clone()));
    }
    let save = if form.saving {
        w.saving
    } else if form.id.is_some() {
        ctx.s.save
    } else {
        w.make_key
    };
    items.push(
        ctx.row(vec![
            super::super::fill_x(),
            ctx.outline(ctx.s.cancel, (!form.saving).then(|| wrap(Msg::Keys(KeyMsg::Cancel)))).into(),
            ctx.primary(save, (!form.saving).then(|| wrap(Msg::Keys(KeyMsg::Save)))).into(),
        ])
        .spacing(8)
        .into(),
    );
    let title = if form.id.is_some() { form.name.clone() } else { w.new_sub_key.to_string() };
    container(column![ctx.bold(title, 15.0), column(items).spacing(12).align_x(ctx.start())].spacing(12).align_x(ctx.start()))
        .padding(16)
        .width(Length::Fill)
        .style(move |_| theme::outlined(p.bg, p.dv, 12.0))
        .into()
}

/// A key: who it's for, what it shows, where it's used, and Copy key, Edit and Revoke.
fn key_row<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm, key: &'a SubKey, text: String, used: Vec<String>) -> El<'a> {
    let p = ctx.p;
    let w = words(ctx.lang);
    let k = &f.remote.keys;
    let data = &ctx.app.snap.data;
    let picked = data.accounts.iter().filter(|a| !a.archived && key.lines.covers(&a.id)).count();
    let facts = [
        words::key_lines(key.lines.all(), picked, ctx.lang),
        (if key.refresh { w.can_refresh } else { w.cant_refresh }).to_string(),
        if used.is_empty() { w.not_used_yet.to_string() } else { words::used_on(&used.join(", "), ctx.lang) },
    ];
    let copied = f.copied.as_deref() == Some(text.as_str());
    let copy = button(
        ctx.row(vec![
            ctx.icon(if copied { Icon::Check } else { Icon::Copy }, 13.0, if copied { OK } else { p.tx }),
            ctx.text(if copied { w.copied } else { w.copy_key }, 12.0, Weight::Semibold, p.tx).into(),
        ])
        .spacing(6),
    )
    .padding([5, 10])
    .style(theme::outline(p, 7.0))
    .on_press(wrap(Msg::Copy(text)));
    let busy = k.form.is_some() || k.revoking;
    let edit = button(ctx.text(w.edit, 12.5, Weight::Semibold, p.tx)).padding([5, 8]).style(theme::ghost(p.tx, p.sf, 7.0)).on_press_maybe((!busy).then(|| wrap(Msg::Keys(KeyMsg::Edit(key.id.clone())))));
    let asking = k.revoke.as_deref() == Some(key.id.as_str());
    let revoke = button(ctx.text(w.revoke, 12.5, Weight::Semibold, p.danger))
        .padding([5, 8])
        .style(theme::ghost(p.danger, p.sf, 7.0))
        .on_press_maybe((!busy && !asking).then(|| wrap(Msg::Keys(KeyMsg::Revoke(key.id.clone())))));
    let who = column![ctx.semi(key.name.clone(), 13.5), ctx.muted(facts.join(" · "), 12.0)].spacing(2).width(Length::Fill).align_x(ctx.start());
    let head = ctx
        .row(vec![
            container(ctx.icon(Icon::Key, 16.0, p.ac_tx)).center(32).style(move |_| theme::fill(theme::fade(p.ac, 0.14), 9.0)).into(),
            who.into(),
            copy.into(),
            edit.into(),
            revoke.into(),
        ])
        .spacing(10)
        .align_y(Alignment::Center);
    let mut items: Vec<El<'a>> = vec![head.into()];
    if k.made.as_deref() == Some(key.id.as_str()) {
        items.push(outcome(ctx, true, w.key_made.into()));
    }
    if asking {
        items.push(confirm_revoke(ctx, k, &key.id, w.revoke_text));
    }
    container(column(items).spacing(8).align_x(ctx.start())).padding([10, 0]).into()
}

/// Asks again before a key goes, saying what stops working.
pub(super) fn confirm_revoke<'a>(ctx: &Ctx<'a>, k: &'a Keys, id: &str, text: &'a str) -> El<'a> {
    let p = ctx.p;
    let w = words(ctx.lang);
    let mut confirm: Vec<El<'a>> = vec![ctx.muted(text, 12.5).line_height(1.4).into()];
    if let Some(e) = &k.revoke_error {
        confirm.push(outcome(ctx, false, server::describe(e, ctx.lang)));
    }
    let danger = button(ctx.text(if k.revoking { w.revoking } else { w.revoke }, 13.0, Weight::ExtraBold, iced::Color::WHITE))
        .padding([7, 12])
        .style(move |_, status| {
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(iced::Background::Color(if hovered { theme::mix(p.danger, iced::Color::BLACK, 0.12) } else { p.danger })),
                border: theme::border(p.danger, 0.0, 8.0),
                ..Default::default()
            }
        })
        .on_press_maybe((!k.revoking).then(|| wrap(Msg::Keys(KeyMsg::Revoke(id.to_string())))));
    confirm.push(
        ctx.row(vec![super::super::fill_x(), ctx.outline(ctx.s.cancel, (!k.revoking).then(|| wrap(Msg::Keys(KeyMsg::Cancel)))).into(), danger.into()])
            .spacing(8)
            .into(),
    );
    container(column(confirm).spacing(8).align_x(ctx.start())).padding(12).style(move |_| theme::outlined(theme::fade(p.danger, 0.06), theme::fade(p.danger, 0.4), 10.0)).into()
}
