use crate::findings::{Act, Area, Group, Item, Risk};
use crate::image::{self, Look};
use crate::policy::Bin;
use crate::walk::{self, Found};
use crate::Env;
use rayon::prelude::*;
use scanner::Progress;
use std::os::unix::fs::MetadataExt;
use std::sync::atomic::Ordering::Relaxed;

const IMAGES: &[&str] = &[".jpg", ".jpeg", ".heic", ".heif", ".png", ".tif", ".tiff", ".webp", ".gif", ".bmp", ".dng", ".cr2", ".cr3", ".nef", ".arw"];
const VIDEOS: &[&str] = &[".mov", ".mp4", ".m4v", ".avi", ".mkv"];
const VIDEO_MIN: u64 = 100_000_000;

pub(crate) fn group(key: &'static str, name: &'static str, detail: &'static str, method: &'static str, items: Vec<Item>) -> Group {
    Group { key, area: Area::Photos, name, detail, method, risk: Risk::Personal, projects: false, size: items.iter().map(|i| i.size).sum(), items }
}

/// Pictures and videos kept as ordinary files. None if cancelled.
pub fn photos(env: &Env, progress: &Progress) -> Option<Vec<Group>> {
    let is = |list: &[&str], n: &str| list.iter().any(|e| n.ends_with(e));
    let files = walk::files(&env.home, progress, &|n, md| (is(IMAGES, n) && md.len() > 50_000) || (is(VIDEOS, n) && md.len() >= VIDEO_MIN));
    let (videos, images): (Vec<_>, Vec<_>) = files.into_iter().partition(|f| is(VIDEOS, &lower(f)));
    let (shots, images): (Vec<_>, Vec<_>) = images.into_iter().partition(|f| ["screenshot", "screen shot", "cleanshot", "simulator screen"].iter().any(|p| lower(f).starts_with(p)));

    let looked: Vec<(Item, Look)> = images.into_par_iter().filter_map(|f| {
        if progress.cancel.load(Relaxed) {
            return None;
        }
        let look = image::look(&f.path)?;
        progress.bytes.fetch_add(f.md.len(), Relaxed);
        Some((item("similar", &f), look))
    }).collect();
    if progress.cancel.load(Relaxed) {
        return None;
    }
    let list = |key, files: Vec<Found>| {
        let mut items: Vec<Item> = files.iter().map(|f| item(key, f)).collect();
        items.sort_by_key(|i| std::cmp::Reverse(i.size));
        items
    };
    let trash = "Move to Trash";
    let mut groups = vec![
        group("similar", "Similar photos", "Close matches, side by side", trash, similar(looked)),
        group("screenshots", "Screenshots", "Pictures of your screen", trash, list("screenshots", shots)),
        group("videos", "Large videos", "Over 100 MB", trash, list("videos", videos)),
    ];
    groups.retain(|g| !g.items.is_empty());
    Some(groups)
}

fn lower(f: &Found) -> String {
    f.path.file_name().unwrap_or_default().to_string_lossy().to_lowercase()
}

fn item(key: &str, f: &Found) -> Item {
    let path = f.path.to_string_lossy().into_owned();
    Item {
        key: format!("{key}:{path}"), id: None, label: f.path.file_name().map(|n| n.to_string_lossy().into_owned()), size: f.md.blocks() * 512,
        age_days: Some(((scanner::now() - f.md.mtime()).max(0) / 86_400) as u32), note: None, blocked: None, set: None, on: false,
        act: Act::Trash(Bin::File), path,
    }
}

/// Puts look-alikes in one set, with the best first: most pixels, then sharpest, then largest file.
pub(crate) fn similar(mut all: Vec<(Item, Look)>) -> Vec<Item> {
    all.sort_by(|(a, x), (b, y)| {
        let px = |l: &Look| l.width as u64 * l.height as u64;
        px(y).cmp(&px(x)).then(y.sharp.total_cmp(&x.sharp)).then(b.size.cmp(&a.size))
    });
    let mut used = vec![false; all.len()];
    let mut sets = Vec::new();
    for i in 0..all.len() {
        if used[i] {
            continue;
        }
        // Everything is compared with the best one, so a chain of small changes can't join unrelated photos.
        let near: Vec<usize> = (i + 1..all.len()).into_par_iter().filter(|&j| !used[j] && all[i].1.like(&all[j].1)).collect();
        if near.is_empty() {
            continue;
        }
        let id = all[i].0.key.clone();
        let set: Vec<Item> = std::iter::once(i).chain(near).map(|j| {
            used[j] = true;
            let (mut item, look) = (all[j].0.clone(), &all[j].1);
            item.set = Some(id.clone());
            let extra = item.note.take().map(|n| format!(", {n}")).unwrap_or_default();
            item.note = Some(if j == i { format!("Best to keep{extra}") } else { format!("{} × {}{extra}", look.width, look.height) });
            item
        }).collect();
        sets.push(set);
    }
    sets.sort_by_key(|s| std::cmp::Reverse(s.iter().map(|i| i.size).sum::<u64>()));
    sets.into_iter().flatten().collect()
}
