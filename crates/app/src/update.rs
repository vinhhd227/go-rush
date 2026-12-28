//! Which release to offer and what to say about it. Asking the server and replacing the program
//! are up to the platform.

use std::path::{Path, PathBuf};
use std::{fmt, fs, io};

use serde::{Deserialize, Serialize};

use crate::Settings;

/// Between two checks that nobody asked for
const DAY: u64 = 24 * 60 * 60;

/// As in <https://semver.org>, without the build metadata: `0.1.0-beta.2` < `0.1.0-beta.10` < `0.1.0`
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    numbers: [u32; 3],
    stage: Stage,
}

// The order of the variants is that of the versions
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Test(Vec<Identifier>),
    Final,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Identifier {
    Number(u32),
    Text(String),
}

impl Version {
    /// With or without a `v` in front
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let text = text.split_once('+').map_or(text, |(version, _)| version);
        let (numbers, test) = match text.split_once('-') {
            Some((numbers, test)) => (numbers, Some(test)),
            None => (text, None),
        };
        let numbers: Vec<u32> = numbers
            .split('.')
            .map(|number| number.parse().ok())
            .collect::<Option<_>>()?;
        let identifier = |text: &str| match text.parse() {
            Ok(number) => Identifier::Number(number),
            Err(_) => Identifier::Text(text.to_owned()),
        };
        Some(Self {
            numbers: numbers.try_into().ok()?,
            stage: test.map_or(Stage::Final, |test| {
                Stage::Test(test.split('.').map(identifier).collect())
            }),
        })
    }

    pub fn is_final(&self) -> bool {
        self.stage == Stage::Final
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.numbers;
        write!(f, "{major}.{minor}.{patch}")?;
        if let Stage::Test(identifiers) = &self.stage {
            for (index, identifier) in identifiers.iter().enumerate() {
                f.write_str(if index == 0 { "-" } else { "." })?;
                match identifier {
                    Identifier::Number(number) => write!(f, "{number}")?,
                    Identifier::Text(text) => f.write_str(text)?,
                }
            }
        }
        Ok(())
    }
}

/// As GitHub describes it
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    body: Option<String>,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    /// `sha256:` and the hash in hexadecimal
    digest: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub version: Version,
    pub url: String,
    pub sha256: [u8; 32],
    /// What changed in it and in every release skipped on the way, newest first
    pub changes: String,
}

/// The newest release after `current` that has a file named `*{file_suffix}`, from GitHub's list
/// of releases. Test versions are only offered to those who already use one.
pub fn find(
    releases: &[u8],
    current: &Version,
    file_suffix: &str,
) -> Result<Option<Update>, serde_json::Error> {
    let releases: Vec<Release> = serde_json::from_slice(releases)?;
    let mut newer: Vec<_> = releases
        .into_iter()
        .filter(|release| !release.draft)
        .filter_map(|release| Some((Version::parse(&release.tag_name)?, release)))
        .filter(|(version, release)| {
            version > current
                && (!current.is_final() || (version.is_final() && !release.prerelease))
        })
        .collect();
    newer.sort_by(|(a, _), (b, _)| b.cmp(a));

    let file = |release: &Release| {
        release.assets.iter().find_map(|asset| {
            let sha256 = parse_digest(asset.digest.as_deref()?)?;
            asset
                .name
                .ends_with(file_suffix)
                .then(|| (asset.browser_download_url.clone(), sha256))
        })
    };
    let found = newer
        .iter()
        .enumerate()
        .find_map(|(index, (_, release))| Some((index, file(release)?)));
    Ok(found.map(|(index, (url, sha256))| {
        let changes: Vec<_> = newer[index..]
            .iter()
            .map(|(version, release)| {
                let body = release.body.as_deref().unwrap_or_default();
                format!("BẢN {version}\n\n{}", plain(body))
            })
            .collect();
        Update {
            version: newer[index].0.clone(),
            url,
            sha256,
            changes: changes.join("\n\n\n"),
        }
    }))
}

fn parse_digest(digest: &str) -> Option<[u8; 32]> {
    let hex = digest.strip_prefix("sha256:")?;
    if hex.len() != 64 || !hex.is_ascii() {
        return None;
    }
    let mut hash = [0; 32];
    for (byte, digits) in hash.iter_mut().zip(hex.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()?;
    }
    Some(hash)
}

/// The little Markdown that release notes use, as it reads in a plain text box
fn plain(markdown: &str) -> String {
    let lines = markdown.trim().lines().map(|line| {
        let line = line.trim_end();
        let text = line.trim_start();
        let indent = &line[..line.len() - text.len()];
        let text = match text.strip_prefix("- ").or_else(|| text.strip_prefix("* ")) {
            Some(item) => format!("• {item}"),
            None if text.starts_with('#') => text.trim_start_matches('#').trim().to_uppercase(),
            None => text.to_owned(),
        };
        format!(
            "{indent}{}",
            without_links(&text).replace("**", "").replace('`', "")
        )
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// `[text](address)` becomes `text (address)`
fn without_links(text: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some((before, link)) = rest.split_once('[') {
        result.push_str(before);
        let parts = link.split_once("](").and_then(|(name, after)| {
            let (address, after) = after.split_once(')')?;
            Some((name, address, after))
        });
        match parts {
            Some((name, address, after)) => {
                result.push_str(&format!("{name} ({address})"));
                rest = after;
            }
            None => {
                result.push('[');
                rest = link;
            }
        }
    }
    result + rest
}

/// Remembered between checks. Not among the settings: those are for the user to change.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Checks {
    /// Seconds since 1970
    last: u64,
    /// The version the user doesn't want to hear about again
    skipped: Option<String>,
}

impl Checks {
    fn path() -> PathBuf {
        Settings::path().with_file_name("update.toml")
    }

    pub fn load() -> Self {
        Self::load_from(&Self::path())
    }

    fn load_from(path: &Path) -> Self {
        let file = fs::read_to_string(path).unwrap_or_default();
        toml::from_str(&file).unwrap_or_default()
    }

    pub fn save(&self) -> io::Result<()> {
        self.save_to(&Self::path())
    }

    fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, toml::to_string(self).map_err(io::Error::other)?)
    }

    /// Also when the clock has been set back
    pub fn due(&self, now: u64) -> bool {
        now < self.last || now - self.last >= DAY
    }

    pub fn checked(&mut self, now: u64) {
        self.last = now;
    }

    pub fn skip(&mut self, version: &Version) {
        self.skipped = Some(version.to_string());
    }

    pub fn is_skipped(&self, version: &Version) -> bool {
        self.skipped.as_deref() == Some(&version.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn versions_in_order() {
        let ordered = [
            "0.1.0-alpha",
            "0.1.0-beta",
            "0.1.0-beta.2",
            "0.1.0-beta.10",
            "0.1.0",
            "0.1.1-beta.1",
            "0.1.1",
            "0.10.0",
            "1.0.0",
        ];
        for pair in ordered.windows(2) {
            assert!(version(pair[0]) < version(pair[1]), "{pair:?}");
        }
        assert_eq!(version("v0.1.0-beta.2+5").to_string(), "0.1.0-beta.2");
        for wrong in ["", "1.2", "1.2.3.4", "nightly", "1.x.0"] {
            assert_eq!(Version::parse(wrong), None);
        }
    }

    fn release(tag: &str, test: bool, body: &str, file: &str) -> String {
        let hash = "ab".repeat(32);
        format!(
            r#"{{"tag_name":"{tag}","body":{body:?},"draft":false,"prerelease":{test},"assets":[
                {{"name":"{file}","browser_download_url":"https://x/{tag}","digest":"sha256:{hash}"}}]}}"#
        )
    }

    fn found(releases: &[String], current: &str) -> Option<Update> {
        let list = format!("[{}]", releases.join(","));
        find(list.as_bytes(), &version(current), "-win-x64.zip").unwrap()
    }

    #[test]
    fn offers_the_newest_with_everything_that_changed() {
        let releases = [
            release("v0.1.0-beta.9", true, "chín", "a-win-x64.zip"),
            release("v0.1.0-beta.10", true, "mười", "a-win-x64.zip"),
            release("v0.1.0-beta.8", true, "tám", "a-win-x64.zip"),
        ];
        let update = found(&releases, "0.1.0-beta.8").unwrap();
        assert_eq!(update.version, version("0.1.0-beta.10"));
        assert_eq!(update.url, "https://x/v0.1.0-beta.10");
        assert_eq!(update.sha256, [0xab; 32]);
        assert_eq!(
            update.changes,
            "BẢN 0.1.0-beta.10\n\nmười\n\n\nBẢN 0.1.0-beta.9\n\nchín"
        );
        assert_eq!(found(&releases, "0.1.0-beta.10"), None);
        assert_eq!(found(&releases, "0.2.0-beta.1"), None);
    }

    #[test]
    fn test_versions_only_for_those_who_use_one() {
        let releases = [
            release("v0.2.0-beta.1", true, "", "a-win-x64.zip"),
            release("v0.1.1", false, "", "a-win-x64.zip"),
        ];
        let offered = |current| found(&releases, current).unwrap().version.to_string();
        assert_eq!(offered("0.1.0"), "0.1.1");
        assert_eq!(offered("0.1.0-beta.3"), "0.2.0-beta.1");
    }

    #[test]
    fn needs_a_file_that_can_be_verified() {
        let other = release("v0.3.0", false, "", "a-mac.zip");
        let no_digest = release("v0.2.0", false, "", "a-win-x64.zip").replace("sha256:", "md5:");
        assert_eq!(found(&[other.clone(), no_digest.clone()], "0.1.0"), None);
        let good = release("v0.1.1", false, "", "a-win-x64.zip");
        let update = found(&[other, no_digest, good], "0.1.0").unwrap();
        assert_eq!(update.version, version("0.1.1"));
        assert!(find(b"{\"message\":\"Not Found\"}", &version("0.1.0"), "").is_err());
    }

    #[test]
    fn notes_without_the_markdown() {
        let notes = "Mở đầu.\r\n\r\n## Thay đổi\r\n\r\n- **Nhanh** hơn, `GoRush.exe`\n  - con\n1. Xem [trang](https://a.b) [nháp]";
        assert_eq!(
            plain(notes),
            "Mở đầu.\n\nTHAY ĐỔI\n\n• Nhanh hơn, GoRush.exe\n  • con\n1. Xem trang (https://a.b) [nháp]"
        );
    }

    #[test]
    fn checks_once_a_day_and_remembers_what_was_skipped() {
        let mut checks = Checks::default();
        let now = 1_800_000_000;
        assert!(checks.due(now));
        checks.checked(now);
        assert!(!checks.due(now + DAY - 1));
        assert!(checks.due(now + DAY));
        assert!(checks.due(now - 1));

        checks.skip(&version("0.2.0"));
        let path = std::env::temp_dir().join(format!("gorush-checks-{}.toml", std::process::id()));
        checks.save_to(&path).unwrap();
        let loaded = Checks::load_from(&path);
        fs::remove_file(&path).unwrap();
        assert_eq!(loaded, checks);
        assert!(loaded.is_skipped(&version("0.2.0")));
        assert!(!loaded.is_skipped(&version("0.2.1")));
    }
}
