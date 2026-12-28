//! Carries out a reviewed plan. The only module that changes the disk.

use crate::findings::{Act, Group};
use crate::policy::{allow_app, allow_cargo, allow_trash, real, Bin, Kind, OpenFiles};
use crate::Env;
use serde::{Deserialize, Serialize};
use std::fs::{self, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

const TOOL_LIMIT: Duration = Duration::from_secs(20 * 60);
const LOG_DAYS: i64 = 7;

/// Device, inode, and for files the size and time, taken when the user reviewed the plan.
type Identity = (u64, u64, u64, i64);

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    #[serde(skip)]
    pub key: String,
    #[serde(skip)]
    act: Act,
    #[serde(skip)]
    path: PathBuf,
    #[serde(skip)]
    identity: Option<Identity>,
    pub group: String,
    pub label: String,
    pub method: String,
    pub size: u64,
    pub permanent: bool,
}

#[derive(Serialize, Debug)]
pub struct Plan {
    pub steps: Vec<Step>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Done,
    Skipped,
    Failed,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct StepResult {
    pub key: String,
    pub group: String,
    pub label: String,
    pub method: String,
    pub status: Status,
    pub detail: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Report {
    pub at: i64,
    /// Measured change in free space. Other apps write at the same time, so it is approximate.
    pub freed: u64,
    /// Size of what went to Trash, which frees nothing until Trash is emptied.
    pub trashed: u64,
    pub results: Vec<StepResult>,
}

fn identity(md: &Metadata) -> Identity {
    if md.is_file() { (md.dev(), md.ino(), md.len(), md.mtime()) } else { (md.dev(), md.ino(), 0, 0) }
}

/// Resolves the keys the user ticked against what was found. Unknown or blocked keys are refused.
/// `share` turns duplicates into copies that share storage instead of moving them to Trash.
pub fn prepare(groups: &[Group], keys: &[String], share: bool, env: &Env) -> Result<Plan, String> {
    let mut steps = Vec::new();
    for key in keys {
        let (g, i) = groups.iter().find_map(|g| g.items.iter().find(|i| i.key == *key).map(|i| (g, i))).ok_or("Something you picked is no longer there. Scan again.")?;
        if i.blocked.is_some() || i.act == Act::None {
            return Err(format!("{} can't be cleaned", i.label.as_ref().unwrap_or(&i.path)));
        }
        let path = PathBuf::from(&i.path);
        let identity = match i.act {
            Act::Remove(Kind::Temp) => real(&path, &env.temp).ok().map(|m| identity(&m)),
            Act::Remove(Kind::SharedTemp) => real(&path, &env.shared_temp).ok().map(|m| identity(&m)),
            Act::App { .. } | Act::Startup { .. } => fs::symlink_metadata(&path).ok().map(|m| identity(&m)),
            Act::Remove(_) | Act::Trash(_) | Act::Copy(_) => real(&path, &env.home).ok().map(|m| identity(&m)),
            _ => None,
        };
        let act = match &i.act {
            Act::Copy(all) => {
                let picked = |p: &Path| g.items.iter().any(|o| keys.contains(&o.key) && Path::new(&o.path) == p);
                let keep = all.iter().find(|p| !picked(p)).ok_or("Keep at least one copy of each file")?;
                Act::Duplicate { keep: keep.clone(), share }
            }
            a => a.clone(),
        };
        steps.push(Step {
            permanent: !matches!(act, Act::Trash(_) | Act::Duplicate { .. } | Act::Startup { .. } | Act::Photo(_) | Act::App { cask: None, .. }),
            key: key.clone(), path, identity,
            group: g.name.into(),
            label: i.label.clone().unwrap_or_else(|| i.path.clone()),
            method: match &act {
                Act::Tool { tool, args } => format!("{tool} {}", args.join(" ")),
                Act::Trash(_) | Act::Duplicate { share: false, .. } => "Move to Trash".into(),
                Act::Duplicate { .. } => "Share storage".into(),
                Act::App { cask: Some(c), .. } => format!("brew uninstall --cask {c}"),
                Act::App { .. } | Act::Startup { .. } => "Move to Trash".into(),
                Act::Photo(_) => "Move to Recently Deleted".into(),
                Act::Cargo { triple: Some(_), .. } => "Direct removal".into(),
                _ => g.method.into(),
            },
            size: i.size,
            act,
        });
    }
    // Startup items first, so nothing restarts the app, then the app, then what it stored.
    steps.sort_by_key(|s| match s.act { Act::Startup { .. } => 0, Act::App { .. } => 1, _ => 2 });
    Ok(Plan { steps })
}

struct Run<'a> {
    env: &'a Env,
    open: Option<(Instant, OpenFiles)>,
    /// Steps macOS confirms with the user are carried out together, so it asks once.
    photos: Vec<String>,
    admin: Vec<PathBuf>,
    together: [Option<Result<(), String>>; 2],
    /// Why the app being uninstalled is staying, if it is.
    app_stays: Option<String>,
}

enum Stop {
    Skip(String),
    Fail(String),
}
type Outcome = Result<String, Stop>;

fn skip<T>(r: Result<T, String>) -> Result<T, Stop> {
    r.map_err(Stop::Skip)
}

/// `on_step` hears about each step as it starts. Setting `stop` ends the run after the current step.
pub fn execute(plan: Plan, env: &Env, stop: &AtomicBool, mut on_step: impl FnMut(usize, &Step)) -> Report {
    let free = || scanner::volume(&env.home).map_or(0, |v| v.free);
    let before = free();
    let mut run = Run { env, open: None, photos: vec![], admin: vec![], together: [None, None], app_stays: None };
    for s in &plan.steps {
        match &s.act {
            Act::Photo(id) => run.photos.push(id.clone()),
            Act::Startup { admin: true, .. } => run.admin.push(s.path.clone()),
            Act::App { .. } => run.app_stays = run.open_files().ok().and_then(|o| o.runs(&s.path)).map(|_| "The app is open. Quit it, then try again".into()),
            _ => {}
        }
    }
    let mut trashed = 0;
    let mut results = Vec::new();
    for (n, s) in plan.steps.iter().enumerate() {
        let outcome = if stop.load(Relaxed) {
            Err(Stop::Skip("Stopped".into()))
        } else {
            on_step(n, s);
            run.step(s)
        };
        let (status, detail) = match outcome {
            Ok(d) => (Status::Done, d),
            Err(Stop::Skip(d)) => (Status::Skipped, d),
            Err(Stop::Fail(d)) => (Status::Failed, d),
        };
        if status == Status::Done && matches!(s.act, Act::Trash(_) | Act::Duplicate { share: false, .. } | Act::App { cask: None, .. } | Act::Photo(_)) {
            trashed += s.size;
        }
        results.push(StepResult { key: s.key.clone(), group: s.group.clone(), label: s.label.clone(), method: s.method.clone(), status, detail });
    }
    // APFS hands space back a moment after the files are gone.
    std::thread::sleep(Duration::from_millis(800));
    Report { at: scanner::now(), freed: free().saturating_sub(before), trashed, results }
}

impl Run<'_> {
    fn open_files(&mut self) -> Result<&OpenFiles, Stop> {
        if self.open.as_ref().is_none_or(|(t, _)| t.elapsed() > Duration::from_secs(3)) {
            self.open = Some((Instant::now(), skip(OpenFiles::now())?));
        }
        Ok(&self.open.as_ref().unwrap().1)
    }

    fn step(&mut self, s: &Step) -> Outcome {
        // Deleting an app's data while the app stays would just break it.
        if let Some(why) = &self.app_stays {
            return Err(Stop::Skip(why.clone()));
        }
        match &s.act {
            Act::App { id, cask } => {
                let r = self.app(s, id, cask.as_deref());
                if r.is_err() {
                    self.app_stays = Some("Kept, because the app wasn't removed".into());
                }
                r
            }
            Act::Startup { admin, app } => self.startup(s, *admin, app.as_deref()),
            Act::Photo(_) => {
                let ids = std::mem::take(&mut self.photos);
                self.together[0].get_or_insert_with(|| crate::library::delete(&ids)).clone().map_err(Stop::Fail)?;
                Ok("Moved to Recently Deleted in Photos".into())
            }
            Act::None => Err(Stop::Skip("Nothing to do".into())),
            Act::Tool { tool, args } => self.tool(tool, args.clone()),
            Act::Cargo { target, triple, release } => self.cargo(target, triple.as_deref(), *release),
            Act::Remove(kind) => self.remove(s, *kind),
            Act::Copy(_) => Err(Stop::Skip("Nothing to do".into())),
            Act::Duplicate { keep, share } => self.duplicate(s, keep, *share),
            Act::Trash(bin) => {
                let md = skip(allow_trash(*bin, &s.path, &self.env.home))?;
                same(s, &md)?;
                skip(self.open_files()?.check(&s.path, None))?;
                to_trash(&s.path).map_err(Stop::Fail)?;
                Ok("Moved to Trash".into())
            }
        }
    }

    fn tool(&self, tool: &str, args: Vec<String>) -> Outcome {
        let out = self.env.run(tool, args, TOOL_LIMIT).map_err(Stop::Fail)?;
        if out.ok { Ok(out.summary()) } else { Err(Stop::Fail(out.summary())) }
    }

    fn remove(&mut self, s: &Step, kind: Kind) -> Outcome {
        let base = match kind {
            Kind::Temp => &self.env.temp,
            Kind::SharedTemp => &self.env.shared_temp,
            _ => &self.env.home,
        };
        let md = skip(kind.allow(&s.path, base))?;
        same(s, &md)?;
        if kind == Kind::Temp && !crate::system::is_old_temp(&s.path, self.env.strict_temp) {
            return Err(Stop::Skip("Used in the last 3 days".into()));
        }
        if kind == Kind::SharedTemp && !crate::system::is_idle(&s.path, self.env.strict_temp) {
            return Err(Stop::Skip("Changed in the last day".into()));
        }
        let project = matches!(kind, Kind::NodeModules | Kind::Next | Kind::Venv).then(|| s.path.parent()).flatten();
        if kind == Kind::Log {
            let open = self.open_files()?;
            let n = remove_old(&s.path, scanner::now() - LOG_DAYS * 86_400, open).map_err(|e| Stop::Fail(e.to_string()))?;
            return if n == 0 { Err(Stop::Skip("Nothing older than 7 days".into())) } else { Ok(format!("Removed {n} old files")) };
        }
        skip(self.open_files()?.check(&s.path, project))?;
        // remove_dir_all never follows symlinks out of the folder.
        let r = if md.is_dir() { fs::remove_dir_all(&s.path) } else { fs::remove_file(&s.path) };
        r.map(|_| "Removed".into()).map_err(|e| Stop::Fail(format!("Partly removed or refused: {e}")))
    }

    fn app(&mut self, s: &Step, id: &str, cask: Option<&str>) -> Outcome {
        let md = skip(allow_app(&s.path, id, &self.env.apps))?;
        same(s, &md)?;
        self.open = None; // startup items were just unloaded
        skip(self.open_files()?.check(&s.path, None))?;
        match cask {
            Some(c) => {
                let done = self.tool("brew", vec!["uninstall".into(), "--cask".into(), c.into()])?;
                if s.path.exists() { Err(Stop::Fail("Homebrew finished but the app is still there".into())) } else { Ok(done) }
            }
            None => to_trash(&s.path).map(|_| "Moved to Trash".into()).map_err(Stop::Fail),
        }
    }

    fn startup(&mut self, s: &Step, admin: bool, app: Option<&Path>) -> Outcome {
        let md = fs::symlink_metadata(&s.path).map_err(|_| Stop::Skip("Already gone".into()))?;
        same(s, &md)?;
        skip(crate::apps::allow_startup(&s.path, admin, app, self.env))?;
        if admin {
            let env = self.env;
            // Every path in the shared script is checked, not only this step's.
            let paths: Vec<PathBuf> = self.admin.iter().filter(|p| **p == s.path || crate::apps::allow_startup(p, true, app, env).is_ok()).cloned().collect();
            self.together[1].get_or_insert_with(|| crate::apps::remove_as_admin(&paths, env)).clone().map_err(Stop::Fail)?;
            return if s.path.exists() { Err(Stop::Fail("Still there".into())) } else { Ok("Moved to Trash".into()) };
        }
        let domain = format!("gui/{}", unsafe { libc::getuid() });
        // Fails harmlessly when the item isn't loaded.
        let _ = self.env.run("launchctl", ["bootout".into(), domain, s.path.to_string_lossy().into_owned()], Duration::from_secs(20));
        to_trash(&s.path).map_err(Stop::Fail)?;
        Ok("Unloaded and moved to Trash".into())
    }

    /// The copy that stays is compared byte for byte before the other one goes.
    fn duplicate(&mut self, s: &Step, keep: &Path, share: bool) -> Outcome {
        let md = skip(allow_trash(Bin::File, &s.path, &self.env.home))?;
        same(s, &md)?;
        let kept = skip(allow_trash(Bin::File, keep, &self.env.home)).map_err(|_| Stop::Skip("The copy to keep is gone".into()))?;
        if (kept.dev(), kept.ino()) == (md.dev(), md.ino()) || !crate::duplicates::identical(&s.path, keep) {
            return Err(Stop::Skip("The copies are no longer identical".into()));
        }
        skip(self.open_files()?.check(&s.path, None))?;
        if share {
            crate::duplicates::share_storage(keep, &s.path).map_err(|e| Stop::Fail(format!("Left as it was: {e}")))?;
            Ok(format!("Now shares storage with {}", keep.display()))
        } else {
            to_trash(&s.path).map_err(Stop::Fail)?;
            Ok(format!("Moved to Trash. Kept {}", keep.display()))
        }
    }

    fn cargo(&mut self, target: &Path, triple: Option<&str>, release: bool) -> Outcome {
        skip(allow_cargo(target, &self.env.home))?;
        let mut dir = target.to_path_buf();
        dir.extend(triple);
        dir.push(if release { "release" } else { "debug" });
        skip(real(&dir, &self.env.home))?;
        skip(self.open_files()?.check(target, None))?;

        if triple.is_some() {
            // `cargo clean --release --target X` ignores the target and empties target/release
            // instead, so one platform's folder has to be emptied here.
            for e in fs::read_dir(&dir).map_err(|e| Stop::Fail(e.to_string()))? {
                let e = e.map_err(|e| Stop::Fail(e.to_string()))?;
                if e.file_name() == "bundle" {
                    continue;
                }
                let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
                if is_dir { fs::remove_dir_all(e.path()) } else { fs::remove_file(e.path()) }.map_err(|e| Stop::Fail(format!("Partly removed: {e}")))?;
            }
            return Ok("Removed".into());
        }

        let mut args: Vec<std::ffi::OsString> = vec!["clean".into(), "--offline".into(), "--manifest-path".into(), target.with_file_name("Cargo.toml").into(), "--target-dir".into(), target.into()];
        args.extend((if release { &["--release"][..] } else { &["--profile", "dev"] }).iter().map(Into::into));

        // cargo clean would delete finished installers too, so they wait outside its reach.
        let bundle = dir.join("bundle");
        let aside = target.join(".reclaimmac-keep");
        if aside.symlink_metadata().is_ok() {
            return Err(Stop::Skip(format!("Installers from an interrupted clean are waiting in {}", aside.display())));
        }
        let keep = bundle.symlink_metadata().is_ok();
        if keep {
            fs::rename(&bundle, &aside).map_err(|e| Stop::Fail(format!("Couldn't protect installers: {e}")))?;
        }
        let result = self.env.run("cargo", args, TOOL_LIMIT);
        if keep {
            fs::create_dir_all(&dir).and_then(|_| fs::rename(&aside, &bundle))
                .map_err(|e| Stop::Fail(format!("Installers are safe in {} but couldn't be moved back: {e}", aside.display())))?;
        }
        let out = result.map_err(Stop::Fail)?;
        if !out.ok {
            return Err(Stop::Fail(out.summary()));
        }
        Ok(if out.stderr.trim().is_empty() { out.summary() } else { out.stderr.lines().last().unwrap_or("").trim().into() })
    }
}

fn same(s: &Step, md: &Metadata) -> Result<(), Stop> {
    if s.identity == Some(identity(md)) { Ok(()) } else { Err(Stop::Skip("Changed since you reviewed it".into())) }
}

fn to_trash(path: &Path) -> Result<(), String> {
    use trash::macos::{DeleteMethod, TrashContextExtMacos};
    let mut t = trash::TrashContext::new();
    // The Finder method needs permission to control Finder and plays a sound per file.
    t.set_delete_method(DeleteMethod::NsFileManager);
    match t.delete(path) {
        Ok(()) => Ok(()),
        // Apps installed for everyone belong to the system. Finder can ask for the password.
        Err(_) if path.starts_with("/Applications") => {
            t.set_delete_method(DeleteMethod::Finder);
            t.delete(path).map_err(|e| e.to_string())
        }
        Err(e) => Err(e.to_string()),
    }
}

fn remove_old(path: &Path, cutoff: i64, open: &OpenFiles) -> std::io::Result<u64> {
    let md = fs::symlink_metadata(path)?;
    if md.is_dir() {
        let mut n = 0;
        for e in fs::read_dir(path)? {
            n += remove_old(&e?.path(), cutoff, open)?;
        }
        return Ok(n);
    }
    if !md.is_file() || md.mtime() >= cutoff || open.has(&fs::canonicalize(path)?) {
        return Ok(0);
    }
    fs::remove_file(path)?;
    Ok(1)
}
