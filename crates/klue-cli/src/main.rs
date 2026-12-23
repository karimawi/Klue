//! klue-cli: Klue from a terminal. It works on the lines the Klue app shows: on Klue Server
//! when this computer follows one, through the app while it's open, and on Klue's data here
//! while it's closed. See docs/cli.md.

/// std's println!, except that a reader that stops reading (as `klue-cli lines | head`
/// does) ends klue-cli quietly, as it does other Unix tools, instead of with a panic.
macro_rules! println {
    () => {
        $crate::out(format_args!("\n"))
    };
    ($($arg:tt)*) => {
        $crate::out(format_args!("{}\n", format_args!($($arg)*)))
    };
}

mod add;
mod ask;
mod backend;
mod edit;
mod find;
mod lines;
mod open;
mod notice;
mod server;
mod stats;
mod text;
mod transfer;
mod widget;

use std::process::ExitCode;

use clap::{ArgAction, Parser, Subcommand, ValueEnum};
use tracing_subscriber::EnvFilter;

/// Release builds get it from the tag (`KLUE_VERSION`), as the app does; others from
/// Cargo.toml.
pub const VERSION: &str = match option_env!("KLUE_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// Writes to standard output, for `println!` above.
pub fn out(args: std::fmt::Arguments) {
    use std::io::Write as _;
    if let Err(e) = std::io::stdout().lock().write_fmt(args) {
        gone(e);
    }
}

/// Standard output failed: quietly, when its reader stopped reading.
pub fn gone(e: std::io::Error) -> ! {
    if e.kind() == std::io::ErrorKind::BrokenPipe {
        std::process::exit(0);
    }
    eprintln!("klue-cli: can't write the output: {e}");
    std::process::exit(1);
}

#[derive(Parser)]
#[command(
    name = "klue-cli",
    version,
    about = "Klue from a terminal: your lines' quotas, refreshes, statistics and settings, and Klue Server",
    after_help = "Without a command, klue-cli lists the lines, and klue opens the app. Lines are named by nickname, by number (the last \
                  four digits will do) or by carrier when it has one line. More: https://github.com/karimawi/Klue/blob/main/docs/cli.md"
)]
struct Cli {
    /// Print JSON for scripts instead of text.
    #[arg(long, global = true)]
    json: bool,
    /// Made-up lines, like the app's demo. Nothing is kept.
    #[arg(long, global = true)]
    demo: bool,
    /// A Klue Server key to use for this command instead of the one this computer follows.
    #[arg(long, global = true, env = "KLUE_KEY", hide_env_values = true, value_name = "KEY")]
    key: Option<String>,
    /// The server's address, for a key without one.
    #[arg(long, global = true, env = "KLUE_ADDRESS", value_name = "HOST[:PORT]")]
    address: Option<String>,
    /// Log what happens to stderr (-v), in detail (-vv).
    #[arg(short, long, global = true, action = ArgAction::Count)]
    verbose: u8,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// List the lines, with what's left of each one's main bundle.
    #[command(visible_alias = "ls")]
    Lines {
        /// Archived lines too.
        #[arg(long, short)]
        all: bool,
    },
    /// A line's plan, balance, renewal and bundles.
    Show {
        line: String,
    },
    /// Refresh lines from their carriers now: the ones named, or all of them.
    Refresh {
        lines: Vec<String>,
    },
    /// Usage statistics of a line's bundle: this cycle so far, past cycles or months, by day or by hour.
    Stats(stats::StatsArgs),
    /// Add a line, signing in to its carrier.
    Add(add::AddArgs),
    /// Give a line a nickname; "" takes it off.
    Rename {
        line: String,
        name: String,
    },
    /// Put a line away: it keeps its password but isn't refreshed or listed.
    Archive {
        line: String,
    },
    /// Bring an archived line back.
    Unarchive {
        line: String,
    },
    /// Remove a line, with its password and history.
    Remove {
        line: String,
        /// Don't ask first.
        #[arg(long, short)]
        yes: bool,
    },
    /// Pick a line's main bundle, the one its card and alerts lead with. Without a bundle, list them.
    Main {
        line: String,
        /// A bundle's number in the list, its name or "default".
        bundle: Option<String>,
    },
    /// How often a line refreshes: 15m, 1h, 3h, 6h, or "default" for the setting for every line.
    Every {
        line: String,
        interval: Option<String>,
    },
    /// Put a line where another is among its carrier's, or a carrier where another is.
    Move(edit::MoveArgs),
    /// A line's low-quota alerts and renewal reminder.
    Alerts(edit::AlertsArgs),
    /// The Home page's groups: tabs of line and bundle cards to glance at together.
    #[command(visible_alias = "tabs")]
    Groups {
        #[command(subcommand)]
        command: Option<edit::GroupsCommand>,
    },
    /// Show the settings, or change one.
    Settings {
        #[command(subcommand)]
        change: Option<edit::SettingsCommand>,
    },
    /// Save lines to an export file, their passwords sealed with a passphrase.
    Export(transfer::ExportArgs),
    /// Take in lines from an export file.
    Import(transfer::ImportArgs),
    /// Save a PDF report of every line.
    Report(transfer::ReportArgs),
    /// Widgets for a phone's Home Screen, drawn by Klue Server.
    #[command(visible_alias = "widget")]
    Widgets {
        #[command(subcommand)]
        command: Option<widget::WidgetsCommand>,
    },
    /// Klue Server: its health, devices, sub keys, settings and log.
    #[command(subcommand)]
    Server(server::ServerCommand),
    /// Where klue-cli finds the lines, and how that's going.
    Status,
    /// Klue's notice, which is accepted once before Klue signs in to carriers from this computer.
    Notice {
        /// Accept it without asking.
        #[arg(long)]
        accept: bool,
    },
    /// Print klue-cli's version.
    Version,
}

/// "on" or "off".
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Switch {
    #[value(alias = "yes", alias = "true")]
    On,
    #[value(alias = "no", alias = "false")]
    Off,
}

impl Switch {
    pub fn on(self) -> bool {
        self == Switch::On
    }
}

/// Why a command failed, and the exit code that says so.
#[derive(Debug)]
pub enum Fail {
    /// Something named that isn't there, or can't be done as asked: 2.
    Usage(String),
    /// Something this server key isn't allowed to do: 3.
    NotAllowed(String),
    /// Nothing answers: the server, or the internet here: 4.
    Unreachable(String),
    /// Anything else: 1.
    Other(String),
    /// Done in part, its output printed already (some lines didn't refresh): 1. In JSON the
    /// output says which parts failed, so no error object follows it.
    Partly(String),
}

impl Fail {
    pub fn usage(text: impl Into<String>) -> Fail {
        Fail::Usage(text.into())
    }

    pub fn other(text: impl Into<String>) -> Fail {
        Fail::Other(text.into())
    }

    /// A carrier sign-in that failed: unreachable when the carrier or the internet is.
    pub fn fetch(e: &klue_core::error::FetchError) -> Fail {
        use klue_core::error::FetchError as F;
        let words = text::fetch_error(e);
        match e {
            F::Network(_) => Fail::Unreachable(words),
            F::InvalidNumber(_) | F::Unsupported | F::AlreadyAdded { .. } => Fail::Usage(words),
            _ => Fail::Other(words),
        }
    }

    fn code(&self) -> u8 {
        match self {
            Fail::Usage(_) => 2,
            Fail::NotAllowed(_) => 3,
            Fail::Unreachable(_) => 4,
            Fail::Other(_) | Fail::Partly(_) => 1,
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Fail::Usage(_) => "usage",
            Fail::NotAllowed(_) => "not_allowed",
            Fail::Unreachable(_) => "unreachable",
            Fail::Other(_) | Fail::Partly(_) => "failed",
        }
    }

    pub fn text(&self) -> &str {
        match self {
            Fail::Usage(t) | Fail::NotAllowed(t) | Fail::Unreachable(t) | Fail::Other(t) | Fail::Partly(t) => t,
        }
    }
}

impl From<klue_client::Error> for Fail {
    fn from(e: klue_client::Error) -> Self {
        use klue_client::Error as E;
        match e {
            E::Unreachable(detail) => Fail::Unreachable(format!("Klue Server can't be reached: {detail}")),
            E::Offline => Fail::Unreachable("This computer isn't connected to the internet.".into()),
            E::WrongServer => Fail::Unreachable("Something else answers at the server's address: its certificate isn't the key's.".into()),
            E::WrongKey => Fail::Other("Klue Server didn't take the key: it was replaced, or revoked if it was a sub key.".into()),
            E::NotAllowed => Fail::NotAllowed(NOT_ALLOWED.into()),
            E::Fetch(e) => Fail::fetch(&e),
            E::Server(detail) => Fail::Other(format!("Klue Server said: {detail}")),
        }
    }
}

/// What a sub key is told when it asks for more than it may.
pub const NOT_ALLOWED: &str = "This server key is a sub key: it shows some lines, and can't change them or the server's settings.";

pub type Result<T> = std::result::Result<T, Fail>;

/// What every command gets: where the lines are, and how to print.
pub struct Ctx {
    pub backend: backend::Backend,
    pub json: bool,
}

impl Ctx {
    /// Prints `value` as JSON.
    pub fn json(&self, value: &impl serde::Serialize) {
        match serde_json::to_string_pretty(value) {
            Ok(text) => println!("{text}"),
            Err(e) => eprintln!("klue-cli: can't write JSON: {e}"),
        }
    }

    /// Prints what was done: `value` with `"ok": true` as JSON, or `words`.
    pub fn done(&self, value: serde_json::Value, words: &str) {
        if self.json {
            let mut value = value;
            value["ok"] = serde_json::json!(true);
            self.json(&value);
        } else {
            println!("{words}");
        }
    }
}

fn main() -> ExitCode {
    // `klue` on its own is the app; `klue-cli` on its own lists the lines.
    if let Some(args) = open::asked() {
        return match open::app(&args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("klue: couldn't open Klue: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let cli = Cli::parse();
    // Quiet unless asked: what goes wrong is told as the command's answer.
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        EnvFilter::new(match cli.verbose {
            0 => "off",
            1 => "klue_cli=info,klue_engine=info,klue_core=info,klue_client=info",
            _ => "klue_cli=debug,klue_engine=debug,klue_core=debug,klue_client=debug",
        })
    });
    tracing_subscriber::fmt().with_env_filter(filter).with_writer(std::io::stderr).init();

    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("klue-cli: {e}");
            return ExitCode::FAILURE;
        }
    };
    let json = cli.json;
    match runtime.block_on(run(cli)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(fail) => {
            if json && !matches!(fail, Fail::Partly(_)) {
                println!("{}", serde_json::json!({ "error": { "kind": fail.kind(), "message": fail.text() } }));
            } else {
                eprintln!("klue-cli: {}", fail.text());
            }
            ExitCode::from(fail.code())
        }
    }
}

async fn run(cli: Cli) -> Result<()> {
    let command = cli.command.unwrap_or(Command::Lines { all: false });
    if let Command::Version = command {
        if cli.json {
            println!("{}", serde_json::json!({ "version": VERSION }));
        } else {
            println!("klue-cli {VERSION}");
        }
        return Ok(());
    }
    // An empty KLUE_KEY or KLUE_ADDRESS is as good as none.
    let given = |v: Option<String>| v.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let pick = backend::Pick { demo: cli.demo, key: given(cli.key), address: given(cli.address) };
    // Connecting klue-cli to a server is done before there's one to work with.
    if let Command::Server(server::ServerCommand::Connect(args)) = &command {
        return server::connect(&pick, args, cli.json).await;
    }
    if let Command::Server(server::ServerCommand::Disconnect) = &command {
        return server::disconnect(cli.json);
    }
    let ctx = Ctx { backend: backend::Backend::pick(&pick).await?, json: cli.json };
    match command {
        Command::Lines { all } => lines::list(&ctx, all).await,
        Command::Show { line } => lines::show(&ctx, &line).await,
        Command::Refresh { lines } => lines::refresh(&ctx, &lines).await,
        Command::Stats(args) => stats::run(&ctx, &args).await,
        Command::Add(args) => add::run(&ctx, &args).await,
        Command::Rename { line, name } => edit::rename(&ctx, &line, &name).await,
        Command::Archive { line } => edit::archive(&ctx, &line, true).await,
        Command::Unarchive { line } => edit::archive(&ctx, &line, false).await,
        Command::Remove { line, yes } => edit::remove(&ctx, &line, yes).await,
        Command::Main { line, bundle } => edit::main_bundle(&ctx, &line, bundle.as_deref()).await,
        Command::Every { line, interval } => edit::every(&ctx, &line, interval.as_deref()).await,
        Command::Move(args) => edit::move_(&ctx, &args).await,
        Command::Alerts(args) => edit::alerts(&ctx, &args).await,
        Command::Groups { command } => edit::groups(&ctx, command.as_ref()).await,
        Command::Settings { change } => edit::settings(&ctx, change.as_ref()).await,
        Command::Export(args) => transfer::export(&ctx, &args).await,
        Command::Import(args) => transfer::import(&ctx, &args).await,
        Command::Report(args) => transfer::report(&ctx, &args).await,
        Command::Widgets { command } => widget::run(&ctx, command.as_ref().unwrap_or(&widget::WidgetsCommand::List)).await,
        Command::Server(command) => server::run(&ctx, &command).await,
        Command::Status => lines::status(&ctx).await,
        Command::Notice { accept } => notice::run(&ctx, accept).await,
        Command::Version => Ok(()),
    }
}
