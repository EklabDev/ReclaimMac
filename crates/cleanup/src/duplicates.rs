use crate::findings::{Act, Area, Group, Item, Risk};
use crate::walk::{self, Found};
use crate::Env;
use rayon::prelude::*;
use scanner::Progress;
use std::collections::HashMap;
use std::ffi::CString;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::fd::AsRawFd;
use std::os::macos::fs::{FileTimesExt, MetadataExt as _};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

const MIN: u64 = 1_000_000;
const EDGE: usize = 16 * 1024;

/// Same size, then same start and end, then same full hash. None if cancelled.
pub fn duplicates(env: &Env, progress: &Progress) -> Option<Group> {
    let files = walk::files(&env.home, progress, &|_, md| md.len() >= MIN);
    let same_size = regroup(vec![files], |f| Some(f.md.len()));
    let same_edges = regroup(same_size, |f| edges(&f.path).ok());
    let sets = regroup(same_edges, |f| {
        if progress.cancel.load(Relaxed) {
            return None;
        }
        progress.bytes.fetch_add(f.md.len(), Relaxed);
        hash(&f.path).ok()
    });
    if progress.cancel.load(Relaxed) {
        return None;
    }

    let mut items = Vec::new();
    let mut gain = 0;
    for mut set in sets {
        // Copies made by Finder already share storage, so only one of them can free anything.
        let mut blocks = std::collections::HashSet::new();
        set.retain(|f| first_block(&f.path).is_none_or(|b| blocks.insert(b)));
        if set.len() < 2 {
            continue;
        }
        // Oldest first: the one most likely to be the original.
        set.sort_by_key(|f| (f.md.st_birthtime(), f.path.as_os_str().len()));
        let all: Vec<PathBuf> = set.iter().map(|f| f.path.clone()).collect();
        let id = all[0].to_string_lossy().into_owned();
        gain += set[1..].iter().map(|f| f.md.blocks() * 512).sum::<u64>();
        for (n, f) in set.iter().enumerate() {
            let path = f.path.to_string_lossy().into_owned();
            items.push(Item {
                key: format!("duplicates:{path}"), id: None, label: None, size: f.md.blocks() * 512,
                age_days: Some(((scanner::now() - f.md.mtime()).max(0) / 86_400) as u32),
                note: (n == 0).then(|| "Oldest copy".into()), blocked: None, set: Some(id.clone()), on: false,
                act: Act::Copy(all.clone()), path,
            });
        }
    }
    let biggest: HashMap<_, _> = items.iter().map(|i| (i.set.clone(), i.size)).collect();
    // Stable, so the oldest copy stays first in its set.
    items.sort_by_key(|i| (std::cmp::Reverse(biggest[&i.set]), i.set.clone()));
    Some(Group {
        key: "duplicates", area: Area::Files, name: "Duplicates", detail: "Files with exactly the same content",
        method: "Share storage or move to Trash", risk: Risk::Personal, projects: false, size: gain, items,
    })
}

/// Splits each set by `key`, dropping files without a match.
fn regroup<K: std::hash::Hash + Eq + Send>(sets: Vec<Vec<Found>>, key: impl Fn(&Found) -> Option<K> + Sync) -> Vec<Vec<Found>> {
    sets.into_iter().flat_map(|set| {
        let keyed: Vec<_> = set.into_par_iter().filter_map(|f| key(&f).map(|k| (k, f))).collect();
        let mut by: HashMap<K, Vec<Found>> = HashMap::new();
        for (k, f) in keyed {
            by.entry(k).or_default().push(f);
        }
        by.into_values().filter(|s| s.len() > 1).collect::<Vec<_>>()
    }).collect()
}

fn edges(path: &Path) -> io::Result<blake3::Hash> {
    let mut f = File::open(path)?;
    let mut buf = vec![0; EDGE * 2];
    f.read_exact(&mut buf[..EDGE])?;
    f.seek(SeekFrom::End(-(EDGE as i64)))?;
    f.read_exact(&mut buf[EDGE..])?;
    Ok(blake3::hash(&buf))
}

fn hash(path: &Path) -> io::Result<blake3::Hash> {
    let mut f = File::open(path)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0; 1 << 20];
    loop {
        match f.read(&mut buf)? {
            0 => return Ok(h.finalize()),
            n => h.update(&buf[..n]),
        };
    }
}

/// Where the file starts on disk. Two files at the same place share storage.
fn first_block(path: &Path) -> Option<i64> {
    let f = File::open(path).ok()?;
    let mut at = libc::log2phys { l2p_flags: 0, l2p_contigbytes: 0, l2p_devoffset: 0 };
    // SAFETY: F_LOG2PHYS writes one log2phys through a valid pointer.
    let ok = unsafe { libc::fcntl(f.as_raw_fd(), libc::F_LOG2PHYS, &mut at) } == 0;
    let offset = at.l2p_devoffset;
    (ok && offset > 0).then_some(offset)
}

pub fn identical(a: &Path, b: &Path) -> bool {
    let compare = || -> io::Result<bool> {
        let (mut a, mut b) = (File::open(a)?, File::open(b)?);
        let mut left = a.metadata()?.len();
        if left != b.metadata()?.len() {
            return Ok(false);
        }
        let (mut x, mut y) = (vec![0; 1 << 20], vec![0; 1 << 20]);
        while left > 0 {
            let n = left.min(1 << 20) as usize;
            a.read_exact(&mut x[..n])?;
            b.read_exact(&mut y[..n])?;
            if x[..n] != y[..n] {
                return Ok(false);
            }
            left -= n as u64;
        }
        Ok(true)
    };
    compare().unwrap_or(false)
}

/// Replaces `copy` with an APFS clone of `keep`, keeping its own name, dates, permissions and tags.
/// The swap is a rename, so `copy` is never missing, even if this is interrupted.
pub fn share_storage(keep: &Path, copy: &Path) -> io::Result<()> {
    let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(io::Error::other);
    let check = |r: libc::c_int| if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) };
    let md = fs::metadata(copy)?;
    let temp = copy.with_file_name(format!(".reclaimmac-{}-{}", std::process::id(), md.ino()));
    let swap = || -> io::Result<()> {
        // SAFETY: every pointer is a NUL-terminated string that outlives its call.
        unsafe {
            check(libc::clonefile(c(keep)?.as_ptr(), c(&temp)?.as_ptr(), 0))?;
            check(libc::copyfile(c(copy)?.as_ptr(), c(&temp)?.as_ptr(), std::ptr::null_mut(), libc::COPYFILE_METADATA))?;
        }
        let times = fs::FileTimes::new().set_modified(md.modified()?).set_accessed(md.accessed()?).set_created(md.created()?);
        File::open(&temp)?.set_times(times)?;
        fs::rename(&temp, copy)
    };
    swap().inspect_err(|_| { let _ = fs::remove_file(&temp); })
}
