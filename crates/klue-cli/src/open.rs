//! `klue` in a terminal: klue-cli by its short name (a link to it on macOS, a copy on
//! Windows). On its own it opens the app.

use std::{path::PathBuf, process::Command};

use klue_engine::launch;

/// The app's flags, when this was typed as `klue` with nothing for klue-cli.
pub fn asked() -> Option<Vec<String>> {
    let mut args = std::env::args();
    let name = PathBuf::from(args.next()?);
    let short = name.file_stem().is_some_and(|n| n.eq_ignore_ascii_case("klue"));
    let args: Vec<String> = args.collect();
    (short && launch::opens_the_app(&args)).then_some(args)
}

/// Opens the app, or brings it forward when it's open.
pub fn app(args: &[String]) -> std::io::Result<()> {
    let app = program()?;
    let mut command;
    if cfg!(target_os = "macos") {
        // Klue.app/Contents/MacOS/klue: opened as Finder does, not as a program in this
        // terminal.
        let bundle = app.ancestors().nth(3).filter(|b| b.extension().is_some_and(|e| e == "app"));
        command = Command::new("open");
        command.arg(bundle.unwrap_or(&app));
        if !args.is_empty() {
            command.arg("--args");
        }
    } else {
        command = Command::new(&app);
    }
    command.args(args).spawn().map(|_| ())
}

/// The app's program file.
fn program() -> std::io::Result<PathBuf> {
    let missing = || std::io::Error::new(std::io::ErrorKind::NotFound, "its program file isn't where it was; open Klue once from its folder");
    #[cfg(windows)]
    let app = windows_registry::CURRENT_USER.open(launch::APP_PATHS).and_then(|key| key.get_string("")).map(PathBuf::from).map_err(|_| missing())?;
    #[cfg(not(windows))]
    let app = std::fs::canonicalize(std::env::current_exe()?)?.with_file_name("klue");
    if app.is_file() { Ok(app) } else { Err(missing()) }
}
