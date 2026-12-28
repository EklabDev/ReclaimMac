//! Carries out a reviewed plan. The only module that changes the disk.

use crate::findings::{Act, Group};
use crate::policy::{allow_cargo, allow_trash, real, Kind, OpenFiles};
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
pub fn prepare(groups: &[Group], keys: &[String], env: &Env) -> Result<Plan, String> {
    let mut steps = Vec::new();
    for key in keys {
        let (g, i) = groups.iter().find_map(|g| g.items.iter().find(|i| i.key == *key).map(|i| (g, i))).ok_or("Something you picked is no longer there. Scan again.")?;
        if i.blocked.is_some() || i.act == Act::None {
            return Err(format!("{} can't be cleaned", i.label.as_ref().unwrap_or(&i.path)));
        }
        let path = PathBuf::from(&i.path);
        let identity = match i.act {
            Act::Remove(_) | Act::Trash => real(&path, &env.home).ok().map(|m| identity(&m)),
            _ => None,
        };
        steps.push(Step {
            key: key.clone(), act: i.act.clone(), path, identity,
            group: g.name.into(),
            label: i.label.clone().unwrap_or_else(|| i.path.clone()),
            method: match &i.act {
                Act::Tool { tool, args } => format!("{tool} {}", args.join(" ")),
                Act::Trash => "Move to Trash".into(),
                Act::Cargo { triple: Some(_), .. } => "Direct removal".into(),
                _ => g.method.into(),
            },
            size: i.size,
            permanent: i.act != Act::Trash,
        });
    }
    Ok(Plan { steps })
}

struct Run<'a> {
    env: &'a Env,
    open: Option<(Instant, OpenFiles)>,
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
    let mut run = Run { env, open: None };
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
        if status == Status::Done && s.act == Act::Trash {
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
        match &s.act {
            Act::None => Err(Stop::Skip("Nothing to do".into())),
            Act::Tool { tool, args } => self.tool(tool, args.clone()),
            Act::Cargo { target, triple, release } => self.cargo(target, triple.as_deref(), *release),
            Act::Remove(kind) => self.remove(s, *kind),
            Act::Trash => {
                let md = skip(allow_trash(&s.path, &self.env.home))?;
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
        let md = skip(kind.allow(&s.path, &self.env.home))?;
        same(s, &md)?;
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
    t.delete(path).map_err(|e| e.to_string())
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
