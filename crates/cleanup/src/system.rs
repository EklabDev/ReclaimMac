//! Temporary files, and an explanation of what macOS calls System Data.

use crate::findings::{Act, Area, Group, Item, Risk};
use crate::policy::Kind;
use crate::Env;
use rayon::prelude::*;
use scanner::{Node, Scan, Volume};
use serde::Serialize;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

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
            age_days: Some(((now - newest) / 86_400) as u32), note: None, blocked: None, set: None, on: false, act: Act::Remove(Kind::Temp),
        })
    }).collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.size));
    let size = items.iter().map(|i| i.size).sum();
    (size > 1_000_000).then_some(Group {
        key: "temp", area: Area::System, name: "Temporary files", detail: "Left behind by apps and unchanged for 3 days",
        method: "Direct removal", risk: Risk::Safe, projects: false, size, items,
    })
}

#[derive(Serialize, Debug, Clone)]
pub struct Part {
    pub name: &'static str,
    pub detail: String,
    pub size: u64,
    /// The screen that can clean it.
    pub screen: Option<&'static str>,
}

/// `groups` must be the plain findings, before tools replace file sizes with their own figures.
pub fn system_data(scan: &Scan, groups: &[Group], temp: u64, home_in_scan: &Path, home: &Path, volume: Volume) -> Vec<Part> {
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
    let part = |name, detail: &str, size, screen| Part { name, detail: detail.into(), size, screen };

    let mut parts = vec![
        part("Developer tools", "Package caches, simulators and containers", claimed(Some(Area::Developer), true) + claimed(Some(Area::Developer), false), Some("developer")),
        part("Data stored by apps", "Settings, documents and databases kept in Library", user.child("Library").map_or(0, |l| l.size).saturating_sub(claimed(None, true)), Some("apps")),
        part("Caches, logs and temporary files", "Listed above", system + temp, None),
        part("Hidden folders in your home", "Settings and data from command-line tools", hidden.saturating_sub(claimed(None, false)), Some("map")),
        part("Mail", "Listed above when readable", mail, None),
        part("iPhone and iPad backups", "Listed above", backups, None),
        part("Sleep image and virtual memory", "Managed by macOS. A restart may shrink it", vm, None),
    ];
    if scan.root != home {
        let top = |n: &str| scan.tree.child(n);
        let size = |n: Option<&Node>| n.map_or(0, |n| n.size);
        parts.extend([
            part("Shared by all users", "The main Library folder, used by apps and drivers", size(top("Library")), Some("map")),
            part("macOS downloads and simulator versions", "Fonts, voices, updates and Xcode's simulator versions", size(top("System")), Some("developer")),
            part("macOS databases and logs", "Managed by macOS", size(top("private")).saturating_sub(temp + vm), None),
            part("Unaccounted", "macOS itself, recovery, and folders that couldn't be read", (volume.total - volume.free).saturating_sub(scan.tree.size), None),
        ]);
    }
    parts.retain(|p| p.size > 50_000_000);
    parts.sort_by_key(|p| std::cmp::Reverse(p.size));
    parts
}
