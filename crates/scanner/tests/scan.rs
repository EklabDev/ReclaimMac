use scanner::{scan, Progress};
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering;

struct Tmp(PathBuf);
impl Tmp {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("reclaimmac-{}-{name}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
    fn file(&self, rel: &str, len: usize) -> PathBuf {
        let p = self.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, vec![7u8; len]).unwrap();
        p
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn du(p: &Path) -> u64 {
    let out = Command::new("/usr/bin/du").arg("-sk").arg(p).output().unwrap().stdout;
    String::from_utf8(out).unwrap().split_whitespace().next().unwrap().parse::<u64>().unwrap() * 1024
}

#[test]
fn total_matches_du_with_hard_links_symlinks_and_sparse_files() {
    let t = Tmp::new("du");
    let big = t.file("a/big.bin", 6_000_000);
    t.file("a/b/small.txt", 10);
    fs::hard_link(&big, t.0.join("a/b/again.bin")).unwrap();
    symlink("/usr", t.0.join("link")).unwrap();
    fs::File::create(t.0.join("sparse")).unwrap().set_len(1 << 32).unwrap();
    // du reads allocation after the data is flushed.
    Command::new("/bin/sync").status().unwrap();
    let s = scan(&t.0, &Progress::default()).unwrap();
    assert_eq!(s.tree.size, du(&t.0));
}

#[test]
fn view_accounts_for_every_byte_and_ids_resolve() {
    let t = Tmp::new("view");
    for i in 0..30 {
        t.file(&format!("d{i}/f"), 200_000 + i * 5000);
    }
    let s = scan(&t.0, &Progress::default()).unwrap();
    let v = s.view(&[], 2, 5).unwrap();
    assert_eq!(v.children.len(), 6);
    assert!(v.size - v.children.iter().map(|c| c.size).sum::<u64>() < 10_000);
    for c in &v.children {
        assert_eq!(s.path(&c.id).unwrap().to_string_lossy(), c.path);
    }
    assert!(s.view(&[999], 1, 5).is_none());
}

#[test]
fn unreadable_folders_are_reported() {
    let t = Tmp::new("denied");
    let p = t.file("locked/x", 10);
    let dir = p.parent().unwrap();
    fs::set_permissions(dir, fs::Permissions::from_mode(0)).unwrap();
    let s = scan(&t.0, &Progress::default()).unwrap();
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(s.denied, 1);
}

#[test]
fn cancel_stops_the_scan() {
    let t = Tmp::new("cancel");
    let p = Progress::default();
    p.cancel.store(true, Ordering::Relaxed);
    assert_eq!(scan(&t.0, &p).err().unwrap().kind(), std::io::ErrorKind::Interrupted);
}
