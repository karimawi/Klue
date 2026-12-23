//! The tray popup: every number at a glance. It sits by the tray icon and closes when it
//! loses focus.

use iced::{
    Alignment, Length,
    font::Weight,
    widget::{button, column, container, row, scrollable},
};
use klue_core::{BundleState, Carrier, format};

use super::{Ctx, El, hline, tile, vline};
use crate::{app::{App, Message}, assets::Icon, i18n, theme};

/// Side padding (16 px less the 1 px frame).
const SIDE: f32 = 15.0;

pub fn view(app: &App) -> El<'_> {
    let ctx = Ctx::new(app, Carrier::We, true);
    let p = ctx.p;
    let s = ctx.s;
    let data = &app.snap.data;
    let refreshing = app.snap.refreshing_all;

    // Without internet here, what's shown is from before.
    let synced = if app.snap.offline {
        let when = data.last_sync().map(|t| i18n::clock(t, ctx.clock, ctx.lang));
        super::settings::words::no_internet_showing(when.as_deref(), ctx.lang)
    } else {
        i18n::synced(data.last_sync(), ctx.now, ctx.lang)
    };
    let mut head = vec![super::logo(16.0), ctx.bold("Klue", 15.0).into(), container(ctx.muted(synced, 12.0)).width(Length::Fill).align_x(ctx.start()).into()];
    if ctx.may_refresh() {
        head.push(ctx.tool(Icon::Refresh, s.refresh_all, (!refreshing).then_some(Message::RefreshAll), refreshing));
    }
    let head = ctx.row(head).spacing(10);

    // Carriers and their numbers in the order the user put them, like the main window.
    let rows: Vec<El<'_>> = data
        .carriers()
        .into_iter()
        .flat_map(|carrier| data.accounts_for(carrier))
        .map(|account| {
            let account = ctx.app.snap.shown(account);
            let t = crate::assets::tile(account.carrier);
            let main = account.main_bundle();
            let low = account.main_alert_triggered();
            let renews = account.usage.as_ref().and_then(|u| u.renews_at).map(|r| {
                let days = (r - ctx.now).num_days().max(0);
                if ctx.rtl() { format!("يتجدد خلال {days} يوم") } else { format!("Renews in {days}d") }
            });
            // A borrowed or frozen bundle (frozen first) matters more than the renewal date. One
            // waiting for a recharge doesn't; it's only dimmed.
            let state = account.usage.as_ref().and_then(|u| {
                let b = u.bundles.iter().filter(|b| matches!(b.state, BundleState::Borrowed | BundleState::Frozen)).max_by_key(|b| b.state == BundleState::Frozen)?;
                Some(match (b.state, b.settle_by) {
                    (BundleState::Frozen, _) => s.frozen.to_string(),
                    (_, Some(by)) => i18n::settle_by_short(by, ctx.lang),
                    _ => s.borrowed.to_string(),
                })
            });
            // An internet that won't work until its landline is back matters more than either.
            let landline = account.usage.as_ref().and_then(|u| u.landline_stopped()).map(|l| klue_report::words::landline_short(l, ctx.lang).to_string());
            let state = landline.or(state);
            let frozen = main.is_some_and(|m| matches!(m.state, BundleState::Frozen | BundleState::Inactive));
            // Don't break inside the number.
            let number = account.pretty_number().replace(' ', "\u{a0}");
            let syncing = app.snap.is_refreshing(&account.id).then(|| s.syncing.to_string());
            // "Settle by 28 Nov" and the number don't fit on one line, so the number goes below.
            let joiner = if syncing.is_none() && state.is_some() { "\n" } else { " · " };
            let sub = [syncing.or(state).or(renews), Some(number)].into_iter().flatten().collect::<Vec<_>>().join(joiner);
            let text = column![ctx.semi(account.display_name(), 13.5), ctx.muted(sub, 11.5)].spacing(0).align_x(ctx.start()).width(Length::Fill);
            let right: El<'_> = match main {
                Some(m) => column![
                    ctx.num(
                        format!("{} {}", format::amount(m.remaining, m.unit), i18n::unit_name(m.unit, ctx.lang)),
                        14.0,
                        Weight::ExtraBold,
                        if frozen { p.mu } else if low { p.danger } else { p.tx },
                    ),
                    super::bundle_bar(m, 4.0, if frozen { p.dv } else if low { p.danger } else { p.ac }, p.sf, None, ctx.rtl()),
                ]
                .spacing(5)
                .align_x(ctx.end())
                .width(96)
                .into(),
                None => container(ctx.muted("—", 14.0)).width(96).align_x(ctx.end()).into(),
            };
            let content = ctx.row(vec![tile(account.carrier, 34.0, t.tray, 10.0, false), text.into(), right]).spacing(12);
            column![
                button(container(content).padding([11.0, SIDE])).padding(0).width(Length::Fill).style(theme::plain(p.sf, None, 0.0)).on_press(Message::ShowMain(Some(account.id.clone()))),
                hline(p.dvs, 1.0)
            ]
            .into()
        })
        .collect();
    let list: El<'_> = if rows.is_empty() {
        container(ctx.muted(s.tray_empty, 13.0)).padding([24.0, SIDE]).into()
    } else {
        super::smooth::smooth(scrollable(column(rows)).style(theme::scroller(p)).height(Length::Fill))
    };

    let open = ctx.primary(s.open_app, Some(Message::ShowMain(None))).width(Length::Fill);
    let settings = ctx.tool(Icon::Sliders, s.settings, Some(Message::PopupSettings), false);
    let foot = ctx.row(vec![open.into(), settings]).spacing(8).align_y(Alignment::Center);

    let panel = column![container(head).padding([12.0, SIDE]), hline(p.dv, 2.0), container(list).height(Length::Fill), hline(p.dv, 2.0), container(foot).padding([12.0, SIDE])]
        .width(Length::Fill)
        .height(Length::Fill);
    // The window is cleared to `p.bg`; the 1 px frame is four lines, because a bordered
    // window-sized quad is slow to redraw while scrolling.
    column![hline(p.dv, 1.0), row![vline(p.dv, 1.0), panel, vline(p.dv, 1.0)].height(Length::Fill), hline(p.dv, 1.0)].into()
}
