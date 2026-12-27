use scanner::{findings, scan, Area, Progress};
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

#[test]
fn findings_need_evidence_and_count_once() {
    let t = Tmp::new("find");
    t.file("code/rusty/target/CACHEDIR.TAG", 10);
    t.file("code/rusty/target/debug/a", 6_000_000);
    t.file("code/java/target/classes", 6_000_000); // Maven: no Cargo tag
    t.file("code/web/node_modules/x/node_modules/y", 6_000_000);
    t.file("Library/Caches/pip/x", 6_000_000);
    t.file("Library/Caches/com.example/x", 6_000_000);
    t.file("movie.mov", 6_000_000); // neither large nor old
    let s = scan(&t.0, &Progress::default()).unwrap();
    let g = findings(&s, &t.0);
    let get = |k: &str| g.iter().find(|g| g.key == k).unwrap();
    assert_eq!(get("rust").items.len(), 1);
    assert!(get("rust").items[0].path.ends_with("rusty/target"));
    assert_eq!(get("node").items.len(), 1);
    assert_eq!(get("caches").items.len(), 1);
    assert_eq!(get("pip").area, Area::Developer);
    assert!(g.iter().all(|g| g.area != Area::Files));
    for i in g.iter().flat_map(|g| &g.items) {
        assert_eq!(s.path(&i.id).unwrap().to_string_lossy(), i.path);
    }
}
