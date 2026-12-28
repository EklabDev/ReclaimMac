# ReclaimMac plan

A free Mac storage cleaner for everyone, with first-class support for developers.
Every feature follows the same flow: **scan → compare → flag → review → reclaim**.

## 1. What this Mac shows

Measured read-only on 27 Dec 2026. The disk is 96% full, with 39 GB free of 926 GB.

| Where | Size | Lesson for the app |
|---|---|---|
| Rust `target` folders in `~/Developer` | 103 GB | Biggest win, so build this cleaner first |
| Simulator runtimes (8 installed) | 67 GB | Stored outside the home folder; ask `simctl`, not the file scan |
| Docker container data | 55 GB | Must go through Docker; can hold databases |
| npm cache (`~/.npm`) | 32 GB | 29 GB downloads, 2.7 GB old `npx` installs |
| `node_modules` in `~/Developer` | 19 GB | About 110 folders; flag by project inactivity |
| Ollama models | 18 GB | User data, never "junk"; list per model |
| pnpm | 17 GB | Shared store; only pnpm knows what is unused |
| `.next` builds | 13 GB | Rebuildable |
| Simulator devices | 11 GB | Remove through `simctl` |
| Xcode DerivedData | 7 GB | Rebuildable |
| App caches (`~/Library/Caches`) | 28 GB | Mostly browsers and dev tools; clean per app |
| Temporary files (`/private/var/folders`) | 11 GB | Some are in use; only old, closed items qualify |
| System logs and diagnostics | 2.8 GB | macOS manages most of this itself |
| App logs (`~/Library/Logs`) | 0.5 GB | Small, low risk |
| Downloads, Desktop, Documents, Movies | 1.9 GB | No file over 100 MB, so the size limit must be adjustable |
| Outlook mail | 1 GB | Local copy of the mailbox; Outlook must manage it |
| Apple Mail | Not readable | Needs Full Disk Access, so its size is unknown |
| Photos library | Not readable | Needs Photos permission, so its size is unknown |

Five different startup items point to a program that is no longer there (Adobe CCXProcess,
Logitech Options, two Zoom updaters, Tunnelblick). They make good real-world test cases.

These are sizes on disk, not promised savings. Files can share storage (see section 5).

## 2. Scope

| Area | What it does |
|---|---|
| Storage map | Zoomable treemap: area = size, colour = time since last change |
| Developer | Tool caches, project build output, SDKs, simulators, containers |
| System Data | Explains what macOS lumps under this label, and links each part to its cleaner |
| Email | Apple Mail and Outlook: saved attachments, mailbox sizes, guided cleanup |
| System | App and system caches, logs, crash reports, temporary files, Trash |
| Apps | Uninstall an app together with its stored data; find leftovers of apps already removed |
| Files | Large and old files, exact duplicates, old downloads and installers |
| Photos | Duplicates, similar shots, screenshots and large videos, in folders and the Photos library |
| Background items | Startup items whose app is gone |

Not in version 1: malware scanning, "RAM cleaning", automatic scheduled deletion,
editing the Photos library's files directly, or removing anything macOS protects.

## 3. Architecture

- **Shell:** Tauri 2. **Core:** Rust. **UI:** React, TypeScript, Vite, Tailwind.
- **Storage:** scan results stay in memory. History is a plain text file, one clean-up per line.
- **Treemap:** `d3-hierarchy` for layout, drawn as buttons so keyboard and VoiceOver work. Rust sends one level at a time,
  with small items grouped as "Other", so the UI never holds millions of files.

```text
src/                     React UI
src-tauri/               thin Tauri layer: commands, progress events, permissions
crates/
  core/                  Finding, Plan, risk levels, safety policy
  scanner/               parallel disk walk and size index
  cleaners/              one module per tool: cargo, npm, brew, docker, ...
  apps/                  installed apps, install source, leftovers, startup items
  system/                caches, logs, crash reports, temporary files, Trash
  mail/                  Apple Mail and Outlook sizes, saved attachments
  files/                 large/old, duplicates, downloads
  photos/                image matching, Photos library access
  executor/              the only crate allowed to change the disk
```

> **As built:** `core`, `cleaners` and `executor` became one crate, `crates/cleanup`. Its `findings` and
> `probe` modules only read, `policy` decides what may be touched, and `engine` is the only module that
> changes the disk. The sketch below was the starting point.

Each cleaner implements one interface, so adding a tool is a small, separate change:

```rust
trait Cleaner {
    fn detect(&self, env: &Env) -> Option<Tool>;             // path and version
    fn scan(&self, ctx: &ScanCtx) -> Result<Vec<Finding>>;   // read-only
    fn plan(&self, picked: &[Finding]) -> Result<Vec<Action>>;
}

enum Action {
    Run { program: PathBuf, args: Vec<OsString>, cwd: PathBuf }, // never a shell string
    Trash { path: PathBuf, identity: FileIdentity },
    Delete { path: PathBuf, identity: FileIdentity },
    ReplaceWithClone { keep: PathBuf, duplicate: PathBuf },
}
```

A `Finding` holds its size, evidence ("project unchanged for 7 months"), risk, how it will be
removed, and how to get it back.

## 4. Developer cleanup: the proper tool first

Rule: use the tool's own command when it has one. Delete directly only when none exists, and
say so in the UI. If the tool is missing, offer the direct route separately; never switch silently.

| Tool | Command | Notes |
|---|---|---|
| Cargo projects | `cargo clean --manifest-path … --profile dev` | `--dry-run` gives a preview. Release is a separate choice, and finished installers are kept. `target/<platform>` is emptied directly, because `cargo clean --release --target` empties the main folder instead |
| Cargo registry | None in installed stable help | Cargo manages old entries itself; show only in v1 |
| Rust toolchains | `rustup toolchain uninstall <name>` | Never the default or one pinned by a project |
| npm | `npm cache verify`, or `npm cache clean --force` | Old `npx` installs: `npm cache npx rm <key>` |
| pnpm | `pnpm store prune` | Removes only unreferenced packages |
| Yarn 1 | `yarn cache clean` | Run outside projects: a repo can redirect Yarn to its own script |
| Bun | `bun pm cache prune` / `rm` | |
| uv | `uv cache prune`, or `uv cache clean` | Prune is the default |
| pip / Poetry | `pip cache purge` / `poetry cache clear` | |
| Go | `go clean -cache`; `-modcache` separately | Module cache means downloading again |
| Homebrew | `brew cleanup`, `brew autoremove` | Both support `--dry-run` |
| Docker | `docker builder prune`, `docker image prune` | Volumes are never preselected |
| Simulators | `xcrun simctl delete unavailable` | Runtimes: list with `simctl runtime list`, then `simctl runtime delete <id>`. Never preselected; flag older ones |
| CocoaPods | `pod cache clean --all` | |
| Ollama | `ollama rm <model>` | Not on PATH here; also look inside the app |
| DerivedData, `node_modules`, `.next`, `.venv`, `__pycache__` | No general command | Direct removal, with the checks below |
| LM Studio, Hugging Face | Each model or dataset to Trash | Nothing preselected; skipped if in use |
| Gradle, Maven, OpenShift Local, Android SDK | View only in v1 | Confirm a safe route before enabling |

Command names for installed tools were checked against their local help; no cleanup was run.
Exact behaviour gets tested on throwaway fixtures before a cleaner is enabled.

**Checks for project folders**

- `target` must carry Cargo's own `CACHEDIR.TAG`; Maven uses the same folder name.
- `node_modules` and `.venv` need a manifest and lockfile, or they are flagged "may not be
  recreatable".
- "Unused" means no recent source edit or git activity. Default 60 days, adjustable.
- Skip anything a running process has open, checked again just before cleaning.

Your existing `clean-rust.sh` already does the Cargo marker and in-use checks and protects
installers. Port that behaviour and use it as the reference for tests.

**Finding the tools:** apps opened from Finder don't get the terminal's PATH. Check known
locations and version managers, then show the resolved path in Settings.

## 5. The other engines

**Scanner.** Walks in parallel and counts allocated size, not apparent size. Counts hard links
once, stays on one volume, doesn't follow symlinks, and never triggers iCloud downloads.
Folders it can't read are reported, not hidden. APFS copies can share storage, so results say
"up to X GB" and the final figure is the measured change in free space.

**System caches and logs.** Grouped by app, so you see "Arc, 3.7 GB" rather than a folder name.

| Item | Location | How it is handled |
|---|---|---|
| App caches | `~/Library/Caches`, caches inside `Containers` | Quit the app first, then clear. Folders owned by a developer tool go to its cleaner in section 4 and are counted once |
| Browser and editor caches | Known cache folders in `Application Support` | Named cache folders only; never profiles, cookies, history or extensions |
| Shared system caches | `/Library/Caches` | Administrator prompt; Apple's own entries are left alone |
| App logs and crash reports | `~/Library/Logs`, `/Library/Logs` | Older than 7 days by default; system-wide ones need the administrator prompt |
| macOS logs | `/private/var/log`, `/private/var/db/diagnostics`, `uuidtext` | Shown, not deleted: macOS rotates them. Clearing them (`log erase --all`) is an advanced option, never preselected |
| Temporary files | This user's `/private/var/folders` area | Only items over 3 days old that no process has open |
| Shared temporary files | `/private/tmp`, with Claude Code's folder split into sessions | Never preselected; blocked if anything inside changed in the last day |
| Trash | `~/.Trash` | Shows size; emptying is always a separate confirmation |
| Local Time Machine snapshots | `tmutil listlocalsnapshots` | Shown only; macOS frees them when space is needed. None exist here |

Never touched: `/System`, virtual memory and sleep files, and anything protected by macOS.

**System Data.** This is a macOS label for whatever fits no other category, not a folder that can
be emptied. ReclaimMac breaks it down:

| Part | Action |
|---|---|
| Caches, logs, temporary files | Clean here |
| Developer caches, simulators, Docker, Homebrew | Clean through section 4 |
| Stored data from apps, including removed ones | Clean through uninstaller or Leftovers |
| Old iPhone and iPad backups (`MobileSync/Backup`) | List by device and date; Personal, never preselected |
| Local Time Machine snapshots | Show, and explain that macOS frees them |
| Virtual memory, sleep image (2 GB here), system databases | Show only; a restart may shrink virtual memory |
| Anything unreadable or unexplained | Shown honestly as "Unaccounted" |

Apple doesn't publish how it calculates the figure, so our total won't match System Settings
exactly. Each item is counted once, even when it appears on two screens.

**Email.** Mail apps keep a private database, so editing its files can corrupt the mailbox.

| Item | Action |
|---|---|
| Apple Mail's saved copies of opened attachments (`Mail Downloads`) | Review, then Trash. An edited copy may be the only one, so never preselected |
| Apple Mail mailboxes | Read-only sizes by account, with the largest attachments |
| Junk and deleted mail, attachments inside messages | Step-by-step guide to Mail's own commands |
| Outlook cache | Its folder in `Caches` is cleaned like any app cache, with Outlook closed |
| Outlook mailbox data | Size only, with guidance; it can hold "On My Computer" mail that exists nowhere else |

Deleting a message or attachment through a mail app usually deletes it from the server and other
devices too, so the guide says so first. Message contents never leave the Mac.

**App uninstaller.** Removes the app *and* the data it stored, in one review:

1. Quit the app and its helpers.
2. Identify how it was installed (table below).
3. Find its stored data and startup items **before** removing the app, while its bundle ID,
   developer ID and shared-group names can still be read from it.
4. Show the app and all its data together, grouped and sized, with a tick beside each group.
5. Unload startup items, remove the app by the matching route, then move the ticked data to Trash.
6. Rescan and list anything left behind and why.

| Installed by | Removal |
|---|---|
| Homebrew cask | `brew uninstall --cask`; `--zap` is optional and previewed |
| App Store or dragged in | Move the app to Trash, then review leftovers |
| `.pkg` installer | Vendor uninstaller if present; otherwise use the receipt as evidence |

| Stored data | Where (inside `~/Library` unless noted) | Ticked |
|---|---|---|
| Caches, logs, saved window state, web data | `Caches`, `Logs`, `Saved Application State`, `HTTPStorages`, `WebKit` | Yes, on exact match |
| Settings | `Preferences` | Yes, on exact match |
| App data | `Application Support`, `Containers` | Yes on exact match, unless it holds documents, databases or mail |
| Startup items and helpers | `LaunchAgents`, `/Library/LaunchAgents`, `/Library/LaunchDaemons`, `/Library/PrivilegedHelperTools` | Yes, on exact match |
| Shared data | `Group Containers`, developer-wide folders such as `Adobe` or `Google` | No, if another installed app may use it |
| Your own files | Documents and projects made with the app | Never listed for removal |

"Exact match" means the app's full bundle ID. A developer ID or name match is low confidence and
never ticked. Saved passwords in Keychain and data in iCloud are mentioned, not removed.
"Reset app" uses the same list but keeps the app itself.

**Leftovers.** The same matching finds data from apps already removed. Without the app to confirm
ownership, evidence is weaker, so nothing is preselected.

**Background items.** Read `LaunchAgents` and `LaunchDaemons`, and flag entries whose program is
missing. Check for unmounted drives first. Removal unloads the item, then moves its file to
Trash. System-wide items need an administrator prompt. Modern login items registered inside
macOS are shown where readable, with a link to System Settings, as there is no supported way to
remove another app's entry individually.

**Large and old files.** Covers Downloads, Desktop, Documents, Movies and any folder you add.
Default: over 100 MB and unchanged for 6 months; both limits are adjustable. Old installers
(`.dmg`, `.pkg`, `.xip`) and large archives get their own groups. Last-opened dates are used
only as a hint because macOS doesn't record them reliably.

**Duplicates.** Group by size → hash the start and end → full BLAKE3 hash → byte comparison
before acting. One copy must always remain. Offer "replace with APFS clone", which keeps every
file in place while sharing the storage. Files that already share storage show no savings.

**Photos.** One review screen covers two sources:

| Source | Read | Removal |
|---|---|---|
| Image folders | Directly from disk | Trash |
| Photos library | Apple's PhotoKit, after you grant Photos access | PhotoKit only: macOS asks you to confirm, then items go to Recently Deleted for up to 30 days |

- **Groups:** exact duplicates, similar shots, screenshots, large videos.
- **Matching:** decode through macOS (for HEIC support), compare perceptual hashes, then show
  close matches side by side. Suggest the sharpest, highest-resolution copy to keep.
- **Nothing is preselected.** Edited photos, favourites and Live Photos are labelled.
- **iCloud Photos:** deleting removes the item from every synced device, so the review sheet warns
  about it. Originals that exist only in iCloud aren't downloaded for scanning.

## 6. Safety rules

1. Scanning never changes anything.
2. The UI sends finding IDs, never paths or commands. Rust builds the action itself.
3. Protected locations are blocked in the executor, whatever a cleaner asks for.
4. Just before acting, recheck that each item is the same file and hasn't changed.
5. Personal files go to Trash, and library photos to Recently Deleted. The UI states that space
   returns only after those are emptied.
6. Tool commands and rebuildable folders are permanent, and labelled that way at review.
7. Every action is recorded: what ran, its output, and space actually freed.

| Risk | Meaning | Preselected |
|---|---|---|
| Safe | Rebuilt or downloaded automatically | Yes |
| Review | Costs time to restore, or evidence is incomplete | No |
| Personal | Your files, photos, mail, models, volumes, backups, app data | Never, except an app's own data when you choose to uninstall it |

## 7. Interface

One window, a short sidebar, one main action per screen. System font, light and dark mode,
neutral surfaces and one accent colour. Colour carries meaning only in the storage map.

```text
┌──────────────┬──────────────────────────────────────────────┐
│ Overview     │  39 GB free of 926 GB                        │
│ Storage map  │  ███████████████████████████████████████░░   │
│              │                                              │
│ Developer    │  Developer            up to … GB   Review ›  │
│ System       │  System caches & logs up to … GB   Review ›  │
│ Apps         │  Apps & leftovers     up to … GB   Review ›  │
│ Files        │  Files                up to … GB   Review ›  │
│ Photos       │  Photos               up to … GB   Review ›  │
│              │  Background items     5 orphaned   Review ›  │
│ Settings     │                                              │
│              │                          [ Scan again ]      │
└──────────────┴──────────────────────────────────────────────┘
```

- **Lists:** name, reason, size, checkbox. Expand for the path and exact command.
- **Review sheet:** what goes, how, what is permanent, and expected space.
- **Result:** space actually freed, plus anything skipped and why.
- **Storage map:** click to zoom, breadcrumb to go back, reveal in Finder. A sortable list view
  provides the same data for keyboard and VoiceOver users.
- Background items live under Apps. System Data and Email live under System. This keeps the
  sidebar short.

## 8. Permissions and distribution

- Full Disk Access is needed for complete results. The app works without it and shows what it
  couldn't read.
- Photos access is requested only when you open Photos. Administrator access is requested only for
  system-wide items, at the moment of cleaning.
- Distribute outside the Mac App Store: its sandbox prevents running tools like `cargo` and
  `brew`.
- This Mac has only an *Apple Development* certificate. That is enough for building locally.
  Public downloads need a *Developer ID* certificate (paid Apple Developer Program) and
  notarization.

## 9. Build order

Each phase ends with something usable.

**Progress (27 Dec 2026):** phases 1 to 7 built. Phase 8: permission guidance, entitlements and the release
script are ready. Signing, notarization and testing on a second Mac need a Developer ID certificate, and
automatic updates need a release host and signing key. Still to test by hand: the Photos library, whole-disk
scans and removing startup items in `/Library`.

| Phase | Deliver | Done when |
|---|---|---|
| 1. Foundation | App shell, scanner, Overview, Storage map | Totals agree with `du` on fixtures; UI stays responsive on a full home scan |
| 2. Safe cleanup | Safety policy, executor, review sheet, history; Cargo, npm, pnpm, `node_modules`, `.next` | Changed, in-use and protected items are refused in tests |
| 3. More dev tools | Homebrew, Python, Go, Yarn, Bun, Xcode, Simulators, Docker, Ollama | Each passes with the tool present, missing and failing |
| 4. System and email | System Data breakdown, app caches, logs, crash reports, temporary files, Trash, mail attachments | Open apps are skipped; browser profiles and mailboxes stay intact; nothing is counted twice |
| 5. Files | Large and old, downloads, duplicates | The last copy can't be removed |
| 6. Photos | Image folders first, then the Photos library | HEIC works; library deletions go only through PhotoKit |
| 7. Apps | Uninstall with stored data, reset, leftovers, background items | A test app leaves nothing behind; shared data survives; the five orphans here are found; installed apps' data isn't flagged |
| 8. Release | Onboarding, accessibility, signing, notarization, updates | Clean install works on a second Mac |

Phase 2 comes before the other cleaners because it targets the largest group found here
(about 185 GB scanned, not all of it reclaimable) and proves the safety model early.

**Testing.** Destructive tests run only in temporary folders, or on a disposable APFS disk image
for clones and hard links. Tool commands are tested with fake binaries first, then real tools
pointed at temporary caches. Tests never touch the real home folder.

## 10. Defaults chosen

- Apple silicon and Intel, macOS 14 or later.
- No account, no telemetry; file names never leave the Mac.
- Open source under MIT, matching the goal of making it available to anyone.
