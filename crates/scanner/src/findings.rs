//! Recognises known storage in a finished scan. It only describes; it never acts.

use crate::{now, Node, Scan};
use serde::Serialize;
use std::path::Path;

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Area {
    Developer,
    System,
    Files,
}

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Safe,
    Review,
    Personal,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: Vec<usize>,
    pub path: String,
    pub size: u64,
    pub age_days: Option<u32>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub key: &'static str,
    pub area: Area,
    pub name: &'static str,
    pub detail: &'static str,
    /// How it will be removed. Empty when it is only shown.
    pub method: &'static str,
    pub risk: Risk,
    pub size: u64,
    /// Largest first.
    pub items: Vec<Item>,
}

struct Rule {
    key: &'static str,
    area: Area,
    name: &'static str,
    detail: &'static str,
    method: &'static str,
    risk: Risk,
}

const fn dev(key: &'static str, name: &'static str, detail: &'static str, method: &'static str, risk: Risk) -> Rule {
    Rule { key, area: Area::Developer, name, detail, method, risk }
}

use Risk::*;
static RUST: Rule = dev("rust", "Rust build folders", "Rebuilt the next time you compile", "cargo clean", Review);
static NODE: Rule = dev("node", "Node modules", "Reinstalled from each project's lockfile", "Direct removal", Review);
static NEXT: Rule = dev("next", "Next.js builds", "Rebuilt the next time you run the project", "Direct removal", Review);
static VENV: Rule = dev("venv", "Python environments", "Recreated from each project's requirements", "Direct removal", Review);

/// Paths inside the home folder.
static PLACES: &[(&str, Rule)] = &[
    (".npm", dev("npm", "npm cache", "Downloaded again when needed", "npm cache clean --force", Safe)),
    ("Library/pnpm/store", dev("pnpm", "pnpm store", "Removes only unused packages. Size shown is the whole store", "pnpm store prune", Safe)),
    (".cache/uv", dev("uv", "uv cache", "Removes only unused entries. Size shown is the whole cache", "uv cache prune", Safe)),
    ("Library/Caches/Homebrew", dev("brew", "Homebrew downloads", "Old installers and packages", "brew cleanup", Safe)),
    ("Library/Caches/Yarn", dev("yarn", "Yarn cache", "Downloaded again when needed", "yarn cache clean", Safe)),
    ("Library/Caches/pip", dev("pip", "pip cache", "Downloaded again when needed", "pip cache purge", Safe)),
    ("Library/Caches/go-build", dev("go", "Go build cache", "Rebuilt when needed", "go clean -cache", Safe)),
    ("Library/Developer/Xcode/DerivedData", dev("xcode", "Xcode derived data", "Rebuilt the next time you build", "Direct removal", Safe)),
    ("Library/Developer/CoreSimulator/Devices", dev("sim", "Simulator devices", "Includes apps and data inside each simulator", "xcrun simctl delete", Review)),
    (".rustup/toolchains", dev("rustup", "Rust toolchains", "Keep the ones your projects use", "rustup toolchain uninstall", Review)),
    ("Library/Containers/com.docker.docker", dev("docker", "Docker", "Images, build cache and volumes. Volumes can hold databases", "docker builder prune", Personal)),
    (".ollama/models", dev("ollama", "Ollama models", "Models you chose to download", "ollama rm", Personal)),
    (".lmstudio/models", dev("lmstudio", "LM Studio models", "Models you chose to download", "", Personal)),
    (".crc", dev("crc", "OpenShift Local", "A virtual machine and its downloads. Shown only for now", "", Personal)),
    ("Library/Android/sdk", dev("android", "Android SDK", "Manage versions in Android Studio", "", Review)),
    (".cargo/registry", dev("cargo", "Cargo registry", "Cargo cleans this up itself", "", Review)),
    (".gradle", dev("gradle", "Gradle", "Shown only for now", "", Review)),
    (".m2", dev("maven", "Maven", "Shown only for now", "", Review)),
    (".cache/huggingface", dev("hf", "Hugging Face", "Models and datasets you downloaded", "", Personal)),
];

static CACHES: Rule = Rule { key: "caches", area: Area::System, name: "App caches", detail: "Apps rebuild these as you use them", method: "Direct removal", risk: Safe };
static LOGS: Rule = Rule { key: "logs", area: Area::System, name: "App logs and crash reports", detail: "Entries older than 7 days", method: "Direct removal", risk: Safe };
static TRASH: Rule = Rule { key: "trash", area: Area::System, name: "Trash", detail: "Already deleted, still using space", method: "Empty Trash", risk: Personal };
static LARGE: Rule = Rule { key: "large", area: Area::Files, name: "Large and old files", detail: "Over 100 MB and unchanged for 6 months", method: "Move to Trash", risk: Personal };

const LARGE_MIN: u64 = 100_000_000;
const OLD_DAYS: u32 = 180;

struct Hit {
    rule: &'static Rule,
    item: Item,
}

pub fn findings(scan: &Scan, home: &Path) -> Vec<Group> {
    // The home folder may be the scan root or somewhere below it.
    let Ok(rel) = home.strip_prefix(&scan.root) else { return vec![] };
    let mut id = Vec::new();
    let mut node = &scan.tree;
    for part in rel {
        let Some(i) = node.children.iter().position(|c| part == c.name.as_str()) else { return vec![] };
        id.push(i);
        node = &node.children[i];
    }

    let mut hits = Vec::new();
    visit(node, "", &mut id, home, now(), &mut hits);

    let mut groups: Vec<Group> = Vec::new();
    for Hit { rule: r, item } in hits {
        match groups.iter_mut().find(|g| g.key == r.key) {
            Some(g) => {
                g.size += item.size;
                g.items.push(item);
            }
            None => groups.push(Group {
                key: r.key, area: r.area, name: r.name, detail: r.detail, method: r.method, risk: r.risk,
                size: item.size, items: vec![item],
            }),
        }
    }
    groups.retain(|g| g.size > 1_000_000);
    for g in &mut groups {
        g.items.sort_unstable_by(|a, b| b.size.cmp(&a.size));
    }
    groups.sort_unstable_by(|a, b| b.size.cmp(&a.size));
    groups
}

/// Each byte is claimed at most once: a claimed folder is not entered again.
fn visit(node: &Node, rel: &str, id: &mut Vec<usize>, home: &Path, now: i64, out: &mut Vec<Hit>) {
    for (i, c) in node.children.iter().enumerate() {
        let path = if rel.is_empty() { c.name.clone() } else { format!("{rel}/{}", c.name) };
        id.push(i);
        let hidden = path.split('/').any(|p| p.starts_with('.'));
        let in_library = path == "Library" || path.starts_with("Library/");
        let rule = if let Some((_, r)) = PLACES.iter().find(|(p, _)| *p == path) {
            Some(r)
        } else if !c.is_dir {
            let old = c.age_days(now).is_some_and(|d| d >= OLD_DAYS);
            match rel {
                "Library/Caches" => Some(&CACHES),
                "Library/Logs" => Some(&LOGS),
                ".Trash" => Some(&TRASH),
                _ => (!in_library && !hidden && c.size >= LARGE_MIN && old).then_some(&LARGE),
            }
        } else {
            match (rel, c.name.as_str()) {
                ("Library/Caches", _) => Some(&CACHES),
                ("Library/Logs", _) => Some(&LOGS),
                (".Trash", _) => Some(&TRASH),
                _ if in_library || hidden && !matches!(c.name.as_str(), ".next" | ".venv") => None,
                (_, "target") if c.cache_tag => Some(&RUST),
                (_, "node_modules") => Some(&NODE),
                (_, ".next") => Some(&NEXT),
                (_, ".venv") => Some(&VENV),
                _ => None,
            }
        };
        match rule {
            Some(rule) => out.push(Hit {
                rule,
                item: Item { id: id.clone(), path: home.join(&path).to_string_lossy().into_owned(), size: c.size, age_days: c.age_days(now) },
            }),
            // Packages look like one file in Finder, so their insides are not listed.
            None if c.is_dir && ![".app", ".photoslibrary", ".sparsebundle"].iter().any(|e| c.name.ends_with(e)) => {
                visit(c, &path, id, home, now, out)
            }
            None => {}
        }
        id.pop();
    }
}
