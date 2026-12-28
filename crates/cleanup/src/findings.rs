//! Recognises known storage in a finished scan. It only describes; it never acts.

use crate::policy::{hugging_face, Bin, Kind};
use scanner::{now, Node, Scan};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Area {
    Developer,
    System,
    Files,
    Photos,
    Apps,
}

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    /// Rebuilt or downloaded automatically. Preselected.
    Safe,
    Review,
    /// The user's own data. Never preselected.
    Personal,
}

/// How an item is reclaimed. Stays in Rust; the UI only ever sees the item's key.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    None,
    Tool { tool: &'static str, args: Vec<String> },
    Cargo { target: PathBuf, triple: Option<String>, release: bool },
    Remove(Kind),
    Trash(Bin),
    /// One of several identical files. Holds every copy, so one can always be kept.
    Copy(Vec<PathBuf>),
    /// A chosen copy, and the identical file that stays.
    Duplicate { keep: PathBuf, share: bool },
    /// An application, by bundle ID, and its Homebrew cask if it has one.
    App { id: String, cask: Option<String> },
    /// A startup item. `app` is the application it belongs to, or None if its program must be gone.
    Startup { admin: bool, app: Option<PathBuf> },
    /// A picture in the Photos library, by its identifier.
    Photo(String),
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub key: String,
    /// Position in the scan, for Show in Finder. None if it isn't a scanned file.
    pub id: Option<Vec<usize>>,
    pub path: String,
    /// Shown instead of the path when a path would mean little.
    pub label: Option<String>,
    pub size: u64,
    /// Days since the bytes changed, or for a project since its source was edited.
    pub age_days: Option<u32>,
    pub note: Option<String>,
    /// Why this item can't be selected.
    pub blocked: Option<String>,
    /// Items with the same set belong side by side: copies of one file, or similar photos.
    pub set: Option<String>,
    /// Ticked to begin with.
    pub on: bool,
    #[serde(skip)]
    pub act: Act,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub key: &'static str,
    pub area: Area,
    pub name: &'static str,
    pub detail: &'static str,
    /// Shown to the user: a command, or how files are removed. Empty when only shown.
    pub method: &'static str,
    pub risk: Risk,
    /// Items are projects, so their age is time since the last edit.
    pub projects: bool,
    pub size: u64,
    /// Largest first.
    pub items: Vec<Item>,
}

pub(crate) struct Rule {
    key: &'static str,
    area: Area,
    name: &'static str,
    detail: &'static str,
    method: &'static str,
    risk: Risk,
}

impl Rule {
    pub(crate) fn group(&self) -> Group {
        Group {
            key: self.key, area: self.area, name: self.name, detail: self.detail, method: self.method, risk: self.risk,
            projects: matches!(self.key, "rust" | "rust-release" | "node" | "next" | "venv"), size: 0, items: vec![],
        }
    }
}

pub(crate) const fn dev(key: &'static str, name: &'static str, detail: &'static str, method: &'static str, risk: Risk) -> Rule {
    Rule { key, area: Area::Developer, name, detail, method, risk }
}

const fn sys(key: &'static str, name: &'static str, detail: &'static str, method: &'static str, risk: Risk) -> Rule {
    Rule { key, area: Area::System, name, detail, method, risk }
}

use Risk::*;
static RUST: Rule = dev("rust", "Rust debug builds", "Rebuilt the next time you compile", "cargo clean --profile dev", Review);
static RUST_RELEASE: Rule = dev("rust-release", "Rust release builds", "Finished installers in release/bundle are kept", "cargo clean --release", Review);
static NODE: Rule = dev("node", "Node modules", "Reinstalled from each project's lockfile", "Direct removal", Review);
static NEXT: Rule = dev("next", "Next.js builds", "Rebuilt the next time you run the project", "Direct removal", Review);
static VENV: Rule = dev("venv", "Python environments", "Recreated from each project's requirements", "Direct removal", Review);
static CACHES: Rule = Rule { key: "caches", area: Area::System, name: "App caches", detail: "Apps rebuild these. Apps that are open are skipped", method: "Direct removal", risk: Safe };
static LOGS: Rule = Rule { key: "logs", area: Area::System, name: "App logs and crash reports", detail: "Removes entries older than 7 days", method: "Direct removal", risk: Safe };
static TRASH: Rule = Rule { key: "trash", area: Area::System, name: "Trash", detail: "Already deleted, still using space", method: "Empty from Trash", risk: Personal };
static INSTALLERS: Rule = Rule { key: "installers", area: Area::Files, name: "Installers", detail: "Disk images and packages in Downloads and on the Desktop", method: "Move to Trash", risk: Review };
static DOWNLOADS: Rule = Rule { key: "downloads", area: Area::Files, name: "Old downloads", detail: "In Downloads and unchanged for 3 months", method: "Move to Trash", risk: Personal };
static LARGE: Rule = Rule { key: "large", area: Area::Files, name: "Large and old files", detail: "Over 100 MB and unchanged for 6 months", method: "Move to Trash", risk: Personal };

/// Paths inside the home folder, with the command that cleans each.
static PLACES: &[(&str, Rule, &[&str])] = &[
    (".npm/_cacache", dev("npm", "npm cache", "Downloaded again when needed", "npm cache clean --force", Safe), &["npm", "cache", "clean", "--force"]),
    ("Library/pnpm/store", dev("pnpm", "pnpm store", "Removes only unused packages. Size shown is the whole store", "pnpm store prune", Safe), &["pnpm", "store", "prune"]),
    (".cache/uv", dev("uv", "uv cache", "Removes only unused entries. Size shown is the whole cache", "uv cache prune", Safe), &["uv", "cache", "prune"]),
    ("Library/Caches/Homebrew", dev("brew", "Homebrew downloads", "Also removes outdated versions of installed packages", "brew cleanup --prune=all", Safe), &["brew", "cleanup", "--prune=all"]),
    ("Library/Caches/Yarn", dev("yarn", "Yarn cache", "Downloaded again when needed", "yarn cache clean", Safe), &["yarn", "cache", "clean"]),
    ("Library/Caches/pip", dev("pip", "pip cache", "Downloaded again when needed", "pip3 cache purge", Safe), &["pip3", "cache", "purge"]),
    ("Library/Caches/go-build", dev("go", "Go build cache", "Rebuilt when needed", "go clean -cache", Safe), &["go", "clean", "-cache"]),
    ("Library/Caches/CocoaPods", dev("pods", "CocoaPods cache", "Downloaded again when needed", "pod cache clean --all", Safe), &["pod", "cache", "clean", "--all"]),
    ("Library/Developer/Xcode/DerivedData", dev("xcode", "Xcode derived data", "Rebuilt the next time you build", "Direct removal", Safe), &[]),
    ("Library/Developer/CoreSimulator/Devices", dev("sim", "Simulator devices", "Includes apps and data inside each simulator", "xcrun simctl delete", Review), &[]),
    (".rustup/toolchains", dev("rustup", "Rust toolchains", "Projects that pin a version download it again", "rustup toolchain uninstall", Review), &[]),
    ("Library/Containers/com.docker.docker", dev("docker", "Docker", "Volumes and containers are shown, never cleaned", "docker prune", Personal), &[]),
    (".ollama/models", dev("ollama", "Ollama models", "Models you chose to download", "ollama rm", Personal), &[]),
    (".lmstudio/models", dev("lmstudio", "LM Studio models", "Models you chose to download", "Move to Trash", Personal), &[]),
    (".crc", dev("crc", "OpenShift Local", "A virtual machine and its downloads. ReclaimMac can't clean this yet", "", Personal), &[]),
    ("Library/Android/sdk", dev("android", "Android SDK", "Manage versions in Android Studio", "", Review), &[]),
    (".cargo/registry", dev("cargo", "Cargo registry", "Cargo cleans this up itself", "", Review), &[]),
    (".gradle", dev("gradle", "Gradle", "ReclaimMac can't clean this yet", "", Review), &[]),
    (".m2", dev("maven", "Maven", "ReclaimMac can't clean this yet", "", Review), &[]),
    ("Library/Containers/com.apple.mail/Data/Library/Mail Downloads", sys("mail", "Saved mail attachments", "Copies Mail made when you opened them. An edited copy may be the only one", "Move to Trash", Personal), &[]),
    ("Library/Mail", sys("applemail", "Apple Mail", "Deleting its files could damage your mail. In Mail, choose Mailbox, then Erase Deleted Items or Erase Junk Mail. This also removes them from the server", "", Personal), &[]),
    ("Library/Group Containers/UBF8T346G9.Office/Outlook", sys("outlook", "Outlook", "Can hold On My Computer mail that exists nowhere else. Clean it inside Outlook", "", Personal), &[]),
    ("Library/Application Support/MobileSync/Backup", sys("backup", "iPhone and iPad backups", "Older backups of your devices stored on this Mac", "Move to Trash", Personal), &[]),
    (".cache/huggingface/hub", dev("hf", "Hugging Face", "Models and datasets you downloaded", "Move to Trash", Personal), &[]),
];

const LARGE_MIN: u64 = 100_000_000;
const OLD_DAYS: u32 = 180;

struct Finder<'a> {
    /// The home folder as the user knows it, whatever the scan root was.
    home: &'a Path,
    now: i64,
    groups: Vec<Group>,
}

/// `home_in_scan` differs from `home` for a whole-disk scan, which starts at the data volume.
pub fn findings(scan: &Scan, home_in_scan: &Path, home: &Path) -> Vec<Group> {
    let Ok(rel) = home_in_scan.strip_prefix(&scan.root) else { return vec![] };
    let mut id = Vec::new();
    let mut node = &scan.tree;
    for part in rel {
        let Some(i) = node.children.iter().position(|c| part == c.name.as_str()) else { return vec![] };
        id.push(i);
        node = &node.children[i];
    }
    let mut f = Finder { home, now: now(), groups: vec![] };
    f.visit(node, "", &mut id);
    f.groups.retain(|g| g.size > 1_000_000);
    tidy(&mut f.groups);
    f.groups
}

pub(crate) fn tidy(groups: &mut [Group]) {
    for g in groups.iter_mut() {
        g.size = g.items.iter().map(|i| i.size).sum();
        g.items.sort_by_key(|i| std::cmp::Reverse(i.size));
        if g.risk == Safe {
            g.items.iter_mut().for_each(|i| i.on = i.blocked.is_none() && i.act != Act::None);
        }
    }
    groups.sort_by_key(|g| std::cmp::Reverse(g.size));
}

impl Finder<'_> {
    fn add(&mut self, rule: &Rule, rel: &str, id: &[usize], n: &Node, act: Act) -> &mut Item {
        let i = self.groups.iter().position(|g| g.key == rule.key).unwrap_or_else(|| {
            self.groups.push(rule.group());
            self.groups.len() - 1
        });
        let g = &mut self.groups[i];
        g.size += n.size;
        g.items.push(Item {
            key: format!("{}:{rel}", rule.key),
            id: Some(id.to_vec()),
            path: self.home.join(rel).to_string_lossy().into_owned(),
            label: None,
            size: n.size,
            age_days: n.age_days(self.now),
            note: None,
            blocked: (act == Act::None && !rule.method.is_empty()).then(|| "Can't be cleaned here".into()),
            set: None,
            on: false,
            act,
        });
        g.items.last_mut().unwrap()
    }

    /// Each byte is claimed at most once: a claimed folder is not entered again.
    fn visit(&mut self, node: &Node, rel: &str, id: &mut Vec<usize>) {
        for (i, c) in node.children.iter().enumerate() {
            let path = if rel.is_empty() { c.name.clone() } else { format!("{rel}/{}", c.name) };
            id.push(i);
            if !self.claim(node, c, rel, &path, id) && c.is_dir && !is_package(&c.name) {
                self.visit(c, &path, id);
            }
            id.pop();
        }
    }

    fn claim(&mut self, parent: &Node, c: &Node, rel: &str, path: &str, id: &mut Vec<usize>) -> bool {
        if let Some((_, rule, cmd)) = PLACES.iter().find(|(p, ..)| *p == path) {
            match rule.key {
                "sim" | "rustup" => {
                    for (i, d) in c.children.iter().enumerate().filter(|(_, d)| d.is_dir) {
                        id.push(i);
                        self.add(rule, &format!("{path}/{}", d.name), id, d, Act::None);
                        id.pop();
                    }
                }
                "mail" | "backup" => {
                    let bin = if rule.key == "mail" { Bin::MailDownload } else { Bin::Backup };
                    for (i, d) in c.children.iter().enumerate() {
                        id.push(i);
                        let item = self.add(rule, &format!("{path}/{}", d.name), id, d, Act::Trash(bin));
                        if bin == Bin::Backup {
                            item.label = backup_name(Path::new(&item.path));
                        }
                        id.pop();
                    }
                }
                "lmstudio" => {
                    for (i, publisher) in c.children.iter().enumerate().filter(|(_, d)| d.is_dir && !d.name.starts_with('.')) {
                        id.push(i);
                        for (j, m) in publisher.children.iter().enumerate().filter(|(_, d)| d.is_dir && !d.name.starts_with('.')) {
                            id.push(j);
                            let name = format!("{}/{}", publisher.name, m.name);
                            let rel = format!("{path}/{name}");
                            self.add(rule, &rel, id, m, Act::Trash(Bin::LmStudio)).label = Some(name);
                            id.pop();
                        }
                        id.pop();
                    }
                }
                "hf" => {
                    for (i, d) in c.children.iter().enumerate().filter(|(_, d)| d.is_dir) {
                        let Some((kind, name)) = hugging_face(&d.name) else { continue };
                        id.push(i);
                        let item = self.add(rule, &format!("{path}/{}", d.name), id, d, Act::Trash(Bin::HuggingFace));
                        item.label = Some(name);
                        item.note = (kind != "models").then(|| if kind == "datasets" { "Dataset" } else { "Space" }.into());
                        id.pop();
                    }
                }
                "xcode" => { self.add(rule, path, id, c, Act::Remove(Kind::DerivedData)); }
                _ => {
                    let act = cmd.split_first().map_or(Act::None, |(tool, args)| Act::Tool { tool, args: args.iter().map(|a| a.to_string()).collect() });
                    self.add(rule, path, id, c, act);
                }
            }
            return true;
        }
        match rel {
            "Library/Caches" => {
                let item = self.add(&CACHES, path, id, c, Act::Remove(Kind::Cache));
                if c.name.starts_with("com.apple.") || c.name == "CloudKit" {
                    item.blocked = Some("Managed by macOS".into());
                }
                return true;
            }
            "Library/Logs" => { self.add(&LOGS, path, id, c, Act::Remove(Kind::Log)); return true; }
            "Downloads" | "Desktop" if [".dmg", ".pkg", ".mpkg", ".xip", ".iso"].iter().any(|e| c.name.to_lowercase().ends_with(e)) => {
                self.add(&INSTALLERS, path, id, c, Act::Trash(Bin::Download));
                return true;
            }
            "Downloads" if !c.name.starts_with('.') && c.age_days(self.now).is_some_and(|d| d >= 90) => {
                self.add(&DOWNLOADS, path, id, c, Act::Trash(Bin::Download));
                return true;
            }
            ".Trash" => { self.add(&TRASH, path, id, c, Act::Remove(Kind::TrashItem)); return true; }
            _ => {}
        }
        if path == "Library" || path.starts_with("Library/") {
            return false;
        }
        let hidden = path.split('/').any(|p| p.starts_with('.'));
        if !c.is_dir {
            if !hidden && c.size >= LARGE_MIN && c.age_days(self.now).is_some_and(|d| d >= OLD_DAYS) {
                self.add(&LARGE, path, id, c, Act::Trash(Bin::File));
            }
            return true;
        }
        // Tools keep their own node_modules and environments inside hidden folders.
        if rel.split('/').any(|p| p.starts_with('.')) {
            return false;
        }
        let idle = parent.idle_days(self.now);
        let (rule, kind) = match c.name.as_str() {
            "target" if c.cache_tag => { self.rust(c, path, id, idle); return true; }
            "node_modules" => (&NODE, Kind::NodeModules),
            ".next" => (&NEXT, Kind::Next),
            ".venv" => (&VENV, Kind::Venv),
            _ => return false,
        };
        let project = self.home.join(rel);
        let has = |names: &[&str]| project.ancestors().take_while(|p| p.starts_with(self.home)).any(|p| names.iter().any(|n| p.join(n).exists()));
        let note = match kind {
            Kind::NodeModules if !has(&["package-lock.json", "pnpm-lock.yaml", "yarn.lock", "bun.lock", "bun.lockb"]) => Some("No lockfile, so versions may change when reinstalled"),
            Kind::Venv if !has(&["requirements.txt", "pyproject.toml", "uv.lock", "poetry.lock", "Pipfile", "setup.py"]) => Some("No requirements file, so it may be hard to recreate"),
            _ => None,
        };
        let blocked = kind.evidence(&self.home.join(path)).err();
        let item = self.add(rule, path, id, c, Act::Remove(kind));
        item.age_days = idle;
        item.note = note.map(Into::into);
        item.blocked = blocked;
        true
    }

    /// Cargo's layout: target/{debug,release} and target/<triple>/{debug,release}.
    fn rust(&mut self, target: &Node, path: &str, id: &mut Vec<usize>, idle: Option<u32>) {
        let root = self.home.join(path);
        let orphan = !root.parent().is_some_and(|p| p.join("Cargo.toml").is_file());
        for (i, c) in target.children.iter().enumerate().filter(|(_, c)| c.is_dir) {
            id.push(i);
            if c.name == "debug" || c.name == "release" {
                self.rust_profile(c, None, &root, &format!("{path}/{}", c.name), id, idle, orphan);
            } else {
                for (j, p) in c.children.iter().enumerate().filter(|(_, p)| p.is_dir && (p.name == "debug" || p.name == "release")) {
                    id.push(j);
                    self.rust_profile(p, Some(&c.name), &root, &format!("{path}/{}/{}", c.name, p.name), id, idle, orphan);
                    id.pop();
                }
            }
            id.pop();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn rust_profile(&mut self, n: &Node, triple: Option<&str>, root: &Path, path: &str, id: &[usize], idle: Option<u32>, orphan: bool) {
        let release = n.name == "release";
        let act = Act::Cargo { target: root.into(), triple: triple.map(Into::into), release };
        let kept = n.child("bundle").map_or(0, |b| b.size);
        let rule = if release { &RUST_RELEASE } else { &RUST };
        let item = self.add(rule, path, id, n, act);
        item.size -= kept;
        item.age_days = idle;
        item.note = (kept > 0).then(|| "Installers are kept".into());
        item.blocked = orphan.then(|| "No Cargo.toml beside this folder".into());
        self.groups.iter_mut().find(|g| g.key == rule.key).unwrap().size -= kept;
    }
}

/// "Edward's iPhone, 12 Mar 2025", from the backup's own description.
fn backup_name(path: &Path) -> Option<String> {
    let info = plist::Value::from_file(path.join("Info.plist")).ok()?;
    let d = info.as_dictionary()?;
    let name = d.get("Device Name")?.as_string()?;
    let date = d.get("Last Backup Date").and_then(|d| d.as_date()).map(|d| d.to_xml_format());
    Some(date.and_then(|d| d.get(..10).map(|d| format!("{name}, backed up {d}"))).unwrap_or_else(|| name.into()))
}

/// Packages look like one file in Finder, so their insides are not listed.
pub(crate) fn is_package(name: &str) -> bool {
    [".app", ".photoslibrary", ".sparsebundle", ".xcarchive"].iter().any(|e| name.ends_with(e))
}
