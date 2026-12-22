//! Changes to lines, their alerts, the Home groups and the settings: the same changes the
//! app's windows make.

use clap::{Args, Subcommand, ValueEnum};
use klue_core::{
    Bundle, Unit, format,
    store::{AlertDefaults, BundleAlert, Card, Clock, Lang, LeadUnit, RefreshEvery, RenewalReminder, Theme, Threshold, ThresholdMode},
};
use klue_engine::Op;
use serde_json::json;

use crate::{
    Ctx, Fail, Result, Switch, ask,
    backend::{Backend, Via, View},
    find::{self, Prefer},
    lines::every_words,
    text::{self, Style, Table, cell, styled},
};

/// At most this many alerts a bundle, as in the app.
const MAX_THRESHOLDS: usize = 5;

pub async fn rename(ctx: &Ctx, line: &str, name: &str) -> Result<()> {
    let view = ctx.backend.view().await?;
    let a = find::line(&view, line, Prefer::Live)?;
    ctx.backend.ops(&view, vec![Op::Rename { id: a.id.clone(), nickname: name.to_string() }]).await?;
    let name = name.trim();
    ctx.done(json!({ "id": a.id, "nickname": (!name.is_empty()).then_some(name) }), &if name.is_empty() { format!("{} has no nickname now.", a.pretty_number()) } else { format!("{} is \"{name}\" now.", a.pretty_number()) });
    Ok(())
}

pub async fn archive(ctx: &Ctx, line: &str, archived: bool) -> Result<()> {
    let view = ctx.backend.view().await?;
    let a = find::line(&view, line, if archived { Prefer::Live } else { Prefer::Archived })?;
    if a.archived == archived {
        ctx.done(json!({ "id": a.id, "archived": archived }), &format!("{} {}.", a.display_name(), if archived { "is archived already" } else { "isn't archived" }));
        return Ok(());
    }
    ctx.backend.ops(&view, vec![Op::SetArchived { id: a.id.clone(), archived }]).await?;
    let said = if archived { format!("Archived {}: it keeps its password, and isn't refreshed or listed until klue-cli unarchive brings it back.", a.display_name()) } else { format!("{} is back, and refreshes again.", a.display_name()) };
    ctx.done(json!({ "id": a.id, "archived": archived }), &said);
    Ok(())
}

pub async fn remove(ctx: &Ctx, line: &str, yes: bool) -> Result<()> {
    let view = ctx.backend.view().await?;
    let a = find::line(&view, line, Prefer::Live)?;
    if !yes && !ask::confirm(&format!("Remove {} ({}), with its password and history? This can't be undone.", a.display_name(), a.pretty_number()), ask::ADD_YES)? {
        return Err(Fail::other("Nothing was removed."));
    }
    ctx.backend.ops(&view, vec![Op::RemoveAccount { id: a.id.clone() }]).await?;
    ctx.done(json!({ "id": a.id, "removed": true }), &format!("Removed {}.", a.display_name()));
    Ok(())
}


pub async fn main_bundle(ctx: &Ctx, line: &str, bundle: Option<&str>) -> Result<()> {
    let view = ctx.backend.view().await?;
    let raw = find::line(&view, line, Prefer::Live)?;
    let a = view.shown(raw);
    let Some(name) = bundle else {
        let usage = a.usage.as_ref().ok_or_else(|| Fail::usage(format!("{} has no bundles yet: refresh it first.", a.display_name())))?;
        let ordered = usage.ordered(a.main_bundle.as_deref());
        if ctx.json {
            ctx.json(&json!({ "id": a.id, "main": ordered.first().map(|b| &b.key), "picked": a.main_bundle, "bundles": ordered.iter().map(|b| json!({ "key": b.key, "name": b.name })).collect::<Vec<_>>() }));
            return Ok(());
        }
        let mut table = Table::new().right(&[0]);
        for (i, b) in ordered.iter().enumerate() {
            table.row(vec![styled(format!("{}", i + 1), Style::Dim), cell(if i == 0 { format!("★ {}", b.name) } else { format!("  {}", b.name) }), styled(text::of(b), Style::Dim)]);
        }
        table.print();
        println!("{}", text::paint(&format!("★ is the main bundle{}. klue-cli main {} N picks another; \"default\" goes back to Klue's pick.", if a.main_bundle.is_some() { ", picked by hand" } else { ", Klue's pick" }, find::quoted(&a.pretty_number())), Style::Dim));
        return Ok(());
    };
    let (key, said) = if matches!(name.trim().to_lowercase().as_str(), "default" | "auto" | "none") {
        (None, format!("{}'s main bundle is Klue's pick again: the largest with something left.", a.display_name()))
    } else {
        let b = find::bundle(a, name)?;
        (Some(b.key.clone()), format!("{} is {}'s main bundle now.", b.name, a.display_name()))
    };
    ctx.backend.ops(&view, vec![Op::SetMainBundle { id: raw.id.clone(), bundle: key.clone() }]).await?;
    ctx.done(json!({ "id": raw.id, "main_bundle": key }), &said);
    Ok(())
}

pub async fn every(ctx: &Ctx, line: &str, interval: Option<&str>) -> Result<()> {
    let view = ctx.backend.view().await?;
    let a = find::line(&view, line, Prefer::Live)?;
    let Some(interval) = interval else {
        let every = a.refresh_every(&view.data.settings);
        ctx.done(json!({ "id": a.id, "every": every, "own": a.refresh.is_some() }), &format!("{} refreshes every {}{}.", a.display_name(), every_words(every), if a.refresh.is_none() { ", the setting for every line" } else { "" }));
        return Ok(());
    };
    let every = match interval.trim().to_lowercase().as_str() {
        "default" | "all" | "auto" => None,
        other => Some(refresh_every(other)?),
    };
    ctx.backend.ops(&view, vec![Op::SetRefresh { id: a.id.clone(), every }]).await?;
    let said = match every {
        Some(e) => format!("{} refreshes every {} now.", a.display_name(), every_words(e)),
        None => format!("{} refreshes as often as every line does now: every {}.", a.display_name(), every_words(view.data.settings.refresh)),
    };
    ctx.done(json!({ "id": a.id, "every": every }), &said);
    Ok(())
}

fn refresh_every(text: &str) -> Result<RefreshEvery> {
    Ok(match text.trim().to_lowercase().replace(' ', "").as_str() {
        "15m" | "15min" | "15" | "15minutes" => RefreshEvery::Minutes15,
        "1h" | "60m" | "1hour" | "hour" | "hourly" => RefreshEvery::Hour1,
        "3h" | "3hours" => RefreshEvery::Hours3,
        "6h" | "6hours" => RefreshEvery::Hours6,
        other => return Err(Fail::usage(format!("\"{other}\" isn't one of 15m, 1h, 3h or 6h."))),
    })
}

#[derive(Args, Debug)]
pub struct MoveArgs {
    /// A line, or a carrier with --carrier.
    pub what: String,
    /// The line (or carrier) whose place it takes; the ones between shift over.
    pub onto: String,
    /// Move carriers rather than lines.
    #[arg(long)]
    pub carrier: bool,
}

pub async fn move_(ctx: &Ctx, args: &MoveArgs) -> Result<()> {
    let view = ctx.backend.view().await?;
    if args.carrier {
        let carrier = |name: &str| find::carrier(name).ok_or_else(|| Fail::usage(format!("\"{name}\" isn't a carrier: we, vodafone, orange or etisalat.")));
        let (c, onto) = (carrier(&args.what)?, carrier(&args.onto)?);
        ctx.backend.ops(&view, vec![Op::MoveCarrier { carrier: c, onto }]).await?;
        ctx.done(json!({ "carrier": c, "onto": onto }), &format!("{} is where {} was.", text::carrier(c), text::carrier(onto)));
        return Ok(());
    }
    let a = find::line(&view, &args.what, Prefer::Live)?;
    let onto = find::line(&view, &args.onto, Prefer::Live)?;
    if a.carrier != onto.carrier {
        return Err(Fail::usage(format!("Lines move among their carrier's: {} is {}'s and {} is {}'s. Carriers move with --carrier.", a.display_name(), text::carrier(a.carrier), onto.display_name(), text::carrier(onto.carrier))));
    }
    ctx.backend.ops(&view, vec![Op::MoveAccount { id: a.id.clone(), onto: onto.id.clone() }]).await?;
    ctx.done(json!({ "id": a.id, "onto": onto.id }), &format!("{} is where {} was.", a.display_name(), onto.display_name()));
    Ok(())
}

#[derive(Args, Debug)]
pub struct AlertsArgs {
    pub line: String,
    /// A bundle to change: its number in klue-cli show, its name or "main". Without one, the
    /// change is to every bundle.
    pub bundle: Option<String>,
    /// The bundle's low-quota alerts on or off.
    #[arg(value_enum)]
    pub switch: Option<Switch>,
    /// Alert when it's down to this: an amount in the bundle's unit (5, 500MB) or a share of
    /// it for data (10%). Several, comma-separated, alert at each.
    #[arg(long, value_delimiter = ',', value_name = "LEVEL")]
    pub at: Vec<String>,
    /// The renewal reminder: how long before it renews (2d, 12h), or off.
    #[arg(long, value_name = "LEAD")]
    pub reminder: Option<String>,
    /// A reminder on the day it renews, too.
    #[arg(long, value_name = "on|off")]
    pub renewal_day: Option<Switch>,
    /// Back to the alert settings for every line.
    #[arg(long, conflicts_with_all = ["switch", "at", "reminder", "renewal_day"])]
    pub reset: bool,
}

pub async fn alerts(ctx: &Ctx, args: &AlertsArgs) -> Result<()> {
    let view = ctx.backend.view().await?;
    let raw = find::line(&view, &args.line, Prefer::Live)?;
    // The alerts follow the bundles as they're shown, related ones together.
    let a = view.shown(raw);
    // "alerts home off": every bundle.
    let (bundle, switch) = match (&args.bundle, args.switch) {
        (Some(b), None) => match Switch::from_str(b, true) {
            Ok(s) => (None, Some(s)),
            Err(_) => (Some(b.as_str()), None),
        },
        (b, s) => (b.as_deref(), s),
    };
    let changing = switch.is_some() || !args.at.is_empty() || args.reminder.is_some() || args.renewal_day.is_some() || args.reset;
    if !changing {
        if bundle.is_some() {
            return Err(Fail::usage("Say what to change: on, off, --at, --reminder or --renewal-day."));
        }
        return show_alerts(ctx, &view, a);
    }
    let mut draft = a.alerts.clone();
    let main = a.main_bundle().map(|b| b.key.clone());
    let bundles: Vec<&Bundle> = a.usage.as_ref().map(|u| u.ordered(a.main_bundle.as_deref())).unwrap_or_default();
    for b in &bundles {
        draft.bundles.entry(b.key.clone()).or_insert_with(|| BundleAlert::default_for(b, main.as_deref() == Some(b.key.as_str())));
    }
    if args.reset {
        let mut copy = a.clone();
        copy.reset_alerts(&view.data.settings.alerts);
        draft = copy.alerts;
    }
    let targets: Vec<&Bundle> = match bundle {
        Some(name) => vec![find::bundle(a, name)?],
        None => bundles.clone(),
    };
    if (switch.is_some() || !args.at.is_empty()) && targets.is_empty() {
        return Err(Fail::usage(format!("{} has no bundles yet: refresh it first.", a.display_name())));
    }
    if !args.at.is_empty() && bundle.is_none() && targets.len() > 1 {
        return Err(Fail::usage("Name the bundle the levels are for: bundles count in different units."));
    }
    for b in &targets {
        let alert = draft.bundles.get_mut(&b.key).expect("every bundle has a draft");
        if let Some(s) = switch {
            alert.enabled = s.on();
        }
        if !args.at.is_empty() {
            if args.at.len() > MAX_THRESHOLDS {
                return Err(Fail::usage(format!("A bundle alerts at {MAX_THRESHOLDS} levels at most.")));
            }
            let levels = args.at.iter().map(|t| level(t, b)).collect::<Result<Vec<Threshold>>>()?;
            alert.value = levels[0].value;
            alert.mode = levels[0].mode;
            alert.more = levels[1..].to_vec();
            alert.enabled = switch.is_none_or(Switch::on);
        }
    }
    let only_reminder = switch.is_none() && args.at.is_empty() && !args.reset && args.renewal_day.is_none();
    if let Some(lead) = &args.reminder {
        match lead.trim().to_lowercase().as_str() {
            "off" | "no" | "none" => draft.renewal.enabled = false,
            "on" | "yes" => draft.renewal.enabled = true,
            other => {
                draft.renewal = reminder(other)?;
            }
        }
    }
    if let Some(day) = args.renewal_day {
        draft.renewal_day = day.on();
    }
    // Turning the reminder on or off alone doesn't re-arm the alerts that went off.
    let op = if only_reminder && draft.renewal.value == a.alerts.renewal.value && draft.renewal.unit == a.alerts.renewal.unit {
        Op::SetReminder { id: raw.id.clone(), on: draft.renewal.enabled }
    } else {
        Op::SetAlerts { id: raw.id.clone(), alerts: draft.clone() }
    };
    ctx.backend.ops(&view, vec![op]).await?;
    if ctx.json {
        ctx.json(&json!({ "ok": true, "id": raw.id, "alerts": draft }));
        return Ok(());
    }
    let mut shown = a.clone();
    shown.alerts = draft;
    show_alerts_text(&shown);
    Ok(())
}

fn show_alerts(ctx: &Ctx, view: &View, a: &klue_core::store::Account) -> Result<()> {
    if ctx.json {
        let bundles: Vec<serde_json::Value> = a
            .usage
            .as_ref()
            .map(|u| u.ordered(a.main_bundle.as_deref()))
            .unwrap_or_default()
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let alert = a.alert_for(b, i == 0);
                json!({ "key": b.key, "name": b.name, "unit": b.unit, "alert": alert, "triggered": alert.is_triggered(b) })
            })
            .collect();
        ctx.json(&json!({ "id": a.id, "bundles": bundles, "renewal": a.alerts.renewal, "renewal_day": a.alerts.renewal_day }));
        return Ok(());
    }
    let _ = view;
    show_alerts_text(a);
    Ok(())
}

fn show_alerts_text(a: &klue_core::store::Account) {
    println!("{}", text::paint(&format!("{} · alerts", a.display_name()), Style::Bold));
    let bundles = a.usage.as_ref().map(|u| u.ordered(a.main_bundle.as_deref())).unwrap_or_default();
    if bundles.is_empty() {
        println!("No bundles yet: refresh it first.");
    }
    let mut table = Table::new().indent(2).right(&[0]);
    for (i, b) in bundles.iter().enumerate() {
        let alert = a.alert_for(b, i == 0);
        let levels: Vec<String> = alert.thresholds().iter().map(|t| threshold(t, b.unit)).collect();
        let state = if !alert.enabled {
            styled("off", Style::Dim)
        } else if alert.is_triggered(b) {
            styled("on, gone off", Style::Red)
        } else {
            styled("on", Style::Green)
        };
        table.row(vec![styled(format!("{}", i + 1), Style::Dim), cell(if i == 0 { format!("★ {}", b.name) } else { format!("  {}", b.name) }), state, cell(format!("at {}", levels.join(", "))), styled(format!("{} left", text::of(b)), Style::Dim)]);
    }
    table.print();
    let r = &a.alerts.renewal;
    let mut reminder = if r.enabled { format!("{} before it renews", lead(r)) } else { "off".to_string() };
    if a.alerts.renewal_day {
        reminder.push_str(", and on the day");
    }
    println!("  Renewal reminder: {reminder}");
}

/// "5 GB", "10%".
fn threshold(t: &Threshold, unit: Unit) -> String {
    match t.mode {
        ThresholdMode::Percent => format!("{}%", format::amount_short(t.value, Unit::Gb)),
        ThresholdMode::Amount => format!("{} {}", format::amount_short(t.value, unit), text::unit(unit)),
    }
}

fn lead(r: &RenewalReminder) -> String {
    match (r.unit, r.value) {
        (LeadUnit::Days, 1) => "1 day".into(),
        (LeadUnit::Days, n) => format!("{n} days"),
        (LeadUnit::Hours, 1) => "1 hour".into(),
        (LeadUnit::Hours, n) => format!("{n} hours"),
    }
}

/// "2d", "12h" as a reminder that's on.
fn reminder(text: &str) -> Result<RenewalReminder> {
    let t = text.trim().to_lowercase().replace(' ', "");
    let split = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
    let (n, unit) = t.split_at(split);
    let value: u32 = n.parse().map_err(|_| Fail::usage(format!("\"{text}\" isn't a lead time like 2d or 12h.")))?;
    let unit = match unit {
        "d" | "day" | "days" | "" => LeadUnit::Days,
        "h" | "hour" | "hours" => LeadUnit::Hours,
        _ => return Err(Fail::usage(format!("\"{text}\" isn't a lead time like 2d or 12h."))),
    };
    if value == 0 || (unit == LeadUnit::Days && value > 30) || (unit == LeadUnit::Hours && value > 72) {
        return Err(Fail::usage("A reminder comes 1 to 30 days, or 1 to 72 hours, before."));
    }
    Ok(RenewalReminder { enabled: true, value, unit })
}

/// An alert level for bundle `b`: an amount in its unit, or a share of a data bundle.
fn level(text: &str, b: &Bundle) -> Result<Threshold> {
    let t = text.trim().to_lowercase().replace(' ', "");
    let data = matches!(b.unit, Unit::Gb | Unit::Mb);
    let bad = || Fail::usage(format!("\"{text}\" isn't a level: an amount like 5 or 500MB{}.", if data { ", or a share like 10%" } else { "" }));
    if let Some(p) = t.strip_suffix('%') {
        if !data {
            return Err(Fail::usage(format!("{} counts in {}: its alerts are amounts, not shares.", b.name, text::unit(b.unit))));
        }
        let value: f64 = p.parse().map_err(|_| bad())?;
        if !(0.0..100.0).contains(&value) {
            return Err(Fail::usage("A share is from 0 to 100%."));
        }
        return Ok(Threshold { value, mode: ThresholdMode::Percent });
    }
    let split = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
    let (n, suffix) = t.split_at(split);
    let value: f64 = n.parse().map_err(|_| bad())?;
    let value = match (suffix, b.unit) {
        ("", _) => value,
        ("gb" | "g", Unit::Gb) | ("mb" | "m", Unit::Mb) => value,
        ("mb" | "m", Unit::Gb) => value / 1024.0,
        ("gb" | "g", Unit::Mb) => value * 1024.0,
        ("min" | "mins" | "minutes" | "m", Unit::Minutes) => value,
        ("sms" | "messages", Unit::Sms) | ("flex" | "flexes", Unit::Flex) | ("units" | "unit", Unit::Units) | ("egp" | "le", Unit::Egp) => value,
        _ => return Err(Fail::usage(format!("{} counts in {}.", b.name, text::unit(b.unit)))),
    };
    if value < 0.0 {
        return Err(bad());
    }
    Ok(Threshold { value, mode: ThresholdMode::Amount })
}

#[derive(Subcommand, Debug)]
pub enum GroupsCommand {
    /// List the groups and their cards (the default).
    List,
    /// Add a group.
    Add { name: Option<String> },
    /// Rename a group; "" gives it back its default name.
    Rename { group: String, name: String },
    /// Remove a group. Its lines stay.
    Remove { group: String },
    /// Put a group where another is.
    Move { group: String, onto: String },
    /// Put a line's card on a group: its main bundle, or the bundle named.
    Pin {
        group: String,
        line: String,
        #[arg(long)]
        bundle: Option<String>,
    },
    /// Take a line's card off a group.
    Unpin {
        group: String,
        line: String,
        #[arg(long)]
        bundle: Option<String>,
    },
    /// Put a card where another is on its group.
    MoveCard {
        group: String,
        line: String,
        onto: String,
        #[arg(long)]
        bundle: Option<String>,
        #[arg(long)]
        onto_bundle: Option<String>,
    },
}

pub async fn groups(ctx: &Ctx, command: Option<&GroupsCommand>) -> Result<()> {
    let view = ctx.backend.view().await?;
    let groups = view.data.groups();
    let card = |line: &str, bundle: Option<&String>| -> Result<Card> {
        let a = find::line(&view, line, Prefer::Live)?;
        Ok(match bundle {
            Some(b) => Card::bundle(&a.id, find::bundle(view.shown(a), b)?),
            None => Card::main(&a.id),
        })
    };
    let (op, said) = match command.unwrap_or(&GroupsCommand::List) {
        GroupsCommand::List => return list_groups(ctx, &view),
        GroupsCommand::Add { name } => {
            let id = uuid::Uuid::new_v4().simple().to_string();
            (Op::AddGroup { id: id.clone(), name: name.clone() }, format!("Added the group {}.", name.clone().unwrap_or_else(|| text::group_name(&klue_core::store::Group { id, name: None, cards: vec![] }, groups.len()))))
        }
        GroupsCommand::Rename { group, name } => {
            let g = find::group(&groups, group)?;
            (Op::RenameGroup { id: g.id.clone(), name: name.clone() }, if name.trim().is_empty() { "The group has its default name again.".into() } else { format!("The group is \"{}\" now.", name.trim()) })
        }
        GroupsCommand::Remove { group } => {
            let g = find::group(&groups, group)?;
            if groups.len() == 1 {
                return Err(Fail::usage("That's the only group: Home always has one."));
            }
            let i = groups.iter().position(|x| x.id == g.id).unwrap_or(0);
            (Op::RemoveGroup { id: g.id.clone() }, format!("Removed the group {}.", text::group_name(g, i)))
        }
        GroupsCommand::Move { group, onto } => {
            let (g, o) = (find::group(&groups, group)?, find::group(&groups, onto)?);
            (Op::MoveGroup { id: g.id.clone(), onto: o.id.clone() }, "Moved.".into())
        }
        GroupsCommand::Pin { group, line, bundle } => {
            let g = find::group(&groups, group)?;
            let c = card(line, bundle.as_ref())?;
            if g.has(&c) {
                return Err(Fail::usage("That card is on the group already."));
            }
            (Op::SetCard { group: g.id.clone(), card: c, on: true }, "Pinned.".into())
        }
        GroupsCommand::Unpin { group, line, bundle } => {
            let g = find::group(&groups, group)?;
            let c = card(line, bundle.as_ref())?;
            if !g.has(&c) {
                return Err(Fail::usage("That card isn't on the group."));
            }
            (Op::SetCard { group: g.id.clone(), card: c, on: false }, "Unpinned.".into())
        }
        GroupsCommand::MoveCard { group, line, onto, bundle, onto_bundle } => {
            let g = find::group(&groups, group)?;
            let (c, o) = (card(line, bundle.as_ref())?, card(onto, onto_bundle.as_ref())?);
            if !g.has(&c) || !g.has(&o) {
                return Err(Fail::usage("Both cards have to be on the group."));
            }
            (Op::MoveCard { group: g.id.clone(), card: c, onto: o }, "Moved.".into())
        }
    };
    ctx.backend.ops(&view, vec![op]).await?;
    ctx.done(json!({}), &said);
    Ok(())
}

fn list_groups(ctx: &Ctx, view: &View) -> Result<()> {
    let groups = view.data.groups();
    if ctx.json {
        let out: Vec<serde_json::Value> = groups
            .iter()
            .enumerate()
            .map(|(i, g)| json!({ "id": g.id, "name": text::group_name(g, i), "cards": g.cards.iter().map(|c| json!({ "line": c.line, "bundle": c.bundle })).collect::<Vec<_>>() }))
            .collect();
        ctx.json(&out);
        return Ok(());
    }
    for (i, g) in groups.iter().enumerate() {
        println!("{} {}", text::paint(&format!("{}", i + 1), Style::Dim), text::paint(&text::group_name(g, i), Style::Bold));
        let cards = view.data.group_cards(&g.id);
        if cards.is_empty() {
            println!("  {}", text::paint("no cards: klue-cli groups pin adds one", Style::Dim));
        }
        let mut table = Table::new().indent(2);
        for (c, a) in cards {
            let shown = view.shown(a);
            let bundle = match &c.bundle {
                Some(key) => shown.usage.as_ref().and_then(|u| u.bundle(key)),
                None => shown.main_bundle(),
            };
            let name = bundle.map(|b| b.name.clone()).or_else(|| c.name.clone()).unwrap_or_else(|| "main bundle".into());
            table.row(vec![cell(a.display_name()), styled(name, Style::Dim), cell(bundle.map(text::of).unwrap_or_default())]);
        }
        table.print();
    }
    Ok(())
}

#[derive(Subcommand, Debug)]
pub enum SettingsCommand {
    /// How often lines refresh, unless they have their own interval: 15m, 1h, 3h or 6h.
    Refresh { every: String },
    /// Recharge amounts with taxes (what's paid at the counter), or the carriers' prices without them.
    #[command(visible_alias = "taxes")]
    Vat { switch: Switch },
    /// Related bundles as one (add-ons, rollovers and gifts with what they add to), or each on its own.
    Consolidate { switch: Switch },
    /// Light, dark, or in the carrier's colours, light or dark: the Klue app's on this computer.
    Theme { theme: ThemeArg },
    /// English or Arabic: the Klue app's on this computer.
    Language { lang: LangArg },
    /// 24-hour or 12-hour times: the Klue app's on this computer.
    Clock { clock: ClockArg },
    /// The alerts new lines start with; --apply gives them to every line.
    Alerts(AlertDefaultsArgs),
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ThemeArg {
    Light,
    Dark,
    /// The selected carrier's colours.
    Match,
    /// The selected carrier's colours, on dark backgrounds.
    MatchDark,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum LangArg {
    #[value(alias = "english")]
    En,
    #[value(alias = "arabic")]
    Ar,
}

impl LangArg {
    pub fn lang(self) -> Lang {
        match self {
            LangArg::En => Lang::En,
            LangArg::Ar => Lang::Ar,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ClockArg {
    #[value(name = "24h", alias = "24")]
    H24,
    #[value(name = "12h", alias = "12")]
    H12,
}

impl ClockArg {
    pub fn clock(self) -> Clock {
        match self {
            ClockArg::H24 => Clock::H24,
            ClockArg::H12 => Clock::H12,
        }
    }
}

#[derive(Args, Debug)]
pub struct AlertDefaultsArgs {
    /// Low-quota alerts on each line's main bundle.
    #[arg(long, value_name = "on|off")]
    pub main: Option<Switch>,
    /// Low-quota alerts on the other bundles.
    #[arg(long, value_name = "on|off")]
    pub others: Option<Switch>,
    /// When a bundle is down to these shares: 10%, or 20%,10% for two alerts.
    #[arg(long, value_delimiter = ',', value_name = "SHARE")]
    pub at: Vec<String>,
    /// The renewal reminder: how long before (2d, 12h), or off.
    #[arg(long, value_name = "LEAD")]
    pub reminder: Option<String>,
    /// A reminder on the day a line renews, too.
    #[arg(long, value_name = "on|off")]
    pub renewal_day: Option<Switch>,
    /// Give every line these alerts now; alerts that went off can go off again.
    #[arg(long)]
    pub apply: bool,
}

pub async fn settings(ctx: &Ctx, change: Option<&SettingsCommand>) -> Result<()> {
    let view = ctx.backend.view().await?;
    let Some(change) = change else { return show_settings(ctx, &view) };
    let s = &view.data.settings;
    match change {
        SettingsCommand::Refresh { every } => {
            let every = refresh_every(every)?;
            ctx.backend.ops(&view, vec![Op::SetRefreshAll { every }]).await?;
            ctx.done(json!({ "refresh": every }), &format!("Lines without their own interval refresh every {} now.", every_words(every)));
        }
        SettingsCommand::Vat { switch } => {
            ctx.backend.ops(&view, vec![Op::SetVat { included: switch.on() }]).await?;
            ctx.done(json!({ "vat_included": switch.on() }), if switch.on() { "Recharge amounts include taxes now: what's paid at the counter." } else { "Recharge amounts are the carriers' prices now, without taxes." });
        }
        SettingsCommand::Consolidate { switch } => {
            ctx.backend.ops(&view, vec![Op::SetConsolidate { on: switch.on() }]).await?;
            ctx.done(json!({ "consolidate": switch.on() }), if switch.on() { "Related bundles show as one now." } else { "Each bundle shows on its own now." });
        }
        SettingsCommand::Theme { theme } => {
            let theme = match theme {
                ThemeArg::Light => Theme::Light,
                ThemeArg::Dark => Theme::Dark,
                ThemeArg::Match => Theme::Match,
                ThemeArg::MatchDark => Theme::MatchDark,
            };
            ctx.backend.personal(Some(theme), None, None).await?;
            ctx.done(json!({ "theme": theme }), "Done.");
        }
        SettingsCommand::Language { lang } => {
            let lang = lang.lang();
            ctx.backend.personal(None, Some(lang), None).await?;
            ctx.done(json!({ "lang": lang }), "Done. klue-cli itself stays in English.");
        }
        SettingsCommand::Clock { clock } => {
            let clock = clock.clock();
            ctx.backend.personal(None, None, Some(clock)).await?;
            ctx.done(json!({ "clock": clock }), "Done.");
        }
        SettingsCommand::Alerts(args) => {
            let mut alerts: AlertDefaults = s.alerts.clone();
            if let Some(m) = args.main {
                alerts.main_quota = m.on();
            }
            if let Some(o) = args.others {
                alerts.other_bundles = o.on();
            }
            if !args.at.is_empty() {
                if args.at.len() > MAX_THRESHOLDS {
                    return Err(Fail::usage(format!("At most {MAX_THRESHOLDS} levels.")));
                }
                let shares = args
                    .at
                    .iter()
                    .map(|t| t.trim().trim_end_matches('%').trim().parse::<f64>().ok().filter(|v| (0.0..100.0).contains(v)).ok_or_else(|| Fail::usage(format!("\"{t}\" isn't a share from 0 to 100%."))))
                    .collect::<Result<Vec<f64>>>()?;
                alerts.percent = Some(shares[0]);
                alerts.more = shares[1..].to_vec();
            }
            if let Some(lead) = &args.reminder {
                match lead.trim().to_lowercase().as_str() {
                    "off" | "no" | "none" => alerts.renewal.enabled = false,
                    "on" | "yes" => alerts.renewal.enabled = true,
                    other => alerts.renewal = reminder(other)?,
                }
            }
            if let Some(d) = args.renewal_day {
                alerts.renewal_day = d.on();
            }
            let mut ops = Vec::new();
            if alerts != s.alerts {
                ops.push(Op::SetAlertDefaults { alerts: alerts.clone() });
            }
            if args.apply {
                ops.push(Op::ApplyAlertDefaults);
            }
            if ops.is_empty() {
                return Err(Fail::usage("Nothing to change: see klue-cli settings alerts --help."));
            }
            ctx.backend.ops(&view, ops).await?;
            ctx.done(json!({ "alerts": alerts, "applied": args.apply }), &format!("{}{}", alert_defaults(&alerts), if args.apply { "\nEvery line has these alerts now." } else { "\nNew lines start with these; --apply gives them to every line." }));
        }
    }
    Ok(())
}

fn alert_defaults(a: &AlertDefaults) -> String {
    let at = std::iter::once(a.percent_or_default()).chain(a.more.iter().copied()).map(|p| format!("{}%", format::amount_short(p, Unit::Gb))).collect::<Vec<_>>().join(", ");
    let r = &a.renewal;
    let mut reminder = if r.enabled { format!("{} before it renews", lead(r)) } else { "off".into() };
    if a.renewal_day {
        reminder.push_str(", and on the day");
    }
    format!(
        "Main bundle: {} · other bundles: {} · at {at} left\nRenewal reminder: {reminder}",
        if a.main_quota { "alerts" } else { "no alerts" },
        if a.other_bundles { "alerts" } else { "no alerts" }
    )
}

fn show_settings(ctx: &Ctx, view: &View) -> Result<()> {
    let s = &view.data.settings;
    let personal = match &ctx.backend {
        Backend::Server(server) => server.via == Via::App,
        _ => true,
    };
    if ctx.json {
        ctx.json(&json!({
            "refresh": s.refresh,
            "vat_included": s.vat_included,
            "consolidate": s.consolidate,
            "carrier_order": view.data.carriers(),
            "alerts": s.alerts,
            "personal": personal.then(|| json!({ "theme": s.theme(), "lang": s.lang, "clock": s.clock })),
        }));
        return Ok(());
    }
    println!("{}", text::paint(if view.server.is_some() { "Every line, on Klue Server" } else { "Every line" }, Style::Bold));
    let mut table = Table::new().indent(2);
    table.row(vec![styled("Refresh", Style::Dim), cell(format!("every {}", every_words(s.refresh)))]);
    table.row(vec![styled("Recharge amounts", Style::Dim), cell(if s.vat_included { "with taxes" } else { "without taxes, as the carriers price them" })]);
    table.row(vec![styled("Related bundles", Style::Dim), cell(if s.consolidate { "shown as one" } else { "each on its own" })]);
    table.row(vec![styled("Carriers", Style::Dim), cell(view.data.carriers().into_iter().map(text::carrier).collect::<Vec<_>>().join(", "))]);
    table.print();
    for line in alert_defaults(&s.alerts).lines() {
        println!("  {line}");
    }
    if personal {
        println!("{}", text::paint("The Klue app on this computer", Style::Bold));
        let mut table = Table::new().indent(2);
        table.row(vec![styled("Theme", Style::Dim), cell(match s.theme() {
            Theme::Light => "light",
            Theme::Dark => "dark",
            Theme::Match => "the carrier's colours",
            Theme::MatchDark => "the carrier's colours, dark",
        })]);
        table.row(vec![styled("Language", Style::Dim), cell(if s.lang == Lang::Ar { "Arabic" } else { "English" })]);
        table.row(vec![styled("Clock", Style::Dim), cell(if s.clock == Clock::H12 { "12-hour" } else { "24-hour" })]);
        table.print();
    }
    if view.access.is_some() {
        println!("{}", text::paint("This sub key can't change the server's settings; taxes and related bundles change on this computer only.", Style::Dim));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use klue_core::BundleKind;

    use super::*;

    fn bundle(unit: Unit) -> Bundle {
        Bundle { key: "k".into(), kind: BundleKind::Data, name: "Data".into(), name_ar: None, unit, total: 100.0, remaining: 50.0, starts_at: None, expires_at: None, state: Default::default(), settle_by: None, parts: vec![] }
    }

    #[test]
    fn levels_are_amounts_in_the_bundles_unit_or_shares() {
        let gb = bundle(Unit::Gb);
        assert_eq!(level("5", &gb).unwrap(), Threshold { value: 5.0, mode: ThresholdMode::Amount });
        assert_eq!(level("512MB", &gb).unwrap(), Threshold { value: 0.5, mode: ThresholdMode::Amount });
        assert_eq!(level("10 %", &gb).unwrap(), Threshold { value: 10.0, mode: ThresholdMode::Percent });
        let minutes = bundle(Unit::Minutes);
        assert_eq!(level("30min", &minutes).unwrap().value, 30.0);
        assert!(level("10%", &minutes).is_err(), "shares are for data, as in the app");
        assert!(level("5GB", &minutes).is_err());
        assert!(level("lots", &gb).is_err());
    }

    #[test]
    fn reminders_and_intervals_read_as_written() {
        assert_eq!(reminder("2d").unwrap(), RenewalReminder { enabled: true, value: 2, unit: LeadUnit::Days });
        assert_eq!(reminder("12 h").unwrap(), RenewalReminder { enabled: true, value: 12, unit: LeadUnit::Hours });
        assert!(reminder("0d").is_err());
        assert!(reminder("soon").is_err());
        assert_eq!(refresh_every("15m").unwrap(), RefreshEvery::Minutes15);
        assert_eq!(refresh_every("6 h").unwrap(), RefreshEvery::Hours6);
        assert!(refresh_every("2h").is_err());
    }
}
