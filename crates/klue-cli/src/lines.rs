//! Listing the lines, one line in full, refreshing them, and where they come from.

use chrono::{DateTime, Utc};
use klue_core::{
    Bundle, FetchError, format,
    model::{PaymentKind, Speed},
    store::{Account, Lang},
};
use klue_report::words;
use serde_json::{Value, json};

use crate::{
    Ctx, Fail, Result,
    backend::{Backend, View},
    find::{self, Prefer},
    text::{self, Style, Table, cell, styled},
};

pub async fn list(ctx: &Ctx, all: bool) -> Result<()> {
    let view = ctx.backend.view().await?;
    let now = Utc::now();
    let shown: Vec<&Account> = view.data.carriers().into_iter().flat_map(|c| view.data.accounts.iter().filter(move |a| a.carrier == c)).filter(|a| all || !a.archived).collect();
    if ctx.json {
        ctx.json(&shown.iter().map(|a| summary(&view, a)).collect::<Vec<_>>());
        return Ok(());
    }
    if view.data.accounts.is_empty() {
        println!("No lines yet: klue-cli add adds one.");
        return Ok(());
    }
    let mut table = Table::new();
    let mut carrier = None;
    for a in &shown {
        if carrier != Some(a.carrier) {
            carrier = Some(a.carrier);
            table.row(vec![styled(text::carrier(a.carrier), Style::Bold)]);
        }
        table.row(row(&view, a, now));
    }
    table.print();
    let hidden = view.data.accounts.iter().filter(|a| a.archived).count();
    if !all && hidden > 0 {
        println!("{}", text::paint(&format!("{hidden} archived line{} not listed: klue-cli lines --all lists {}.", plural(hidden), if hidden == 1 { "it" } else { "them" }), Style::Dim));
    }
    notes(&view);
    Ok(())
}

/// A line in the list: its name, kind and number, what's left of its main bundle, its
/// renewal, and how its last refresh went.
fn row(view: &View, a: &Account, now: DateTime<Utc>) -> Vec<(String, Style)> {
    let shown = view.shown(a);
    let main = shown.main_bundle();
    let left = match main {
        Some(b) if b.total > 0.0 => cell(text::of(b)),
        Some(b) => cell(text::quantity(b.remaining, b.unit)),
        None => styled("not refreshed yet", Style::Dim),
    };
    let share = match main {
        Some(b) if shown.alert_for(b, true).is_triggered(b) => styled(text::percent(b), Style::Red),
        Some(b) => cell(text::percent(b)),
        None => cell(""),
    };
    let renews = shown.usage.as_ref().and_then(|u| u.renews_at).map(|r| format!("renews {}", text::day(r))).unwrap_or_default();
    let status = if view.refreshing.contains(&a.id) {
        styled("refreshing…", Style::Yellow)
    } else if a.archived {
        styled("archived", Style::Dim)
    } else if let Some(e) = &a.last_error {
        styled(format!("{} · {}", text::fetch_error_short(e), a.last_attempt.map(|t| text::ago(t, now)).unwrap_or_default()), Style::Red)
    } else if let Some(l) = a.usage.as_ref().and_then(|u| u.landline_stopped()) {
        styled(words::landline_brief(l, Lang::En), Style::Red)
    } else {
        styled(a.updated_at().map(|t| text::ago(t, now)).unwrap_or_default(), Style::Dim)
    };
    vec![cell(format!("  {}", a.display_name())), styled(text::line_kind(a.line), Style::Dim), cell(a.pretty_number()), left, share, styled(renews, Style::Dim), status]
}

/// What the whole list needs to say: no internet, or a server that's away.
fn notes(view: &View) {
    if view.offline {
        let whose = if view.server.is_some() { "Klue Server isn't" } else { "This computer isn't" };
        println!("{}", text::paint(&format!("{whose} connected to the internet: these are from before."), Style::Yellow));
    }
}

pub async fn show(ctx: &Ctx, name: &str) -> Result<()> {
    let view = ctx.backend.view().await?;
    let raw = find::line(&view, name, Prefer::Live)?;
    let a = view.shown(raw);
    if ctx.json {
        ctx.json(&detail(&view, raw));
        return Ok(());
    }
    let now = Utc::now();
    let clock = view.clock();
    let vat = view.data.settings.vat_included;
    println!("{}", text::paint(&format!("{} · {} {} · {}", a.display_name(), text::carrier(a.carrier), text::line_kind(a.line), a.pretty_number()), Style::Bold));
    let mut facts = Table::new().indent(2);
    let mut fact = |k: &str, v: String| facts.row(vec![styled(k, Style::Dim), cell(v)]);
    if let Some(owner) = a.owner_name.as_deref().filter(|o| a.nickname.as_deref().is_some_and(|n| !n.trim().is_empty() && n != *o)) {
        fact("Owner", owner.to_string());
    }
    if let Some(u) = &a.usage {
        let info = &u.info;
        let plan = [u.package_name.clone(), info.plan.clone().filter(|p| Some(p) != u.package_name.as_ref())].into_iter().flatten().collect::<Vec<_>>().join(" · ");
        if !plan.is_empty() {
            fact("Plan", plan);
        }
        if let Some(speed) = &info.speed {
            fact("Speed", speeds(speed));
        }
        if let Some(kind) = info.payment {
            fact("Payment", if kind == PaymentKind::Prepaid { "Prepaid" } else { "Postpaid" }.into());
        }
        if let Some(status) = &info.status {
            fact("Status", status.clone());
        }
        if let Some(balance) = u.balance_egp {
            let mut v = text::money(balance);
            if let Some(needed) = a.recharge() {
                v.push_str(" · ");
                v.push_str(&recharge(needed, vat));
            }
            fact("Balance", v);
        }
        for (i, fee) in u.fees.iter().enumerate() {
            let taxes = if vat { "" } else { " + taxes" };
            let due = words::due(fee, now, Lang::En).map(|d| format!(", {d}")).unwrap_or_default();
            fact(if i == 0 { "Also to pay" } else { "" }, format!("{}: {}{taxes}{due}", fee.name, text::money(fee.amount(a.line, vat))));
        }
        if let Some(l) = u.landline_stopped() {
            fact("Landline", words::landline(l, vat, Lang::En));
        }
        if let Some(owed) = u.owed(vat) {
            fact("Owed", format!("{}{} (the next recharge pays it first)", text::money(owed), if vat { "" } else { " + taxes" }));
        }
        if let Some(renews) = u.renews_at {
            fact("Renews", format!("{} ({})", text::when(renews, clock), text::until(renews, now)));
        }
        if let Some(until) = info.valid_until {
            fact("Valid until", text::date(until));
        }
        if let Some(since) = info.since {
            fact("Line since", text::date(since));
        }
        if let Some(c) = &u.consumption {
            if let Some(calls) = c.calls {
                let mut v = format!("{} min", format::grouped(calls.ceil(), 0));
                if let Some(own) = c.calls_onnet {
                    v.push_str(&format!(" · {} to {} numbers", format::grouped(own.ceil(), 0), text::carrier(a.carrier)));
                }
                if let Some(egp) = c.calls_egp.filter(|e| *e > 0.0) {
                    v.push_str(&format!(" · {} from the balance", text::money(egp)));
                }
                fact("Calls", v);
            }
            if let Some(sms) = c.sms.filter(|n| *n > 0.0) {
                fact("Messages", format::grouped(sms, 0));
            }
        }
        fact("Updated", format!("{} ({})", text::when(u.fetched_at, clock), text::ago(u.fetched_at, now)));
    }
    let every = raw.refresh_every(&view.data.settings);
    fact("Refreshes", format!("every {}{}", every_words(every), if raw.refresh.is_none() { " (the setting for every line)" } else { "" }));
    if view.refreshing.contains(&raw.id) {
        fact("Now", "refreshing…".into());
    }
    if let Some(e) = &raw.last_error {
        let at = raw.last_attempt.map(|t| format!(" ({})", text::ago(t, now))).unwrap_or_default();
        fact("Last refresh", format!("failed{at}: {}", text::fetch_error(e)));
    }
    if raw.archived {
        fact("Archived", "yes: it isn't refreshed; klue-cli unarchive brings it back".into());
    }
    if let Some(internet) = raw.login.as_deref().filter(|l| raw.carrier == klue_core::Carrier::We && raw.line != klue_core::LineType::Landline && *l != raw.number) {
        fact("Through", format!("the WE account of the home internet line {}", format::pretty_number(internet)));
    }
    facts.print();

    let Some(u) = &a.usage else {
        println!("\nNo bundles yet: klue-cli refresh {} reads them.", find::quoted(&a.pretty_number()));
        return Ok(());
    };
    let ordered = u.ordered(a.main_bundle.as_deref());
    if ordered.is_empty() {
        println!("\nNo bundles.");
        return Ok(());
    }
    println!("\n{}", text::paint("Bundles", Style::Bold));
    let mut table = Table::new().indent(2).right(&[0]);
    for (i, b) in ordered.iter().enumerate() {
        table.row(bundle_row(a, b, i, now));
        for p in b.parts.iter().filter(|_| b.parts.len() > 1) {
            let left = format!("{} of {} {}", format::amount(p.remaining, b.unit), format::amount_short(p.total, b.unit), text::unit(b.unit));
            table.row(vec![cell(""), styled(format!("  + {}", p.name), Style::Dim), styled(text::bundle_kind(p.kind), Style::Dim), styled(left, Style::Dim), cell(""), styled(p.expires_at.map(|e| format!("until {}", text::date(e))).unwrap_or_default(), Style::Dim)]);
        }
    }
    table.print();
    if a.usage.as_ref().is_some_and(|u| u.bundles.iter().any(|b| b.parts.len() > 1)) {
        println!("{}", text::paint("Related bundles are shown together: klue-cli settings consolidate off lists each on its own.", Style::Dim));
    }
    Ok(())
}

fn bundle_row(a: &Account, b: &Bundle, i: usize, now: DateTime<Utc>) -> Vec<(String, Style)> {
    let alert = a.alert_for(b, i == 0);
    let share = if alert.is_triggered(b) { styled(text::percent(b), Style::Red) } else { cell(text::percent(b)) };
    let mut end = b.expires_at.map(|e| format!("until {}", text::date(e))).unwrap_or_default();
    if let Some(state) = text::state(b.state) {
        end = format!("{end}  {state}").trim().to_string();
    }
    if let Some(settle) = b.settle_by.filter(|s| *s > now) {
        end.push_str(&format!(", pay by {}", text::date(settle)));
    }
    let left = if b.total > 0.0 { text::of(b) } else { text::quantity(b.remaining, b.unit) };
    let name = if i == 0 { format!("★ {}", b.name) } else { format!("  {}", b.name) };
    vec![styled(format!("{}", i + 1), Style::Dim), cell(name), styled(text::bundle_kind(b.kind), Style::Dim), cell(left), share, styled(end, Style::Dim)]
}

fn speeds(s: &Speed) -> String {
    let one = |kbps: u32| {
        let (n, mbps) = format::speed(kbps);
        format!("{n} {}", if mbps { "Mbps" } else { "Kbps" })
    };
    let mut out = match s.up_kbps {
        Some(up) => format!("{} down, {} up", one(s.down_kbps), one(up)),
        None => one(s.down_kbps),
    };
    if let Some(t) = s.throttled_kbps {
        out.push_str(&format!(" ({} once the quota runs out)", one(t)));
    }
    out
}

/// "recharge 107.93 EGP + taxes to renew", as the app says it, with a line's other payments
/// apart: "recharge 395.00 EGP + 10.00 EGP + taxes to renew".
fn recharge(needed: klue_core::Recharge, with_taxes: bool) -> String {
    if needed.amount(with_taxes) <= 0.0 {
        return "enough for the next renewal".into();
    }
    let amount = match needed.split(with_taxes) {
        (package, Some(fees)) => format!("{} + {}", text::money(package), text::money(fees)),
        (all, None) => text::money(all),
    };
    if with_taxes { format!("recharge {amount} to renew, taxes included") } else { format!("recharge {amount} + taxes to renew") }
}

pub fn every_words(e: klue_core::store::RefreshEvery) -> &'static str {
    use klue_core::store::RefreshEvery as R;
    match e {
        R::Minutes15 => "15 minutes",
        R::Hour1 => "hour",
        R::Hours3 => "3 hours",
        R::Hours6 => "6 hours",
    }
}

pub fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

pub async fn refresh(ctx: &Ctx, names: &[String]) -> Result<()> {
    let view = ctx.backend.view().await?;
    if view.stale.is_some() {
        return Err(Fail::Unreachable("Klue Server can't be reached, so it can't refresh; the Klue app can refresh here while it's away (Refresh here).".into()));
    }
    let ids: Option<Vec<String>> = if names.is_empty() {
        None
    } else {
        let mut ids = Vec::new();
        for name in names {
            let a = find::line(&view, name, Prefer::Live)?;
            if a.archived {
                return Err(Fail::usage(format!("{} is archived: klue-cli unarchive brings it back.", a.display_name())));
            }
            if !ids.contains(&a.id) {
                ids.push(a.id.clone());
            }
        }
        Some(ids)
    };
    // In the order asked, or as klue-cli lines lists them.
    let asked: Vec<&Account> = match &ids {
        Some(ids) => ids.iter().filter_map(|id| view.data.account(id)).collect(),
        None => view.data.carriers().into_iter().flat_map(|c| view.data.accounts.iter().filter(move |a| a.carrier == c && !a.archived)).collect(),
    };
    if asked.is_empty() {
        return Err(Fail::usage("There are no lines to refresh."));
    }
    let before: Vec<(String, Option<DateTime<Utc>>)> = asked.iter().map(|a| (a.id.clone(), a.last_attempt)).collect();
    crate::notice::check(ctx, &view).await?;
    if !ctx.json && text::colours() {
        eprintln!("Refreshing {}…", if asked.len() == 1 { asked[0].display_name() } else { format!("{} lines", asked.len()) });
    }
    ctx.backend.refresh(ids, &view).await?;
    let after = ctx.backend.view().await?;
    let mut out = Vec::new();
    let mut failed = 0;
    for (id, then) in &before {
        let Some(a) = after.data.account(id) else { continue };
        let outcome = if a.last_attempt == *then {
            Outcome::Skipped(skipped(&after, a))
        } else if let Some(e) = &a.last_error {
            failed += 1;
            Outcome::Failed(e.clone())
        } else {
            Outcome::Refreshed
        };
        out.push((a, outcome));
    }
    if ctx.json {
        let lines: Vec<Value> = out
            .iter()
            .map(|(a, o)| {
                let mut v = summary(&after, a);
                v["outcome"] = match o {
                    Outcome::Refreshed => json!("refreshed"),
                    Outcome::Failed(_) => json!("failed"),
                    Outcome::Skipped(why) => json!({ "skipped": why }),
                };
                v
            })
            .collect();
        ctx.json(&lines);
    } else {
        let mut table = Table::new();
        for (a, o) in &out {
            let shown = after.shown(a);
            let (mark, what) = match o {
                Outcome::Refreshed => (styled("✓", Style::Green), shown.main_bundle().map(|b| format!("{} left", text::of(b))).unwrap_or_else(|| "refreshed".into())),
                Outcome::Failed(e) => (styled("✗", Style::Red), text::fetch_error(e)),
                Outcome::Skipped(why) => (styled("–", Style::Dim), format!("not refreshed: {why}")),
            };
            table.row(vec![mark, cell(a.display_name()), styled(a.pretty_number(), Style::Dim), cell(what)]);
        }
        table.print();
        notes(&after);
    }
    // Lines skipped for want of the internet didn't refresh either.
    let missed = failed + if after.offline { out.iter().filter(|(_, o)| matches!(o, Outcome::Skipped(_))).count() } else { 0 };
    if missed > 0 { Err(Fail::Partly(format!("{missed} of {} line{} didn't refresh.", out.len(), plural(out.len())))) } else { Ok(()) }
}

enum Outcome {
    Refreshed,
    Failed(FetchError),
    /// Not tried, and why.
    Skipped(String),
}

/// Why a line wasn't tried.
fn skipped(view: &View, a: &Account) -> String {
    let now = Utc::now();
    if let Some(until) = a.blocked_until.filter(|u| *u > now) {
        return format!("the carrier is refusing sign-ins until {}", text::when(until, klue_core::store::Clock::H24));
    }
    if !a.carrier.supports_line(a.line) {
        return "Klue can't read this kind of line yet".into();
    }
    if view.offline {
        return if view.server.is_some() { "Klue Server isn't connected to the internet" } else { "this computer isn't connected to the internet" }.into();
    }
    if view.refreshing.contains(&a.id) {
        return "it's refreshing already".into();
    }
    if a.last_attempt.is_some_and(|t| now - t < chrono::Duration::seconds(30)) {
        return "it was refreshed moments ago".into();
    }
    "Klue didn't try it this time".into()
}

pub async fn status(ctx: &Ctx) -> Result<()> {
    let view = ctx.backend.view().await;
    let health = match ctx.backend.server() {
        Some(s) => Some(s.client.health().await),
        None => None,
    };
    if ctx.json {
        let mut v = json!({ "source": source(&ctx.backend), "where": ctx.backend.describe() });
        if let Ok(view) = &view {
            v["lines"] = json!(view.data.accounts.iter().filter(|a| !a.archived).count());
            v["archived"] = json!(view.data.accounts.iter().filter(|a| a.archived).count());
            v["refreshing"] = json!(view.refreshing);
            v["offline"] = json!(view.offline);
            v["sub_key"] = json!(view.access);
            v["stale"] = json!(view.stale);
        }
        if let Some(Ok(h)) = &health {
            v["server"] = json!({ "name": h.name, "version": h.version, "offline": h.offline });
        }
        ctx.json(&v);
        return view.map(|_| ());
    }
    println!("klue-cli {} works with {}.", crate::VERSION, ctx.backend.describe());
    let view = view?;
    let live = view.data.accounts.iter().filter(|a| !a.archived).count();
    let archived = view.data.accounts.len() - live;
    let failing = view.data.accounts.iter().filter(|a| !a.archived && a.last_error.is_some()).count();
    let mut facts = Table::new().indent(2);
    facts.row(vec![styled("Lines", Style::Dim), cell(format!("{live}{}{}", if archived > 0 { format!(", and {archived} archived") } else { String::new() }, if failing > 0 { format!(" ({failing} failing to refresh)") } else { String::new() }))]);
    if let Some(t) = view.data.last_sync() {
        facts.row(vec![styled("Last refresh", Style::Dim), cell(text::ago(t, Utc::now()))]);
    }
    if !view.refreshing.is_empty() {
        facts.row(vec![styled("Refreshing", Style::Dim), cell(format!("{} line{}", view.refreshing.len(), plural(view.refreshing.len())))]);
    }
    if let Some(Ok(h)) = &health {
        facts.row(vec![styled("Server", Style::Dim), cell(text::server_title(&h.name, &h.version, " · "))]);
    }
    if let Some(access) = &view.access {
        facts.row(vec![styled("Key", Style::Dim), cell(format!("sub key \"{}\": some lines{}", access.name, if access.refresh { ", may refresh them" } else { ", can't refresh them" }))]);
    }
    facts.print();
    notes(&view);
    Ok(())
}

fn source(b: &Backend) -> &'static str {
    match b {
        Backend::Here { engine, .. } if engine.demo => "demo",
        Backend::Here { .. } => "here",
        Backend::App { .. } => "app",
        Backend::Server(_) => "server",
    }
}

/// A line for `--json` lists: who it is, its main bundle and how its refreshes go.
pub fn summary(view: &View, a: &Account) -> Value {
    let shown = view.shown(a);
    let main = shown.main_bundle();
    json!({
        "id": a.id,
        "name": a.display_name(),
        "nickname": a.nickname,
        "carrier": a.carrier,
        "line": a.line,
        "number": a.number,
        "archived": a.archived,
        "refreshing": view.refreshing.contains(&a.id),
        "updated_at": a.updated_at(),
        "last_attempt": a.last_attempt,
        "error": a.last_error,
        "refresh_every": a.refresh_every(&view.data.settings),
        "renews_at": shown.usage.as_ref().and_then(|u| u.renews_at),
        "balance_egp": shown.usage.as_ref().and_then(|u| u.balance_egp),
        "main": main.map(bundle_json),
        "main_alert": shown.main_alert_triggered(),
    })
}

pub fn bundle_json(b: &Bundle) -> Value {
    let mut v = serde_json::to_value(b).unwrap_or_default();
    v["used"] = json!(b.used());
    v["remaining_pct"] = json!(b.remaining_pct());
    v
}

/// A line in full for `show --json`: as it's shown, without its history.
fn detail(view: &View, raw: &Account) -> Value {
    let a = view.shown(raw);
    let mut v = serde_json::to_value(a).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        o.remove("history");
        o.remove("stats");
        o.remove("fired");
        o.insert("name".into(), json!(a.display_name()));
        o.insert("refreshing".into(), json!(view.refreshing.contains(&a.id)));
        o.insert("refresh_every".into(), json!(a.refresh_every(&view.data.settings)));
        if let Some(u) = &a.usage {
            o.insert("bundles".into(), json!(u.ordered(a.main_bundle.as_deref()).into_iter().map(bundle_json).collect::<Vec<_>>()));
            o.insert("recharge_needed_egp".into(), json!(a.recharge().map(|r| r.balance)));
            o.insert("recharge_with_taxes_egp".into(), json!(a.recharge().map(|r| r.pay)));
        }
    }
    v
}
