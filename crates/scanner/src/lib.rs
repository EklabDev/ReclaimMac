//! Read-only disk scanner. Nothing in this crate changes the disk.

mod view;

pub use view::{View, ViewKind};

use rayon::prelude::*;
use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::io;
use std::os::macos::fs::MetadataExt as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

/// Files at least this big get their own node; smaller ones are summed per folder.
const FILE_NODE_MIN: u64 = 5_000_000;
/// iCloud placeholder. Listing such a folder would trigger a download.
const SF_DATALESS: u32 = 0x4000_0000;
/// Folders whose changes say nothing about whether a project is being worked on.
const NOT_SOURCE: &[&str] = &["target", "node_modules", ".next", ".venv", "dist", "build", "__pycache__", ".git"];

#[derive(Debug, Default, Clone)]
pub struct Node {
    pub name: String,
    /// Space allocated on disk, not the apparent file length.
    pub size: u64,
    pub files: u64,
    /// Sum of size × modification time, so a folder's age reflects where its bytes are.
    weighted_mtime: f64,
    /// Latest file change, ignoring build output, dependencies and Git's own files.
    pub newest: i64,
    pub is_dir: bool,
    pub denied: bool,
    /// Holds CACHEDIR.TAG, which Cargo writes into its build folders.
    pub cache_tag: bool,
    /// Largest first.
    pub children: Vec<Node>,
    pub loose_size: u64,
    pub loose_files: u64,
    loose_weighted: f64,
}

impl Node {
    pub fn age_days(&self, now: i64) -> Option<u32> {
        age(self.weighted_mtime, self.size, now)
    }
    /// Days since anything in a project was edited.
    pub fn idle_days(&self, now: i64) -> Option<u32> {
        (self.newest > 0).then(|| ((now - self.newest).max(0) / 86_400) as u32)
    }
    pub fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }
    pub fn descend(&self, rel: &Path) -> Option<&Node> {
        rel.iter().try_fold(self, |n, part| n.child(part.to_str()?))
    }
}

pub(crate) fn age(weighted: f64, size: u64, now: i64) -> Option<u32> {
    (size > 0).then(|| ((now as f64 - weighted / size as f64) / 86_400.0).max(0.0) as u32)
}

#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    pub denied: AtomicU64,
    pub cancel: AtomicBool,
}

pub struct Scan {
    pub root: PathBuf,
    pub tree: Node,
    pub denied: u64,
    pub finished_at: i64,
}

struct Ctx<'a> {
    dev: u64,
    links: Mutex<HashSet<u64>>,
    progress: &'a Progress,
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Returns `Interrupted` if cancelled.
pub fn scan(root: &Path, progress: &Progress) -> io::Result<Scan> {
    let md = fs::symlink_metadata(root)?;
    if !md.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotADirectory, "not a folder"));
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(std::thread::available_parallelism().map_or(8, |n| n.get()))
        .stack_size(16 << 20)
        .build()
        .map_err(io::Error::other)?;
    let ctx = Ctx { dev: md.dev(), links: Mutex::default(), progress };
    let name = root.file_name().map_or("/".into(), |n| n.to_string_lossy().into_owned());
    let tree = pool.install(|| walk(&ctx, root, name, &md));
    if progress.cancel.load(Relaxed) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "scan cancelled"));
    }
    Ok(Scan { root: root.into(), tree, denied: progress.denied.load(Relaxed), finished_at: now() })
}

fn walk(ctx: &Ctx, path: &Path, name: String, md: &Metadata) -> Node {
    let own = md.blocks() * 512;
    let mut node = Node {
        name,
        is_dir: true,
        size: own,
        weighted_mtime: own as f64 * md.mtime() as f64,
        ..Node::default()
    };
    if ctx.progress.cancel.load(Relaxed) || md.st_flags() & SF_DATALESS != 0 {
        return node;
    }
    let entries = match fs::read_dir(path) {
        Ok(e) => e,
        Err(_) => {
            node.denied = true;
            ctx.progress.denied.fetch_add(1, Relaxed);
            return node;
        }
    };

    let mut dirs = Vec::new();
    let (mut seen, mut bytes) = (0, 0);
    for entry in entries.flatten() {
        // DirEntry::metadata does not follow symlinks.
        let Ok(md) = entry.metadata() else { continue };
        if md.dev() != ctx.dev {
            continue; // another volume is mounted here
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if md.is_dir() {
            dirs.push((entry.path(), name, md));
            continue;
        }
        node.cache_tag |= name == "CACHEDIR.TAG";
        if md.nlink() > 1 && !ctx.links.lock().unwrap().insert(md.ino()) {
            continue; // hard link already counted
        }
        let size = md.blocks() * 512;
        let weighted = size as f64 * md.mtime() as f64;
        if name != ".DS_Store" {
            node.newest = node.newest.max(md.mtime());
        }
        seen += 1;
        bytes += size;
        if size >= FILE_NODE_MIN {
            node.children.push(Node { name, size, files: 1, weighted_mtime: weighted, ..Node::default() });
        } else {
            node.loose_size += size;
            node.loose_files += 1;
            node.loose_weighted += weighted;
        }
    }
    ctx.progress.files.fetch_add(seen, Relaxed);
    ctx.progress.bytes.fetch_add(bytes, Relaxed);

    let folders: Vec<Node> = dirs.into_par_iter().map(|(p, n, md)| walk(ctx, &p, n, &md)).collect();
    node.children.extend(folders);
    node.size += node.loose_size;
    node.files = node.loose_files;
    node.weighted_mtime += node.loose_weighted;
    for c in &node.children {
        node.size += c.size;
        node.files += c.files;
        node.weighted_mtime += c.weighted_mtime;
        if c.is_dir && !NOT_SOURCE.contains(&c.name.as_str()) {
            node.newest = node.newest.max(c.newest);
        }
    }
    node.children.sort_unstable_by(|a, b| b.size.cmp(&a.size));
    node.children.shrink_to_fit();
    node
}

#[derive(serde::Serialize, Clone, Copy, Debug)]
pub struct Volume {
    pub total: u64,
    pub free: u64,
}

pub fn volume(path: &Path) -> io::Result<Volume> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes())?;
    let mut s = std::mem::MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: `c` is NUL-terminated and `s` is a valid out pointer, read only on success.
    let s = unsafe {
        if libc::statfs(c.as_ptr(), s.as_mut_ptr()) != 0 {
            return Err(io::Error::last_os_error());
        }
        s.assume_init()
    };
    let block = s.f_bsize as u64;
    Ok(Volume { total: s.f_blocks * block, free: s.f_bavail * block })
}
