//! Writes THIRD-PARTY.txt: licenses/intro.txt, then the license of every library that ends up in
//! Gõ Rush for Windows, macOS or Linux, as Cargo knows them, and that of Rust's own. To be run after any change to Cargo.lock:
//!
//!     cargo run -p gorush-app --example third_party
//!
//! With `-- --check` it only says whether the file is up to date. It would rather stop than leave
//! a library out.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::{env, fs};

use serde_json::Value;

const FILE: &str = "THIRD-PARTY.txt";
const INTRO: &str = "licenses/intro.txt";

/// The systems, with the crate and the targets of each
const SYSTEMS: [(&str, &str, &[&str]); 3] = [
    ("Windows", "gorush-windows", &["x86_64-pc-windows-msvc"]),
    (
        "macOS",
        "gorush-macos",
        &["aarch64-apple-darwin", "x86_64-apple-darwin"],
    ),
    (
        "Linux",
        "gorush-linux",
        &["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"],
    ),
];

/// Libraries that come without the text of their license, by repository. This one is
/// LICENSE-MIT.txt there, as of December 2026: it was added after the versions in use.
const ELSEWHERE: [(&str, &str); 1] = [("https://github.com/madsmtm/objc2", "licenses/objc2.txt")];

/// Libraries with a second license, which only asks to come along: the library, its licenses, and
/// the file with the second one
const BOTH: [(&str, &str, &str); 1] = [(
    "unicode-ident",
    "(MIT OR Apache-2.0) AND Unicode-3.0",
    "LICENSE-UNICODE",
)];

/// Rust's own library, which Cargo doesn't list. From COPYRIGHT-library.html and the licenses that
/// come with Rust 1.100, in share/doc.
const RUST: &str = "licenses/rust.txt";

/// The first words of the permission every MIT license gives
const PERMISSION: &str = "Permission is hereby granted, free of charge";

type Result<T> = std::result::Result<T, String>;

/// The systems a library is used on, by its name
type Users = BTreeMap<String, BTreeSet<&'static str>>;

fn main() -> ExitCode {
    let check = env::args().any(|argument| argument == "--check");
    match run(check) {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(check: bool) -> Result<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    env::set_current_dir(&root).map_err(|error| format!("{}: {error}", root.display()))?;

    // By the text without its line breaks, which differ between copies of the same license
    let mut licenses: BTreeMap<String, (String, Users)> = BTreeMap::new();
    for (system, package, targets) in SYSTEMS {
        for target in targets {
            for library in libraries(package, target)? {
                let text = license_text(&library)?;
                let (_, users) = licenses
                    .entry(on_one_line(&text))
                    .or_insert_with(|| (text, Users::new()));
                let name = string(&library, "name").to_owned();
                users.entry(name).or_default().insert(system);
            }
        }
    }

    let mut file = read(INTRO)?.trim_end().to_owned() + "\n";
    let mut licenses: Vec<_> = licenses.into_values().collect();
    licenses.sort_by_key(|(_, users)| users.keys().next().cloned());
    let mut count = 0;
    for (text, users) in &licenses {
        count += users.len();
        file += &format!("\n{}\n{}\n{text}\n", "-".repeat(72), names(users));
    }
    file += &format!(
        "\n{}\nLinux, Windows, macOS: thư viện chuẩn của Rust\n\n{}\n",
        "-".repeat(72),
        tidy(&read(RUST)?)
    );
    if !check {
        fs::write(FILE, file).map_err(|error| format!("{FILE}: {error}"))?;
        return Ok(format!(
            "{FILE}: {count} thư viện, {} văn bản giấy phép",
            licenses.len()
        ));
    }
    if read(FILE)? == file {
        Ok(format!("{FILE} đúng với Cargo.lock"))
    } else {
        Err(format!(
            "{FILE} đã cũ. Chạy: cargo run -p gorush-app --example third_party"
        ))
    }
}

/// The names and versions of all that is linked into this package. `cargo metadata` can't tell: it
/// also counts what a library only needs for its own macros.
fn linked(package: &str, target: &str) -> Result<HashSet<String>> {
    let output = Command::new(env::var_os("CARGO").unwrap_or("cargo".into()))
        .args(["tree", "--locked", "--package", package, "--target", target])
        .args(["--edges", "normal,no-proc-macro", "--prefix", "none"])
        .args(["--format", "{p}"])
        .output()
        .map_err(|error| format!("cargo tree: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let name_and_version = |line: &str| {
        let mut words = line.split(' ');
        Some(format!("{} {}", words.next()?, words.next()?))
    };
    let tree = String::from_utf8_lossy(&output.stdout);
    Ok(tree.lines().filter_map(name_and_version).collect())
}

/// What is linked into this package, its own crates left out. Build scripts and procedural macros
/// only run while building.
fn libraries(package: &str, target: &str) -> Result<Vec<Value>> {
    let output = Command::new(env::var_os("CARGO").unwrap_or("cargo".into()))
        .args(["metadata", "--format-version=1", "--locked"])
        .args(["--filter-platform", target])
        .output()
        .map_err(|error| format!("cargo metadata: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let metadata: Value =
        serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())?;
    let packages: HashMap<_, _> = array(&metadata["packages"])
        .map(|package| (string(package, "id"), package))
        .collect();
    let nodes: HashMap<_, _> = array(&metadata["resolve"]["nodes"])
        .map(|node| (string(node, "id"), node))
        .collect();

    let first = packages
        .values()
        .find(|found| string(found, "name") == package)
        .ok_or_else(|| format!("Không có {package}"))?;
    let linked = linked(package, target)?;
    let mut waiting = vec![string(first, "id")];
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    while let Some(id) = waiting.pop() {
        let package = packages[id];
        let is_macro = array(&package["targets"])
            .flat_map(|target| array(&target["kind"]))
            .any(|kind| kind == "proc-macro");
        let name = format!(
            "{} v{}",
            string(package, "name"),
            string(package, "version")
        );
        if is_macro || !linked.contains(&name) || !seen.insert(id) {
            continue;
        }
        if !package["source"].is_null() {
            found.push(package.clone());
        }
        waiting.extend(
            array(&nodes[id]["deps"])
                .filter(|dep| array(&dep["dep_kinds"]).any(|kind| kind["kind"].is_null()))
                .map(|dep| string(dep, "pkg")),
        );
    }
    Ok(found)
}

fn license_text(library: &Value) -> Result<String> {
    let name = string(library, "name");
    let license = string(library, "license");
    let second = BOTH
        .iter()
        .find(|(known, licenses, _)| *known == name && *licenses == license)
        .map(|(_, _, file)| *file);
    if second.is_none() && !allows_mit(license) {
        return Err(format!(
            "{name}: giấy phép {license:?} không có lựa chọn MIT. Xem có dùng được không, rồi sửa third_party.rs"
        ));
    }
    let repository = string(library, "repository");
    if let Some((_, file)) = ELSEWHERE.iter().find(|(known, _)| *known == repository) {
        return Ok(tidy(&read(file)?));
    }
    let folder = Path::new(string(library, "manifest_path"))
        .parent()
        .unwrap_or(Path::new("."));
    let entries = fs::read_dir(folder).map_err(|error| format!("{name}: {error}"))?;
    let mut paths: Vec<_> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .collect();
    paths.sort();
    let texts = |starts: &[&str]| -> Vec<String> {
        let wanted = |path: &&PathBuf| {
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            let file = file.to_lowercase();
            starts.iter().any(|start| file.starts_with(start))
        };
        let read = |path| fs::read_to_string(path).ok();
        paths.iter().filter(wanted).filter_map(read).collect()
    };
    let text = texts(&["license", "licence"])
        .into_iter()
        .find(|text| on_one_line(text).contains(PERMISSION))
        .map(|text| tidy(&text))
        .ok_or_else(|| {
            format!("{name}: không kèm văn bản MIT. Lấy từ {repository}, rồi thêm vào ELSEWHERE trong third_party.rs")
        })?;
    if let Some(second) = second {
        let second = read(&folder.join(second).to_string_lossy())?;
        return Ok(format!("{text}\n\n{}", tidy(&second)));
    }
    if !holders(&text).is_empty() {
        return Ok(text);
    }
    // Some say whose it is in another file, some nowhere
    let holders = texts(&["copying", "copyright", "notice"])
        .iter()
        .flat_map(|text| holders(text))
        .collect::<Vec<_>>()
        .join("\n");
    Ok(format!("{holders}\n\n{text}").trim_start().to_owned())
}

/// The lines that say whose it is
fn holders(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| line.starts_with("Copyright"))
        .map(str::to_owned)
        .collect()
}

/// "MIT", "Apache-2.0 OR MIT", "MIT/Apache-2.0", but nothing that asks for more besides
fn allows_mit(license: &str) -> bool {
    !license.contains(" AND ")
        && license
            .split(" OR ")
            .flat_map(|part| part.split('/'))
            .any(|part| part.trim() == "MIT")
}

fn on_one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Without the margins that some have
fn tidy(text: &str) -> String {
    let lines: Vec<_> = text.lines().map(str::trim_end).collect();
    let margin = |line: &&str| line.len() - line.trim_start().len();
    let least = lines
        .iter()
        .filter(|line| !line.is_empty())
        .map(margin)
        .min();
    let lines = lines
        .iter()
        .map(|line| line.get(least.unwrap_or(0)..).unwrap_or_default());
    lines
        .collect::<Vec<_>>()
        .join("\n")
        .trim_matches('\n')
        .to_owned()
}

/// The libraries, each group of them after the systems it is used on
fn names(users: &Users) -> String {
    let mut groups: BTreeMap<_, Vec<&str>> = BTreeMap::new();
    for (name, systems) in users {
        groups.entry(systems).or_default().push(name);
    }
    let mut lines = String::new();
    for (systems, names) in groups {
        let systems: Vec<_> = systems.iter().copied().collect();
        let mut line = format!("{}:", systems.join(", "));
        for (index, name) in names.iter().enumerate() {
            let comma = if index + 1 < names.len() { "," } else { "" };
            if line.chars().count() + name.len() + 2 > 72 {
                lines += &line;
                lines += "\n";
                line = " ".to_owned();
            }
            line += &format!(" {name}{comma}");
        }
        lines += &line;
        lines += "\n";
    }
    lines
}

/// Git on Windows may have changed the line ends
fn read(file: &str) -> Result<String> {
    fs::read_to_string(file)
        .map(|text| text.replace("\r\n", "\n"))
        .map_err(|error| format!("{file}: {error}"))
}

fn array(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn string<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}
