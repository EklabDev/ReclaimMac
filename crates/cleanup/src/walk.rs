//! Finds personal files: not hidden, not in Library, not part of a code project or a package.

use crate::findings::is_package;
use scanner::Progress;
use std::fs::{self, Metadata};
use std::os::macos::fs::MetadataExt as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

const SF_DATALESS: u32 = 0x4000_0000;
const PROJECT: &[&str] = &[".git", "package.json", "Cargo.toml", "go.mod", "pyproject.toml", "Package.swift"];

const PERSONAL: &[&str] = &["Desktop", "Documents", "Downloads", "Pictures", "Movies", "Music"];

pub struct Found {
    pub path: PathBuf,
    pub md: Metadata,
}

/// `keep` sees each file's lowercase name. iCloud placeholders are skipped, since reading one
/// would download it. A file with several hard links is returned once.
pub fn files(home: &Path, progress: &Progress, keep: &dyn Fn(&str, &Metadata) -> bool) -> Vec<Found> {
    let Ok(dev) = fs::metadata(home).map(|m| m.dev()) else { return vec![] };
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut todo = vec![home.to_path_buf()];
    while let Some(dir) = todo.pop() {
        if progress.cancel.load(Relaxed) {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        let entries: Vec<_> = entries.flatten().collect();
        // A stray package.json in Downloads or Documents doesn't make the whole folder a project.
        let top = dir == home || dir.parent() == Some(home) && PERSONAL.iter().any(|p| dir.ends_with(p));
        if !top && entries.iter().any(|e| PROJECT.iter().any(|p| e.file_name() == *p)) {
            continue;
        }
        for e in entries {
            let (Ok(name), Ok(md)) = (e.file_name().into_string(), e.metadata()) else { continue };
            if name.starts_with('.') || md.dev() != dev || md.st_flags() & SF_DATALESS != 0 {
                continue;
            }
            if md.is_dir() {
                let top = dir == home && matches!(name.as_str(), "Library" | "Applications" | "go");
                if !top && !is_package(&name) && !matches!(name.as_str(), "node_modules" | "target") {
                    todo.push(e.path());
                }
            } else if md.is_file() && keep(&name.to_lowercase(), &md) && (md.nlink() == 1 || seen.insert(md.ino())) {
                progress.files.fetch_add(1, Relaxed);
                out.push(Found { path: e.path(), md });
            }
        }
    }
    out
}
