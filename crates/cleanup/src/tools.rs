use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Where to look for tools. Apps opened from Finder don't inherit the terminal's PATH.
#[derive(Clone, Debug)]
pub struct Env {
    pub home: PathBuf,
    pub bins: Vec<PathBuf>,
    /// This user's temporary folder.
    pub temp: PathBuf,
    /// The temporary folder every program on this Mac shares.
    pub shared_temp: PathBuf,
    /// Also judge temporary files by when they were put there. Only tests turn this off.
    pub strict_temp: bool,
    /// Folders that hold applications.
    pub apps: Vec<PathBuf>,
    /// Folders of startup items, and whether changing them needs an administrator.
    pub launch: Vec<(PathBuf, bool)>,
}

pub struct Output {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    /// The line most worth showing: the first error on failure, otherwise the closing line.
    pub fn summary(&self) -> String {
        let clean = |s: &str| s.trim().chars().take(240).collect::<String>();
        let lines = |s: &'_ str| s.lines().map(clean).filter(|l| !l.is_empty()).collect::<Vec<_>>();
        if self.ok {
            lines(&self.stdout).pop().or_else(|| lines(&self.stderr).pop()).unwrap_or_default()
        } else {
            let err = lines(&self.stderr);
            err.iter().find(|l| l.to_lowercase().contains("error")).or(err.first()).cloned()
                .or_else(|| lines(&self.stdout).pop()).unwrap_or_else(|| "The command failed".into())
        }
    }
}

impl Env {
    pub fn new(home: &Path) -> Self {
        let mut bins: Vec<PathBuf> = [
            ".cargo/bin", ".local/bin", "Library/pnpm", "Library/pnpm/bin", ".yarn/bin", ".bun/bin", ".volta/bin", ".orbstack/bin", ".docker/bin",
        ].iter().map(|p| home.join(p)).collect();
        bins.extend([
            "/opt/homebrew/bin", "/usr/local/bin", "/usr/local/go/bin", "/Applications/Docker.app/Contents/Resources/bin",
            "/Applications/Ollama.app/Contents/Resources", "/usr/bin", "/bin", "/usr/sbin", "/sbin",
        ].map(PathBuf::from));
        let temp = std::fs::canonicalize(std::env::temp_dir()).unwrap_or_default();
        Env { home: home.into(), bins, temp, shared_temp: "/private/tmp".into(), strict_temp: true,
            apps: vec!["/Applications".into(), home.join("Applications")],
            launch: vec![(home.join("Library/LaunchAgents"), false), ("/Library/LaunchAgents".into(), true), ("/Library/LaunchDaemons".into(), true)],
        }
    }

    pub fn find(&self, tool: &str) -> Option<PathBuf> {
        use std::os::unix::fs::PermissionsExt;
        self.bins.iter().map(|b| b.join(tool)).find(|p| {
            p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
    }

    /// Runs a tool directly, never through a shell, from the home folder so that no
    /// project's configuration can redirect it.
    pub fn run<S: Into<OsString>>(&self, tool: &str, args: impl IntoIterator<Item = S>, limit: Duration) -> Result<Output, String> {
        let program = self.find(tool).ok_or_else(|| format!("{tool} wasn't found"))?;
        let mut child = Command::new(program)
            .args(args.into_iter().map(Into::into))
            .current_dir(&self.home)
            .env("PATH", std::env::join_paths(&self.bins).map_err(|e| e.to_string())?)
            .env("HOME", &self.home)
            .env("NO_COLOR", "1")
            .env("HOMEBREW_NO_AUTO_UPDATE", "1")
            .env("HOMEBREW_NO_ENV_HINTS", "1")
            .env("COREPACK_ENABLE_DOWNLOAD_PROMPT", "0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{tool} couldn't start: {e}"))?;
        // Drain both pipes, or a chatty tool would block forever.
        let read = |mut r: Box<dyn Read + Send>| std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = r.read_to_end(&mut b);
            String::from_utf8_lossy(&b).into_owned()
        });
        let out = read(Box::new(child.stdout.take().unwrap()));
        let err = read(Box::new(child.stderr.take().unwrap()));
        let start = Instant::now();
        let status = loop {
            if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
                break s;
            }
            if start.elapsed() > limit {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{tool} took too long and was stopped"));
            }
            std::thread::sleep(Duration::from_millis(30));
        };
        Ok(Output { ok: status.success(), stdout: out.join().unwrap_or_default(), stderr: err.join().unwrap_or_default() })
    }
}
