//! Klue Server: its health, devices, log, sub keys, settings and secrets, as the app's
//! Settings → Server shows them; and klue-cli's own key to it.

use std::{path::PathBuf, time::Duration};

use clap::{Args, Subcommand, ValueEnum};
use klue_core::store::{Account, Clock};
use klue_engine::remote::{Health, Key, Lines, Problem, ProxySettings, ReportPeriod, ServerSettings, SmtpSecurity, SubKey, SubKeyRequest, WebhookKind, secret};
use serde_json::json;

use crate::{
    Ctx, Fail, Result, Switch, ask,
    backend::{self, Pick, Server, View},
    edit::{ClockArg, LangArg},
    find::{self, Prefer},
    lines::plural,
    text::{self, Style, Table, cell, styled},
    transfer::PeriodArg,
};

#[derive(Subcommand, Debug)]
pub enum ServerCommand {
    /// How the server is doing: its version, lines, devices, storage and problems.
    Status,
    /// The devices that use the server, and when each was last seen.
    Devices,
    /// The server's log. Its key, the vault's contents and anything like a token are hidden.
    Logs {
        /// Keep printing new lines as they come, until Ctrl+C.
        #[arg(long, short)]
        follow: bool,
        /// How many of the latest lines.
        #[arg(long, short = 'n', default_value_t = 50)]
        lines: usize,
    },
    /// Sub keys: keys that show another device some of the lines, and nothing else.
    Keys {
        #[command(subcommand)]
        command: Option<KeysCommand>,
    },
    /// The server's settings, or change one.
    Settings {
        #[command(subcommand)]
        change: Option<SettingsCommand>,
    },
    /// Set or remove one of the server's secrets, typed without being shown.
    Secret(SecretArgs),
    /// A link that links a Telegram chat to the server's bot when it's opened in Telegram.
    TelegramLink,
    /// Send a test: telegram, report (the daily report, now), or an email destination or
    /// webhook by name.
    Test { channel: String },
    /// Try reaching each carrier through the server's proxy.
    TestProxy,
    /// Delete what the server left behind: unfinished writes and copies of unreadable files.
    Clean,
    /// Delete every line and password on the server, and its channels' settings. Its name
    /// and key stay.
    Erase {
        /// Don't ask first.
        #[arg(long, short)]
        yes: bool,
    },
    /// Keep a server key for klue-cli on this computer, for when the Klue app here doesn't
    /// follow the server, or should follow it with another key.
    Connect(ConnectArgs),
    /// Forget the key klue-cli server connect kept.
    Disconnect,
}

#[derive(Subcommand, Debug)]
pub enum KeysCommand {
    /// The sub keys (without the keys themselves: see show).
    List,
    /// Make a sub key for some lines, and print it to paste into Klue on the other device.
    Add {
        /// What to call it: who or what it's for.
        name: String,
        /// A line it shows; more than once for several.
        #[arg(long = "line", value_name = "LINE", required_unless_present = "all")]
        lines: Vec<String>,
        /// Every line, new ones too.
        #[arg(long, conflicts_with = "lines")]
        all: bool,
        /// Its devices may refresh the lines.
        #[arg(long)]
        refresh: bool,
    },
    /// Change a sub key: its name, its lines, or whether its devices may refresh.
    Change {
        /// The sub key: its name, or its number in the list.
        #[arg(value_name = "SUB_KEY")]
        sub: String,
        #[arg(long)]
        name: Option<String>,
        /// The lines it shows, instead of the ones it does; more than once for several.
        #[arg(long = "line", value_name = "LINE")]
        lines: Vec<String>,
        /// A line to show too.
        #[arg(long = "add-line", value_name = "LINE")]
        add: Vec<String>,
        /// A line to stop showing.
        #[arg(long = "remove-line", value_name = "LINE")]
        remove: Vec<String>,
        /// Every line, new ones too.
        #[arg(long, conflicts_with_all = ["lines", "add", "remove"])]
        all: bool,
        /// Whether its devices may refresh.
        #[arg(long, value_name = "on|off")]
        refresh: Option<Switch>,
    },
    /// Print a sub key, to give it to another device again.
    Show {
        /// The sub key: its name, or its number in the list.
        #[arg(value_name = "SUB_KEY")]
        sub: String,
    },
    /// Revoke a sub key: its devices are refused from now on.
    Remove {
        /// The sub key: its name, or its number in the list.
        #[arg(value_name = "SUB_KEY")]
        sub: String,
        /// Don't ask first.
        #[arg(long, short)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum SettingsCommand {
    /// The server's name, as the app and its messages show it.
    Name { name: String },
    /// The language of its messages and reports.
    Language { lang: LangArg },
    /// 24-hour or 12-hour times in its messages.
    Clock { clock: ClockArg },
    /// The daily report: how far back it looks, and when it goes out (HH:MM, the server's
    /// time zone). Which chats, addresses and webhooks get it is each one's own.
    Report {
        #[arg(long, value_enum)]
        period: Option<PeriodArg>,
        #[arg(long, value_name = "HH:MM")]
        at: Option<String>,
    },
    /// The proxy the carriers are reached through. Its password is a secret: klue-cli server
    /// secret proxy-password.
    Proxy(ProxyArgs),
    /// The mail server alerts and reports are sent through. Its password is a secret:
    /// klue-cli server secret email-password.
    Email(EmailArgs),
    /// Every setting at once, as JSON from a file or "-" for standard input, the way
    /// klue-cli --json server settings prints them: for Telegram chats, email destinations
    /// and webhooks.
    Apply { file: PathBuf },
}

#[derive(Args, Debug)]
pub struct ProxyArgs {
    /// on or off.
    switch: Option<Switch>,
    /// socks5://host:1080, http://host:3128 or https://….
    #[arg(long)]
    url: Option<String>,
    #[arg(long)]
    username: Option<String>,
    /// Only these carriers go through it (we,orange); "all" for every one.
    #[arg(long, value_delimiter = ',')]
    carriers: Vec<String>,
}

#[derive(Args, Debug)]
pub struct EmailArgs {
    /// on or off.
    switch: Option<Switch>,
    #[arg(long)]
    host: Option<String>,
    #[arg(long)]
    port: Option<u16>,
    #[arg(long, value_enum)]
    security: Option<Security>,
    #[arg(long)]
    username: Option<String>,
    /// Who it's from: "Klue <klue@example.com>".
    #[arg(long)]
    from: Option<String>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Security {
    /// TLS from the start, usually port 465.
    Tls,
    /// STARTTLS, usually port 587.
    #[value(name = "starttls")]
    StartTls,
    /// None, for a relay on the same network.
    None,
}

#[derive(Args, Debug)]
pub struct SecretArgs {
    which: SecretName,
    /// The webhook, by name, for webhook-url and webhook-signing.
    webhook: Option<String>,
    /// Remove it instead.
    #[arg(long, conflicts_with = "stdin")]
    remove: bool,
    /// Read it from standard input instead of asking for it.
    #[arg(long)]
    stdin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SecretName {
    /// The Telegram bot's token, from @BotFather.
    TelegramToken,
    /// The mail server's password.
    #[value(alias = "smtp-password")]
    EmailPassword,
    ProxyPassword,
    /// A webhook's address.
    WebhookUrl,
    /// What a JSON webhook's requests are signed with.
    WebhookSigning,
}

#[derive(Args, Debug)]
pub struct ConnectArgs {
    /// Read the key from standard input; without it (or the global --key), it's asked for
    /// without being shown.
    #[arg(long)]
    key_stdin: bool,
}

pub async fn run(ctx: &Ctx, command: &ServerCommand) -> Result<()> {
    let server = ctx.backend.need_server()?;
    match command {
        ServerCommand::Status => status(ctx, server).await,
        ServerCommand::Devices => devices(ctx, server).await,
        ServerCommand::Logs { follow, lines } => logs(ctx, server, *follow, *lines).await,
        ServerCommand::Keys { command } => keys(ctx, server, command.as_ref().unwrap_or(&KeysCommand::List)).await,
        ServerCommand::Settings { change } => settings(ctx, server, change.as_ref()).await,
        ServerCommand::Secret(args) => set_secret(ctx, server, args).await,
        ServerCommand::TelegramLink => {
            let link = server.client.telegram_link().await?;
            if ctx.json {
                ctx.json(&link);
            } else {
                println!("Open this in Telegram before {} to link that chat to the bot:\n\n  {}\n", text::time(link.expires, Clock::H24), link.url);
            }
            Ok(())
        }
        ServerCommand::Test { channel } => test(ctx, server, channel).await,
        ServerCommand::TestProxy => {
            let proxy = server.client.settings().await?.proxy;
            if !proxy.enabled || proxy.url.trim().is_empty() {
                return Err(Fail::usage("The server has no proxy on: klue-cli server settings proxy on --url … sets one."));
            }
            let results = server.client.test_proxy(&proxy).await?;
            if ctx.json {
                ctx.json(&results);
                let failed = results.iter().any(|r| r.error.is_some() || r.millis.is_none());
                return if failed { Err(Fail::Partly("Some carriers couldn't be reached through the proxy.".into())) } else { Ok(()) };
            }
            let mut table = Table::new();
            for r in &results {
                let outcome = match (r.millis, &r.error) {
                    (Some(ms), None) => styled(format!("reached in {ms} ms"), Style::Green),
                    (_, Some(e)) => styled(e.clone(), Style::Red),
                    _ => cell("no answer"),
                };
                table.row(vec![cell(text::carrier(r.carrier)), outcome]);
            }
            table.print();
            let failed = results.iter().filter(|r| r.error.is_some() || r.millis.is_none()).count();
            if failed > 0 { Err(Fail::Partly(format!("{failed} of {} carrier{} couldn't be reached through the proxy.", results.len(), plural(results.len())))) } else { Ok(()) }
        }
        ServerCommand::Clean => {
            let cleaned = server.client.clean_storage().await?;
            ctx.done(json!({ "freed": cleaned.freed }), &if cleaned.freed == 0 { "There was nothing to clean up.".into() } else { format!("Freed {}.", text::bytes(cleaned.freed)) });
            Ok(())
        }
        ServerCommand::Erase { yes } => {
            let name = server.client.health().await.map(|h| h.name).unwrap_or_else(|_| "the server".into());
            if !yes && !ask::confirm(&format!("Delete every line and password on {name}, and its channels' settings? This can't be undone."), ask::ADD_YES)? {
                return Err(Fail::other("Nothing was deleted."));
            }
            server.client.erase().await?;
            ctx.done(json!({ "erased": true }), &format!("{name} has no lines now."));
            Ok(())
        }
        // Handled before there's a backend: see main.
        ServerCommand::Connect(_) | ServerCommand::Disconnect => Ok(()),
    }
}

async fn status(ctx: &Ctx, server: &Server) -> Result<()> {
    let health = server.client.health().await?;
    if ctx.json {
        ctx.json(&json!({ "address": server.address, "via": server.via, "health": health }));
        return Ok(());
    }
    let now = health.now;
    let mut t = Table::new();
    let up = text::span(now - health.started_at);
    t.row(vec![styled("Server", Style::Dim), cell(format!("{} at {}, up {up}", text::server_title(&health.name, &health.version, ", "), server.address))]);
    if let Some(access) = &health.access {
        t.row(vec![styled("Key", Style::Dim), cell(format!("the sub key \"{}\": its lines only{}", access.name, if access.refresh { ", and it may refresh them" } else { ", and it can't refresh them" }))]);
    }
    let failing = if health.failing.is_empty() { String::new() } else { format!(", {} failing", health.failing.len()) };
    t.row(vec![styled("Lines", Style::Dim), styled(format!("{}{failing}", health.lines), if health.failing.is_empty() { Style::Plain } else { Style::Yellow })]);
    if let Some(at) = health.last_refresh {
        t.row(vec![styled("Refreshed", Style::Dim), cell(text::ago(at, now))]);
    }
    t.row(vec![styled("Internet", Style::Dim), if health.offline { styled("none: refreshes wait until it's back", Style::Red) } else { cell("connected") }]);
    t.row(vec![styled("Devices", Style::Dim), cell(format!("{}, {} connected now", health.devices.len(), health.connected()))]);
    if let Some(tz) = &health.time_zone {
        t.row(vec![styled("Time zone", Style::Dim), cell(tz.clone())]);
    }
    if let Some(free) = health.disk_free {
        let total = health.storage.as_ref().and_then(|s| s.disk_total).map(|t| format!(" of {}", text::bytes(t))).unwrap_or_default();
        t.row(vec![styled("Disk", Style::Dim), cell(format!("{} free{total}", text::bytes(free)))]);
    }
    if let Some(s) = &health.storage {
        let leftovers = if s.leftovers > 0 { format!(", {} left behind (klue-cli server clean)", text::bytes(s.leftovers)) } else { String::new() };
        t.row(vec![styled("Kept", Style::Dim), cell(format!("lines {}, settings {}{leftovers}", text::bytes(s.lines), text::bytes(s.settings)))]);
    }
    if let Some(h) = &health.host {
        let cpu = h.cpu.map(|c| format!("CPU {c:.0}% of {} core{}", h.cores, plural(h.cores as usize))).unwrap_or_else(|| format!("{} core{}", h.cores, plural(h.cores as usize)));
        t.row(vec![styled("Machine", Style::Dim), cell(format!("{cpu}; memory {} of {}", text::bytes(h.ram_used), text::bytes(h.ram_total)))]);
    }
    for p in &health.problems {
        t.row(vec![styled("Problem", Style::Dim), styled(problem(p), Style::Red)]);
    }
    t.print();
    Ok(())
}

fn problem(p: &Problem) -> String {
    match p {
        Problem::LinesFailing { count } => format!("{count} line{} failed {} last refresh", plural(*count), if *count == 1 { "its" } else { "their" }),
        Problem::DiskLow { free } => format!("only {} of disk left", text::bytes(*free)),
        Problem::Channel { channel, error } => format!("{channel} couldn't send: {error}"),
    }
}

async fn devices(ctx: &Ctx, server: &Server) -> Result<()> {
    let health = server.client.health().await?;
    if health.access.is_some() {
        return Err(Fail::NotAllowed("This server key is a sub key: the server's devices are its owner's to see.".into()));
    }
    // The sub keys' names, to say which key each device uses.
    let keys = server.client.keys().await.unwrap_or_default();
    if ctx.json {
        ctx.json(&health.devices);
        return Ok(());
    }
    if health.devices.is_empty() {
        println!("No device has connected yet.");
        return Ok(());
    }
    let mut table = Table::new();
    table.head(&["Device", "Version", "Key", "Seen", "First seen"]);
    let mut devices = health.devices.clone();
    devices.sort_by_key(|d| std::cmp::Reverse(d.last_seen));
    for d in &devices {
        let key = match &d.key {
            None => "the server's".to_string(),
            Some(id) => keys.iter().find(|k| &k.id == id).map(|k| format!("sub key \"{}\"", k.name)).unwrap_or_else(|| "a sub key".into()),
        };
        let seen = if d.connected { styled("connected now", Style::Green) } else { cell(text::ago(d.last_seen, health.now)) };
        table.row(vec![cell(d.name.clone()), cell(d.version.clone().unwrap_or_default()), cell(key), seen, styled(text::date(d.first_seen), Style::Dim)]);
    }
    table.print();
    Ok(())
}

async fn logs(ctx: &Ctx, server: &Server, follow: bool, count: usize) -> Result<()> {
    let Some(page) = server.client.logs(0).await? else {
        return Err(Fail::other("This Klue Server is too old to share its log: update it."));
    };
    let skip = page.lines.len().saturating_sub(count);
    for line in page.lines.iter().skip(skip) {
        print_log(ctx, line);
    }
    if !follow {
        return Ok(());
    }
    let mut next = page.next;
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let Some(page) = server.client.logs(next).await? else { return Ok(()) };
        for line in &page.lines {
            print_log(ctx, line);
        }
        next = page.next;
    }
}

fn print_log(ctx: &Ctx, line: &klue_engine::remote::LogLine) {
    if ctx.json {
        // One object a line, so it can be followed.
        if let Ok(text) = serde_json::to_string(line) {
            println!("{text}");
        }
        return;
    }
    let style = match line.level.as_str() {
        "ERROR" => Style::Red,
        "WARN" => Style::Yellow,
        "DEBUG" | "TRACE" => Style::Dim,
        _ => Style::Plain,
    };
    let at = line.at.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S");
    println!("{} {} {}", text::paint(&at.to_string(), Style::Dim), text::paint(&format!("{:5}", line.level), style), line.text);
}

async fn keys(ctx: &Ctx, server: &Server, command: &KeysCommand) -> Result<()> {
    let list = match server.client.keys().await {
        // Widgets have keys of their own, and commands of their own.
        Ok(list) => list.into_iter().filter(|k| k.widget.is_none()).collect::<Vec<_>>(),
        // A server from before sub keys doesn't know what's asked.
        Err(klue_client::Error::Server(e)) if e.starts_with("404") => {
            let version = server.client.health().await.map(|h| h.version).unwrap_or_default();
            if version.is_empty() || klue_engine::remote::at_least(&version, [0, 8, 0]) {
                return Err(klue_client::Error::Server(e).into());
            }
            return Err(Fail::other(format!("Sub keys need Klue Server 0.8 or later, and this one is {version}: update it first (see Updating in docs/server.md).")));
        }
        Err(e) => return Err(e.into()),
    };
    match command {
        KeysCommand::List => {
            let devices = server.client.health().await.map(|h| h.devices).unwrap_or_default();
            if ctx.json {
                let keys: Vec<_> = list
                    .iter()
                    .map(|k| json!({ "id": k.id, "name": k.name, "lines": k.lines, "refresh": k.refresh, "created_at": k.created_at, "devices": devices.iter().filter(|d| d.key.as_deref() == Some(k.id.as_str())).map(|d| &d.name).collect::<Vec<_>>() }))
                    .collect();
                ctx.json(&keys);
                return Ok(());
            }
            if list.is_empty() {
                println!("There are no sub keys. klue-cli server keys add NAME --line LINE makes one.");
                return Ok(());
            }
            let view = ctx.backend.view().await?;
            let mut table = Table::new();
            table.head(&["", "Sub key", "Lines", "Refresh", "Devices", "Made"]);
            for (i, k) in list.iter().enumerate() {
                let used: Vec<&str> = devices.iter().filter(|d| d.key.as_deref() == Some(k.id.as_str())).map(|d| d.name.as_str()).collect();
                table.row(vec![
                    styled(format!("{}", i + 1), Style::Dim),
                    styled(k.name.clone(), Style::Bold),
                    cell(lines_text(&view, &k.lines)),
                    cell(if k.refresh { "yes" } else { "no" }),
                    cell(if used.is_empty() { "none yet".to_string() } else { used.join(", ") }),
                    styled(text::date(k.created_at), Style::Dim),
                ]);
            }
            table.print();
            Ok(())
        }
        KeysCommand::Add { name, lines, all, refresh } => {
            let name = name.trim();
            if name.is_empty() {
                return Err(Fail::usage("A sub key needs a name: who or what it's for."));
            }
            let view = ctx.backend.view().await?;
            let lines = if *all { Lines(None) } else { Lines(Some(ids(&view, lines)?)) };
            let made = server.client.add_key(&SubKeyRequest { name: name.to_string(), lines, refresh: *refresh, widget: None }).await?;
            print_key(ctx, server, &view, &made, "Made")
        }
        KeysCommand::Change { sub, name, lines, add, remove, all, refresh } => {
            let k = sub_key(&list, sub, "sub key")?;
            let view = ctx.backend.view().await?;
            let mut request = SubKeyRequest { name: k.name.clone(), lines: k.lines.clone(), refresh: k.refresh, widget: None };
            if let Some(name) = name {
                let name = name.trim();
                if name.is_empty() {
                    return Err(Fail::usage("A sub key needs a name."));
                }
                request.name = name.to_string();
            }
            if *all {
                request.lines = Lines(None);
            }
            if !lines.is_empty() {
                request.lines = Lines(Some(ids(&view, lines)?));
            }
            for id in ids(&view, add)? {
                if !request.lines.covers(&id) {
                    request.lines.toggle(&id);
                }
            }
            let removing = ids(&view, remove)?;
            if !removing.is_empty() {
                if request.lines.all() {
                    // From every line to every line but these.
                    request.lines = Lines(Some(view.data.accounts.iter().map(|a| a.id.clone()).collect()));
                }
                for id in removing {
                    if request.lines.covers(&id) {
                        request.lines.toggle(&id);
                    }
                }
            }
            if let Some(refresh) = refresh {
                request.refresh = refresh.on();
            }
            let changed = server.client.change_key(&k.id, &request).await?;
            if ctx.json {
                ctx.done(json!({ "id": changed.id, "name": changed.name, "lines": changed.lines, "refresh": changed.refresh }), "");
            } else {
                println!("\"{}\" shows {}{}. Its devices take the change at their next sync.", changed.name, lines_text(&view, &changed.lines), refresh_words(&changed.lines, changed.refresh));
            }
            Ok(())
        }
        KeysCommand::Show { sub } => {
            let k = sub_key(&list, sub, "sub key")?;
            let view = ctx.backend.view().await?;
            print_key(ctx, server, &view, k, "")
        }
        KeysCommand::Remove { sub, yes } => {
            let k = sub_key(&list, sub, "sub key")?;
            if !yes && !ask::confirm(&format!("Revoke \"{}\"? Its devices are refused from now on.", k.name), ask::ADD_YES)? {
                return Err(Fail::other("Nothing was revoked."));
            }
            server.client.remove_key(&k.id).await?;
            ctx.done(json!({ "id": k.id, "removed": true }), &format!("Revoked \"{}\".", k.name));
            Ok(())
        }
    }
}

/// Prints a sub key for the other device, with what it shows. `verb` says it was just made.
fn print_key(ctx: &Ctx, server: &Server, view: &View, k: &SubKey, verb: &str) -> Result<()> {
    let address = server.public_address();
    let key: Key = k.key(&server.fingerprint, address.as_deref());
    if ctx.json {
        ctx.json(&json!({ "ok": true, "id": k.id, "name": k.name, "lines": k.lines, "refresh": k.refresh, "key": key.to_text(), "address": address }));
        return Ok(());
    }
    if !verb.is_empty() {
        println!("{verb} \"{}\": it shows {}{}.", k.name, lines_text(view, &k.lines), refresh_words(&k.lines, k.refresh));
    }
    println!("Paste this key into Klue on the other device, in Settings → Server:\n\n  {}\n", key.to_text());
    if address.is_none() {
        println!("Klue asks that device for the server's address too: its IP or domain. Set KLUE_ADDRESS on the server to put it in the key.");
    }
    println!("Anyone with it sees those lines. klue-cli server keys remove \"{}\" revokes it.", k.name);
    Ok(())
}

/// "every line, new ones too", "2 lines: Mom, 010 1234 5678".
fn lines_text(view: &View, lines: &Lines) -> String {
    match &lines.0 {
        None => "every line, new ones too".into(),
        Some(ids) if ids.is_empty() => "no lines".into(),
        Some(ids) => {
            let names: Vec<String> = ids.iter().filter_map(|id| view.data.account(id)).map(Account::display_name).collect();
            format!("{} line{}: {}", ids.len(), plural(ids.len()), names.join(", "))
        }
    }
}

/// ", and its devices may refresh them", after `lines_text`.
fn refresh_words(lines: &Lines, refresh: bool) -> String {
    let them = match &lines.0 {
        Some(ids) if ids.is_empty() => return String::new(),
        Some(ids) if ids.len() == 1 => "it",
        _ => "them",
    };
    if refresh { format!(", and its devices may refresh {them}") } else { format!("; its devices can't refresh {them}") }
}

/// The ids of the lines named.
fn ids(view: &View, names: &[String]) -> Result<Vec<String>> {
    let mut ids: Vec<String> = Vec::new();
    for name in names {
        let id = find::line(view, name, Prefer::Live)?.id.clone();
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// A sub key (or a `kind` made with one) by its number in the list, its id, or its name or
/// the start of it.
pub fn sub_key<'a>(list: &'a [SubKey], name: &str, kind: &str) -> Result<&'a SubKey> {
    let wanted = name.trim().to_lowercase();
    if let Ok(n) = wanted.parse::<usize>()
        && let Some(k) = n.checked_sub(1).and_then(|i| list.get(i))
    {
        return Ok(k);
    }
    if let Some(k) = list.iter().find(|k| k.id == name.trim() || k.name.to_lowercase() == wanted) {
        return Ok(k);
    }
    // The start of its name, else the start of a word in it: "sara" for "Phone of Sara".
    let mut starts: Vec<&SubKey> = list.iter().filter(|k| k.name.to_lowercase().starts_with(&wanted)).collect();
    if starts.is_empty() {
        starts = list.iter().filter(|k| k.name.to_lowercase().split_whitespace().any(|w| w.starts_with(&wanted))).collect();
    }
    match starts.as_slice() {
        [one] => Ok(one),
        [] => Err(Fail::usage(format!("There's no {kind} {}: klue-cli {} lists them.", find::quoted(name), if kind == "widget" { "widgets" } else { "server keys" }))),
        many => Err(Fail::usage(format!("{} could be {}.", find::quoted(name), many.iter().map(|k| format!("\"{}\"", k.name)).collect::<Vec<_>>().join(" or ")))),
    }
}

async fn settings(ctx: &Ctx, server: &Server, change: Option<&SettingsCommand>) -> Result<()> {
    let mut s = server.client.settings().await?;
    let Some(change) = change else {
        if ctx.json {
            ctx.json(&s);
        } else {
            show_settings(&s);
        }
        return Ok(());
    };
    let said = match change {
        SettingsCommand::Name { name } => {
            let name = name.trim();
            if name.is_empty() {
                return Err(Fail::usage("The server needs a name."));
            }
            s.name = name.to_string();
            format!("The server is \"{name}\" now.")
        }
        SettingsCommand::Language { lang } => {
            s.lang = lang.lang();
            "Its messages and reports are in that language now.".into()
        }
        SettingsCommand::Clock { clock } => {
            s.clock = clock.clock();
            format!("Its messages show {} times now.", if s.clock == Clock::H12 { "12-hour" } else { "24-hour" })
        }
        SettingsCommand::Report { period, at } => {
            if let Some(period) = period {
                s.report.period = match period {
                    PeriodArg::Cycle => ReportPeriod::Cycle,
                    PeriodArg::Week => ReportPeriod::Week,
                    PeriodArg::Month => ReportPeriod::Month,
                };
            }
            if let Some(at) = at {
                s.report.daily_at = daily_at(at)?;
            }
            format!("The daily report goes out at {} and looks back over {}.", s.report.daily_at, period_words(s.report.period))
        }
        SettingsCommand::Proxy(args) => {
            if let Some(url) = &args.url {
                s.proxy.url = url.trim().to_string();
            }
            if let Some(username) = &args.username {
                s.proxy.username = username.trim().to_string();
            }
            if !args.carriers.is_empty() {
                s.proxy.carriers = if args.carriers.iter().any(|c| c.trim().eq_ignore_ascii_case("all")) {
                    Vec::new()
                } else {
                    args.carriers.iter().map(|c| find::carrier(c).ok_or_else(|| Fail::usage(format!("{} isn't a carrier.", find::quoted(c))))).collect::<Result<_>>()?
                };
            }
            if let Some(switch) = args.switch {
                s.proxy.enabled = switch.on();
            }
            if s.proxy.enabled && s.proxy.url.trim().is_empty() {
                return Err(Fail::usage("The proxy needs an address: --url socks5://host:1080."));
            }
            if s.proxy.enabled { format!("Signing in to carriers goes through the proxy now: {}.", proxy_words(&s.proxy)) } else { "The server signs in to carriers directly now.".into() }
        }
        SettingsCommand::Email(args) => {
            let e = &mut s.email;
            if let Some(host) = &args.host {
                e.host = host.trim().to_string();
            }
            if let Some(port) = args.port {
                e.port = port;
            }
            if let Some(security) = args.security {
                e.security = match security {
                    Security::Tls => SmtpSecurity::Tls,
                    Security::StartTls => SmtpSecurity::StartTls,
                    Security::None => SmtpSecurity::None,
                };
            }
            if let Some(username) = &args.username {
                e.username = username.trim().to_string();
            }
            if let Some(from) = &args.from {
                e.from = from.trim().to_string();
            }
            if let Some(switch) = args.switch {
                e.enabled = switch.on();
            }
            if e.enabled && e.host.is_empty() {
                return Err(Fail::usage("Email needs the mail server: --host smtp.example.com."));
            }
            if e.enabled { format!("Email goes out through {}:{} now.", e.host, e.port) } else { "Email is off.".into() }
        }
        SettingsCommand::Apply { file } => {
            let bytes = if file.as_os_str() == "-" {
                let mut bytes = Vec::new();
                std::io::Read::read_to_end(&mut std::io::stdin(), &mut bytes).map_err(|e| Fail::other(e.to_string()))?;
                bytes
            } else {
                std::fs::read(file).map_err(|e| Fail::usage(format!("Couldn't read {}: {e}", file.display())))?
            };
            s = serde_json::from_slice(&bytes).map_err(|e| Fail::usage(format!("Those aren't the server's settings: {e}")))?;
            "Saved the settings.".into()
        }
    };
    let saved = server.client.put_settings(&s).await?;
    if ctx.json {
        ctx.json(&saved);
    } else {
        println!("{said}");
    }
    Ok(())
}

fn show_settings(s: &ServerSettings) {
    let set = |name: &str| if s.secrets.contains(name) { "set" } else { "not set" };
    let mut t = Table::new();
    let mut row = |k: &str, v: String| t.row(vec![styled(k.to_string(), Style::Dim), cell(v)]);
    row("Name", s.name.clone());
    row("Language", if s.lang == klue_core::store::Lang::Ar { "Arabic".into() } else { "English".into() });
    row("Clock", if s.clock == Clock::H12 { "12-hour".into() } else { "24-hour".into() });
    row("Daily report", format!("at {}, over {}", s.report.daily_at, period_words(s.report.period)));
    row("Proxy", format!("{} (password {})", proxy_words(&s.proxy), set(secret::PROXY_PASSWORD)));
    let bot = s.telegram.bot.as_deref().map(|b| format!("@{b}")).unwrap_or_else(|| "no bot".into());
    row("Telegram", format!("{bot}, {} chat{} (token {})", s.telegram.chats.len(), plural(s.telegram.chats.len()), set(secret::TELEGRAM_TOKEN)));
    for c in &s.telegram.chats {
        row("", format!("{}: {}", c.name, channel_words(&c.lines, c.alerts.quota, c.alerts.renewal, c.daily_report)));
    }
    let e = &s.email;
    row("Email", if e.enabled { format!("through {}:{} as {} (password {})", e.host, e.port, if e.username.is_empty() { "nobody" } else { &e.username }, set(secret::SMTP_PASSWORD)) } else { "off".into() });
    for d in &e.destinations {
        let name = if d.name.is_empty() { d.to.join(", ") } else { format!("{} ({})", d.name, d.to.join(", ")) };
        row("", format!("{name}: {}", channel_words(&d.lines, d.alerts.quota, d.alerts.renewal, d.daily_report)));
    }
    row("Webhooks", if s.webhooks.is_empty() { "none".into() } else { format!("{}", s.webhooks.len()) });
    for h in &s.webhooks {
        let url = if s.secrets.contains(&secret::webhook_url(&h.id)) { "" } else { ", no address yet" };
        row("", format!("{} ({}{url}): {}", h.name, webhook_kind(h.kind), channel_words(&h.lines, h.alerts.quota, h.alerts.renewal, h.daily_report)));
    }
    t.print();
}

/// "every line; low quota and renewal alerts, daily report".
fn channel_words(lines: &Lines, quota: bool, renewal: bool, daily: bool) -> String {
    let which = match &lines.0 {
        None => "every line".to_string(),
        Some(ids) => format!("{} line{}", ids.len(), plural(ids.len())),
    };
    let mut what = Vec::new();
    if quota {
        what.push("low quota");
    }
    if renewal {
        what.push("renewals");
    }
    if daily {
        what.push("daily report");
    }
    format!("{which}; {}", if what.is_empty() { "nothing".into() } else { what.join(", ") })
}

/// A webhook's kind, as the app names it.
fn webhook_kind(kind: WebhookKind) -> &'static str {
    match kind {
        WebhookKind::Discord => "Discord",
        WebhookKind::Slack => "Slack",
        WebhookKind::GoogleChat => "Google Chat",
        WebhookKind::Teams => "Microsoft Teams",
        WebhookKind::Ntfy => "ntfy",
        WebhookKind::Json => "any address, Klue's JSON",
    }
}

fn proxy_words(p: &ProxySettings) -> String {
    if !p.enabled {
        return "off".into();
    }
    let carriers = if p.carriers.is_empty() { "every carrier".to_string() } else { p.carriers.iter().map(|c| text::carrier(*c)).collect::<Vec<_>>().join(", ") };
    format!("{} for {carriers}", p.url)
}

fn period_words(p: ReportPeriod) -> &'static str {
    match p {
        ReportPeriod::Cycle => "each line's cycle so far",
        ReportPeriod::Week => "the last 7 days",
        ReportPeriod::Month => "the last 30 days",
    }
}

/// "21:30", from "21:30", "9:30" or "21".
fn daily_at(text: &str) -> Result<String> {
    let text = text.trim();
    let (h, m) = text.split_once(':').unwrap_or((text, "0"));
    match (h.parse::<u32>(), m.parse::<u32>()) {
        (Ok(h), Ok(m)) if h < 24 && m < 60 => Ok(format!("{h:02}:{m:02}")),
        _ => Err(Fail::usage(format!("{} isn't a time of day: 21:30.", find::quoted(text)))),
    }
}

async fn set_secret(ctx: &Ctx, server: &Server, args: &SecretArgs) -> Result<()> {
    let settings = server.client.settings().await?;
    let name = match args.which {
        SecretName::TelegramToken => secret::TELEGRAM_TOKEN.to_string(),
        SecretName::EmailPassword => secret::SMTP_PASSWORD.to_string(),
        SecretName::ProxyPassword => secret::PROXY_PASSWORD.to_string(),
        SecretName::WebhookUrl | SecretName::WebhookSigning => {
            let Some(webhook) = &args.webhook else { return Err(Fail::usage("Which webhook? Name it after the secret.")) };
            let hook = settings
                .webhooks
                .iter()
                .find(|h| h.id == *webhook || h.name.eq_ignore_ascii_case(webhook.trim()))
                .ok_or_else(|| Fail::usage(format!("There's no webhook {}.", find::quoted(webhook))))?;
            if args.which == SecretName::WebhookUrl { secret::webhook_url(&hook.id) } else { secret::webhook_signing(&hook.id) }
        }
    };
    let value = if args.remove { None } else { Some(ask::secret("It (it isn't shown)", args.stdin, "--stdin")?.trim().to_string()) };
    let saved = server.client.secret(&name, value.clone()).await?;
    let said = match (&value, args.which) {
        (None, _) => "Removed it.".to_string(),
        (Some(_), SecretName::TelegramToken) => saved.telegram.bot.as_deref().map(|b| format!("Telegram took the token: the bot is @{b}.")).unwrap_or_else(|| "Saved it.".into()),
        (Some(_), _) => "Saved it.".into(),
    };
    ctx.done(json!({ "secret": name, "set": value.is_some(), "bot": saved.telegram.bot }), &said);
    Ok(())
}

async fn test(ctx: &Ctx, server: &Server, channel: &str) -> Result<()> {
    let wanted = channel.trim().to_lowercase();
    let id = match wanted.as_str() {
        "telegram" | "report" => wanted.clone(),
        _ => {
            let s = server.client.settings().await?;
            let emails: Vec<_> = s.email.destinations.iter().filter(|d| wanted == "email" || d.name.to_lowercase() == wanted || d.to.iter().any(|t| t.to_lowercase() == wanted)).collect();
            let hooks: Vec<_> = s.webhooks.iter().filter(|h| h.name.to_lowercase() == wanted || h.id == channel.trim()).collect();
            match (emails.as_slice(), hooks.as_slice()) {
                ([d], []) => format!("email-{}", d.id),
                ([], [h]) => format!("webhook-{}", h.id),
                ([], []) if wanted == "email" => return Err(Fail::usage("The server has no email destination to send to: add one in the Klue app (Settings → Email), or with klue-cli server settings apply.")),
                ([], []) => return Err(Fail::usage(format!("There's no channel {}: give telegram, report, or an email destination's or webhook's name.", find::quoted(channel)))),
                _ => return Err(Fail::usage(format!("{} could be more than one: name the email destination or webhook.", find::quoted(channel)))),
            }
        }
    };
    let sent = server.client.test(&id).await?;
    match (sent.ok, sent.error) {
        (true, _) => {
            ctx.done(json!({ "channel": id, "sent": true }), if id == "report" { "Sent the daily report wherever it's on." } else { "Sent." });
            Ok(())
        }
        (false, error) => Err(Fail::other(format!("It didn't go: {}", error.unwrap_or_else(|| "no reason given".into())))),
    }
}

/// `klue-cli server connect`: checks the key with the server, then keeps it for klue-cli.
pub async fn connect(pick: &Pick, args: &ConnectArgs, json: bool) -> Result<()> {
    let text = match &pick.key {
        Some(key) => key.clone(),
        None => ask::secret("Klue Server key (it isn't shown)", args.key_stdin, "--key-stdin")?,
    };
    let key = Key::parse(&text).ok_or_else(|| Fail::usage("That isn't a Klue Server key. Keys look like klue://203.0.113.7:8443#… or, without the address, two parts with a dot between."))?;
    let address = match pick.address.as_deref().or(key.address.as_deref()) {
        Some(a) => klue_client::address(a).ok_or_else(|| Fail::usage(format!("{} isn't an address.", find::quoted(a))))?,
        None => return Err(Fail::usage("This key doesn't say where the server is: give its address with --address.")),
    };
    let dir = klue_core::store::default_data_dir().ok_or_else(|| Fail::other("Klue's data folder can't be found: this account has no home folder."))?;
    let health: Health = backend::check(&address, &key, Some(dir.clone())).await?;
    backend::save_cli_link(&dir, &address, &key, &health.name).map_err(|e| Fail::other(format!("The key couldn't be kept: {e}")))?;
    let sub = health.access.as_ref().map(|a| format!(", with the sub key \"{}\"", a.name)).unwrap_or_default();
    let said = format!("klue-cli uses {} at {address} now{sub}. klue-cli server disconnect forgets the key.", health.name);
    if json {
        println!("{}", json!({ "ok": true, "server": health.name, "address": address, "version": health.version, "sub_key": health.access.map(|a| a.name) }));
    } else {
        println!("{said}");
    }
    Ok(())
}

/// `klue-cli server disconnect`.
pub fn disconnect(json: bool) -> Result<()> {
    let dir = klue_core::store::default_data_dir().ok_or_else(|| Fail::other("Klue's data folder can't be found: this account has no home folder."))?;
    let forgot = backend::forget_cli_link(&dir);
    let app = dir.join("server.json").exists();
    let then = if app { " It still uses the server the Klue app follows." } else { "" };
    let said = match &forgot {
        Some(link) => format!("klue-cli forgot its key to {} at {}.{then}", if link.name.is_empty() { "Klue Server" } else { &link.name }, link.address),
        None => format!("klue-cli had no key of its own.{then}"),
    };
    if json {
        println!("{}", json!({ "ok": true, "forgot": forgot.is_some(), "follows_app": app }));
    } else {
        println!("{said}");
    }
    Ok(())
}
