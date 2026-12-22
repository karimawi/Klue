//! Updates from GitHub releases. Only releases built from a commit on `main` count.

use std::{
    cmp::Ordering,
    fmt,
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use serde_json::Value;
use wreq::header::{ACCEPT, USER_AGENT};

use crate::{FetchError, http, json as j};

const API: &str = "https://api.github.com/repos/karimawi/Klue";
pub const BRANCH: &str = "main";

/// `major.minor.patch`, optionally with a pre-release part (`0.3.0-beta.1`) that sorts
/// before the release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl Version {
    /// `v0.3.0`, `0.3.0`, `0.3.0-beta.1`, `0.3.0+build`; `None` for anything else.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().trim_start_matches(['v', 'V']);
        let text = text.split('+').next()?;
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) if !pre.is_empty() => (core, Some(pre.to_string())),
            Some(_) => return None,
            None => (text, None),
        };
        let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
        let (major, minor, patch) = (parts.next()??, parts.next()??, parts.next().unwrap_or(Some(0))?);
        if parts.next().is_some() {
            return None;
        }
        Some(Self { major, minor, patch, pre })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch)).then_with(|| match (&self.pre, &other.pre) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => compare_pre(a, b),
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Pre-release parts compare field by field, numbers numerically (`beta.2 < beta.10`).
fn compare_pre(a: &str, b: &str) -> Ordering {
    let mut a = a.split('.');
    let mut b = b.split('.');
    loop {
        match (a.next(), b.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let order = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(x), Ok(y)) => x.cmp(&y),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(pre) = &self.pre {
            write!(f, "-{pre}")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: Version,
    pub tag: String,
    pub title: String,
    /// Markdown.
    pub notes: String,
    /// The release's page on GitHub.
    pub page: String,
    pub published: Option<DateTime<Utc>>,
    pub prerelease: bool,
    pub assets: Vec<Asset>,
    /// Commit (or branch) it was built from.
    pub target: String,
    /// Each version's own notes, this one's first, down to the version installed.
    pub history: Vec<VersionNotes>,
}

/// What a version brought, for the update dialog.
#[derive(Debug, Clone, PartialEq)]
pub struct VersionNotes {
    pub version: Version,
    pub published: Option<DateTime<Utc>>,
    /// Markdown, without the version's heading.
    pub notes: String,
}

/// A release's own notes. Releases up to 0.7 listed every earlier version's too, each under
/// "## New in 0.6.0"; the section for its own version is the one kept. Without one, it's
/// the text before the first HTML comment, which ends what the app shows.
pub fn own_notes(body: &str, version: &Version) -> String {
    let shown: Vec<&str> = body.lines().take_while(|l| !l.trim_start().starts_with("<!--")).collect();
    let heading = |l: &str| -> Option<Version> {
        let rest = l.trim().strip_prefix("## ")?.trim();
        let rest = rest.strip_prefix("New in ").or_else(|| rest.strip_prefix("new in "))?;
        Version::parse(rest.trim())
    };
    match shown.iter().position(|l| heading(l).as_ref() == Some(version)) {
        Some(at) => shown[at + 1..].iter().take_while(|l| !l.trim_start().starts_with("## ")).copied().collect::<Vec<_>>().join("\n").trim().to_string(),
        None => shown.join("\n").trim().to_string(),
    }
}

impl Release {
    /// First asset whose name ends with one of `suffixes`, in that order.
    pub fn asset(&self, suffixes: &[&str]) -> Option<&Asset> {
        suffixes.iter().find_map(|s| self.assets.iter().find(|a| a.name.ends_with(s)))
    }
}

/// Newest first, without drafts or tags that aren't versions.
pub(crate) fn parse_releases(v: &Value) -> Vec<Release> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter(|r| !j::truthy(&r["draft"]))
        .filter_map(|r| {
            let tag = j::text(&r["tag_name"])?;
            let assets = r["assets"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| {
                    // The name becomes a file path, so no directories.
                    let name = j::text(&a["name"]).filter(|n| !n.contains(['/', '\\']) && !n.starts_with('.'))?;
                    Some(Asset { name, url: j::text(&a["browser_download_url"])?, size: j::num(&a["size"]).unwrap_or(0.0) as u64 })
                })
                .collect();
            Some(Release {
                version: Version::parse(&tag)?,
                title: j::text(&r["name"]).unwrap_or_else(|| tag.clone()),
                notes: j::text(&r["body"]).unwrap_or_default(),
                page: j::text(&r["html_url"]).unwrap_or_default(),
                published: j::iso_datetime(&r["published_at"]),
                prerelease: j::truthy(&r["prerelease"]),
                target: j::text(&r["target_commitish"]).unwrap_or_default(),
                assets,
                tag,
                history: Vec::new(),
            })
        })
        .collect()
}

/// Whether `compare/main...<commit>` puts the commit in main's history.
pub(crate) fn in_branch(compare: &Value) -> bool {
    matches!(j::text(&compare["status"]).as_deref(), Some("behind" | "identical"))
}

fn is_commit(target: &str) -> bool {
    (7..=40).contains(&target.len()) && target.chars().all(|c| c.is_ascii_hexdigit())
}

async fn get_json(client: &wreq::Client, url: &str) -> Result<Value, FetchError> {
    let resp = client
        .get(url)
        .header(ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header(USER_AGENT, "Klue-updater")
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(FetchError::Unexpected(format!("GitHub answered HTTP {}", status.as_u16())));
    }
    http::json_body(resp, "GitHub").await
}

/// The newest release from `main` that's newer than `current`.
pub async fn newer_than(current: &Version) -> Result<Option<Release>, FetchError> {
    let client = http::plain_client(Duration::from_secs(30))?;
    let list = get_json(&client, &format!("{API}/releases?per_page=30")).await?;
    let all = parse_releases(&list);
    for mut release in offered(&all, current) {
        let on_main = if release.target == BRANCH {
            true
        } else if is_commit(&release.target) {
            in_branch(&get_json(&client, &format!("{API}/compare/{BRANCH}...{}", release.target)).await?)
        } else {
            false
        };
        if on_main {
            release.history = history(&all, &release.version, current);
            return Ok(Some(release));
        }
        tracing::debug!("release {} isn't from {BRANCH}", release.tag);
    }
    Ok(None)
}

/// The releases that may be offered instead of `current`, newest first. Pre-releases aren't:
/// a release is published as one to be tried first, and offered once it's a full release.
pub(crate) fn offered(all: &[Release], current: &Version) -> Vec<Release> {
    let mut list: Vec<Release> = all.iter().filter(|r| !r.prerelease && r.version > *current).cloned().collect();
    list.sort_by(|a, b| b.version.cmp(&a.version));
    list
}

/// The notes of every version from `newest` down to `current`, newest first. Pre-releases in
/// between are left out; `current` is kept even when it's one.
pub(crate) fn history(all: &[Release], newest: &Version, current: &Version) -> Vec<VersionNotes> {
    let mut list: Vec<VersionNotes> = all
        .iter()
        .filter(|r| r.version <= *newest && r.version >= *current && (!r.prerelease || r.version == *current))
        .map(|r| VersionNotes { version: r.version.clone(), published: r.published, notes: own_notes(&r.notes, &r.version) })
        .collect();
    list.sort_by(|a, b| b.version.cmp(&a.version));
    list.dedup_by(|a, b| a.version == b.version);
    list
}

/// The repository's FUNDING.yml, which GitHub's Sponsor button reads too.
const FUNDING: &str = "https://raw.githubusercontent.com/karimawi/Klue/main/.github/FUNDING.yml";

/// A way to donate, from the repository's FUNDING.yml.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FundingLink {
    /// "Ko-fi", "PayPal"...
    pub name: String,
    pub url: String,
}

/// The donation links in the repository's FUNDING.yml as it is on GitHub now.
pub async fn funding() -> Result<Vec<FundingLink>, FetchError> {
    let client = http::plain_client(Duration::from_secs(20))?;
    let resp = client.get(FUNDING).header(USER_AGENT, "Klue-updater").send().await?;
    let status = resp.status();
    if status.as_u16() == 404 {
        return Ok(Vec::new());
    }
    if !status.is_success() {
        return Err(FetchError::Unexpected(format!("GitHub answered HTTP {}", status.as_u16())));
    }
    Ok(parse_funding(&resp.text().await?))
}

/// The links in a FUNDING.yml, in its order, as GitHub makes them of each platform's name:
/// `key: name`, `key: [a, b]` or a list under the key, and `custom` for any https address.
pub fn parse_funding(text: &str) -> Vec<FundingLink> {
    let mut found: Vec<(String, FundingLink)> = Vec::new();
    let mut list_key: Option<String> = None;
    for line in text.lines() {
        let line = without_comment(line);
        let item = line.trim();
        if item.is_empty() {
            continue;
        }
        if let Some(value) = item.strip_prefix('-') {
            if let Some(key) = list_key.as_deref().filter(|_| line.starts_with([' ', '\t', '-'])) {
                found.extend(funding_link(key, unquote(value)).map(|l| (key.to_string(), l)));
            }
            continue;
        }
        let Some((key, value)) = item.split_once(':') else { continue };
        let key = key.trim();
        if !key.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            list_key = None;
            continue;
        }
        let value = value.trim();
        list_key = value.is_empty().then(|| key.to_string());
        let values: Vec<&str> = match value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
            Some(inner) => inner.split(',').map(unquote).collect(),
            None => vec![unquote(value)],
        };
        found.extend(values.into_iter().filter_map(|v| funding_link(key, v)).map(|l| (key.to_string(), l)));
    }
    // Two links of one platform: each with its account.
    let mut links: Vec<FundingLink> = Vec::new();
    for (i, (_, link)) in found.iter().enumerate() {
        let twin = found.iter().enumerate().any(|(j, (_, other))| i != j && other.name == link.name);
        let name = if twin { format!("{} ({})", link.name, link.url.trim_end_matches('/').rsplit('/').next().unwrap_or_default()) } else { link.name.clone() };
        if !links.iter().any(|l| l.url == link.url) {
            links.push(FundingLink { name, url: link.url.clone() });
        }
    }
    links.truncate(8);
    links
}

/// A line of YAML without its comment: a `#` that starts the line or follows a space, outside
/// quotes.
fn without_comment(line: &str) -> &str {
    let mut quote = None;
    let mut previous = ' ';
    for (i, c) in line.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if c == q => quote = None,
            (None, '#') if previous.is_whitespace() => return &line[..i],
            _ => {}
        }
        previous = c;
    }
    line
}

fn unquote(value: &str) -> &str {
    let v = value.trim();
    v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).or_else(|| v.strip_prefix('\'').and_then(|v| v.strip_suffix('\''))).unwrap_or(v).trim()
}

/// A platform's link for `value`, as GitHub makes it; `custom` takes an https address.
fn funding_link(key: &str, value: &str) -> Option<FundingLink> {
    let name_ok = !value.is_empty() && value.len() <= 100 && !value.contains("..") && value.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c));
    let (name, url) = match key {
        "custom" => {
            let url = if value.contains("://") { value.to_string() } else { format!("https://{value}") };
            let host = url.strip_prefix("https://")?.split(['/', '?', '#']).next()?.to_ascii_lowercase();
            if !host.contains('.') || !host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
                return None;
            }
            if url.len() > 300 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
                return None;
            }
            let host = host.strip_prefix("www.").unwrap_or(&host).to_string();
            let name = match host.as_str() {
                "paypal.me" | "paypal.com" => "PayPal".to_string(),
                "ko-fi.com" => "Ko-fi".to_string(),
                "buymeacoffee.com" => "Buy Me a Coffee".to_string(),
                "patreon.com" => "Patreon".to_string(),
                "github.com" => "GitHub".to_string(),
                _ => host,
            };
            return Some(FundingLink { name, url });
        }
        _ if !name_ok => return None,
        "github" => ("GitHub Sponsors", format!("https://github.com/sponsors/{value}")),
        "patreon" => ("Patreon", format!("https://www.patreon.com/{value}")),
        "open_collective" => ("Open Collective", format!("https://opencollective.com/{value}")),
        "ko_fi" => ("Ko-fi", format!("https://ko-fi.com/{value}")),
        "liberapay" => ("Liberapay", format!("https://liberapay.com/{value}")),
        "buy_me_a_coffee" => ("Buy Me a Coffee", format!("https://www.buymeacoffee.com/{value}")),
        "polar" => ("Polar", format!("https://polar.sh/{value}")),
        "issuehunt" => ("IssueHunt", format!("https://issuehunt.io/r/{value}")),
        "thanks_dev" => ("thanks.dev", format!("https://thanks.dev/{value}")),
        "tidelift" => ("Tidelift", format!("https://tidelift.com/funding/github/{value}")),
        "community_bridge" | "lfx_crowdfunding" => ("LFX Crowdfunding", format!("https://crowdfunding.lfx.linuxfoundation.org/projects/{value}")),
        _ => return None,
    };
    Some(FundingLink { name: name.to_string(), url })
}

/// Downloads `asset` into `dir`, reporting (bytes so far, total).
pub async fn download(asset: &Asset, dir: &Path, mut progress: impl FnMut(u64, Option<u64>)) -> Result<PathBuf, FetchError> {
    let client = http::plain_client(Duration::from_secs(15 * 60))?;
    let resp = client.get(&asset.url).header(USER_AGENT, "Klue-updater").send().await?;
    if !resp.status().is_success() {
        return Err(FetchError::Unexpected(format!("the download answered HTTP {}", resp.status().as_u16())));
    }
    let total = resp.content_length().or((asset.size > 0).then_some(asset.size));
    std::fs::create_dir_all(dir).map_err(io)?;
    let path = dir.join(&asset.name);
    let mut file = std::fs::File::create(&path).map_err(io)?;
    let mut got = 0;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        file.write_all(&chunk).map_err(io)?;
        got += chunk.len() as u64;
        progress(got, total);
    }
    file.flush().map_err(io)?;
    if asset.size > 0 && got != asset.size {
        let _ = std::fs::remove_file(&path);
        return Err(FetchError::Unexpected(format!("the download stopped at {got} of {} bytes", asset.size)));
    }
    Ok(path)
}

fn io(e: std::io::Error) -> FetchError {
    FetchError::Unexpected(e.to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn versions_compare_like_semver() {
        assert!(v("v0.3.0") > v("0.2.0"));
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("1.0.0-rc.1"));
        assert!(v("1.0.0-beta.10") > v("1.0.0-beta.2"));
        assert!(v("1.0.0-beta") > v("1.0.0-alpha"));
        assert_eq!(v("0.3"), v("0.3.0"));
        assert_eq!(v("0.3.0+abc").to_string(), "0.3.0");
        assert_eq!(v("0.3.0-beta.1").to_string(), "0.3.0-beta.1");
        assert_eq!(Version::parse("latest"), None);
        assert_eq!(Version::parse("1.2.3.4"), None);
    }

    #[test]
    fn each_version_keeps_only_its_own_notes() {
        let cumulative = "Klue keeps the quota of your lines.\n\nThis is a beta.\n\n## New in 0.6.0\n- Klue Server\n- A Telegram bot\n\n## New in 0.5.0\n- Home\n\n<!-- The app's update dialog stops here. -->\n\n## Downloads\n| a | b |";
        assert_eq!(own_notes(cumulative, &v("0.6.0")), "- Klue Server\n- A Telegram bot");
        assert_eq!(own_notes(cumulative, &v("0.5.0")), "- Home");
        // Without a heading of its own: what's before the comment.
        assert_eq!(own_notes("## What's new\n- A fix\n<!-- end -->\nmore", &v("0.3.0")), "## What's new\n- A fix");
    }

    #[test]
    fn the_history_goes_from_the_new_version_down_to_the_installed_one() {
        let release = |version: &str, body: &str| Release {
            version: v(version),
            tag: format!("v{version}"),
            title: String::new(),
            notes: body.into(),
            page: String::new(),
            published: None,
            prerelease: false,
            assets: Vec::new(),
            target: BRANCH.into(),
            history: Vec::new(),
        };
        let all = vec![
            release("0.7.0", "## New in 0.7.0\n- C"),
            release("0.6.0", "## New in 0.6.0\n- B\n## New in 0.5.0\n- A"),
            release("0.5.0", "## New in 0.5.0\n- A"),
            release("0.4.1", "## New in 0.4.1\n- Z"),
        ];
        let got: Vec<(String, String)> = history(&all, &v("0.7.0"), &v("0.5.0")).into_iter().map(|n| (n.version.to_string(), n.notes)).collect();
        assert_eq!(got, [("0.7.0".to_string(), "- C".to_string()), ("0.6.0".into(), "- B".into()), ("0.5.0".into(), "- A".into())]);
    }

    #[test]
    fn donation_links_come_from_funding_yml_as_github_reads_it() {
        let names = |text: &str| parse_funding(text).into_iter().map(|l| (l.name, l.url)).collect::<Vec<_>>();
        // Klue's own.
        assert_eq!(
            names("ko_fi: karimawi\ncustom: [\"https://paypal.me/karimawi\"]\n"),
            [("Ko-fi".to_string(), "https://ko-fi.com/karimawi".to_string()), ("PayPal".into(), "https://paypal.me/karimawi".into())]
        );
        // GitHub's template, comments and all: only what's filled in counts.
        let template = "# These are supported funding model platforms\n\ngithub: # Replace with up to 4 GitHub Sponsors-enabled usernames e.g., [user1, user2]\npatreon: # Replace with a single Patreon username\nko_fi: someone # Ko-fi\ncustom: # e.g. ['link1', 'link2']\n";
        assert_eq!(names(template), [("Ko-fi".to_string(), "https://ko-fi.com/someone".to_string())]);
        // Lists both ways; two accounts on one platform are told apart; addresses without
        // https get it, and odd names are left out.
        let lists = "github: [alice, 'bob']\ncustom:\n  - example.org/give#now\n  - \"https://www.buymeacoffee.com/x\"\n  - javascript:alert(1)\npatreon: ../evil\n";
        assert_eq!(
            names(lists),
            [
                ("GitHub Sponsors (alice)".to_string(), "https://github.com/sponsors/alice".to_string()),
                ("GitHub Sponsors (bob)".into(), "https://github.com/sponsors/bob".into()),
                ("example.org".into(), "https://example.org/give#now".into()),
                ("Buy Me a Coffee".into(), "https://www.buymeacoffee.com/x".into()),
            ]
        );
        assert!(parse_funding("").is_empty() && parse_funding("not: [yaml").is_empty());
    }

    #[test]
    fn pre_releases_arent_offered_until_theyre_full_releases() {
        let all = parse_releases(&json!([
            {"tag_name": "v0.9.0", "draft": false, "prerelease": true, "body": "## New in 0.9.0\n- Next", "target_commitish": "main", "assets": []},
            {"tag_name": "v0.8.2", "draft": false, "prerelease": false, "body": "## New in 0.8.2\n- Two", "target_commitish": "main", "assets": []},
            {"tag_name": "v0.8.1", "draft": false, "prerelease": true, "body": "## New in 0.8.1\n- One", "target_commitish": "main", "assets": []},
            {"tag_name": "v0.8.0", "draft": false, "prerelease": false, "body": "## New in 0.8.0\n- Zero", "target_commitish": "main", "assets": []}
        ]));
        let tags = |list: Vec<Release>| list.into_iter().map(|r| r.tag).collect::<Vec<_>>();
        assert_eq!(tags(offered(&all, &v("0.8.0"))), ["v0.8.2"]);
        assert!(offered(&all, &v("0.8.2")).is_empty(), "0.9.0 is still a pre-release");
        // The notes skip the pre-release in between, but not the version that's installed.
        let notes = |newest: &str, current: &str| history(&all, &v(newest), &v(current)).into_iter().map(|n| n.version.to_string()).collect::<Vec<_>>();
        assert_eq!(notes("0.8.2", "0.8.0"), ["0.8.2", "0.8.0"]);
        assert_eq!(notes("0.8.2", "0.8.1"), ["0.8.2", "0.8.1"]);
    }

    #[test]
    fn reads_releases_and_their_files() {
        let list = json!([
            {"tag_name": "v0.3.0", "name": "Klue v0.3.0", "body": "- Graphs", "draft": false, "prerelease": false,
             "html_url": "https://github.com/karimawi/Klue/releases/tag/v0.3.0", "target_commitish": "main",
             "published_at": "2026-12-01T10:00:00Z",
             "assets": [
                {"name": "Klue-0.3.0-windows-x64.zip", "browser_download_url": "https://example.invalid/w.zip", "size": 9000000},
                {"name": "../evil.zip", "browser_download_url": "https://example.invalid/e.zip", "size": 1}
             ]},
            {"tag_name": "v0.4.0", "draft": true, "assets": []},
            {"tag_name": "nightly", "draft": false, "assets": []}
        ]);
        let releases = parse_releases(&list);
        assert_eq!(releases.len(), 1, "no drafts, no tags that aren't versions");
        let r = &releases[0];
        assert_eq!((r.version.to_string(), r.title.as_str(), r.notes.as_str()), ("0.3.0".into(), "Klue v0.3.0", "- Graphs"));
        assert_eq!(r.assets.len(), 1, "no path tricks in file names");
        assert_eq!(r.asset(&["-windows-x64.zip"]).map(|a| a.size), Some(9_000_000));
        assert_eq!(r.asset(&["-linux-x64.tar.gz"]), None);
    }

    /// `cargo test -p klue-core --no-default-features update -- --ignored`
    #[tokio::test]
    #[ignore = "needs the network"]
    async fn live_releases_count_only_from_main() {
        let found = newer_than(&v("0.0.1")).await.unwrap();
        println!("newest release from {BRANCH}: {:?}", found.as_ref().map(|r| &r.tag));
    }

    /// `cargo test -p klue-core --no-default-features update -- --ignored`
    #[tokio::test]
    #[ignore = "needs the network"]
    async fn live_funding_links() {
        let links = funding().await.unwrap();
        println!("donate links: {links:?}");
        assert!(!links.is_empty());
    }

    #[test]
    fn a_commit_is_on_main_when_main_has_it() {
        assert!(in_branch(&json!({"status": "behind"})));
        assert!(in_branch(&json!({"status": "identical"})));
        assert!(!in_branch(&json!({"status": "ahead"})));
        assert!(!in_branch(&json!({"status": "diverged"})));
        assert!(is_commit("3ebe1823b08299a8061a5742bc2ad527dd8688f1"));
        assert!(!is_commit("dev"));
    }
}
