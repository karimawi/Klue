//! Klue desktop app.
//!
//! Flags: `--demo` (or `KLUE_DEMO=1`), `--minimized` (start in the tray), `--quick-view`
//! (open the tray popup), `--debug` (log everything, with a console). `KLUE_DEBUG_DIR=<dir>`
//! saves raw carrier responses with secrets redacted.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod about;
mod app;
mod assets;
mod autostart;
mod console;
mod i18n;
mod install;
mod instance;
mod notify;
mod product;
mod server;
mod shared;
mod sound;
mod systray;
mod theme;
mod ui;
mod updater;

use klue_core::store::Store;
use tracing_subscriber::{EnvFilter, layer::SubscriberExt, util::SubscriberInitExt};

fn main() -> iced::Result {
    let args: Vec<String> = std::env::args().collect();
    // `klue lines` and the like are klue-cli's, which comes along. (On Windows and macOS,
    // `klue` in a terminal is klue-cli already.)
    #[cfg(unix)]
    if !klue_engine::launch::opens_the_app(&args[1..]) {
        hand_to_cli(&args[1..]);
    }
    // --debug logs everything, minus iced/winit window dumps (icon pixels included),
    // cosmic-text layout timings and the HTTP pool's every reused connection (the server's
    // log is fetched every two seconds). RUST_LOG overrides it.
    let debug = args.iter().any(|a| a == "--debug");
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        EnvFilter::new(if debug { "debug,klue=trace,klue_core=trace,iced_winit=warn,winit=warn,cosmic_text=info,hyper_util=info" } else { "klue=info,klue_core=info" })
    });
    tracing_subscriber::registry().with(filter).with(tracing_subscriber::fmt::layer()).with(debug.then_some(console::Capture)).init();
    if debug {
        console::enable();
        tracing::info!("Klue {} started with --debug", about::VERSION);
    }

    let demo = args.iter().any(|a| a == "--demo") || std::env::var_os("KLUE_DEMO").is_some();
    let minimized = args.iter().any(|a| a == "--minimized");
    let quick_view = args.iter().any(|a| a == "--quick-view");

    // Started by an update: wait for the old instance to exit.
    if args.iter().any(|a| a == "--after-update") {
        if !instance::wait_until_gone(std::time::Duration::from_secs(30)) {
            tracing::warn!("the old Klue is still running after an update");
        }
        updater::cleanup();
        updater::update_cli();
    }

    // A second launch brings the running one forward.
    if !demo && matches!(instance::claim(quick_view), instance::Start::Second) {
        tracing::info!("Klue is already running; showing it");
        return Ok(());
    }

    let store = if demo { Store::open(std::env::temp_dir().join("klue-demo")) } else { Store::open_default() };
    let store = match store {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("can't open the data directory: {e}");
            std::process::exit(1);
        }
    };
    notify::init(store.dir());
    if !demo {
        install::register();
    }
    let dir = store.dir().to_path_buf();
    let shared = shared::new(store, demo);
    if !demo {
        instance::serve(shared.clone(), &dir);
    }
    // Connected to Klue Server: the lines are there, and this copy follows it.
    server::resume(&shared, &dir);
    app::run(shared, minimized || quick_view, quick_view, debug)
}

/// Becomes klue-cli, which is next to this program, in the same terminal.
#[cfg(unix)]
fn hand_to_cli(args: &[String]) -> ! {
    use std::os::unix::process::CommandExt;
    let cli = std::env::current_exe().and_then(std::fs::canonicalize).map(|exe| exe.with_file_name("klue-cli"));
    let e = match cli {
        Ok(cli) => std::process::Command::new(cli).arg0("klue").args(args).exec(),
        Err(e) => e,
    };
    eprintln!("klue: couldn't start klue-cli, which should be next to Klue: {e}");
    std::process::exit(1);
}
