//! Widgets for a phone's Home Screen: the choices the app's wizard makes, as options. Klue
//! Server draws a widget; the script printed here shows it on the phone.

use std::path::PathBuf;

use clap::{
    Args, Subcommand,
    builder::{PossibleValuesParser, TypedValueParser},
};
use klue_client::Answers;
use klue_core::{
    store::Account,
    widget::{By, Colours, MOST_LINES, Show, Size, Style as Drawn, Widget},
};
use klue_engine::{
    remote::{DRAWS_WIDGETS, Lines, SubKey, SubKeyRequest, at_least},
    script::{self, Script},
};
use serde_json::json;

use crate::{
    Ctx, Fail, Result, ask,
    backend::{Server, View},
    edit::LangArg,
    find::{self, Prefer},
    server::sub_key,
    text::{self, Style, Table, cell, styled},
    transfer::save,
};

#[derive(Subcommand, Debug)]
pub enum WidgetsCommand {
    /// The widgets made, and when a phone last fetched each.
    List,
    /// Make a widget, and print what to paste on the phone: the script for Scriptable on an
    /// iPhone, or the link for Better URL Image Widget on Android.
    Make {
        /// The lines it shows, up to 6. Several need a large size: large, or 4x3 on Android.
        #[arg(required = true, value_name = "LINE")]
        lines: Vec<String>,
        #[command(flatten)]
        look: LookArgs,
        /// What to call it in Klue; the lines' names if left out.
        #[arg(long)]
        name: Option<String>,
        #[command(flatten)]
        script: ScriptArgs,
    },
    /// Print a widget's script or link again.
    Script {
        /// The widget: its name, or its number in the list.
        widget: String,
        #[command(flatten)]
        script: ScriptArgs,
    },
    /// Save a picture of what a widget would look like, without making one.
    Preview {
        #[arg(required = true, value_name = "LINE")]
        lines: Vec<String>,
        #[command(flatten)]
        look: LookArgs,
        /// The PNG to write; "-" writes to standard output. klue-widget.png in this folder if
        /// left out.
        #[arg(long, short, value_name = "FILE")]
        output: Option<PathBuf>,
        /// Replace the file if it's there.
        #[arg(long, short)]
        force: bool,
    },
    /// Revoke a widget's key: the phone gets no more pictures.
    Remove {
        /// The widget: its name, or its number in the list.
        widget: String,
        /// Don't ask first.
        #[arg(long, short)]
        yes: bool,
    },
}

/// Takes the ids of a choice's values, and gives the choice.
macro_rules! choice {
    ($t:ty) => {
        PossibleValuesParser::new(<$t>::ALL.iter().map(|c| c.id())).map(|id| <$t>::parse(&id).unwrap_or_default())
    };
}

#[derive(Args, Debug)]
pub struct LookArgs {
    /// Show usage instead of what's left: today, the last 7 days, this cycle, past cycles or
    /// months.
    #[arg(long, value_name = "BY", value_parser = choice!(By))]
    usage: Option<By>,
    #[arg(long, value_parser = choice!(Drawn), default_value = "tank")]
    style: Drawn,
    /// Klue's own colours, or the line's carrier's, on light or dark.
    #[arg(long, value_parser = choice!(Colours), default_value = "carrier")]
    look: Colours,
    /// small, medium, large, circle and rectangle are an iPhone's; the rest are Android's, in
    /// Home Screen cells.
    #[arg(long, value_parser = choice!(Size), default_value = "medium")]
    size: Size,
    /// Its language; the app's if left out.
    #[arg(long, value_enum)]
    lang: Option<LangArg>,
}

#[derive(Args, Debug)]
pub struct ScriptArgs {
    /// Where the phone reaches the server; the address klue-cli uses if left out.
    #[arg(long = "phone-address", value_name = "ADDRESS")]
    address: Option<String>,
    /// The picture's link for an iPhone's sizes too, instead of the script. Android's always get
    /// the link.
    #[arg(long)]
    link: bool,
    /// A file for it, instead of printing it.
    #[arg(long, short, value_name = "FILE")]
    output: Option<PathBuf>,
    /// Replace the file if it's there.
    #[arg(long, short)]
    force: bool,
}

pub async fn run(ctx: &Ctx, command: &WidgetsCommand) -> Result<()> {
    if let WidgetsCommand::Preview { lines, look, output, force } = command {
        return preview(ctx, lines, look, output.as_deref(), *force).await;
    }
    let server = ctx.backend.need_server()?;
    let health = server.client.health().await?;
    if health.access.is_some() {
        return Err(Fail::NotAllowed("This server key is a sub key: widgets are made with the server's own.".into()));
    }
    if !at_least(&health.version, DRAWS_WIDGETS) {
        return Err(Fail::other(format!("Widgets need Klue Server 0.9 or later, and this one is {}: update it first (see Updating in docs/server.md).", health.version)));
    }
    let list: Vec<SubKey> = server.client.keys().await?.into_iter().filter(|k| k.widget.is_some()).collect();
    match command {
        WidgetsCommand::List => {
            if ctx.json {
                let all: Vec<_> = list.iter().map(|k| json!({ "id": k.id, "name": k.name, "widget": k.widget, "created_at": k.created_at, "fetched_at": k.fetched_at })).collect();
                ctx.json(&all);
                return Ok(());
            }
            if list.is_empty() {
                println!("There are no widgets. klue-cli widgets make LINE makes one.");
                return Ok(());
            }
            let view = ctx.backend.view().await?;
            let mut table = Table::new();
            table.head(&["", "Widget", "Lines", "Shows", "Looks", "Fetched"]);
            for (i, k) in list.iter().enumerate() {
                let w = k.widget.clone().unwrap_or_default();
                table.row(vec![
                    styled(format!("{}", i + 1), Style::Dim),
                    styled(k.name.clone(), Style::Bold),
                    cell(names(&view, &w).join(", ")),
                    cell(shows(&w)),
                    cell(format!("{}, {}, {}", w.style.id(), w.look.id(), w.size.id())),
                    // Counted since the server last started.
                    k.fetched_at.map_or_else(|| styled("not lately", Style::Dim), |at| cell(text::ago(at, health.now))),
                ]);
            }
            table.print();
            Ok(())
        }
        WidgetsCommand::Make { lines, look, name, script } => {
            let view = ctx.backend.view().await?;
            let widget = widget(&view, lines, look)?;
            let address = Address::of(server, script).await?;
            let name = name.as_deref().map(str::trim).filter(|n| !n.is_empty()).map_or_else(|| names(&view, &widget).join(", "), String::from);
            let request = SubKeyRequest { name, lines: Lines(Some(widget.lines.clone())), refresh: false, widget: Some(widget) };
            let made = server.client.add_key(&request).await?;
            print(ctx, &view, &made, &address, script)
        }
        WidgetsCommand::Script { widget, script } => {
            let k = sub_key(&list, widget, "widget")?;
            let view = ctx.backend.view().await?;
            print(ctx, &view, k, &Address::of(server, script).await?, script)
        }
        WidgetsCommand::Remove { widget, yes } => {
            let k = sub_key(&list, widget, "widget")?;
            if !yes && !ask::confirm(&format!("Revoke \"{}\"? The phone gets no more pictures.", k.name), ask::ADD_YES)? {
                return Err(Fail::other("Nothing was revoked."));
            }
            server.client.remove_key(&k.id).await?;
            ctx.done(json!({ "id": k.id, "removed": true }), &format!("Revoked \"{}\".", k.name));
            Ok(())
        }
        WidgetsCommand::Preview { .. } => Ok(()),
    }
}

/// The choices given, checked against each other.
fn widget(view: &View, lines: &[String], args: &LookArgs) -> Result<Widget> {
    let mut ids: Vec<String> = Vec::new();
    for name in lines {
        let id = find::line(view, name, Prefer::Live)?.id.clone();
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let widget = Widget {
        lines: ids,
        show: if args.usage.is_some() { Show::Usage } else { Show::Quota },
        by: args.usage.unwrap_or_default(),
        style: args.style,
        look: args.look,
        size: args.size,
        lang: args.lang.map_or(view.data.settings.lang, LangArg::lang),
    };
    if widget.lines.len() > MOST_LINES {
        return Err(Fail::usage(format!("A widget shows {MOST_LINES} lines at most.")));
    }
    if widget.lines.len() > 1 && widget.show == Show::Usage {
        return Err(Fail::usage("A usage widget shows one line."));
    }
    if widget.several() && !widget.size.takes_several() {
        return Err(Fail::usage("Several lines need a large widget: --size large, or --size 4x3 on Android."));
    }
    Ok(widget)
}

fn names(view: &View, widget: &Widget) -> Vec<String> {
    widget.lines.iter().filter_map(|id| view.data.account(id)).map(Account::display_name).collect()
}

fn shows(w: &Widget) -> String {
    match (w.show, w.by) {
        (Show::Quota, _) => "what's left".into(),
        (Show::Usage, By::Today) => "usage today".into(),
        (Show::Usage, By::Week) => "usage in 7 days".into(),
        (Show::Usage, By::Cycle) => "usage this cycle".into(),
        (Show::Usage, By::Cycles) => "usage by cycle".into(),
        (Show::Usage, By::Months) => "usage by month".into(),
    }
}

/// Where the phone reaches the server, tried from here.
struct Address {
    base: String,
    own_certificate: bool,
}

impl Address {
    async fn of(server: &Server, args: &ScriptArgs) -> Result<Address> {
        let given = args.address.clone().or_else(|| server.public_address()).ok_or_else(|| Fail::usage("Say where the phone reaches the server, with --phone-address or KLUE_ADDRESS on the server."))?;
        let base = script::address(&given).ok_or_else(|| Fail::usage(format!("{given} isn't an address: give an IP or a domain, such as 203.0.113.7 or https://klue.example.com.")))?;
        let own_certificate = match klue_client::widget_answers(&base, &server.fingerprint).await {
            Ok(answers) => answers == Answers::ItsOwn,
            Err(klue_client::Error::WrongServer) => return Err(Fail::usage(format!("{base} answers with a certificate that isn't this server's and that phones don't trust."))),
            // The phone may get there where this computer can't.
            Err(e) => {
                eprintln!("klue-cli: {base} didn't answer from here ({e}), so whether the phone reaches it is yours to check.");
                true
            }
        };
        if script::is_local(&base) {
            eprintln!("klue-cli: {base} works only on the server's own network: away from it the phone shows the last picture. Give an address it reaches anywhere with --phone-address.");
        }
        Ok(Address { base, own_certificate })
    }
}

fn print(ctx: &Ctx, view: &View, k: &SubKey, address: &Address, args: &ScriptArgs) -> Result<()> {
    let widget = k.widget.clone().unwrap_or_default();
    let names = names(view, &widget);
    let script = Script { widget: &widget, names: &names, address: &address.base, key: &k.secret, own_certificate: address.own_certificate };
    let android = widget.size.is_android();
    let link = args.link || android;
    let text = if link { script.link() } else { script.text() };
    if let Some(file) = &args.output {
        if let Some(path) = save(Some(file), "klue-widget.js", text.as_bytes(), args.force)? {
            ctx.done(json!({ "id": k.id, "name": k.name, "widget": widget, "file": path }), &format!("Saved the {} of \"{}\" to {}.", if link { "link" } else { "script" }, k.name, path.display()));
        }
        return Ok(());
    }
    if ctx.json {
        ctx.json(&json!({ "ok": true, "id": k.id, "name": k.name, "widget": widget, "address": address.base, "script": script.text(), "link": script.link() }));
        return Ok(());
    }
    // The script or the link alone goes to standard output, to copy or pipe.
    println!("{text}");
    if android {
        eprintln!("Paste this into Better URL Image Widget as its URL, with a Scaling that fits the whole picture, and stretch the widget to {}.", widget.size.id());
    } else if link {
        eprintln!("Paste this into an app that shows a picture from a link.");
    }
    if link && address.own_certificate {
        eprintln!("Turn on \"Accept untrusted SSL certificates\" in the app: the server makes its own.");
    }
    if !link {
        eprintln!("Paste this into a new script in Scriptable, then add a {} Scriptable widget and choose the script in its settings.", widget.size.id());
    }
    eprintln!("Its key gets this widget's picture and nothing else. klue-cli widgets remove \"{}\" revokes it.", k.name);
    Ok(())
}

async fn preview(ctx: &Ctx, lines: &[String], args: &LookArgs, output: Option<&std::path::Path>, force: bool) -> Result<()> {
    use std::io::IsTerminal as _;

    let view = ctx.backend.view().await?;
    let widget = widget(&view, lines, args)?;
    if output.is_some_and(|p| p.as_os_str() == "-") && std::io::stdout().is_terminal() {
        return Err(Fail::usage("A picture doesn't belong on the terminal: give a file with --output, or pipe it somewhere."));
    }
    let shown: Vec<&Account> = widget.lines.iter().filter_map(|id| view.data.account(id)).collect();
    let look = klue_report::Look { lang: widget.lang, clock: view.clock(), now: chrono::Utc::now(), server: None, vat_included: view.data.settings.vat_included };
    let png = klue_report::widget::png(&widget, &shown, &look, klue_report::widget::corner(widget.size), 3.0).ok_or_else(|| Fail::other("The picture couldn't be drawn."))?;
    if let Some(path) = save(output, "klue-widget.png", &png, force)? {
        ctx.done(json!({ "file": path, "bytes": png.len() }), &format!("Saved the picture to {}.", path.display()));
    }
    Ok(())
}
