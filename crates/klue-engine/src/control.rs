//! Requests from klue-cli to the Klue app open on the same computer. With the app open, the
//! CLI asks it rather than writing the same data itself, and the app does what was asked the
//! way its own windows would, so they show it at once.
//!
//! They come over the app's single-instance socket ([`SOCKET`]), a line at a time. The app
//! keeps a token in a file only this computer's user can read ([`TOKEN_FILE`]), and each side
//! proves it has it without sending it, so another user of the computer can neither ask
//! anything nor, by taking the socket's name while Klue is closed, hear what the CLI asks:
//!
//! 1. the CLI sends [`hello`] with a nonce;
//! 2. the app answers [`greeting`]: proof it has the token, and a nonce of its own;
//! 3. the CLI checks it ([`check_greeting`]) and sends the request ([`line`]) with its proof;
//! 4. the app checks that ([`read`]) and answers with one line, the [`Reply`] as JSON.
//!
//! An app from before 0.8 doesn't know these lines: it shows its window and closes the
//! connection without a word.

use std::{collections::BTreeSet, io::Write, path::Path};

use sha2::{Digest, Sha256};

use klue_core::{
    FetchError, LineType, Usage,
    store::{AppData, Clock, Lang, Theme},
    transfer,
};
use serde::{Deserialize, Serialize};

use crate::{
    Engine, Op,
    remote::{AddRequest, OthersRequest, VerifyRequest},
};

/// The app's single-instance socket: a local socket, a named pipe on Windows.
pub const SOCKET: &str = "io.github.karimawi.klue.sock";
/// Where the open app keeps its token, in Klue's data folder.
pub const TOKEN_FILE: &str = "control-token";
const HELLO: &str = "control-hello ";
const REQUEST: &str = "control ";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Request {
    /// The lines, Home tabs and settings, and what's refreshing.
    Data,
    /// Changes, as the windows make them.
    Ops { ops: Vec<Op> },
    /// This computer's own settings; `None` leaves one as it is.
    Personal {
        #[serde(default)]
        theme: Option<Theme>,
        #[serde(default)]
        lang: Option<Lang>,
        #[serde(default)]
        clock: Option<Clock>,
    },
    /// Refreshes these lines, or every line, and answers once they're done.
    Refresh { ids: Option<Vec<String>> },
    Verify { request: VerifyRequest },
    Others { request: OthersRequest },
    Add { request: Box<AddRequest> },
    /// An export file of these lines, with their passwords sealed when there's a passphrase.
    Export { ids: Vec<String>, passphrase: Option<String> },
    Import { lines: Vec<(transfer::Line, Option<String>)> },
    /// Klue's notice was read and accepted at klue-cli, as it is in the app's window.
    Accept,
}

impl Request {
    /// What's asked, for the log: never what it carries, which can be a password.
    pub fn name(&self) -> &'static str {
        match self {
            Request::Data => "data",
            Request::Ops { .. } => "changes",
            Request::Personal { .. } => "this computer's settings",
            Request::Refresh { .. } => "refresh",
            Request::Verify { .. } => "sign in",
            Request::Others { .. } => "other lines on an account",
            Request::Add { .. } => "add a line",
            Request::Export { .. } => "export",
            Request::Import { .. } => "import",
            Request::Accept => "accept the notice",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "snake_case")]
pub enum Reply {
    /// `accepted`: whether this version's notice has been accepted, which sign-ins wait for.
    Data { data: AppData, refreshing: BTreeSet<String>, offline: bool, demo: bool, accepted: bool },
    Done,
    Usage { usage: Box<Usage> },
    Others { lines: Vec<(LineType, Usage)> },
    Added { id: String },
    /// The export file, as its text.
    Export { file: String },
    Imported { ids: Vec<String> },
    /// Signing in to the carrier failed.
    Failed { error: FetchError },
    /// Not done, and why: a wrong token, a request this app can't read, or one it can't do.
    Refused { reason: String },
}

/// Why a sign-in is refused until the notice is accepted.
pub const NOTICE_DUE: &str = "Klue's notice hasn't been accepted on this computer yet, and Klue signs in to carriers only once it is.";

/// Does what's asked, as the windows would.
pub async fn answer(engine: &Engine, request: Request) -> Reply {
    // As in the windows, nothing signs in to a carrier before the notice is accepted.
    let signs_in = matches!(request, Request::Refresh { .. } | Request::Verify { .. } | Request::Others { .. } | Request::Add { .. });
    if signs_in && !engine.notice_accepted() {
        return Reply::Refused { reason: NOTICE_DUE.into() };
    }
    match request {
        Request::Data => {
            let snap = engine.snapshot();
            Reply::Data { data: snap.data, refreshing: snap.refreshing, offline: snap.offline, demo: snap.demo, accepted: engine.notice_accepted() }
        }
        Request::Accept => {
            engine.accept_notice();
            Reply::Done
        }
        Request::Ops { ops } => {
            for op in ops {
                engine.apply(op);
            }
            Reply::Done
        }
        Request::Personal { theme, lang, clock } => {
            engine.update(|d| {
                if let Some(theme) = theme {
                    d.settings.set_theme(theme);
                }
                if let Some(lang) = lang {
                    d.settings.lang = lang;
                }
                if let Some(clock) = clock {
                    d.settings.clock = clock;
                }
            });
            Reply::Done
        }
        Request::Refresh { ids: None } => {
            engine.refresh_all().await;
            Reply::Done
        }
        Request::Refresh { ids: Some(ids) } => {
            for id in ids {
                engine.refresh(&id, true).await;
            }
            Reply::Done
        }
        Request::Verify { request: r } => match engine.verify(r.carrier, r.line, &r.number, &r.password).await {
            Ok(usage) => Reply::Usage { usage: Box::new(usage) },
            Err(error) => Reply::Failed { error },
        },
        Request::Others { request: r } => Reply::Others { lines: engine.other_lines(r.carrier, r.line, &r.number, &r.own, &r.password).await },
        Request::Add { request: r } => match engine.add_account(r.carrier, r.line, &r.number, &r.password, r.nickname, r.usage) {
            Ok(id) => Reply::Added { id },
            Err(error) => Reply::Failed { error },
        },
        Request::Export { ids, passphrase } => match engine.export(&ids, passphrase.as_deref()) {
            Ok(file) => Reply::Export { file: String::from_utf8_lossy(&file).into_owned() },
            Err(e) => Reply::Refused { reason: e.to_string() },
        },
        Request::Import { lines } => Reply::Imported { ids: engine.import(lines) },
    }
}

/// A new token for this run of the app, in `dir` where only this user can read it.
pub fn new_token(dir: &Path) -> std::io::Result<String> {
    let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    let tmp = dir.join(format!("{TOKEN_FILE}.tmp"));
    let _ = std::fs::remove_file(&tmp);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&tmp)?.write_all(token.as_bytes())?;
    std::fs::rename(&tmp, dir.join(TOKEN_FILE))?;
    Ok(token)
}

/// The open app's token, as the CLI finds it.
pub fn token(dir: &Path) -> Option<String> {
    std::fs::read_to_string(dir.join(TOKEN_FILE)).ok().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

/// A fresh random nonce.
pub fn nonce() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// The CLI's first line.
pub fn hello(nonce: &str) -> String {
    format!("{HELLO}{nonce}\n")
}

/// The CLI's nonce, when `line` is a [`hello`].
pub fn is_hello(line: &str) -> Option<&str> {
    line.trim_end().strip_prefix(HELLO).filter(|n| !n.is_empty() && !n.contains(' '))
}

/// The app's answer to a hello with `nonce`: its proof, and its own nonce for the CLI's.
pub fn greeting(token: &str, nonce: &str, own: &str) -> String {
    format!("{} {own}\n", proof("app", token, nonce))
}

/// The app's nonce, when its greeting proves it has the token the CLI read.
pub fn check_greeting(line: &str, token: &str, nonce: &str) -> Option<String> {
    let (given, own) = line.trim_end().split_once(' ')?;
    (same(given.as_bytes(), proof("app", token, nonce).as_bytes()) && !own.is_empty()).then(|| own.to_string())
}

/// The request, with the CLI's proof for the app's nonce.
pub fn line(token: &str, nonce: &str, request: &Request) -> String {
    format!("{REQUEST}{} {}\n", proof("cli", token, nonce), serde_json::to_string(request).expect("requests serialize"))
}

/// The request in `line`, when it proves the CLI has `token` for the app's `nonce`;
/// otherwise why it's refused, for [`Reply::Refused`].
pub fn read(line: &str, token: &str, nonce: &str) -> Result<Request, String> {
    let (given, json) = line.trim_end().strip_prefix(REQUEST).and_then(|rest| rest.split_once(' ')).ok_or("not a request")?;
    if !same(given.as_bytes(), proof("cli", token, nonce).as_bytes()) {
        return Err("wrong token".into());
    }
    serde_json::from_str(json).map_err(|e| format!("this Klue can't read the request ({e}); are Klue and klue-cli the same version?"))
}

/// What shows a side has the token: a hash of it with the other side's nonce, and with who's
/// proving, so one side's proof can't stand in for the other's.
fn proof(who: &str, token: &str, nonce: &str) -> String {
    let hash = Sha256::new().chain_update(b"klue-control\0").chain_update(who).chain_update(b"\0").chain_update(token).chain_update(b"\0").chain_update(nonce).finalize();
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

/// Compares without stopping at the first difference, so timing tells nothing.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use klue_core::store::{Secrets, Store};

    use super::*;

    #[test]
    fn both_sides_prove_they_have_the_token_without_sending_it() {
        let token = "t0k3n";
        // The CLI says hello; the app proves it has the token.
        let cli = nonce();
        let hi = hello(&cli);
        assert_eq!(is_hello(&hi), Some(cli.as_str()));
        assert_eq!(is_hello("show\n"), None);
        let app = nonce();
        let greeted = greeting(token, &cli, &app);
        assert!(!greeted.contains(token));
        assert_eq!(check_greeting(&greeted, token, &cli), Some(app.clone()));
        // Something else on the socket's name can't.
        assert_eq!(check_greeting(&greeting("guess", &cli, &app), token, &cli), None);
        assert_eq!(check_greeting(&greeting(token, "other", &app), token, &cli), None);
        assert_eq!(check_greeting("", token, &cli), None);
        // Then the CLI's request, for the app's nonce only.
        let request = Request::Refresh { ids: Some(vec!["a".into()]) };
        let sent = line(token, &app, &request);
        assert!(!sent.contains(token) && sent.ends_with('\n'));
        assert_eq!(read(&sent, token, &app), Ok(request.clone()));
        let refused = Err("wrong token".to_string());
        assert_eq!(read(&sent, "t0k3m", &app), refused);
        assert_eq!(read(&sent, token, &nonce()), refused, "a request heard once can't be sent again");
        assert_eq!(read(&line(token, &cli, &request), token, &app), refused);
        // The app's own proof can't pass for the CLI's.
        let app_proof = greeting(token, &app, "x");
        let forged = format!("control {} {}", app_proof.split(' ').next().unwrap(), serde_json::to_string(&request).unwrap());
        assert_eq!(read(&forged, token, &app), refused);
        let unknown = format!("control {} {{\"ask\":\"fly\"}}", line(token, &app, &request).split(' ').nth(1).unwrap());
        assert!(read(&unknown, token, &app).is_err_and(|why| why.contains("can't read the request")));
    }

    #[test]
    fn the_token_is_kept_for_this_user_only() {
        let dir = std::env::temp_dir().join(format!("klue-control-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = new_token(&dir).unwrap();
        let second = new_token(&dir).unwrap();
        assert_ne!(first, second);
        assert_eq!(token(&dir), Some(second));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(dir.join(TOKEN_FILE)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn the_app_answers_as_its_windows_would() {
        let dir = std::env::temp_dir().join(format!("klue-control-{}", uuid::Uuid::new_v4()));
        let engine = Engine::new(Store::open(&dir).unwrap(), Box::new(Secrets::new()), true, "0.8.0");
        let Reply::Data { data, demo: true, .. } = answer(&engine, Request::Data).await else { panic!("data") };
        let id = data.accounts[0].id.clone();
        assert_eq!(answer(&engine, Request::Ops { ops: vec![Op::Rename { id: id.clone(), nickname: "Home".into() }] }).await, Reply::Done);
        assert_eq!(answer(&engine, Request::Personal { theme: None, lang: Some(Lang::Ar), clock: Some(Clock::H12) }).await, Reply::Done);
        let Reply::Data { data, .. } = answer(&engine, Request::Data).await else { panic!("data") };
        assert_eq!(data.account(&id).and_then(|a| a.nickname.as_deref()), Some("Home"));
        assert_eq!((data.settings.lang, data.settings.clock), (Lang::Ar, Clock::H12));
        // Through JSON, as it travels.
        let reply: Reply = serde_json::from_str(&serde_json::to_string(&answer(&engine, Request::Export { ids: vec![id], passphrase: None }).await).unwrap()).unwrap();
        let Reply::Export { file } = reply else { panic!("export") };
        assert_eq!(transfer::Export::parse(file.as_bytes()).unwrap().lines.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn nothing_signs_in_before_the_notice_is_accepted() {
        let dir = std::env::temp_dir().join(format!("klue-control-{}", uuid::Uuid::new_v4()));
        let engine = Engine::new(Store::open(&dir).unwrap(), Box::new(Secrets::new()), false, "0.8.0");
        let Reply::Data { accepted: false, .. } = answer(&engine, Request::Data).await else { panic!("not accepted yet") };
        assert_eq!(answer(&engine, Request::Refresh { ids: Some(Vec::new()) }).await, Reply::Refused { reason: NOTICE_DUE.into() });
        assert_eq!(answer(&engine, Request::Accept).await, Reply::Done);
        let Reply::Data { accepted: true, data, .. } = answer(&engine, Request::Data).await else { panic!("accepted") };
        assert_eq!(data.settings.accepted_disclaimer.as_deref(), Some("0.8.0"));
        assert_eq!(answer(&engine, Request::Refresh { ids: Some(Vec::new()) }).await, Reply::Done);
        let _ = std::fs::remove_dir_all(dir);
    }
}
