//! Destructive tests. Everything happens inside a temporary folder that stands in for home.

use cleanup::{duplicates, execute, findings, history, inspect, leftovers, list_apps, photos, prepare, probe, shared_temporary, startup_items, temporary, Area, Env, Group, Report, Status};
use scanner::Progress;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

const BIG: usize = 2_000_000;

struct Home(PathBuf);
impl Home {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("reclaimmac-{}-{name}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        Home(fs::canonicalize(p).unwrap())
    }
    fn file(&self, rel: &str, len: usize) -> PathBuf {
        let p = self.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, vec![7u8; len]).unwrap();
        p
    }
    fn age(&self, rel: &str, days: u64) {
        let t = std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
        fs::File::options().write(true).open(self.0.join(rel)).unwrap().set_modified(t).unwrap();
    }
    /// A stand-in tool that records its arguments and prints a line.
    fn tool(&self, name: &str, body: &str) {
        let p = self.file(&format!("fakebin/{name}"), 0);
        fs::write(&p, format!("#!/bin/sh\necho \"{name} $*\" >> \"{}/calls\"\n{body}\n", self.0.display())).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    }
    fn calls(&self) -> String {
        fs::read_to_string(self.0.join("calls")).unwrap_or_default()
    }
    fn env(&self) -> Env {
        Env { home: self.0.clone(), bins: vec![self.0.join("fakebin"), "/bin".into()], temp: self.0.join("tmp"), shared_temp: self.0.join("shared"), strict_temp: false, apps: vec![self.0.join("Applications")], launch: vec![(self.0.join("Library/LaunchAgents"), false)] }
    }
    fn find(&self) -> Vec<Group> {
        let s = scanner::scan(&self.0, &Progress::default()).unwrap();
        findings(&s, &self.0, &self.0)
    }
    fn clean(&self, groups: &[Group], keys: &[&str]) -> Report {
        let keys: Vec<String> = keys.iter().map(|k| k.to_string()).collect();
        let plan = prepare(groups, &keys, false, &self.env()).unwrap();
        execute(plan, &self.env(), &AtomicBool::new(false), |_, _| {})
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn group<'a>(g: &'a [Group], key: &str) -> &'a Group {
    g.iter().find(|g| g.key == key).unwrap_or_else(|| panic!("no {key}"))
}

fn node_project(h: &Home) {
    h.file("code/web/package.json", 10);
    h.file("code/web/package-lock.json", 10);
    h.file("code/web/src/index.js", 10);
    h.file("code/web/node_modules/x/index.js", BIG);
}

#[test]
fn findings_need_evidence_and_count_once() {
    let h = Home::new("find");
    node_project(&h);
    h.file("code/web/node_modules/x/node_modules/y", BIG);
    h.file("code/odd/node_modules/x", BIG); // no package.json
    h.file("code/java/target/classes", BIG); // Maven: no Cargo tag
    h.file(".nvm/v1/lib/node_modules/npm/x", BIG); // belongs to a tool
    h.file("Library/Caches/pip/x", BIG);
    h.file("Library/Caches/com.example/x", BIG);
    h.file("Library/Caches/com.apple.thing/x", BIG);
    h.age("code/web/package.json", 90);
    h.age("code/web/package-lock.json", 90);
    h.age("code/web/src/index.js", 80);
    let g = h.find();
    assert!(!g.iter().any(|g| g.key == "rust" || g.area == Area::Files));
    let node = group(&g, "node");
    assert_eq!(node.items.len(), 2);
    let web = node.items.iter().find(|i| i.path.contains("/web/")).unwrap();
    assert_eq!((web.blocked.is_none(), web.age_days), (true, Some(80)), "age is the source's, not the dependency's");
    assert!(node.items.iter().find(|i| i.path.contains("/odd/")).unwrap().blocked.is_some());
    assert_eq!(group(&g, "pip").area, Area::Developer);
    let caches = group(&g, "caches");
    assert_eq!(caches.items.len(), 2);
    assert!(caches.items.iter().find(|i| i.path.contains("com.apple")).unwrap().blocked.is_some());
}

#[test]
fn removes_only_what_was_picked() {
    let h = Home::new("remove");
    node_project(&h);
    h.file("Library/Caches/com.example/x", BIG);
    h.file("Library/Caches/com.other/x", BIG);
    let precious = h.file("elsewhere/precious", 10);
    symlink(precious.parent().unwrap(), h.0.join("code/web/node_modules/link")).unwrap();
    let g = h.find();
    let r = h.clean(&g, &["node:code/web/node_modules", "caches:Library/Caches/com.example"]);
    assert!(r.results.iter().all(|r| r.status == Status::Done), "{r:?}");
    assert!(!h.0.join("code/web/node_modules").exists());
    assert!(!h.0.join("Library/Caches/com.example").exists());
    assert!(h.0.join("Library/Caches/com.other/x").exists());
    assert!(h.0.join("code/web/src/index.js").exists());
    assert!(precious.exists(), "a link inside must not be followed");
}

#[test]
fn unknown_and_blocked_keys_are_refused() {
    let h = Home::new("refuse");
    h.file("Library/Caches/com.apple.thing/x", BIG);
    let g = h.find();
    for key in ["caches:Library/Caches/com.apple.thing", "caches:../../etc", "node:Documents"] {
        assert!(prepare(&g, &[key.into()], false, &h.env()).is_err(), "{key}");
    }
}

#[test]
fn anything_changed_since_review_is_skipped() {
    let h = Home::new("changed");
    node_project(&h);
    h.file("Library/Caches/a/x", BIG);
    h.file("Library/Caches/b/x", BIG);
    let g = h.find();
    let keys = ["node:code/web/node_modules", "caches:Library/Caches/a", "caches:Library/Caches/b"].map(String::from);
    let plan = prepare(&g, &keys, false, &h.env()).unwrap();
    // The project vanished, one cache was replaced, and the other became a link to real data.
    fs::remove_file(h.0.join("code/web/package.json")).unwrap();
    fs::rename(h.0.join("Library/Caches/a"), h.0.join("old-a")).unwrap();
    h.file("Library/Caches/a/new", 10);
    fs::rename(h.0.join("Library/Caches/b"), h.0.join("real-b")).unwrap();
    symlink(h.0.join("real-b"), h.0.join("Library/Caches/b")).unwrap();
    let r = execute(plan, &h.env(), &AtomicBool::new(false), |_, _| {});
    assert!(r.results.iter().all(|r| r.status == Status::Skipped), "{r:?}");
    for p in ["code/web/node_modules/x/index.js", "Library/Caches/a/new", "real-b/x"] {
        assert!(h.0.join(p).exists(), "{p}");
    }
}

#[test]
fn files_in_use_and_running_projects_are_skipped() {
    let h = Home::new("busy");
    node_project(&h);
    let cache = h.file("Library/Caches/com.example/x", BIG);
    let g = h.find();
    let mut reader = Command::new("/usr/bin/tail").arg("-f").arg(&cache).stdout(std::process::Stdio::null()).spawn().unwrap();
    let mut server = Command::new("/bin/sleep").arg("60").current_dir(h.0.join("code/web")).spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let r = h.clean(&g, &["node:code/web/node_modules", "caches:Library/Caches/com.example"]);
    let _ = (reader.kill(), server.kill(), reader.wait(), server.wait());
    assert!(r.results.iter().all(|r| r.status == Status::Skipped && r.detail.starts_with("In use by")), "{r:?}");
    assert!(cache.exists() && h.0.join("code/web/node_modules").exists());
}

#[test]
fn stopping_leaves_the_rest_alone() {
    let h = Home::new("stop");
    h.file("Library/Caches/a/x", BIG);
    h.file("Library/Caches/b/x", BIG);
    let g = h.find();
    let plan = prepare(&g, &["caches:Library/Caches/a".into(), "caches:Library/Caches/b".into()], false, &h.env()).unwrap();
    let stop = AtomicBool::new(false);
    let r = execute(plan, &h.env(), &stop, |_, _| stop.store(true, std::sync::atomic::Ordering::Relaxed));
    assert_eq!(r.results.iter().map(|r| r.status).collect::<Vec<_>>(), [Status::Done, Status::Skipped]);
    assert!(h.0.join("Library/Caches/b/x").exists());
}

#[test]
fn only_old_logs_go() {
    let h = Home::new("logs");
    h.file("Library/Logs/App/old.log", BIG);
    h.file("Library/Logs/App/new.log", 10);
    h.age("Library/Logs/App/old.log", 30);
    let g = h.find();
    let r = h.clean(&g, &["logs:Library/Logs/App"]);
    assert_eq!(r.results[0].status, Status::Done, "{r:?}");
    assert!(!h.0.join("Library/Logs/App/old.log").exists());
    assert!(h.0.join("Library/Logs/App/new.log").exists());
}

#[test]
fn caches_with_a_tool_go_through_it() {
    let h = Home::new("tools");
    h.file(".npm/_cacache/x", BIG);
    h.file("Library/pnpm/store/v10/x", BIG);
    h.file("Library/Caches/Yarn/x", BIG);
    h.tool("npm", "echo cleaned");
    h.tool("pnpm", "echo 'ERR broken store: error' >&2; exit 1");
    let mut g = h.find();
    probe(&mut g, &h.env());
    assert!(group(&g, "yarn").items[0].blocked.as_ref().unwrap().contains("yarn wasn't found"));
    let r = h.clean(&g, &["npm:.npm/_cacache", "pnpm:Library/pnpm/store"]);
    assert_eq!((r.results[0].status, r.results[0].detail.as_str()), (Status::Done, "cleaned"));
    assert_eq!((r.results[1].status, r.results[1].detail.as_str()), (Status::Failed, "ERR broken store: error"));
    assert_eq!(h.calls(), "npm cache clean --force\npnpm store prune\n");
    assert!(h.0.join("Library/pnpm/store/v10/x").exists(), "a failing tool must not fall back to deleting");
}

#[test]
fn probes_describe_docker_simulators_and_toolchains() {
    let h = Home::new("probe");
    h.file("Library/Containers/com.docker.docker/raw", BIG);
    h.file("Library/Developer/CoreSimulator/Devices/AAA/data", BIG);
    h.file("Library/Developer/CoreSimulator/Devices/BBB/data", BIG);
    h.file(".rustup/toolchains/stable-x/lib", BIG);
    h.file(".rustup/toolchains/nightly-x/lib", BIG);
    h.tool("docker", r#"echo '{"Reclaimable":"2GB","Size":"3GB","Type":"Build Cache"}'; echo '{"Reclaimable":"1GB (5%)","Size":"4GB","Type":"Local Volumes"}'"#);
    h.tool("rustup", "echo 'stable-x (default)'");
    h.tool("xcrun", r#"case "$*" in *runtime*) echo '{"R1":{"version":"18.0","build":"22A","sizeBytes":7000000000,"deletable":true,"platformIdentifier":"com.apple.platform.iphonesimulator","lastUsedAt":"2026-01-02T03:04:05Z"}}';; *) echo '{"devices":{"com.apple.CoreSimulator.SimRuntime.iOS-18-0":[{"udid":"AAA","name":"iPhone","state":"Shutdown"},{"udid":"BBB","name":"iPad","state":"Booted"}]}}';; esac"#);
    let mut g = h.find();
    probe(&mut g, &h.env());
    let find = |k: &str, l: &str| group(&g, k).items.iter().find(|i| i.label.as_deref() == Some(l)).unwrap_or_else(|| panic!("{k}/{l}: {:?}", group(&g, k)));
    assert_eq!(find("docker", "Build cache").size, 2_000_000_000);
    assert!(find("docker", "Volumes").blocked.is_some());
    assert!(find("rustup", "stable-x").blocked.is_some());
    assert!(find("rustup", "nightly-x").blocked.is_none());
    assert!(find("sim", "iPhone, iOS 18.0").blocked.is_none());
    assert_eq!(find("sim", "iPad, iOS 18.0").blocked.as_deref(), Some("Running now"));
    assert_eq!(find("simruntime", "iOS 18.0 (22A)").note.as_deref(), Some("Last used 2026-01-02"));
}

#[test]
fn cargo_clean_keeps_installers_and_everything_else() {
    let h = Home::new("cargo");
    let cargo = PathBuf::from(env!("CARGO"));
    h.file("code/demo/Cargo.toml", 0);
    fs::write(h.0.join("code/demo/Cargo.toml"), "[package]\nname='demo'\nversion='0.1.0'\nedition='2021'\n").unwrap();
    h.file("code/demo/src/main.rs", 0);
    fs::write(h.0.join("code/demo/src/main.rs"), "fn main() {}").unwrap();
    let project = h.0.join("code/demo");
    for extra in [&[][..], &["--release"]] {
        let path = std::env::join_paths([cargo.parent().unwrap(), Path::new("/usr/bin"), Path::new("/bin")]).unwrap();
        assert!(Command::new(&cargo).args(["build", "-q", "--offline", "--target-dir", "target"]).args(extra).env("PATH", path).env_remove("RUSTC").current_dir(&project).status().unwrap().success());
    }
    h.file("code/demo/target/debug/pad", BIG);
    h.file("code/demo/target/release/pad", BIG);
    h.file("code/demo/target/aarch64-apple-darwin/release/pad", BIG);
    let dmg = h.file("code/demo/target/release/bundle/dmg/App.dmg", BIG);
    let shot = h.file("code/demo/target/screens/a.png", 10);
    let g = h.find();
    assert!(group(&g, "rust-release").items.iter().any(|i| i.note.is_some()));
    let env = Env { bins: vec![cargo.parent().unwrap().into(), "/usr/bin".into(), "/bin".into()], ..h.env() };
    let keys = ["rust:code/demo/target/debug", "rust-release:code/demo/target/release", "rust-release:code/demo/target/aarch64-apple-darwin/release"].map(String::from);
    let r = execute(prepare(&g, &keys, false, &env).unwrap(), &env, &AtomicBool::new(false), |_, _| {});
    assert!(r.results.iter().all(|r| r.status == Status::Done), "{r:?}");
    for gone in ["target/debug/pad", "target/release/pad", "target/aarch64-apple-darwin/release/pad", "target/.reclaimmac-keep"] {
        assert!(!project.join(gone).exists(), "{gone}");
    }
    assert!(dmg.exists() && shot.exists() && project.join("src/main.rs").exists());
}

#[test]
fn installers_return_even_when_cargo_fails() {
    let h = Home::new("cargofail");
    h.file("code/demo/Cargo.toml", 10);
    fs::create_dir_all(h.0.join("code/demo/target")).unwrap();
    fs::write(h.0.join("code/demo/target/CACHEDIR.TAG"), "# created by cargo").unwrap();
    h.file("code/demo/target/release/pad", BIG);
    let dmg = h.file("code/demo/target/release/bundle/App.dmg", BIG);
    h.tool("cargo", "echo 'error: nope' >&2; exit 101");
    let r = h.clean(&h.find(), &["rust-release:code/demo/target/release"]);
    assert_eq!((r.results[0].status, r.results[0].detail.as_str()), (Status::Failed, "error: nope"));
    assert!(dmg.exists() && h.0.join("code/demo/target/release/pad").exists());
}

#[test]
fn history_survives_a_damaged_line() {
    let h = Home::new("history");
    let f = h.0.join("sub/history.jsonl");
    let r = Report { at: 1, freed: 2, trashed: 0, results: vec![] };
    history::append(&f, &r).unwrap();
    fs::write(&f, format!("{}garbage\n", fs::read_to_string(&f).unwrap())).unwrap();
    history::append(&f, &Report { at: 5, ..r }).unwrap();
    assert_eq!(history::read(&f).iter().map(|r| r.at).collect::<Vec<_>>(), [5, 1]);
}

#[test]
fn cleaning_one_platform_leaves_the_main_build_alone() {
    let h = Home::new("triple");
    h.file("code/demo/Cargo.toml", 10);
    fs::create_dir_all(h.0.join("code/demo/target")).unwrap();
    fs::write(h.0.join("code/demo/target/CACHEDIR.TAG"), "# created by cargo").unwrap();
    let main = h.file("code/demo/target/release/bundle/App.dmg", BIG);
    let pad = h.file("code/demo/target/x86_64-apple-darwin/release/deps/pad", BIG);
    let dmg = h.file("code/demo/target/x86_64-apple-darwin/release/bundle/App.dmg", BIG);
    h.tool("cargo", "exit 0");
    let r = h.clean(&h.find(), &["rust-release:code/demo/target/x86_64-apple-darwin/release"]);
    assert_eq!(r.results[0].status, Status::Done, "{r:?}");
    assert!(!pad.exists() && dmg.exists() && main.exists());
    assert_eq!(h.calls(), "", "cargo would empty the wrong folder");
}

#[test]
fn only_stale_temporary_files_go() {
    let h = Home::new("temp");
    h.file("tmp/old/deep/x", BIG);
    h.file("tmp/mixed/old", BIG);
    h.file("tmp/mixed/new", BIG);
    h.file("tmp/com.apple.thing/x", BIG);
    for f in ["tmp/old/deep/x", "tmp/mixed/old", "tmp/com.apple.thing/x"] {
        h.age(f, 10);
    }
    let g = vec![temporary(&h.env()).unwrap()];
    assert_eq!(g[0].items.iter().map(|i| i.key.as_str()).collect::<Vec<_>>(), ["temp:old"]);
    assert!(g[0].items[0].on, "safe items start ticked");
    let keys = ["temp:old".to_string()];
    // Something starts using it between review and clean.
    let plan = prepare(&g, &keys, false, &h.env()).unwrap();
    h.file("tmp/old/deep/fresh", 1);
    let run = |p| execute(p, &h.env(), &AtomicBool::new(false), |_, _| {}).results[0].status;
    assert_eq!(run(plan), Status::Skipped);
    h.age("tmp/old/deep/fresh", 9);
    assert_eq!(run(prepare(&g, &keys, false, &h.env()).unwrap()), Status::Done);
    assert!(!h.0.join("tmp/old").exists() && h.0.join("tmp/mixed/old").exists());
}

#[test]
fn shared_temporary_files_go_one_session_at_a_time() {
    let h = Home::new("shared");
    for f in ["claude-501/s/111/scratchpad/x", "claude-501/s/222/old", "claude-501/-Users-me/x", "tool/x", "com.apple.thing/x", ".hidden/x"] {
        h.file(&format!("shared/{f}"), BIG);
        h.age(&format!("shared/{f}"), 2);
    }
    h.file("shared/claude-501/s/222/new", 1);
    symlink(h.0.join("shared/tool"), h.0.join("shared/link")).unwrap();
    let g = vec![shared_temporary(&h.env()).unwrap()];
    let mut keys: Vec<_> = g[0].items.iter().map(|i| (i.key.as_str(), i.blocked.is_some())).collect();
    keys.sort();
    assert_eq!(keys, [("sharedtemp:claude-501/-Users-me", false), ("sharedtemp:claude-501/s/111", false), ("sharedtemp:claude-501/s/222", true), ("sharedtemp:tool", false)]);
    assert!(g[0].items.iter().all(|i| !i.on), "nothing is ticked for the user");

    let picked = ["sharedtemp:claude-501/s/111", "sharedtemp:tool"].map(String::from);
    let plan = prepare(&g, &picked, false, &h.env()).unwrap();
    h.file("shared/tool/fresh", 1);
    let r = execute(plan, &h.env(), &AtomicBool::new(false), |_, _| {});
    assert_eq!(r.results.iter().map(|r| r.status).collect::<Vec<_>>(), [Status::Done, Status::Skipped]);
    assert!(!h.0.join("shared/claude-501/s/111").exists() && h.0.join("shared/claude-501/s/222/old").exists() && h.0.join("shared/tool/x").exists());
}

fn copies(h: &Home) -> Vec<Group> {
    vec![duplicates(&h.env(), &Progress::default()).unwrap()]
}

#[test]
fn duplicates_compare_content_and_skip_projects() {
    let h = Home::new("dups");
    h.file("Documents/a.bin", BIG);
    h.file("Desktop/b.bin", BIG);
    let mut near = vec![7u8; BIG];
    near[BIG / 2] = 8; // same size, same start and end
    fs::write(h.file("Documents/near.bin", 1), near).unwrap();
    h.file("Documents/package.json", 1); // stray, so Documents still counts
    h.file("code/app/.git/HEAD", 1);
    h.file("code/app/asset.bin", BIG);
    h.file("Library/x.bin", BIG);
    let g = copies(&h);
    let mut names: Vec<_> = g[0].items.iter().map(|i| i.path.rsplit('/').next().unwrap()).collect();
    names.sort();
    assert_eq!(names, ["a.bin", "b.bin"]);
    assert!(g[0].items.iter().all(|i| !i.on));
    let all: Vec<String> = g[0].items.iter().map(|i| i.key.clone()).collect();
    assert!(prepare(&g, &all, true, &h.env()).is_err(), "one copy must stay");
}

#[test]
fn sharing_storage_keeps_both_files() {
    use std::os::unix::fs::MetadataExt;
    let h = Home::new("share");
    let a = h.file("Documents/a.bin", BIG);
    let b = h.file("Documents/b.bin", BIG);
    h.age("Documents/b.bin", 40);
    fs::set_permissions(&b, fs::Permissions::from_mode(0o600)).unwrap();
    let before = fs::metadata(&b).unwrap();
    let g = copies(&h);
    let key = g[0].items.iter().find(|i| i.path.ends_with("b.bin")).unwrap().key.clone();
    let r = execute(prepare(&g, &[key.clone()], true, &h.env()).unwrap(), &h.env(), &AtomicBool::new(false), |_, _| {});
    assert_eq!(r.results[0].status, Status::Done, "{r:?}");
    let after = fs::metadata(&b).unwrap();
    assert_eq!((after.mtime(), after.mode()), (before.mtime(), before.mode()));
    assert_eq!(fs::read(&a).unwrap(), fs::read(&b).unwrap());
    assert_eq!(fs::read_dir(h.0.join("Documents")).unwrap().count(), 2, "no temporary file left");
    // They now share storage, so there is nothing more to gain.
    assert!(duplicates(&h.env(), &Progress::default()).unwrap().items.is_empty());
}

#[test]
fn a_copy_that_changed_is_left_alone() {
    let h = Home::new("dupchange");
    let a = h.file("Documents/a.bin", BIG);
    let b = h.file("Documents/b.bin", BIG);
    let g = copies(&h);
    let key = g[0].items.iter().find(|i| i.path.ends_with("b.bin")).unwrap().key.clone();
    let plan = prepare(&g, &[key], true, &h.env()).unwrap();
    fs::write(&a, vec![1u8; BIG]).unwrap(); // the copy that would have stayed
    let r = execute(plan, &h.env(), &AtomicBool::new(false), |_, _| {});
    assert_eq!(r.results[0].status, Status::Skipped, "{r:?}");
    assert_eq!(fs::read(&b).unwrap(), vec![7u8; BIG]);
}

fn app(h: &Home, name: &str, id: &str) -> PathBuf {
    let p = h.0.join(format!("Applications/{name}.app"));
    let exec = h.file(&format!("Applications/{name}.app/Contents/MacOS/{name}"), 10);
    let _ = exec;
    fs::write(p.join("Contents/Info.plist"), format!(r#"<?xml version="1.0"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>{id}</string><key>CFBundleName</key><string>{name}</string><key>CFBundleExecutable</key><string>{name}</string></dict></plist>"#)).unwrap();
    p
}

fn agent(h: &Home, file: &str, program: &Path) {
    let p = h.file(&format!("Library/LaunchAgents/{file}"), 0);
    fs::write(p, format!(r#"<?xml version="1.0"?><plist version="1.0"><dict><key>Label</key><string>x</string><key>ProgramArguments</key><array><string>{}</string></array></dict></plist>"#, program.display())).unwrap();
}

#[test]
fn uninstall_ticks_only_certain_matches() {
    let h = Home::new("inspect");
    let a = app(&h, "Studio", "com.sample.studio");
    app(&h, "Other", "com.sample.studiopro");
    agent(&h, "com.sample.studio.helper.plist", &a.join("Contents/MacOS/Studio"));
    agent(&h, "com.unrelated.plist", Path::new("/bin/ls"));
    for f in ["Application Support/com.sample.studio/x", "Application Support/Studio/x", "Caches/com.sample.studio/x", "Preferences/com.sample.studio.plist",
        "Caches/com.sample.studiopro/x", "Containers/com.sample.studio.share/x"] {
        h.file(&format!("Library/{f}"), 5000);
    }
    let apps = list_apps(&h.env());
    assert_eq!(apps.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["com.sample.studiopro", "com.sample.studio"].map(|s| s).iter().copied().collect::<Vec<_>>());
    let g = inspect(&h.env(), &a).unwrap();
    let on = |end: &str| g.items.iter().find(|i| i.path.ends_with(end)).map(|i| i.on);
    assert_eq!(on("Studio.app"), Some(true));
    assert_eq!(on("Application Support/com.sample.studio"), Some(true));
    assert_eq!(on("Preferences/com.sample.studio.plist"), Some(true));
    assert_eq!(on("Containers/com.sample.studio.share"), Some(true));
    assert_eq!(on("com.sample.studio.helper.plist"), Some(true));
    assert_eq!(on("Application Support/Studio"), Some(false), "a name match is only a guess");
    assert_eq!(on("Caches/com.sample.studiopro"), None, "another app's data");
    assert_eq!(on("com.unrelated.plist"), None);
}

#[test]
fn an_open_app_and_its_data_are_left_alone() {
    let h = Home::new("openapp");
    let a = app(&h, "Studio", "com.sample.studio");
    fs::copy("/bin/sleep", a.join("Contents/MacOS/Studio")).unwrap();
    h.file("Library/Caches/com.sample.studio/x", 5000);
    let g = vec![inspect(&h.env(), &a).unwrap()];
    let keys: Vec<String> = g[0].items.iter().map(|i| i.key.clone()).collect();
    let mut p = Command::new(a.join("Contents/MacOS/Studio")).arg("30").spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let r = execute(prepare(&g, &keys, false, &h.env()).unwrap(), &h.env(), &AtomicBool::new(false), |_, _| {});
    let _ = (p.kill(), p.wait());
    assert!(r.results.iter().all(|r| r.status == Status::Skipped), "{r:?}");
    assert!(a.exists() && h.0.join("Library/Caches/com.sample.studio/x").exists());
}

#[test]
fn a_failed_cask_uninstall_keeps_the_data() {
    let h = Home::new("cask");
    let a = app(&h, "Studio", "com.sample.studio");
    h.file("Library/Caches/com.sample.studio/x", 5000);
    h.tool("brew", &format!(r#"case "$1" in info) echo '{{"casks":[{{"token":"studio","artifacts":[{{"app":["Studio.app"],"target":"{}"}}]}}]}}';; *) echo 'Error: no' >&2; exit 1;; esac"#, a.display()));
    let g = vec![inspect(&h.env(), &a).unwrap()];
    let keys: Vec<String> = g[0].items.iter().map(|i| i.key.clone()).collect();
    let r = execute(prepare(&g, &keys, false, &h.env()).unwrap(), &h.env(), &AtomicBool::new(false), |_, _| {});
    assert_eq!((r.results[0].status, r.results[0].detail.as_str()), (Status::Failed, "Error: no"));
    assert_eq!(r.results[1].status, Status::Skipped);
    assert!(h.calls().contains("brew uninstall --cask studio"));
    assert!(h.0.join("Library/Caches/com.sample.studio/x").exists());
}

#[test]
fn leftovers_and_startup_items_need_a_missing_app() {
    let h = Home::new("left");
    let a = app(&h, "Studio", "com.sample.studio");
    for d in ["com.sample.studio", "com.sample.sibling", "org.gone.tool", "com.apple.thing", "Plain Name"] {
        h.file(&format!("Library/Application Support/{d}/x"), BIG);
    }
    h.tool("mdfind", &format!("echo '{}'", a.display()));
    let g = leftovers(&h.env()).unwrap();
    assert_eq!(g.items.iter().map(|i| i.path.rsplit('/').next().unwrap()).collect::<Vec<_>>(), ["org.gone.tool"]);
    assert!(!g.items[0].on);
    h.tool("mdfind", "true");
    assert!(leftovers(&h.env()).is_none(), "no list of apps means no evidence");

    agent(&h, "gone.plist", Path::new("/Applications/Gone.app/Contents/MacOS/x"));
    agent(&h, "drive.plist", Path::new("/Volumes/Unplugged/x"));
    agent(&h, "fine.plist", Path::new("/bin/ls"));
    let s = startup_items(&h.env()).unwrap();
    assert_eq!(s.items.iter().map(|i| i.label.as_deref().unwrap()).collect::<Vec<_>>(), ["gone"]);
}

#[test]
fn downloaded_models_are_picked_one_by_one() {
    let h = Home::new("models");
    h.file(".lmstudio/models/org/one/a.safetensors", BIG);
    h.file(".lmstudio/models/org/two/a.safetensors", BIG);
    h.file(".lmstudio/models/org/loose.gguf", BIG);
    h.file(".lmstudio/models/.hidden/x/a", BIG);
    h.file(".lmstudio/conversations/chat.json", BIG);
    h.file(".cache/huggingface/token", BIG);
    h.file(".cache/huggingface/hub/.locks/models--org--bert/a", BIG);
    h.file(".cache/huggingface/hub/version.txt", BIG);
    h.file(".cache/huggingface/hub/models--org--bert/blobs/a", BIG);
    h.file(".cache/huggingface/hub/datasets--org--set/blobs/a", BIG);
    let g = h.find();
    let names = |k: &str| {
        let mut n: Vec<_> = group(&g, k).items.iter().map(|i| i.label.clone().unwrap()).collect();
        n.sort();
        n
    };
    assert_eq!(names("lmstudio"), ["org/one", "org/two"]);
    assert_eq!(names("hf"), ["org/bert", "org/set"]);
    assert!(["lmstudio", "hf"].iter().flat_map(|k| &group(&g, k).items).all(|i| !i.on && i.blocked.is_none()));

    let keys = ["lmstudio:.lmstudio/models/org/one", "hf:.cache/huggingface/hub/models--org--bert"].map(String::from);
    let plan = prepare(&g, &keys, false, &h.env()).unwrap();
    assert!(plan.steps.iter().all(|s| !s.permanent && s.method == "Move to Trash"));
    // Replaced by a link to somewhere else after the review.
    let safe = h.file("Documents/keep/a", BIG);
    for p in [".lmstudio/models/org/one", ".cache/huggingface/hub/models--org--bert"] {
        fs::rename(h.0.join(p), h.0.join(p).with_extension("old")).unwrap();
        symlink(safe.parent().unwrap(), h.0.join(p)).unwrap();
    }
    let r = execute(plan, &h.env(), &AtomicBool::new(false), |_, _| {});
    assert!(r.results.iter().all(|r| r.status == Status::Skipped), "{:?}", r.results);
    assert!(safe.exists());
}

/// A 24-bit BMP drawn from a function, which macOS can decode like any photo.
fn picture(h: &Home, rel: &str, w: usize, hgt: usize, f: impl Fn(f32, f32) -> [u8; 3]) {
    let row = (w * 3).div_ceil(4) * 4;
    let mut b = Vec::from(*b"BM");
    for v in [54 + row * hgt, 0, 54, 40, w, hgt] {
        b.extend((v as u32).to_le_bytes());
    }
    b.extend([1, 0, 24, 0]);
    b.extend([0; 24]);
    for y in 0..hgt {
        let mut line: Vec<u8> = (0..w).flat_map(|x| f(x as f32 / w as f32, y as f32 / hgt as f32)).collect();
        line.resize(row, 0);
        b.extend(line);
    }
    let p = h.file(rel, 0);
    fs::write(p, b).unwrap();
}

#[test]
fn similar_photos_are_grouped_and_the_largest_suggested() {
    let h = Home::new("photos");
    let hills = |x: f32, y: f32| if y < 0.4 + 0.2 * (x * 9.0).sin() { [40, 90, 60] } else { [230, (200.0 * y) as u8, 120] };
    let bars = |x: f32, y: f32| if ((x * 6.0) as i32 + (y * 3.0) as i32) % 2 == 0 { [20, 20, 200] } else { [240, 230, 30] };
    picture(&h, "Pictures/big.bmp", 640, 480, hills);
    picture(&h, "Pictures/small.bmp", 320, 240, |x, y| hills(x, y).map(|c| c.saturating_add(6)));
    picture(&h, "Pictures/bars.bmp", 640, 480, bars);
    picture(&h, "Pictures/Screenshot 1.bmp", 640, 480, hills);
    let g = photos(&h.env(), &Progress::default()).unwrap();
    let similar = group(&g, "similar");
    assert_eq!(similar.items.iter().map(|i| i.label.as_deref().unwrap()).collect::<Vec<_>>(), ["big.bmp", "small.bmp"]);
    assert_eq!(similar.items[0].note.as_deref(), Some("Best to keep"));
    assert_eq!(group(&g, "screenshots").items.len(), 1);
    let jpeg = cleanup::thumbnail(&h.0.join("Pictures/big.bmp"), 100).unwrap();
    assert_eq!(&jpeg[..2], [0xFF, 0xD8]);
}
