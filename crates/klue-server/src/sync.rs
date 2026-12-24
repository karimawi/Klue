//! What changed, for the devices: a revision for each change to what they share, and what
//! changed since any revision they hold.
//!
//! The engine doesn't say what it changed, so each of its revisions is compared with the
//! last: lines, their history and statistics, the Home tabs and the shared settings. History
//! is sent as the samples added since a device's revision, and statistics as the days from
//! the first that changed, since they're most of the data.

use std::collections::{BTreeSet, HashMap, VecDeque};

use chrono::{DateTime, NaiveDate, Utc};
use klue_core::{
    history::History,
    stats::Stats,
    store::{Account, AppData, Card, Group},
};
use klue_engine::remote::{SharedSettings, SubKey, Sync};

/// How many history changes to remember per line, and removed lines overall.
const KEEP: usize = 256;

#[derive(Clone, Copy)]
struct Added {
    rev: u64,
    sample: Option<DateTime<Utc>>,
    day: Option<NaiveDate>,
}

pub struct Tracker {
    epoch: String,
    rev: u64,
    previous: Option<AppData>,
    /// When each line last changed, and when it came.
    changed: HashMap<String, u64>,
    born: HashMap<String, u64>,
    /// When each line's history gained samples or its statistics changed, with the oldest
    /// new sample and the first day that changed.
    added: HashMap<String, VecDeque<Added>>,
    /// Lines whose history changes before this revision were forgotten.
    trimmed: HashMap<String, u64>,
    removed: VecDeque<(String, u64)>,
    groups: u64,
    settings: u64,
    order: u64,
    /// Devices behind this revision sync in full: what came before was forgotten.
    horizon: u64,
    refreshing: (BTreeSet<String>, bool),
}

impl Tracker {
    pub fn new() -> Self {
        Self {
            epoch: uuid::Uuid::new_v4().simple().to_string(),
            rev: 1,
            previous: None,
            changed: HashMap::new(),
            born: HashMap::new(),
            added: HashMap::new(),
            trimmed: HashMap::new(),
            removed: VecDeque::new(),
            groups: 1,
            settings: 1,
            order: 1,
            horizon: 1,
            refreshing: (BTreeSet::new(), false),
        }
    }

    pub fn epoch(&self) -> &str {
        &self.epoch
    }

    pub fn rev(&self) -> u64 {
        self.rev
    }

    /// Compares the data with what it was. Returns whether that's a new revision.
    pub fn observe(&mut self, data: &AppData) -> bool {
        let Some(prev) = self.previous.take() else {
            for a in &data.accounts {
                self.changed.insert(a.id.clone(), self.rev);
                self.born.insert(a.id.clone(), self.rev);
            }
            self.previous = Some(data.clone());
            return false;
        };
        let next = self.rev + 1;
        let mut changed = false;
        if SharedSettings::of(&prev.settings) != SharedSettings::of(&data.settings) {
            self.settings = next;
            changed = true;
        }
        if prev.groups != data.groups {
            self.groups = next;
            changed = true;
        }
        if !prev.accounts.iter().map(|a| &a.id).eq(data.accounts.iter().map(|a| &a.id)) {
            self.order = next;
            changed = true;
        }
        let before: HashMap<&str, &Account> = prev.accounts.iter().map(|a| (a.id.as_str(), a)).collect();
        for a in &data.accounts {
            match before.get(a.id.as_str()) {
                None => {
                    self.changed.insert(a.id.clone(), next);
                    self.born.insert(a.id.clone(), next);
                    changed = true;
                }
                Some(b) => {
                    if bare(a) != bare(b) {
                        self.changed.insert(a.id.clone(), next);
                        changed = true;
                    }
                    // Samples only thinned out aren't news: devices thin theirs the same way.
                    let sample = if a.history != b.history { new_samples(&b.history, &a.history) } else { None };
                    let day = if a.stats != b.stats { Stats::changed_since(&b.stats, &a.stats) } else { None };
                    if sample.is_some() || day.is_some() {
                        let list = self.added.entry(a.id.clone()).or_default();
                        list.push_back(Added { rev: next, sample, day });
                        if list.len() > KEEP
                            && let Some(gone) = list.pop_front()
                        {
                            self.trimmed.insert(a.id.clone(), gone.rev);
                        }
                        self.changed.insert(a.id.clone(), next);
                        changed = true;
                    }
                }
            }
        }
        let now: BTreeSet<&str> = data.accounts.iter().map(|a| a.id.as_str()).collect();
        for b in prev.accounts.iter().filter(|b| !now.contains(b.id.as_str())) {
            for map in [&mut self.changed, &mut self.born, &mut self.trimmed] {
                map.remove(&b.id);
            }
            self.added.remove(&b.id);
            self.removed.push_back((b.id.clone(), next));
            if self.removed.len() > KEEP
                && let Some((_, rev)) = self.removed.pop_front()
            {
                self.horizon = rev;
            }
            changed = true;
        }
        if changed {
            self.rev = next;
        }
        self.previous = Some(data.clone());
        changed
    }

    /// Notes which lines are refreshing. Returns whether that changed.
    pub fn refreshing(&mut self, ids: &BTreeSet<String>, all: bool) -> bool {
        if self.refreshing.0 == *ids && self.refreshing.1 == all {
            return false;
        }
        self.refreshing = (ids.clone(), all);
        true
    }

    /// What a device at revision `since` of `epoch` needs, from `data`.
    pub fn since(&self, data: &AppData, epoch: Option<&str>, since: u64) -> Sync {
        let full = epoch != Some(self.epoch.as_str()) || since < self.horizon || since > self.rev;
        let mut out = Sync {
            epoch: self.epoch.clone(),
            rev: self.rev,
            full,
            settings: None,
            groups: None,
            order: None,
            accounts: Vec::new(),
            history_full: BTreeSet::new(),
            removed: Vec::new(),
            refreshing: self.refreshing.0.clone(),
            refreshing_all: self.refreshing.1,
        };
        if full {
            out.settings = Some(SharedSettings::of(&data.settings));
            out.groups = Some(data.groups.clone());
            out.order = Some(data.accounts.iter().map(|a| a.id.clone()).collect());
            out.accounts = data.accounts.clone();
            out.history_full = data.accounts.iter().map(|a| a.id.clone()).collect();
            return out;
        }
        if self.settings > since {
            out.settings = Some(SharedSettings::of(&data.settings));
        }
        if self.groups > since {
            out.groups = Some(data.groups.clone());
        }
        if self.order > since {
            out.order = Some(data.accounts.iter().map(|a| a.id.clone()).collect());
        }
        for a in &data.accounts {
            if self.changed.get(&a.id).copied().unwrap_or(0) <= since {
                continue;
            }
            let new_line = self.born.get(&a.id).copied().unwrap_or(0) > since;
            let forgotten = self.trimmed.get(&a.id).is_some_and(|rev| *rev > since);
            if new_line || forgotten {
                out.history_full.insert(a.id.clone());
                out.accounts.push(a.clone());
                continue;
            }
            let added = || self.added.get(&a.id).into_iter().flatten().filter(|x| x.rev > since);
            let mut line = bare(a);
            if let Some(oldest) = added().filter_map(|x| x.sample).min() {
                for (key, samples) in &a.history.bundles {
                    let recent: Vec<_> = samples.iter().filter(|s| s.at >= oldest).copied().collect();
                    if !recent.is_empty() {
                        line.history.bundles.insert(key.clone(), recent);
                    }
                }
            }
            if let Some(day) = added().filter_map(|x| x.day).min() {
                line.stats = a.stats.since(day);
            }
            out.accounts.push(line);
        }
        out.removed = self.removed.iter().filter(|(_, rev)| *rev > since).map(|(id, _)| id.clone()).collect();
        out
    }
}

/// The epoch a sub key's devices hold: the server's, the key's and its generation, so a key
/// that changed, or another key, means its devices take their lines afresh.
pub fn sub_epoch(epoch: &str, key: &SubKey) -> String {
    format!("{epoch}.{}.{}", key.id, key.generation)
}

/// The server's epoch in what a sub key's device holds, if it's from this key as it is now.
pub fn server_epoch<'a>(held: &'a str, key: &SubKey) -> Option<&'a str> {
    let (rest, generation) = held.rsplit_once('.')?;
    let (epoch, id) = rest.rsplit_once('.')?;
    (id == key.id && generation.parse::<u64>().ok() == Some(key.generation)).then_some(epoch)
}

/// What a sub key's devices get of `sync`: its lines alone, and the Home tabs with only
/// their cards. Lines removed are passed on whoever had them: their ids say nothing.
pub fn limited(mut sync: Sync, key: &SubKey, data: &AppData) -> Sync {
    let covers = |id: &str| key.lines.covers(id);
    sync.epoch = sub_epoch(&sync.epoch, key);
    sync.accounts.retain(|a| covers(&a.id));
    sync.history_full.retain(|id| covers(id));
    sync.refreshing.retain(|id| covers(id));
    if let Some(order) = &mut sync.order {
        order.retain(|id| covers(id));
    }
    // Lines that came or went change the tabs as well when they're made up here.
    if sync.full || sync.groups.is_some() || sync.order.is_some() {
        sync.groups = Some(tabs(key, data));
    }
    sync
}

/// The Home tabs as a sub key's devices see them: the server's, with only the key's cards,
/// and none left empty. When none is left, one tab with each of the key's lines.
fn tabs(key: &SubKey, data: &AppData) -> Vec<Group> {
    let mut groups: Vec<Group> = data
        .groups
        .iter()
        .map(|g| Group { cards: g.cards.iter().filter(|c| key.lines.covers(&c.line)).cloned().collect(), ..g.clone() })
        .filter(|g| !g.cards.is_empty())
        .collect();
    if groups.is_empty() {
        let cards: Vec<Card> = key.lines.pick(&data.accounts).into_iter().map(|a| Card::main(&a.id)).collect();
        groups.push(Group { id: Group::FIRST.into(), name: None, cards });
    }
    groups
}

/// A line without its history and statistics. Every field is named, so a new one isn't
/// forgotten.
fn bare(a: &Account) -> Account {
    let Account {
        id,
        carrier,
        line,
        number,
        login,
        nickname,
        owner_name,
        refresh,
        archived,
        alerts,
        usage,
        last_error,
        last_attempt,
        blocked_until,
        fired,
        created_at,
        main_bundle,
        history: _,
        stats: _,
    } = a;
    Account {
        id: id.clone(),
        carrier: *carrier,
        line: *line,
        number: number.clone(),
        login: login.clone(),
        nickname: nickname.clone(),
        owner_name: owner_name.clone(),
        refresh: *refresh,
        archived: *archived,
        alerts: alerts.clone(),
        usage: usage.clone(),
        last_error: last_error.clone(),
        last_attempt: *last_attempt,
        blocked_until: *blocked_until,
        fired: fired.clone(),
        created_at: *created_at,
        main_bundle: main_bundle.clone(),
        history: History::default(),
        stats: Stats::default(),
    }
}

/// The time of the oldest sample in `new` that `old` doesn't have, if any.
fn new_samples(old: &History, new: &History) -> Option<DateTime<Utc>> {
    let mut oldest: Option<DateTime<Utc>> = None;
    for (key, samples) in &new.bundles {
        let had = old.samples(key);
        for s in samples {
            if had.binary_search_by(|h| h.at.cmp(&s.at)).is_err() {
                oldest = Some(oldest.map_or(s.at, |o| o.min(s.at)));
            }
        }
    }
    oldest
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use klue_core::store::Card;

    use super::*;

    #[test]
    fn devices_catch_up_on_what_changed_and_end_up_alike() {
        let mut server = klue_engine::demo::data();
        let mut t = Tracker::new();
        t.observe(&server);

        // A device syncs in full.
        let first = t.since(&server, None, 0);
        assert!(first.full);
        let mut device = AppData::default();
        first.apply_to(&mut device);
        assert_eq!(device.accounts, server.accounts);

        // A refresh adds a sample to one line and changes its statistics; a tab changes; a
        // line goes.
        let mut usage = server.accounts[0].usage.clone().unwrap();
        let bundles = usage.bundles.len();
        usage.fetched_at = Utc::now() + Duration::minutes(5);
        for b in &mut usage.bundles {
            b.remaining = (b.remaining - 1.0).max(0.0);
        }
        server.accounts[0].apply_usage(usage, &Default::default());
        server.set_card(klue_core::store::Group::FIRST, Card::main(&server.accounts[1].id), false);
        let gone = server.accounts.remove(3).id;
        server.accounts.swap(0, 1);
        assert!(t.observe(&server));
        assert!(!t.observe(&server), "nothing new the second time");

        let delta = t.since(&server, Some(t.epoch()), first.rev);
        assert!(!delta.full);
        assert_eq!(delta.accounts.len(), 1);
        let sent: usize = delta.accounts[0].history.bundles.values().map(Vec::len).sum();
        assert!(sent <= bundles, "only the new samples: {sent}");
        // Only the days that changed, of a year of statistics.
        let stats = &delta.accounts[0].stats;
        assert!(stats.from.is_some() && stats.bundles.values().all(|l| l.days.len() <= 2), "{:?}", stats.bundles.values().map(|l| l.days.len()).collect::<Vec<_>>());
        let line = server.account(&delta.accounts[0].id).unwrap();
        assert!(line.stats.bundles.values().any(|l| l.days.len() > 300));
        assert_eq!(delta.removed, [gone]);
        assert!(delta.groups.is_some() && delta.order.is_some() && delta.settings.is_none());

        delta.apply_to(&mut device);
        assert_eq!(device.accounts, server.accounts);
        assert_eq!(device.groups, server.groups);

        // Another start of the server, or an unknown revision, means a full sync.
        assert!(t.since(&server, Some("other"), first.rev).full);
        assert!(t.since(&server, Some(t.epoch()), t.rev() + 5).full);
    }

    #[test]
    fn a_sub_keys_devices_get_its_lines_alone_and_start_over_when_it_changes() {
        use klue_engine::remote::Lines;
        let mut server = klue_engine::demo::data();
        let mut t = Tracker::new();
        t.observe(&server);
        let (mine, other) = (server.accounts[0].id.clone(), server.accounts[1].id.clone());
        let mut key = SubKey { id: "k".into(), name: "Mom".into(), secret: "s".repeat(32), lines: Lines(Some(vec![mine.clone()])), refresh: false, created_at: Utc::now(), generation: 1, widget: None, fetched_at: None, chat: None };

        // A full sync: one line, and the tabs with its cards alone.
        let first = limited(t.since(&server, None, 0), &key, &server);
        assert!(first.full);
        assert_eq!(first.epoch, format!("{}.k.1", t.epoch()));
        assert_eq!(first.accounts.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), [mine.as_str()]);
        assert_eq!(first.history_full.len(), 1);
        assert_eq!(first.order.as_deref(), Some(&[mine.clone()][..]));
        let groups = first.groups.clone().unwrap();
        assert!(!groups.is_empty() && groups.iter().all(|g| !g.cards.is_empty() && g.cards.iter().all(|c| c.line == mine)));
        let mut device = AppData::default();
        first.apply_to(&mut device);
        assert_eq!(device.accounts.len(), 1);

        // The epoch it holds is the server's while the key stays as it is. Another key's, or
        // the server's own, is from elsewhere.
        assert_eq!(server_epoch(&first.epoch, &key), Some(t.epoch()));
        assert_eq!(server_epoch(t.epoch(), &key), None);
        let other_key = SubKey { id: "j".into(), ..key.clone() };
        assert_eq!(server_epoch(&first.epoch, &other_key), None);

        // A change to another line: nothing of it comes, a change to its own does.
        server.accounts[1].nickname = Some("Work".into());
        assert!(t.observe(&server));
        let delta = limited(t.since(&server, server_epoch(&first.epoch, &key), first.rev), &key, &server);
        assert!(!delta.full && delta.accounts.is_empty());
        server.accounts[0].nickname = Some("Mine".into());
        assert!(t.observe(&server));
        let delta = limited(t.since(&server, server_epoch(&first.epoch, &key), first.rev), &key, &server);
        assert_eq!(delta.accounts.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), [mine.as_str()]);
        delta.apply_to(&mut device);
        assert_eq!(device.accounts[0].nickname.as_deref(), Some("Mine"));

        // The key changes: what its devices hold is from before, so they start over.
        key.lines = Lines(Some(vec![mine.clone(), other.clone()]));
        key.generation += 1;
        assert_eq!(server_epoch(&first.epoch, &key), None);
        let again = limited(t.since(&server, server_epoch(&first.epoch, &key), delta.rev), &key, &server);
        assert!(again.full && again.accounts.len() == 2);

        // With no tab holding its lines, it gets one with each of them.
        server.groups = vec![Group { id: "g".into(), name: Some("Work".into()), cards: vec![Card::main(&server.accounts[2].id)] }];
        let tabs = tabs(&key, &server);
        assert_eq!(tabs.len(), 1);
        assert_eq!(tabs[0].cards.iter().map(|c| c.line.as_str()).collect::<Vec<_>>(), [mine.as_str(), other.as_str()]);
    }
}
