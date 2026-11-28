//! Klue Server from the app's side: the link to it, connecting (which sets this computer's
//! own data aside), and switching back. See docs/server.md.

pub mod client;
mod worker;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

use chrono::{DateTime, Utc};
use klue_core::store::{Clock, Lang, Secrets};
use klue_engine::{
    Engine,
    remote::{Health, Key},
};
use serde::{Deserialize, Serialize};

pub use client::{Client, Device, Error};
pub use worker::{Note, RUNTIME, Server, take_notes};

const LINK_FILE: &str = "server.json";
const QUEUE_FILE: &str = "server-queue.json";
/// This computer's own data, set aside while a server holds the lines.
const BACKUP_FILE: &str = "klue.before-server.json";
const DEVICE_FILE: &str = "device-id";
/// The key's secret, in the credential store.
const KEY_ENTRY: &str = "server-key";

/// The server this computer follows, saved next to the data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Link {
    /// `host:port`.
    pub address: String,
    pub fingerprint: String,
    /// Only when this computer has no credential store to keep it in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<String>,
    /// As the server calls itself, for the title bar while it's away.
    pub name: String,
    pub keep_passwords: bool,
    pub connected_at: DateTime<Utc>,
    /// When this computer's own data was set aside, while it's kept.
    #[serde(default)]
    pub backup_at: Option<DateTime<Utc>>,
    /// Where this computer's copy is.
    #[serde(default)]
    pub epoch: Option<String>,
    #[serde(default)]
    pub rev: u64,
    /// The last time the server answered.
    #[serde(default)]
    pub last_seen: Option<DateTime<Utc>>,
}

impl Link {
    fn load(dir: &Path) -> Option<Link> {
        serde_json::from_slice(&std::fs::read(dir.join(LINK_FILE)).ok()?).ok()
    }

    pub fn save(&self, dir: &Path) {
        let path = dir.join(LINK_FILE);
        let Ok(json) = serde_json::to_vec_pretty(self) else {
            return;
        };
        let tmp = dir.join(format!("{LINK_FILE}.tmp"));
        if std::fs::write(&tmp, json).is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
            }
            let _ = std::fs::rename(tmp, path);
        }
    }

    pub fn has_backup(&self, dir: &Path) -> bool {
        self.backup_at.is_some() && dir.join(BACKUP_FILE).exists()
    }
}

static CURRENT: RwLock<Option<Arc<Server>>> = RwLock::new(None);

/// What went wrong, worded for the Settings page.
pub fn describe(e: &Error, lang: Lang) -> String {
    crate::ui::settings::words::error(e, lang)
}

/// The server this computer follows, if any.
pub fn current() -> Option<Arc<Server>> {
    CURRENT.read().ok().and_then(|c| c.clone())
}

fn set_current(server: Option<Arc<Server>>) {
    if let Ok(mut c) = CURRENT.write() {
        *c = server;
    }
}

/// This computer, as the server lists it.
pub fn device(dir: &Path) -> Device {
    let path = dir.join(DEVICE_FILE);
    let id = match std::fs::read_to_string(&path) {
        Ok(id) if !id.trim().is_empty() => id.trim().to_string(),
        _ => {
            let id = uuid::Uuid::new_v4().to_string();
            let _ = std::fs::write(&path, &id);
            id
        }
    };
    let name = hostname::get().ok().and_then(|h| h.into_string().ok()).map(|h| h.trim_end_matches(".local").to_string()).filter(|h| !h.is_empty());
    Device { id, name: name.unwrap_or_else(|| "Klue".into()) }
}

/// Follows the saved server again, when Klue starts.
pub fn resume(engine: &Arc<Engine>, dir: &Path) -> Option<Arc<Server>> {
    let link = Link::load(dir)?;
    if engine.demo {
        return None;
    }
    let secret = link.secret.clone().or_else(|| Secrets::new().get_named(KEY_ENTRY)).unwrap_or_default();
    let client = Client::new(&link.address, &secret, &link.fingerprint, device(dir));
    Some(follow(engine, Server::new(client, link, dir.to_path_buf())))
}

fn follow(engine: &Arc<Engine>, server: Arc<Server>) -> Arc<Server> {
    engine.set_remote(Some(server.clone()));
    server.start(engine.clone());
    set_current(Some(server.clone()));
    server
}

/// Whether the address answers with the key's certificate, and takes the key.
pub async fn check(dir: PathBuf, address: String, key: Key) -> Result<Health, Error> {
    RUNTIME
        .spawn(async move {
            let client = Client::new(&address, &key.secret, &key.fingerprint, device(&dir));
            client.ping().await?;
            client.health().await
        })
        .await
        .map_err(|e| Error::Unreachable(e.to_string()))?
}

#[derive(Debug, Clone)]
pub struct Connect {
    pub address: String,
    pub key: Key,
    /// What to call the server; empty keeps its name.
    pub name: String,
    pub keep_passwords: bool,
    /// This computer's language and clock, for a server with no lines yet.
    pub lang: Lang,
    pub clock: Clock,
}

/// What connecting did.
#[derive(Debug, Clone, PartialEq)]
pub struct Connected {
    pub name: String,
    /// Lines that went to the server, and lines it had already.
    pub added: usize,
    pub merged: usize,
}

/// Copies everything here to the server, sets this computer's own data aside, and follows
/// the server from now on.
pub async fn connect(engine: Arc<Engine>, c: Connect) -> Result<Connected, Error> {
    let dir = engine.data_file().parent().map(Path::to_path_buf).unwrap_or_default();
    let worker_engine = engine.clone();
    let (link, client, connected) = RUNTIME
        .spawn(async move {
            let engine = worker_engine;
            let client = Client::new(&c.address, &c.key.secret, &c.key.fingerprint, device(&dir));
            let health = client.health().await?;

            // Kept as it is, so connecting can be undone exactly.
            let now = Utc::now();
            let backup_at = std::fs::copy(engine.data_file(), dir.join(BACKUP_FILE)).ok().map(|_| now);

            let copy = engine.copy_out();
            let copied = if copy.accounts.is_empty() && copy.groups.iter().all(|g| g.cards.is_empty()) { Default::default() } else { client.copy_in(&copy).await? };

            let mut settings = client.settings().await?;
            if !c.name.trim().is_empty() {
                settings.name = c.name.trim().to_string();
            }
            // A new server speaks the language of the computer that set it up.
            if health.lines == 0 {
                settings.lang = c.lang;
                settings.clock = c.clock;
            }
            let settings = client.put_settings(&settings).await?;

            let sync = client.sync(None, 0).await?;
            engine.apply_sync(&sync);
            if !c.keep_passwords {
                engine.forget_passwords();
            }

            let mut link = Link {
                address: c.address.clone(),
                fingerprint: c.key.fingerprint.clone(),
                secret: None,
                name: settings.name.clone(),
                keep_passwords: c.keep_passwords,
                connected_at: now,
                backup_at,
                epoch: Some(sync.epoch.clone()),
                rev: sync.rev,
                last_seen: Some(now),
            };
            if !Secrets::new().set_named(KEY_ENTRY, &c.key.secret) {
                link.secret = Some(c.key.secret.clone());
            }
            link.save(&dir);
            let connected = Connected { name: settings.name.clone(), added: copied.added, merged: copied.merged };
            Ok::<_, Error>((link, client, connected))
        })
        .await
        .map_err(|e| Error::Unreachable(e.to_string()))??;
    let dir = engine.data_file().parent().map(Path::to_path_buf).unwrap_or_default();
    let server = Server::new(client, link, dir);
    follow(&engine, server);
    Ok(connected)
}

/// Enters the key again (after `klue-server new-key`), keeping everything else.
pub fn change_key(engine: &Arc<Engine>, key: &Key) -> Option<Arc<Server>> {
    let old = current()?;
    let dir = engine.data_file().parent().map(Path::to_path_buf).unwrap_or_default();
    let mut link = old.link();
    old.stop();
    link.fingerprint = key.fingerprint.clone();
    link.secret = None;
    if !Secrets::new().set_named(KEY_ENTRY, &key.secret) {
        link.secret = Some(key.secret.clone());
    }
    link.save(&dir);
    let client = Client::new(&link.address, &key.secret, &key.fingerprint, device(&dir));
    Some(follow(engine, Server::new(client, link, dir)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Back {
    /// The server's lines, passwords, history and settings, as they are now.
    BringHere,
    /// This computer's data from before it connected.
    Restore,
}

/// Stops following the server; this computer refreshes on its own again.
pub async fn switch_back(engine: Arc<Engine>, back: Back, erase: bool) -> Result<(), Error> {
    let Some(server) = current() else {
        return Ok(());
    };
    let dir = engine.data_file().parent().map(Path::to_path_buf).unwrap_or_default();
    let client = server.client.clone();
    // Everything on the server, with the passwords: what's brought here, or the passwords
    // the set-aside data may be missing.
    let copy = RUNTIME.spawn(async move { client.copy_out().await }).await.map_err(|e| Error::Unreachable(e.to_string()))?;
    let copy = match (back, copy) {
        (Back::BringHere, Err(e)) => return Err(e),
        (_, copy) => copy.ok(),
    };

    server.stop();
    engine.set_remote(None);
    match back {
        Back::BringHere => {
            if let Some(copy) = copy {
                engine.replace_with(copy);
            }
        }
        Back::Restore => {
            if std::fs::copy(dir.join(BACKUP_FILE), engine.data_file()).is_ok() {
                engine.reload();
            }
            if let Some(copy) = &copy {
                engine.take_passwords_from(copy);
            }
        }
    }
    if erase {
        let client = server.client.clone();
        if let Ok(Err(e)) = RUNTIME.spawn(async move { client.erase().await }).await {
            tracing::warn!("couldn't erase the server: {e}");
        }
    }
    for file in [LINK_FILE, QUEUE_FILE, BACKUP_FILE] {
        let _ = std::fs::remove_file(dir.join(file));
    }
    Secrets::new().delete_named(KEY_ENTRY);
    set_current(None);
    engine.touch();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_saved_and_read_back() {
        let dir = std::env::temp_dir().join(format!("klue-link-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let link = Link {
            address: "203.0.113.7:8443".into(),
            fingerprint: "fp_0123456789abcdefghij".into(),
            secret: None,
            name: "Home VPS".into(),
            keep_passwords: true,
            connected_at: Utc::now(),
            backup_at: None,
            epoch: Some("e1".into()),
            rev: 42,
            last_seen: None,
        };
        link.save(&dir);
        assert_eq!(Link::load(&dir), Some(link));
        let device = device(&dir);
        assert_eq!(super::device(&dir).id, device.id, "the device keeps its id");
        let _ = std::fs::remove_dir_all(dir);
    }
}
