//! Settings → Widgets: the phone widgets made so far, each with its script again and Revoke.
//! Each has a key of its own on Klue Server, beside the sub keys (see docs/widgets.md).

use iced::{
    Alignment, Length,
    font::Weight,
    widget::{button, column, container},
};
use klue_engine::remote::{DRAWS_WIDGETS, SubKey, at_least};

use super::{Msg, SettingsForm, command, connection::UPDATE, group, heading, keys::{self, KeyMsg}, outcome, words, wrap};
use crate::{
    app::{Message, ModalKind},
    assets::Icon,
    server, theme,
    ui::{Ctx, El, gap, widgets},
};

pub fn view<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm) -> El<'a> {
    let p = ctx.p;
    let w = widgets::words(ctx.lang);
    let page = column![heading(ctx, w.widgets, w.intro)].spacing(20).align_x(ctx.start());
    let health = server::current().and_then(|s| s.status().health);
    if health.as_ref().is_some_and(|h| !at_least(&h.version, DRAWS_WIDGETS)) {
        return page.push(column![outcome(ctx, false, w.old_server.into()), command(ctx, f, UPDATE)].spacing(8).align_x(ctx.start())).into();
    }
    let make = button(ctx.row(vec![ctx.icon(Icon::Plus, 15.0, p.on), ctx.text(w.make, 13.5, Weight::ExtraBold, p.on).into()]).spacing(8).align_y(Alignment::Center))
        .padding([9, 14])
        .style(theme::primary(p))
        .on_press(Message::OpenModal(ModalKind::Widget(Vec::new())));
    let page = page.push(make);
    if server::current().is_none() {
        // The wizard says what's needed, once there's something to see.
        return page.into();
    }
    let k = &f.remote.keys;
    let Some(list) = &k.list else {
        let waiting: El<'a> = match &k.error {
            Some(e) => {
                let s = words(ctx.lang);
                column![outcome(ctx, false, format!("{} {}", s.load_failed, server::describe(e, ctx.lang))), gap(10.0), ctx.outline(s.try_again, Some(wrap(Msg::Keys(KeyMsg::Load))))].align_x(ctx.start()).into()
            }
            None => ctx.muted(w.loading, 13.0).into(),
        };
        return page.push(waiting).into();
    };
    let mut rows: Vec<El<'a>> = list.iter().filter(|k| k.widget.is_some()).map(|key| row(ctx, f, key)).collect();
    if rows.is_empty() {
        rows.push(container(ctx.muted(w.none, 13.0)).padding([10, 0]).into());
    }
    page.push(group(ctx, w.made, rows)).into()
}

/// A widget: its lines, what it shows and how it looks, and when the phone last fetched it.
fn row<'a>(ctx: &Ctx<'a>, f: &'a SettingsForm, key: &'a SubKey) -> El<'a> {
    let p = ctx.p;
    let w = widgets::words(ctx.lang);
    let k = &f.remote.keys;
    let widget = key.widget.clone().unwrap_or_default();
    let fetched = match key.fetched_at {
        Some(at) => widgets::words::fetched_ago(&words::ago(ctx.now - at, ctx.lang), ctx.lang),
        None => w.not_fetched.to_string(),
    };
    let mut facts = vec![widgets::words::about(widget.show, widget.by, ctx.lang), widgets::words::size(widget.size, ctx.lang).to_string()];
    facts.push(widgets::words::style(widget.style, ctx.lang).to_string());
    if !widget.size.is_lock_screen() {
        facts.push(widgets::words::colours(widget.look, ctx.lang).to_string());
    }
    // One made in the Telegram bot, and in which chat.
    let since = match &key.chat {
        Some(chat) => format!("{fetched} · {}: {}", words(ctx.lang).telegram, chat.name),
        None => fetched,
    };
    let who = column![ctx.semi(key.name.clone(), 13.5), ctx.muted(facts.join(" · "), 12.0), ctx.muted(since, 12.0)].spacing(2).width(Length::Fill).align_x(ctx.start());
    let again = if widget.size.is_android() { w.link } else { w.script };
    let script = button(ctx.row(vec![ctx.icon(Icon::FileText, 13.0, p.tx), ctx.text(again, 12.0, Weight::Semibold, p.tx).into()]).spacing(6))
        .padding([5, 10])
        .style(theme::outline(p, 7.0))
        .on_press(Message::OpenModal(ModalKind::WidgetAgain(Box::new(key.clone()))));
    let asking = k.revoke.as_deref() == Some(key.id.as_str());
    let revoke = button(ctx.text(words(ctx.lang).revoke, 12.5, Weight::Semibold, p.danger))
        .padding([5, 8])
        .style(theme::ghost(p.danger, p.sf, 7.0))
        .on_press_maybe((!k.revoking && !asking).then(|| wrap(Msg::Keys(KeyMsg::Revoke(key.id.clone())))));
    let head = ctx
        .row(vec![
            container(ctx.icon(Icon::Widgets, 16.0, p.ac_tx)).center(32).style(move |_| theme::fill(theme::fade(p.ac, 0.14), 9.0)).into(),
            who.into(),
            script.into(),
            revoke.into(),
        ])
        .spacing(10)
        .align_y(Alignment::Center);
    let mut items: Vec<El<'a>> = vec![head.into()];
    if asking {
        items.push(keys::confirm_revoke(ctx, k, &key.id, w.revoke_text));
    }
    container(column(items).spacing(8).align_x(ctx.start())).padding([10, 0]).into()
}
