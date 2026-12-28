//! The last word on whether a path may be touched. Every rule is re-checked at the moment of
//! removal, because the disk may have changed since the scan.

use std::fs::{self, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    NodeModules,
    Next,
    Venv,
    DerivedData,
    Cache,
    Log,
    TrashItem,
    Temp,
    /// The user's own entries in the temporary folder shared by all programs.
    SharedTemp,
}

/// "claude-501", where the number is the user's.
pub fn is_claude(name: &str) -> bool {
    name.strip_prefix("claude-").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

impl Kind {
    /// Proof that the folder is what its name suggests.
    pub fn evidence(self, path: &Path) -> Result<(), String> {
        let beside = |f: &str| path.parent().is_some_and(|p| p.join(f).is_file());
        let named = |n: &str| path.file_name().is_some_and(|f| f == n);
        let ok = match self {
            Kind::NodeModules => named("node_modules") && beside("package.json"),
            Kind::Next => named(".next") && beside("package.json"),
            Kind::Venv => named(".venv") && path.join("pyvenv.cfg").is_file(),
            _ => true,
        };
        ok.then_some(()).ok_or_else(|| match self {
            Kind::Venv => "Not a recognised Python environment".into(),
            _ => "No package.json beside this folder".into(),
        })
    }

    fn place(self, rel: &Path) -> bool {
        let parent = rel.parent().unwrap_or(Path::new(""));
        let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let hidden_above = parent.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.'));
        match self {
            Kind::NodeModules | Kind::Next | Kind::Venv => !rel.starts_with("Library") && !hidden_above && parent != Path::new(""),
            Kind::DerivedData => rel == Path::new("Library/Developer/Xcode/DerivedData"),
            Kind::Cache => parent == Path::new("Library/Caches") && !name.starts_with("com.apple.") && name != "CloudKit",
            Kind::Log => parent == Path::new("Library/Logs"),
            Kind::Temp => parent == Path::new("") && !name.starts_with("com.apple."),
            Kind::SharedTemp => !hidden_above && !name.starts_with('.') && !name.starts_with("com.apple.") && match parent.components().count() {
                // Claude Code's folder holds many sessions, so it is only ever taken apart.
                0 => !is_claude(name),
                1 => is_claude(&parent.to_string_lossy()) && name != "s",
                2 => parent.parent().is_some_and(|p| is_claude(&p.to_string_lossy())) && parent.ends_with("s"),
                _ => false,
            },
            Kind::TrashItem => parent == Path::new(".Trash"),
        }
    }

    /// `base` is the home folder, or the matching temporary folder for `Temp` and `SharedTemp`.
    pub fn allow(self, path: &Path, base: &Path) -> Result<Metadata, String> {
        let md = real(path, base)?;
        if !self.place(path.strip_prefix(base).map_err(|_| "Outside your home folder")?) {
            return Err("This location is protected".into());
        }
        if self == Kind::SharedTemp && (md.uid() != unsafe { libc::getuid() } || !(md.is_dir() || md.is_file())) {
            return Err("Belongs to macOS or another user".into());
        }
        self.evidence(path)?;
        Ok(md)
    }
}

/// The path is exactly what it says: inside home, on the same volume, with no symlink anywhere.
pub fn real(path: &Path, home: &Path) -> Result<Metadata, String> {
    let rel = path.strip_prefix(home).map_err(|_| "Outside your home folder")?;
    if rel.as_os_str().is_empty() || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err("This location is protected".into());
    }
    let md = fs::symlink_metadata(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "Already gone".to_string(),
        _ => format!("Can't be read: {e}"),
    })?;
    if md.is_symlink() {
        return Err("This is a link to somewhere else".into());
    }
    let resolved = fs::canonicalize(path).map_err(|e| e.to_string())?;
    let base = fs::canonicalize(home).map_err(|e| e.to_string())?;
    if resolved != base.join(rel) {
        return Err("The path goes through a link".into());
    }
    if md.dev() != fs::metadata(home).map_err(|e| e.to_string())?.dev() {
        return Err("On another disk".into());
    }
    Ok(md)
}

/// The kinds of thing that may go to Trash.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bin {
    /// A personal file outside Library and hidden folders.
    File,
    Download,
    /// Models left behind by an app that is gone.
    Ollama,
    /// One model in LM Studio's folder: publisher, then model.
    LmStudio,
    /// One model or dataset in Hugging Face's download folder.
    HuggingFace,
    MailDownload,
    Backup,
    /// Something an app stored in Library.
    AppData,
}

/// Folders in Library where each app keeps things under its own name.
pub const APP_DATA: &[&str] = &[
    "Application Support", "Caches", "Logs", "Preferences", "Preferences/ByHost", "Saved Application State", "HTTPStorages", "WebKit", "Cookies",
    "Containers", "Group Containers", "Application Scripts",
];

/// "models--org--name" is how Hugging Face stores org/name. Anything else in the folder is its own bookkeeping.
pub fn hugging_face(folder: &str) -> Option<(&str, String)> {
    let (kind, name) = folder.split_once("--")?;
    (["models", "datasets", "spaces"].contains(&kind) && !name.is_empty()).then(|| (kind, name.replace("--", "/")))
}

pub fn allow_trash(bin: Bin, path: &Path, home: &Path) -> Result<Metadata, String> {
    let md = real(path, home)?;
    let rel = path.strip_prefix(home).unwrap();
    let file = md.is_file() && !rel.starts_with("Library") && !rel.to_string_lossy().split('/').any(|p| p.starts_with('.'));
    let parent = rel.parent().unwrap_or(Path::new(""));
    let ok = match bin {
        Bin::File => file,
        Bin::Download => parent == Path::new("Downloads") || parent == Path::new("Desktop"),
        Bin::Ollama => rel == Path::new(".ollama/models"),
        Bin::LmStudio => md.is_dir() && parent.parent() == Some(Path::new(".lmstudio/models")) && !rel.components().skip(2).any(|c| c.as_os_str().to_string_lossy().starts_with('.')),
        Bin::HuggingFace => md.is_dir() && parent == Path::new(".cache/huggingface/hub") && rel.file_name().and_then(|n| n.to_str()).is_some_and(|n| hugging_face(n).is_some()),
        Bin::MailDownload => parent == Path::new("Library/Containers/com.apple.mail/Data/Library/Mail Downloads"),
        Bin::AppData => {
            let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
            let apple = ["com.apple.", "group.com.apple.", "apple"].iter().any(|p| name.starts_with(p)) || ["byhost", "mobilesync", "crashreporter", "clouddocs", "addressbook", "knowledge", "dock"].contains(&name.as_str());
            !apple && !name.starts_with('.') && APP_DATA.iter().any(|d| parent == Path::new("Library").join(d))
        }
        Bin::Backup => parent == Path::new("Library/Application Support/MobileSync/Backup"),
    };
    if ok {
        Ok(md)
    } else {
        Err("This location is protected".into())
    }
}

pub fn allow_cargo(target: &Path, home: &Path) -> Result<(), String> {
    real(target, home)?;
    if target.file_name().is_none_or(|n| n != "target") {
        return Err("Not a Cargo build folder".into());
    }
    let tag = fs::read_to_string(target.join("CACHEDIR.TAG")).unwrap_or_default();
    if !tag.contains("created by cargo") {
        return Err("Not marked as a Cargo build folder".into());
    }
    if !target.with_file_name("Cargo.toml").is_file() {
        return Err("No Cargo.toml beside this folder".into());
    }
    Ok(())
}

/// A bundle ID, if the folder really is a third-party app in one of `roots`, at most one folder deep.
pub fn allow_app(path: &Path, id: &str, roots: &[PathBuf]) -> Result<Metadata, String> {
    let root = roots.iter().find(|r| path.starts_with(r)).ok_or("Not in an Applications folder")?;
    let md = real(path, root)?;
    let depth = path.strip_prefix(root).map_or(9, |r| r.components().count());
    if !md.is_dir() || depth > 2 || path.extension().is_none_or(|e| e != "app") {
        return Err("Not an app".into());
    }
    if id.starts_with("com.apple.") || crate::apps::bundle_id(path).as_deref() != Some(id) {
        return Err("Not the app you reviewed".into());
    }
    Ok(md)
}

/// Files the user's processes have open, taken at one moment.
#[derive(Default)]
pub struct OpenFiles(Vec<(String, bool, String)>);

const SHELLS: &[&str] = &["zsh", "bash", "sh", "fish", "login", "tmux", "screen"];

impl OpenFiles {
    pub fn now() -> Result<Self, String> {
        let uid = unsafe { libc::getuid() }.to_string();
        let out = Command::new("/usr/sbin/lsof").args(["-nP", "-w", "-u", &uid, "-F", "pcfn"]).output().map_err(|e| e.to_string())?;
        let me = std::process::id().to_string();
        let (mut list, mut pid, mut cmd, mut cwd) = (vec![], String::new(), String::new(), false);
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let Some((tag, rest)) = line.split_at_checked(1) else { continue };
            match tag {
                "p" => pid = rest.into(),
                "c" => cmd = rest.into(),
                "f" => cwd = rest == "cwd",
                "n" if pid != me && rest.starts_with('/') => list.push((cmd.clone(), cwd, rest.to_string())),
                _ => {}
            }
        }
        // Never read "nothing reported" as "nothing in use".
        if list.is_empty() { Err("Couldn't check which files are in use".into()) } else { Ok(OpenFiles(list)) }
    }

    fn under<'a>(&'a self, dir: &'a Path) -> impl Iterator<Item = &'a (String, bool, String)> {
        self.0.iter().filter(move |(_, _, p)| Path::new(p).starts_with(dir))
    }

    /// Whether the app's own main program is running, as opposed to a background helper.
    pub fn runs(&self, app: &Path) -> Option<()> {
        let main = app.join("Contents/MacOS");
        self.0.iter().any(|(_, _, p)| Path::new(p).starts_with(&main)).then_some(())
    }

    pub fn has(&self, file: &Path) -> bool {
        self.under(file).next().is_some()
    }

    /// Fails if a program has something open inside `path`, or is running from `project`.
    pub fn check(&self, path: &Path, project: Option<&Path>) -> Result<(), String> {
        // lsof reports resolved paths.
        let path = fs::canonicalize(path).unwrap_or(path.into());
        let project = project.map(|p| fs::canonicalize(p).unwrap_or(p.into()));
        let user = self.under(&path).next().or_else(|| {
            self.0.iter().find(|(cmd, cwd, p)| *cwd && !SHELLS.contains(&cmd.as_str()) && project.as_ref().is_some_and(|d| Path::new(p).starts_with(d)))
        });
        match user {
            Some((cmd, ..)) => Err(format!("In use by {}", cmd.replace("\\x20", " "))),
            None => Ok(()),
        }
    }
}
