//! Export files and reports: what the app's Export, Import and Save report do.

use std::{
    io::{IsTerminal, Read, Write},
    path::{Path, PathBuf},
};

use clap::{Args, ValueEnum};
use klue_core::{
    store::Account,
    transfer::{self, Export, TransferError},
};
use klue_engine::remote::ReportPeriod;
use serde_json::json;

use crate::{
    Ctx, Fail, NOT_ALLOWED, Result, ask,
    backend::interactive,
    edit::LangArg,
    find::{self, Prefer},
    lines::plural,
    text,
};

#[derive(Args, Debug)]
pub struct ExportArgs {
    /// The lines to export; every line, archived ones too, if none are named.
    lines: Vec<String>,
    /// The file to write; "-" writes to standard output. In this folder, named after the
    /// line or the day, if left out.
    #[arg(long, short, value_name = "FILE")]
    output: Option<PathBuf>,
    /// Leave the passwords out: the lines can then only join lines that are there already.
    #[arg(long, conflicts_with = "passphrase_stdin")]
    no_passwords: bool,
    /// Read the passphrase that seals the passwords from standard input.
    #[arg(long)]
    passphrase_stdin: bool,
    /// Replace the file if it's there.
    #[arg(long, short)]
    force: bool,
}

#[derive(Args, Debug)]
pub struct ImportArgs {
    /// An export file (.klue); "-" reads standard input.
    file: PathBuf,
    /// Read the passphrase from standard input.
    #[arg(long)]
    passphrase_stdin: bool,
    /// Don't open the passwords: lines that are here already take the file's history, and
    /// new ones are left out.
    #[arg(long, conflicts_with = "passphrase_stdin")]
    no_passwords: bool,
}

#[derive(Args, Debug)]
pub struct ReportArgs {
    /// The PDF to write; "-" writes to standard output. klue-report-<date>.pdf in this folder
    /// if left out.
    #[arg(long, short, value_name = "FILE")]
    output: Option<PathBuf>,
    /// How far back it looks: each line's cycle so far, the last 7 days or the last 30.
    #[arg(long, value_enum, default_value = "cycle")]
    period: PeriodArg,
    /// Its language; the app's if left out.
    #[arg(long, value_enum)]
    lang: Option<LangArg>,
    /// Replace the file if it's there.
    #[arg(long, short)]
    force: bool,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum PeriodArg {
    Cycle,
    Week,
    Month,
}

pub async fn export(ctx: &Ctx, args: &ExportArgs) -> Result<()> {
    let view = ctx.backend.view().await?;
    let accounts: Vec<&Account> = if args.lines.is_empty() {
        view.data.accounts.iter().collect()
    } else {
        let mut picked: Vec<&Account> = Vec::new();
        for name in &args.lines {
            let a = find::line(&view, name, Prefer::Live)?;
            if !picked.iter().any(|p| p.id == a.id) {
                picked.push(a);
            }
        }
        picked
    };
    if accounts.is_empty() {
        return Err(Fail::usage("There are no lines to export."));
    }
    let passphrase = if args.no_passwords {
        None
    } else if !args.passphrase_stdin && !interactive() {
        return Err(Fail::usage("The passwords are sealed with a passphrase: pipe one in with --passphrase-stdin, or leave them out with --no-passwords."));
    } else {
        let p = ask::new_secret(&format!("A passphrase to seal the passwords with ({} characters at least)", transfer::MIN_PASSPHRASE), args.passphrase_stdin, "--passphrase-stdin")?;
        if p.chars().count() < transfer::MIN_PASSPHRASE {
            return Err(Fail::usage(format!("The passphrase needs {} characters at least.", transfer::MIN_PASSPHRASE)));
        }
        Some(p)
    };
    let name = match accounts.as_slice() {
        [one] => format!("klue-{}-{}.{}", format!("{:?}", one.carrier).to_lowercase(), one.number, transfer::EXTENSION),
        _ => format!("klue-numbers-{}.{}", chrono::Local::now().format("%Y-%m-%d"), transfer::EXTENSION),
    };
    let ids: Vec<String> = accounts.iter().map(|a| a.id.clone()).collect();
    let count = ids.len();
    let asked = passphrase.is_some();
    let bytes = ctx.backend.export(&view, ids, passphrase).await?;
    // Klue may not have every password: one that didn't reach this computer's credential store.
    let sealed = if asked { transfer::Export::parse(&bytes).map(|e| e.lines.iter().filter(|l| l.has_password()).count()).unwrap_or(count) } else { 0 };
    let path = save(args.output.as_deref(), &name, &bytes, args.force)?;
    if let Some(path) = path {
        let passwords = match (asked, count) {
            (false, 1) => "without its password".to_string(),
            (false, _) => "without their passwords".to_string(),
            (true, 1) if sealed == 1 => "its password sealed with the passphrase".to_string(),
            (true, 1) => "without its password, which Klue doesn't have".to_string(),
            (true, _) if sealed == count => "their passwords sealed with the passphrase".to_string(),
            (true, _) if sealed == 0 => "without their passwords, which Klue doesn't have".to_string(),
            (true, _) => format!("{sealed} of their passwords sealed with the passphrase (Klue doesn't have the others)"),
        };
        ctx.done(json!({ "file": path, "lines": count, "passwords": sealed }), &format!("Saved {count} line{} to {}, {passwords}.", plural(count), path.display()));
    }
    Ok(())
}

pub async fn import(ctx: &Ctx, args: &ImportArgs) -> Result<()> {
    let bytes = if args.file.as_os_str() == "-" {
        let mut bytes = Vec::new();
        std::io::stdin().read_to_end(&mut bytes).map_err(|e| Fail::other(format!("Couldn't read standard input: {e}")))?;
        bytes
    } else {
        std::fs::read(&args.file).map_err(|e| Fail::usage(format!("Couldn't read {}: {e}", args.file.display())))?
    };
    let export = Export::parse(&bytes).map_err(|e| match e {
        TransferError::TooNew => Fail::usage("This file comes from a newer Klue: update klue-cli to take it in."),
        _ => Fail::usage("This isn't a Klue export file."),
    })?;
    let view = ctx.backend.view().await?;
    if view.access.is_some() {
        return Err(Fail::NotAllowed(NOT_ALLOWED.into()));
    }
    if view.stale.is_some() {
        return Err(Fail::Unreachable("Klue Server can't be reached, so nothing can be taken in now.".into()));
    }
    let sealed = export.lines.iter().any(|l| l.has_password());
    let passwords = if sealed && !args.no_passwords {
        if !args.passphrase_stdin && !interactive() {
            return Err(Fail::usage("The file's passwords are sealed: pipe the passphrase in with --passphrase-stdin, or take the lines in without them with --no-passwords."));
        }
        let mut tries = 0;
        loop {
            let passphrase = ask::secret("The file's passphrase", args.passphrase_stdin, "--passphrase-stdin")?;
            let opened = tokio::task::block_in_place(|| export.passwords(&passphrase));
            match opened {
                Ok(passwords) => break passwords,
                Err(TransferError::WrongPassphrase) if !args.passphrase_stdin && tries < 2 => {
                    tries += 1;
                    eprintln!("That isn't the passphrase. Try again.");
                }
                Err(TransferError::WrongPassphrase) => return Err(Fail::usage("The passphrase is wrong.")),
                Err(e) => return Err(Fail::other(format!("The passwords couldn't be opened: {e}."))),
            }
        }
    } else {
        vec![None; export.lines.len()]
    };
    let here = |l: &transfer::Line| view.data.accounts.iter().any(|a| l.is(a));
    let total = export.lines.len();
    let mut lines = Vec::new();
    let mut unreadable = 0;
    for (line, password) in export.lines.into_iter().zip(passwords) {
        if !line.carrier.supports_line(line.line) && !here(&line) {
            unreadable += 1;
            continue;
        }
        lines.push((line, password));
    }
    let left_out = lines.iter().filter(|(l, p)| !here(l) && p.is_none()).count();
    let (added, merged, lost) = ctx.backend.import(&view, lines).await?;
    let mut said = format!("Added {added} line{}", plural(added));
    if merged > 0 {
        said.push_str(&format!("; {merged} {} here already and took the file's history", if merged == 1 { "was" } else { "were" }));
    }
    said.push('.');
    if left_out > 0 {
        let why = match (sealed && args.no_passwords, left_out == 1) {
            (true, true) => "its password wasn't opened",
            (true, false) => "their passwords weren't opened",
            (false, true) => "the file has no password for it",
            (false, false) => "the file has no passwords for them",
        };
        said.push_str(&format!(" {left_out} new line{} {} left out: {why}.", plural(left_out), if left_out == 1 { "was" } else { "were" }));
    }
    if unreadable > 0 {
        said.push_str(&format!(" {unreadable} line{} of a kind Klue can't read yet {} left out.", plural(unreadable), if unreadable == 1 { "was" } else { "were" }));
    }
    ctx.done(json!({ "lines": total, "added": added, "merged": merged, "left_out": left_out + unreadable }), &said);
    if lost > 0 {
        eprintln!("klue-cli: {}", text::passwords_lost(lost, "import the file"));
    }
    Ok(())
}

pub async fn report(ctx: &Ctx, args: &ReportArgs) -> Result<()> {
    let view = ctx.backend.view().await?;
    let lang = args.lang.map(LangArg::lang).unwrap_or(view.data.settings.lang);
    let period = match args.period {
        PeriodArg::Cycle => ReportPeriod::Cycle,
        PeriodArg::Week => ReportPeriod::Week,
        PeriodArg::Month => ReportPeriod::Month,
    };
    if args.output.as_deref().is_some_and(|p| p.as_os_str() == "-") && std::io::stdout().is_terminal() {
        return Err(Fail::usage("A PDF doesn't belong on the terminal: give a file with --output, or pipe it somewhere."));
    }
    if view.data.accounts.iter().all(|a| a.archived) {
        return Err(Fail::usage("There are no lines to report on."));
    }
    let bytes = ctx.backend.report(&view, lang, period).await?;
    let name = format!("klue-report-{}.pdf", chrono::Local::now().format("%Y-%m-%d"));
    if let Some(path) = save(args.output.as_deref(), &name, &bytes, args.force)? {
        ctx.done(json!({ "file": path, "bytes": bytes.len() }), &format!("Saved the report to {}.", path.display()));
    }
    Ok(())
}

/// Writes `bytes` to `path` (`name` in this folder when there's none), readable only by this
/// user, since it tells about the lines; or to standard output for "-", returning `None`.
/// A file that's there already is only replaced with `force`, or when the person says so.
pub fn save(path: Option<&Path>, name: &str, bytes: &[u8], force: bool) -> Result<Option<PathBuf>> {
    let path = path.map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from(name));
    if path.as_os_str() == "-" {
        let mut out = std::io::stdout().lock();
        out.write_all(bytes).and_then(|_| out.flush()).unwrap_or_else(|e| crate::gone(e));
        return Ok(None);
    }
    let path = if path.is_dir() { path.join(name) } else { path };
    let mut replace = force;
    if path.exists() && !force {
        if !interactive() || !ask::confirm(&format!("{} is there already. Replace it?", path.display()), "")? {
            return Err(Fail::usage(format!("{} is there already: add --force to replace it.", path.display())));
        }
        replace = true;
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true);
    if replace {
        options.create(true).truncate(true);
    } else {
        options.create_new(true);
    }
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&path).map_err(|e| Fail::other(format!("Couldn't write {}: {e}", path.display())))?;
    file.write_all(bytes).map_err(|e| Fail::other(format!("Couldn't write {}: {e}", path.display())))?;
    Ok(Some(path))
}
