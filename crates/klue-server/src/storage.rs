//! What the server keeps on disk, and keeping it small.
//!
//! Pictures and reports are made in memory when they're needed and never written; history
//! thins out as it ages and goes after 62 days; the log stays in memory; devices not seen
//! for 90 days are forgotten. What's left to tidy is what gets left behind: unfinished
//! writes, and copies of files that couldn't be read. Those go once a day, and from
//! Settings → Server → Storage.

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use klue_engine::remote::{Cleaned, Storage};

use crate::state::State;

/// An unfinished write this old was left behind, not in progress.
const STALE_WRITE: Duration = Duration::from_secs(3600);
/// Copies of unreadable files kept, newest first, in case one is wanted back.
const KEEP_COPIES: usize = 1;

struct File {
    path: PathBuf,
    name: String,
    size: u64,
    modified: SystemTime,
}

fn files(dir: &Path) -> Vec<File> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok().filter(std::fs::Metadata::is_file)?;
            Some(File { path: e.path(), name: e.file_name().to_string_lossy().into_owned(), size: meta.len(), modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH) })
        })
        .collect()
}

/// What Clean up removes: unfinished writes over an hour old, and all but the newest copy of
/// each file that couldn't be read.
fn removable(all: &[File], now: SystemTime) -> Vec<&File> {
    let mut out: Vec<&File> = all.iter().filter(|f| f.name.ends_with(".tmp") && now.duration_since(f.modified).unwrap_or_default() > STALE_WRITE).collect();
    let mut copies: Vec<(&str, &File)> = all.iter().filter_map(|f| f.name.split_once(".corrupt-").map(|(of, _)| (of, f))).collect();
    copies.sort_by_key(|(of, f)| (*of, std::cmp::Reverse(f.modified)));
    let mut kept: Vec<&str> = Vec::new();
    for (of, f) in copies {
        if kept.iter().filter(|k| **k == of).count() < KEEP_COPIES {
            kept.push(of);
        } else {
            out.push(f);
        }
    }
    out
}

/// The data folder: where the lines and their history live (in demo mode, a folder of its
/// own), and everything else.
fn folders(state: &State) -> Vec<PathBuf> {
    let mut dirs = vec![state.data_dir.clone()];
    if let Some(lines_dir) = state.engine.data_file().parent()
        && lines_dir != state.data_dir
    {
        dirs.push(lines_dir.to_path_buf());
    }
    dirs
}

/// "Left behind" is what Clean up would remove, so it's 0 once it has run. A copy it keeps
/// counts with what it's a copy of.
pub fn usage(state: &State) -> Storage {
    let lines_file = state.engine.data_file();
    let lines_name = lines_file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let all: Vec<File> = folders(state).iter().flat_map(|d| files(d)).collect();
    let gone: Vec<&Path> = removable(&all, SystemTime::now()).into_iter().map(|f| f.path.as_path()).collect();
    let mut out = Storage { disk_total: fs4::total_space(&state.data_dir).ok(), ..Storage::default() };
    for f in &all {
        if gone.contains(&f.path.as_path()) {
            out.leftovers += f.size;
        } else if f.path == lines_file || (f.path.parent() == lines_file.parent() && f.name.starts_with(&lines_name)) {
            out.lines += f.size;
        } else if f.path.parent() == Some(state.data_dir.as_path()) {
            out.settings += f.size;
        }
    }
    out
}

/// Removes what was left behind. The newest copy of an unreadable file stays.
pub fn clean(state: &State) -> Cleaned {
    let all: Vec<File> = folders(state).iter().flat_map(|d| files(d)).collect();
    let mut freed = 0;
    for f in removable(&all, SystemTime::now()) {
        if std::fs::remove_file(&f.path).is_ok() {
            freed += f.size;
        }
    }
    if freed > 0 {
        tracing::info!(bytes = freed, "cleaned up files left behind");
    }
    Cleaned { freed }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_unfinished_writes_and_older_copies_go_and_the_newest_copy_of_each_file_stays() {
        let now = SystemTime::now();
        let file = |name: &str, mins: u64| File { path: PathBuf::from(name), name: name.into(), size: 10, modified: now - Duration::from_secs(mins * 60) };
        let all = vec![
            file("klue.json", 1),
            file("vault.json", 300),
            file("klue.json.tmp", 2),
            file("server.json.tmp", 120),
            file("klue.json.corrupt-20261101", 900),
            file("klue.json.corrupt-20261120", 100),
            file("vault.json.corrupt-20261110", 500),
        ];
        let mut gone: Vec<&str> = removable(&all, now).into_iter().map(|f| f.name.as_str()).collect();
        gone.sort();
        // A write two minutes old may still be going on.
        assert_eq!(gone, vec!["klue.json.corrupt-20261101", "server.json.tmp"]);
    }
}
