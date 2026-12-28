//! Temporary files, and an explanation of what macOS calls System Data.

use crate::findings::{Act, Area, Group, Item, Risk};
use crate::policy::{is_claude, Kind};
use crate::Env;
use rayon::prelude::*;
use scanner::{Node, Scan, Volume};
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const TEMP_DAYS: i64 = 3;

/// Without this permission, Mail, Messages, Safari and backups can't be read.
pub fn full_disk_access(home: &Path) -> bool {
    // Always present and always protected, unlike Mail's folder.
    fs::File::open(home.join("Library/Application Support/com.apple.TCC/TCC.db")).is_ok()
}

/// Size, and the latest change to anything inside. None if part of it can't be read.
pub(crate) fn measure(path: &Path, strict: bool) -> Option<(u64, i64)> {
    let md = fs::symlink_metadata(path).ok()?;
    let mut total = (md.blocks() * 512, if md.is_dir() { 0 } else { if strict { md.mtime().max(md.ctime()) } else { md.mtime() } });
    if md.is_dir() {
        for e in fs::read_dir(path).ok()? {
            let (size, newest) = measure(&e.ok()?.path(), strict)?;
            total = (total.0 + size, total.1.max(newest));
        }
        if total.1 == 0 {
            total.1 = md.mtime(); // empty folder
        }
    }
    Some(total)
}

pub fn is_old_temp(path: &Path, strict: bool) -> bool {
    measure(path, strict).is_some_and(|(_, newest)| newest < scanner::now() - TEMP_DAYS * 86_400)
}

pub fn temporary(env: &Env) -> Option<Group> {
    let now = scanner::now();
    let entries: Vec<_> = fs::read_dir(&env.temp).ok()?.flatten().collect();
    let mut items: Vec<Item> = entries.into_par_iter().filter_map(|e| {
        let name = e.file_name().into_string().ok()?;
        if name.starts_with("com.apple.") || e.file_type().ok()?.is_symlink() {
            return None;
        }
        let (size, newest) = measure(&e.path(), env.strict_temp)?;
        (newest < now - TEMP_DAYS * 86_400 && size > 0).then(|| Item {
            key: format!("temp:{name}"), id: None, path: e.path().to_string_lossy().into_owned(), label: Some(name), size,
            age_days: Some(((now - newest) / 86_400) as u32), note: None, blocked: None, set: None, on: true, act: Act::Remove(Kind::Temp),
        })
    }).collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.size));
    let size = items.iter().map(|i| i.size).sum();
    (size > 1_000_000).then_some(Group {
        key: "temp", area: Area::System, name: "Temporary files", detail: "Left behind by apps and unchanged for 3 days",
        method: "Direct removal", risk: Risk::Safe, projects: false, size, items,
    })
}

/// Like `measure`, for folders with very many files that may be changing: works in parallel, counts
/// hard-linked files once, and accepts that something may disappear meanwhile.
fn gauge(path: &Path, strict: bool, linked: &Mutex<HashSet<u64>>) -> Option<(u64, i64)> {
    let gone = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
    let md = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) => return gone(&e).then_some((0, 0)),
    };
    if md.is_dir() {
        let list = match fs::read_dir(path) {
            Ok(l) => l.collect::<Result<Vec<_>, _>>().ok()?,
            Err(e) => return gone(&e).then_some((0, 0)),
        };
        return list.into_par_iter().map(|e| gauge(&e.path(), strict, linked)).try_reduce(|| (0, 0), |a, b| Some((a.0 + b.0, a.1.max(b.1))));
    }
    let size = if md.nlink() > 1 && !linked.lock().unwrap().insert(md.ino()) { 0 } else { md.blocks() * 512 };
    Some((size, if strict { md.mtime().max(md.ctime()) } else { md.mtime() }))
}

const IDLE: i64 = 86_400;

pub fn is_idle(path: &Path, strict: bool) -> bool {
    gauge(path, strict, &Mutex::default()).is_some_and(|(_, newest)| newest < scanner::now() - IDLE)
}

/// What the user's programs left in the temporary folder that all programs share.
pub fn shared_temporary(env: &Env) -> Option<Group> {
    let now = scanner::now();
    let base = &env.shared_temp;
    let list = |p: &Path| -> Vec<PathBuf> { fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect() };
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut paths = Vec::new();
    for p in list(base) {
        if is_claude(&name(&p)) && fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) {
            let (sessions, rest): (Vec<_>, Vec<_>) = list(&p).into_iter().partition(|c| name(c) == "s");
            paths.extend(rest);
            paths.extend(sessions.iter().flat_map(|s| list(s)));
        } else {
            paths.push(p);
        }
    }
    let mut items: Vec<Item> = paths.into_par_iter().filter_map(|p| {
        Kind::SharedTemp.allow(&p, base).ok()?;
        let (size, newest) = gauge(&p, env.strict_temp, &Mutex::default())?;
        let rel = p.strip_prefix(base).ok()?.to_str()?.to_string();
        let session = p.parent().is_some_and(|d| name(d) == "s");
        Some(Item {
            key: format!("sharedtemp:{rel}"), id: None, path: p.to_string_lossy().into_owned(),
            label: session.then(|| format!("Claude Code session {}", name(&p))), size,
            age_days: Some(((now - newest).max(0) / 86_400) as u32),
            note: session.then(|| "Working files. Can include unfinished work that was never saved to a project".into()),
            blocked: (newest >= now - IDLE).then(|| "Changed in the last day, so it may be in use".into()),
            set: None, on: false, act: Act::Remove(Kind::SharedTemp),
        })
    }).filter(|i| i.size > 1_000_000).collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.size));
    let size: u64 = items.iter().map(|i| i.size).sum();
    (size > 0).then_some(Group {
        key: "sharedtemp", area: Area::System, name: "Shared temporary files", detail: "Working files that tools such as Claude Code left in /tmp",
        method: "Direct removal", risk: Risk::Review, projects: false, size, items,
    })
}

#[derive(Serialize, Debug, Clone)]
pub struct Part {
    pub name: &'static str,
    pub detail: String,
    pub size: u64,
    /// The screen that can clean it.
    pub screen: Option<&'static str>,
    /// Where the storage map should open.
    pub id: Option<Vec<usize>>,
}

/// `groups` must be the plain findings, before tools replace file sizes with their own figures.
pub fn system_data(scan: &Scan, groups: &[Group], temp: u64, shared: u64, home_in_scan: &Path, home: &Path, volume: Volume) -> Vec<Part> {
    let Some(user) = home_in_scan.strip_prefix(&scan.root).ok().and_then(|r| scan.tree.descend(r)) else { return vec![] };
    let library = home.join("Library");
    // Claimed by a group, split by whether it sits in Library or a hidden folder.
    let claimed = |area: Option<Area>, in_library: bool| -> u64 {
        groups.iter().filter(|g| area.is_none_or(|a| g.area == a)).flat_map(|g| &g.items).filter(|i| {
            let p = Path::new(&i.path);
            if in_library {
                p.starts_with(&library)
            } else {
                p.strip_prefix(home).is_ok_and(|r| r.to_string_lossy().starts_with('.'))
            }
        }).map(|i| i.size).sum()
    };
    let hidden: u64 = user.children.iter().filter(|c| c.name.starts_with('.')).map(|c| c.size).sum();
    let system: u64 = groups.iter().filter(|g| matches!(g.key, "caches" | "logs")).map(|g| g.size).sum();
    let backups: u64 = groups.iter().filter(|g| g.key == "backup").map(|g| g.size).sum();
    let mail: u64 = groups.iter().filter(|g| matches!(g.key, "mail" | "applemail" | "outlook")).map(|g| g.size).sum();
    let vm = measure(Path::new("/private/var/vm"), false).map_or(0, |m| m.0);
    let part = |name, detail: &str, size, screen| Part { name, detail: detail.into(), size, screen, id: None };
    // A part the storage map can open.
    let place = |name, detail: &str, size, at: &str| Part { id: locate(&scan.tree, at), ..part(name, detail, size, Some("map")) };
    let disk = scan.root != home;

    let mut parts = vec![
        part("Developer tools", "Package caches, simulators and containers", claimed(Some(Area::Developer), true) + claimed(Some(Area::Developer), false), Some("developer")),
        part("Data stored by apps", "Settings, documents and databases kept in Library", user.child("Library").map_or(0, |l| l.size).saturating_sub(claimed(None, true)), Some("apps")),
        part("Caches, logs and temporary files", "Listed above", system + temp, None),
        part("Hidden folders in your home", "Settings and data from command-line tools", hidden.saturating_sub(claimed(None, false)), Some("map")),
        part("Shared temporary files", "Listed above. Left in /tmp by tools such as Claude Code", shared, None),
        part("Mail", "Listed above when readable", mail, None),
        part("iPhone and iPad backups", "Listed above", backups, None),
        part("Sleep image and virtual memory", "Managed by macOS. A restart may shrink it", vm, None),
    ];
    if disk {
        let size = |at: &str| scan.tree.descend(Path::new(at)).map_or(0, |n| n.size);
        let logs = ["log", "logs", "db/diagnostics", "db/uuidtext"].iter().map(|p| size(&format!("private/var/{p}"))).sum::<u64>();
        let folders = size("private/var/folders");
        parts.extend([
            place("Shared by all users", "The main Library folder, used by apps and drivers", size("Library"), "Library"),
            part("macOS downloads and simulator versions", "Fonts, voices, updates and Xcode's simulator versions", size("System"), Some("developer")),
            place("macOS activity logs", "macOS limits their size and removes the oldest itself", logs, "private/var/db"),
            place("Working files of apps", "Caches and temporary files too recent to remove", folders.saturating_sub(temp), "private/var/folders"),
            place("macOS databases", "Needed for security, updates and installed software", size("private").saturating_sub(size("private/tmp") + folders + logs + vm), "private/var"),
            part("Unaccounted", "macOS itself, recovery, and folders that couldn't be read", (volume.total - volume.free).saturating_sub(scan.tree.size), None),
        ]);
    }
    parts.retain(|p| p.size > 50_000_000);
    parts.sort_by_key(|p| std::cmp::Reverse(p.size));
    parts
}

fn locate(tree: &Node, at: &str) -> Option<Vec<usize>> {
    let (mut id, mut node) = (vec![], tree);
    for part in at.split('/') {
        let i = node.children.iter().position(|c| c.name == part)?;
        id.push(i);
        node = &node.children[i];
    }
    Some(id)
}
