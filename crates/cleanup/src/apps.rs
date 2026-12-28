//! Installed apps, what they stored, and what removed apps left behind.

use crate::findings::{Act, Area, Group, Item, Risk};
use crate::policy::{allow_app, allow_trash, Bin, APP_DATA};
use crate::system::measure;
use crate::Env;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(20);
const SELF: &str = "com.eklab.reclaimmac";

#[derive(Serialize, Debug, Clone)]
pub struct App {
    pub path: String,
    pub name: String,
    pub id: String,
    pub version: String,
    pub from: &'static str,
    pub size: u64,
}

fn info(app: &Path) -> Option<plist::Dictionary> {
    plist::Value::from_file(app.join("Contents/Info.plist")).ok()?.into_dictionary()
}

fn text(d: &plist::Dictionary, key: &str) -> Option<String> {
    d.get(key)?.as_string().map(Into::into)
}

pub fn bundle_id(app: &Path) -> Option<String> {
    text(&info(app)?, "CFBundleIdentifier")
}

/// Apps in each root, and in folders directly inside it such as "Adobe Acrobat DC".
fn paths(env: &Env) -> Vec<PathBuf> {
    let list = |d: &Path| -> Vec<PathBuf> { fs::read_dir(d).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect() };
    let is_app = |p: &PathBuf| p.extension().is_some_and(|e| e == "app");
    env.apps.iter().flat_map(|root| list(root)).flat_map(|p| if is_app(&p) { vec![p] } else { list(&p).into_iter().filter(is_app).collect() }).collect()
}

/// Largest first. Apple's own apps and this one are left out.
pub fn list(env: &Env) -> Vec<App> {
    let casks = casks(env);
    let mut apps: Vec<App> = paths(env).into_par_iter().filter_map(|p| {
        let d = info(&p)?;
        let id = text(&d, "CFBundleIdentifier")?;
        if id.starts_with("com.apple.") || id == SELF {
            return None;
        }
        Some(App {
            name: p.file_stem()?.to_string_lossy().into_owned(),
            version: text(&d, "CFBundleShortVersionString").unwrap_or_default(),
            from: if casks.contains_key(&p) { "Homebrew" } else if p.join("Contents/_MASReceipt/receipt").exists() { "App Store" } else { "Downloaded" },
            size: measure(&p, false).map_or(0, |m| m.0),
            path: p.to_string_lossy().into_owned(), id,
        })
    }).collect();
    apps.sort_by(|a, b| b.size.cmp(&a.size).then(a.name.cmp(&b.name)));
    apps
}

/// Where each Homebrew cask put its app.
fn casks(env: &Env) -> HashMap<PathBuf, String> {
    let json = env.run("brew", ["info", "--json=v2", "--installed", "--cask"], LIMIT).ok().filter(|o| o.ok).map(|o| o.stdout).unwrap_or_default();
    let json: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
    let mut map = HashMap::new();
    for c in json["casks"].as_array().into_iter().flatten() {
        for a in c["artifacts"].as_array().into_iter().flatten() {
            let Some(name) = a["app"][0].as_str() else { continue };
            let target = a["target"].as_str().map_or_else(|| Path::new("/Applications").join(name), PathBuf::from);
            if let Some(t) = c["token"].as_str() {
                map.insert(target, t.to_string());
            }
        }
    }
    map
}

fn item(key: &str, path: &Path, act: Act, on: bool, note: Option<&str>) -> Item {
    let path_text = path.to_string_lossy().into_owned();
    Item {
        key: format!("{key}:{path_text}"), id: None, path: path_text, label: None, size: measure(path, false).map_or(0, |m| m.0),
        age_days: None, note: note.map(Into::into), blocked: None, set: None, on, act,
    }
}

/// A file name without the endings macOS adds to a bundle ID.
fn stem(name: &str) -> &str {
    [".plist", ".savedState", ".binarycookies"].iter().find_map(|s| name.strip_suffix(s)).unwrap_or(name)
}

/// The app and everything it stored. Only matches on the full bundle ID are ticked.
pub fn inspect(env: &Env, app: &Path) -> Result<Group, String> {
    let d = info(app).ok_or("This app couldn't be read")?;
    let id = text(&d, "CFBundleIdentifier").ok_or("This app has no identifier")?;
    allow_app(app, &id, &env.apps)?;
    let mut names: HashSet<String> = [text(&d, "CFBundleName"), text(&d, "CFBundleDisplayName"), app.file_stem().map(|n| n.to_string_lossy().into_owned())].into_iter().flatten().collect();
    names.retain(|n| n.len() > 2);
    let others: Vec<String> = paths(env).iter().filter(|p| *p != app).filter_map(|p| bundle_id(p)).collect();
    let groups = shared_groups(env, app);

    let mut items = vec![item("app", app, Act::App { id: id.clone(), cask: casks(env).remove(app) }, true, None)];
    for (plist, admin) in startup_files(env) {
        if program(&plist).is_some_and(|p| p.starts_with(app)) {
            let note = if admin { "Startup item. macOS asks for your password" } else { "Startup item" };
            items.push(item("app", &plist, Act::Startup { admin, app: Some(app.into()) }, true, Some(note)));
        }
    }
    for dir in APP_DATA {
        for e in fs::read_dir(env.home.join("Library").join(dir)).into_iter().flatten().flatten() {
            let Ok(name) = e.file_name().into_string() else { continue };
            let s = stem(&name);
            // "com.sample.app.helper" belongs to com.sample.app, unless a closer match is installed.
            let exact = s == id || (s.starts_with(&format!("{id}.")) && !others.iter().any(|o| o.len() > id.len() && (s == o || s.starts_with(&format!("{o}.")))));
            let (on, note) = if exact {
                (true, None)
            } else if groups.contains(&name) {
                (false, Some("May be shared with other apps from the same developer"))
            } else if names.contains(s) {
                (false, Some("Matched by name only. Check that it belongs to this app"))
            } else {
                continue;
            };
            let act = Act::Trash(Bin::AppData);
            if allow_trash(Bin::AppData, &e.path(), &env.home).is_ok() {
                items.push(item("app", &e.path(), act, on, note));
            }
        }
    }
    items[1..].sort_by_key(|i| (!i.on, std::cmp::Reverse(i.size)));
    Ok(Group {
        key: "app", area: Area::Apps, name: "Uninstall", detail: "The app and what it stored", method: "Move to Trash",
        risk: Risk::Personal, projects: false, size: items.iter().map(|i| i.size).sum(), items,
    })
}

/// Shared folders the app is signed to use.
fn shared_groups(env: &Env, app: &Path) -> HashSet<String> {
    let Ok(out) = env.run("codesign", ["-d".as_ref(), "--entitlements".as_ref(), "-".as_ref(), "--xml".as_ref(), app.as_os_str()], LIMIT) else { return HashSet::new() };
    let value = plist::Value::from_reader_xml(out.stdout.as_bytes()).ok().and_then(|v| v.into_dictionary());
    let list = value.as_ref().and_then(|d| d.get("com.apple.security.application-groups")).and_then(|g| g.as_array());
    list.into_iter().flatten().filter_map(|g| g.as_string().map(Into::into)).collect()
}

/// Reverse-domain names such as "com.example.app". Anything else is too vague to judge.
fn looks_like_id(s: &str) -> bool {
    const TOP: &[&str] = &["com", "net", "org", "io", "app", "dev", "co", "me", "ai", "us", "uk", "de", "fr", "nl", "eu", "ch", "se", "no", "jp", "cn", "hk", "tw", "kr", "ru", "ca", "au", "tv", "info", "xyz"];
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() >= 3 && TOP.contains(&parts[0]) && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
}

fn vendor(id: &str) -> String {
    id.split('.').take(2).collect::<Vec<_>>().join(".").to_lowercase()
}

/// Data named after an app that is nowhere on this Mac. If any app from the same developer is
/// installed, it is assumed to be in use. None without a list of apps, which would prove nothing.
pub fn leftovers(env: &Env) -> Option<Group> {
    let found = env.run("mdfind", ["kMDItemContentType == 'com.apple.application-bundle'"], LIMIT).ok().filter(|o| o.ok)?;
    let known: Vec<PathBuf> = found.stdout.lines().map(PathBuf::from).filter(|p| !p.starts_with(env.home.join(".Trash"))).collect();
    if known.is_empty() {
        return None;
    }
    let vendors: HashSet<String> = known.into_par_iter().chain(paths(env)).filter_map(|p| bundle_id(&p)).map(|i| vendor(&i)).collect();

    let mut by: BTreeMap<String, Vec<Item>> = BTreeMap::new();
    // Caches and logs have their own groups, and shared containers can't be tied to one app.
    for dir in APP_DATA.iter().filter(|d| !matches!(**d, "Caches" | "Logs" | "Group Containers")) {
        for e in fs::read_dir(env.home.join("Library").join(dir)).into_iter().flatten().flatten() {
            let Ok(name) = e.file_name().into_string() else { continue };
            let id = stem(&name);
            if looks_like_id(id) && !vendors.contains(&vendor(id)) && allow_trash(Bin::AppData, &e.path(), &env.home).is_ok() {
                let mut i = item("leftovers", &e.path(), Act::Trash(Bin::AppData), false, None);
                i.note = Some(format!("No app from {} is installed", vendor(id)));
                by.entry(vendor(id)).or_default().push(i);
            }
        }
    }
    let mut items: Vec<Item> = by.into_values().filter(|v| v.iter().map(|i| i.size).sum::<u64>() > 1_000_000).flatten().collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.size));
    (!items.is_empty()).then(|| Group {
        key: "leftovers", area: Area::Apps, name: "Leftovers", detail: "Data from apps that are no longer installed", method: "Move to Trash",
        risk: Risk::Personal, projects: false, size: items.iter().map(|i| i.size).sum(), items,
    })
}

fn startup_files(env: &Env) -> Vec<(PathBuf, bool)> {
    env.launch.iter().flat_map(|(d, admin)| {
        fs::read_dir(d).into_iter().flatten().flatten().map(|e| (e.path(), *admin)).filter(|(p, _)| p.extension().is_some_and(|e| e == "plist")).collect::<Vec<_>>()
    }).collect()
}

/// The program a startup item runs, if it names one by full path.
fn program(plist: &Path) -> Option<PathBuf> {
    let d = plist::Value::from_file(plist).ok()?.into_dictionary()?;
    let p = text(&d, "Program").or_else(|| d.get("ProgramArguments")?.as_array()?.first()?.as_string().map(Into::into))?;
    p.starts_with('/').then(|| p.into())
}

/// Gone, and not merely on a drive that isn't plugged in or in a folder we can't see into.
fn is_missing(p: &Path) -> bool {
    !p.starts_with("/Volumes") && matches!(fs::symlink_metadata(p), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

pub fn startup_items(env: &Env) -> Option<Group> {
    let items: Vec<Item> = startup_files(env).into_iter().filter_map(|(plist, admin)| {
        let program = program(&plist).filter(|p| is_missing(p))?;
        let mut i = item("startup", &plist, Act::Startup { admin, app: None }, false, None);
        i.label = Some(plist.file_stem()?.to_string_lossy().into_owned());
        i.note = Some(format!("Tries to start {}, which is gone{}", program.display(), if admin { ". macOS asks for your password" } else { "" }));
        i.blocked = (admin && !safe_name(&plist)).then(|| "Unusual file name. Remove it in Finder".into());
        Some(i)
    }).collect();
    (!items.is_empty()).then(|| Group {
        key: "startup", area: Area::Apps, name: "Broken startup items", detail: "They try to start apps that were removed", method: "Move to Trash",
        risk: Risk::Review, projects: false, size: items.iter().map(|i| i.size).sum(), items,
    })
}

fn safe_name(p: &Path) -> bool {
    p.to_str().is_some_and(|s| s.chars().all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c)) && !s.contains(".."))
}

pub fn allow_startup(plist: &Path, admin: bool, app: Option<&Path>, env: &Env) -> Result<(), String> {
    let parent = plist.parent().ok_or("Not a startup item")?;
    if !env.launch.iter().any(|(d, a)| d == parent && *a == admin) || plist.extension().is_none_or(|e| e != "plist") {
        return Err("Not a startup item".into());
    }
    if !fs::symlink_metadata(plist).is_ok_and(|m| m.is_file()) || (admin && !safe_name(plist)) {
        return Err("Unusual file. Remove it in Finder".into());
    }
    match program(plist) {
        Some(p) if is_missing(&p) || app.is_some_and(|a| p.starts_with(a)) => Ok(()),
        _ => Err("Its program exists, so it may be in use".into()),
    }
}

/// macOS shows its own password prompt; the password never reaches this app. Every path has been
/// through `allow_startup`, so it contains nothing a shell would interpret.
pub fn remove_as_admin(paths: &[PathBuf], env: &Env) -> Result<(), String> {
    let trash = env.home.join(".Trash");
    if !paths.iter().all(|p| safe_name(p)) || !safe_name(&trash) {
        return Err("Unusual file name. Remove it in Finder".into());
    }
    let uid = unsafe { libc::getuid() };
    let script: Vec<String> = paths.iter().map(|p| {
        let domain = if p.starts_with("/Library/LaunchDaemons") { "system".into() } else { format!("gui/{uid}") };
        let to = trash.join(format!("{}-{}", scanner::now(), p.file_name().unwrap_or_default().to_string_lossy()));
        format!("/bin/launchctl bootout {domain} {0} 2>/dev/null; /bin/mv -n {0} {1} && /usr/sbin/chown {uid} {1}", p.display(), to.display())
    }).collect();
    let run = "on run argv\ndo shell script (item 1 of argv) with prompt \"ReclaimMac wants to remove broken startup items.\" with administrator privileges\nend run";
    let out = env.run("osascript", ["-e", run, &script.join("\n")], Duration::from_secs(300))?;
    match out.ok {
        true => Ok(()),
        false if out.stderr.contains("-128") => Err("You cancelled the password prompt".into()),
        false => Err(out.summary()),
    }
}
