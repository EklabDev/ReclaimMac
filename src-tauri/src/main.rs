#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use cleanup::library::Access;
use cleanup::{Act, App, Env, Group, Part, Plan, Report};
use scanner::{Progress, Scan, View, Volume};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{ipc::Channel, Manager, State};

/// Writable half of the startup disk. "/" itself is the sealed system volume.
const DATA: &str = "/System/Volumes/Data";

#[derive(Default)]
struct AppState {
    scan: Mutex<Option<Arc<Scan>>>,
    running: Mutex<Option<Arc<Progress>>>,
    groups: Mutex<Vec<Group>>,
    /// What the user is looking at in the review sheet. Only this can be carried out.
    plan: Mutex<Option<Plan>>,
    /// Set while cleaning; true asks it to stop after the current step.
    cleaning: Mutex<Option<Arc<AtomicBool>>>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Scope {
    Home,
    Disk,
}

#[derive(Serialize, Clone)]
struct Tick {
    files: u64,
    bytes: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Summary {
    size: u64,
    files: u64,
    denied: u64,
    finished_at: i64,
    groups: Vec<Group>,
    system_data: Vec<Part>,
}

fn home(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path().home_dir().map_err(|e| e.to_string())
}

fn current(state: &State<AppState>) -> Result<Arc<Scan>, String> {
    state.scan.lock().unwrap().clone().ok_or_else(|| "Scan first".into())
}

#[tauri::command]
fn volume() -> Result<Volume, String> {
    scanner::volume(Path::new(DATA)).map_err(|e| e.to_string())
}

#[tauri::command]
async fn start_scan(app: tauri::AppHandle, state: State<'_, AppState>, scope: Scope, on_tick: Channel<Tick>) -> Result<Summary, String> {
    let home = home(&app)?;
    let (root, home_in_scan) = match scope {
        Scope::Home => (home.clone(), home.clone()),
        Scope::Disk => (DATA.into(), Path::new(DATA).join(home.strip_prefix("/").unwrap_or(&home))),
    };
    if state.cleaning.lock().unwrap().is_some() {
        return Err("Wait for cleaning to finish".into());
    }
    let progress = Arc::new(Progress::default());
    {
        let mut running = state.running.lock().unwrap();
        if running.is_some() {
            return Err("A scan is already running".into());
        }
        *running = Some(progress.clone());
    }

    let worker = progress.clone();
    let ticker = progress.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        std::thread::scope(|s| {
            let (done, wait) = std::sync::mpsc::channel::<()>();
            s.spawn(move || {
                while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = wait.recv_timeout(Duration::from_millis(120)) {
                    let _ = on_tick.send(Tick { files: ticker.files.load(Relaxed), bytes: ticker.bytes.load(Relaxed) });
                }
            });
            let scan = scanner::scan(&root, &worker);
            drop(done);
            scan.map(|scan| {
                let env = Env::new(&home);
                let mut groups = cleanup::findings(&scan, &home_in_scan, &home);
                let temp = cleanup::temporary(&env);
                let shared = cleanup::shared_temporary(&env);
                let parts = scanner::volume(Path::new(DATA)).map(|v| {
                    cleanup::system_data(&scan, &groups, temp.as_ref().map_or(0, |t| t.size), shared.as_ref().map_or(0, |t| t.size), &home_in_scan, &home, v)
                });
                groups.extend(temp);
                groups.extend(shared);
                cleanup::probe(&mut groups, &env);
                (scan, groups, parts.unwrap_or_default())
            })
        })
    })
    .await;
    *state.running.lock().unwrap() = None;

    let (scan, groups, system_data) = result.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let summary = Summary { size: scan.tree.size, files: scan.tree.files, denied: scan.denied, finished_at: scan.finished_at, groups: groups.clone(), system_data };
    put(&state, groups, |g| SCANNED.contains(&g.area));
    *state.plan.lock().unwrap() = None;
    *state.scan.lock().unwrap() = Some(Arc::new(scan));
    Ok(summary)
}

#[tauri::command]
fn cancel_scan(state: State<AppState>) {
    if let Some(p) = &*state.running.lock().unwrap() {
        p.cancel.store(true, Relaxed);
    }
}

#[tauri::command]
fn storage_view(state: State<AppState>, id: Vec<usize>) -> Result<View, String> {
    current(&state)?.view(&id, 2, 24).ok_or_else(|| "That item is no longer in the scan".into())
}

/// Takes an item id, never a path, so the UI cannot point it anywhere else.
#[tauri::command]
fn reveal(state: State<AppState>, id: Vec<usize>) -> Result<(), String> {
    let path = current(&state)?.path(&id).ok_or("That item is no longer in the scan")?;
    let ok = std::process::Command::new("/usr/bin/open").arg("-R").arg(path).status().map_err(|e| e.to_string())?;
    ok.success().then_some(()).ok_or_else(|| "Finder couldn't show this item".into())
}

#[tauri::command]
fn prepare_clean(app: tauri::AppHandle, state: State<AppState>, keys: Vec<String>, share: bool) -> Result<tauri::ipc::Response, String> {
    let plan = cleanup::prepare(&state.groups.lock().unwrap(), &keys, share, &Env::new(&home(&app)?))?;
    let json = serde_json::to_string(&plan).map_err(|e| e.to_string())?;
    *state.plan.lock().unwrap() = Some(plan);
    Ok(tauri::ipc::Response::new(json))
}

/// Carries out the plan last returned by `prepare_clean`, once.
#[tauri::command]
async fn run_clean(app: tauri::AppHandle, state: State<'_, AppState>, on_step: Channel<usize>) -> Result<Report, String> {
    let env = Env::new(&home(&app)?);
    let log = history_file(&app)?;
    if state.running.lock().unwrap().is_some() {
        return Err("Wait for the scan to finish".into());
    }
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut cleaning = state.cleaning.lock().unwrap();
        if cleaning.is_some() {
            return Err("Already cleaning".into());
        }
        *cleaning = Some(stop.clone());
    }
    let plan = state.plan.lock().unwrap().take();
    let result = match plan {
        None => Err("Review what you picked first".to_string()),
        Some(plan) => tauri::async_runtime::spawn_blocking(move || {
            let report = cleanup::execute(plan, &env, &stop, |n, _| {
                let _ = on_step.send(n);
            });
            if let Err(e) = cleanup::history::append(&log, &report) {
                eprintln!("history not saved: {e}");
            }
            report
        })
        .await
        .map_err(|e| e.to_string()),
    };
    *state.cleaning.lock().unwrap() = None;
    let report = result?;
    let done: std::collections::HashSet<_> = report.results.iter().filter(|r| r.status == cleanup::Status::Done).map(|r| r.key.as_str()).collect();
    for g in state.groups.lock().unwrap().iter_mut() {
        g.items.retain(|i| !done.contains(i.key.as_str()));
    }
    Ok(report)
}

#[tauri::command]
fn stop_clean(state: State<AppState>) {
    if let Some(s) = &*state.cleaning.lock().unwrap() {
        s.store(true, Relaxed);
    }
}

/// Areas filled in by a scan. The others are looked up on their own screens.
const SCANNED: [cleanup::Area; 3] = [cleanup::Area::Developer, cleanup::Area::System, cleanup::Area::Files];

/// Replaces the groups that `old` matches. Anything under review is no longer valid.
fn put(state: &State<AppState>, new: Vec<Group>, old: impl Fn(&Group) -> bool) {
    let mut groups = state.groups.lock().unwrap();
    groups.retain(|g| !old(g));
    groups.extend(new);
    *state.plan.lock().unwrap() = None;
}

/// Runs a long search on another thread, with progress and cancelling, one at a time.
async fn search<T: Send + 'static>(state: &State<'_, AppState>, on_tick: Channel<Tick>, work: impl FnOnce(&Progress) -> T + Send + 'static) -> Result<T, String> {
    let progress = Arc::new(Progress::default());
    {
        let mut running = state.running.lock().unwrap();
        if running.is_some() || state.cleaning.lock().unwrap().is_some() {
            return Err("Something else is still running".into());
        }
        *running = Some(progress.clone());
    }
    let result = tauri::async_runtime::spawn_blocking(move || {
        std::thread::scope(|s| {
            let (done, wait) = std::sync::mpsc::channel::<()>();
            let p = &progress;
            s.spawn(move || {
                while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = wait.recv_timeout(Duration::from_millis(150)) {
                    let _ = on_tick.send(Tick { files: p.files.load(Relaxed), bytes: p.bytes.load(Relaxed) });
                }
            });
            let r = work(p);
            drop(done);
            r
        })
    })
    .await;
    *state.running.lock().unwrap() = None;
    result.map_err(|e| e.to_string())
}

#[tauri::command]
async fn find_duplicates(app: tauri::AppHandle, state: State<'_, AppState>, on_tick: Channel<Tick>) -> Result<Vec<Group>, String> {
    let env = Env::new(&home(&app)?);
    let g = search(&state, on_tick, move |p| cleanup::duplicates(&env, p)).await?.ok_or("cancelled")?;
    put(&state, vec![g.clone()], |g| g.key == "duplicates");
    Ok(vec![g])
}

/// Photo groups from the library have keys starting with "lib".
#[tauri::command]
async fn find_photos(app: tauri::AppHandle, state: State<'_, AppState>, library: bool, on_tick: Channel<Tick>) -> Result<Vec<Group>, String> {
    let env = Env::new(&home(&app)?);
    let found = search(&state, on_tick, move |p| {
        if !library {
            return Ok(cleanup::photos(&env, p));
        }
        match if cleanup::library::access() == Access::Ask { cleanup::library::ask() } else { cleanup::library::access() } {
            Access::Granted => Ok(cleanup::library::library(p)),
            _ => Err("Allow ReclaimMac under Photos in System Settings, then try again".to_string()),
        }
    })
    .await??;
    let groups = found.ok_or("cancelled")?;
    put(&state, groups.clone(), |g| g.area == cleanup::Area::Photos && g.key.starts_with("lib") == library);
    Ok(groups)
}

/// A small JPEG of an item already found, chosen by key.
#[tauri::command]
async fn thumbnail(state: State<'_, AppState>, key: String) -> Result<tauri::ipc::Response, String> {
    let (act, path) = state.groups.lock().unwrap().iter().filter(|g| g.area == cleanup::Area::Photos).flat_map(|g| &g.items)
        .find(|i| i.key == key).map(|i| (i.act.clone(), i.path.clone())).ok_or("Not found")?;
    tauri::async_runtime::spawn_blocking(move || match act {
        Act::Photo(id) => cleanup::library::thumbnail(&id, 480),
        _ => cleanup::thumbnail(Path::new(&path), 480),
    })
    .await
    .map_err(|e| e.to_string())?
    .map(tauri::ipc::Response::new)
    .ok_or_else(|| "No preview".into())
}

#[tauri::command]
async fn list_apps(app: tauri::AppHandle) -> Result<Vec<App>, String> {
    let env = Env::new(&home(&app)?);
    tauri::async_runtime::spawn_blocking(move || cleanup::list_apps(&env)).await.map_err(|e| e.to_string())
}

/// Separate from the list of apps, because macOS may stop this one to ask for permission.
#[tauri::command]
async fn find_leftovers(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<Vec<Group>, String> {
    let env = Env::new(&home(&app)?);
    let groups = tauri::async_runtime::spawn_blocking(move || {
        [cleanup::leftovers(&env), cleanup::startup_items(&env)].into_iter().flatten().collect::<Vec<Group>>()
    })
    .await
    .map_err(|e| e.to_string())?;
    put(&state, groups.clone(), |g| matches!(g.key, "leftovers" | "startup"));
    Ok(groups)
}

/// The engine only accepts apps inside an Applications folder.
#[tauri::command]
async fn inspect_app(app: tauri::AppHandle, state: State<'_, AppState>, path: String) -> Result<Group, String> {
    let env = Env::new(&home(&app)?);
    let g = tauri::async_runtime::spawn_blocking(move || cleanup::inspect(&env, Path::new(&path))).await.map_err(|e| e.to_string())??;
    put(&state, vec![g.clone()], |g| g.key == "app");
    Ok(g)
}

/// Shows an item in Finder, chosen by key.
#[tauri::command]
fn reveal_item(state: State<AppState>, key: String) -> Result<(), String> {
    let path = state.groups.lock().unwrap().iter().flat_map(|g| &g.items).find(|i| i.key == key).map(|i| i.path.clone()).filter(|p| p.starts_with('/')).ok_or("Not found")?;
    std::process::Command::new("/usr/bin/open").arg("-R").arg(path).status().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn full_disk_access(app: tauri::AppHandle) -> Result<bool, String> {
    Ok(cleanup::full_disk_access(&home(&app)?))
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Pane {
    Disk,
    Photos,
}

#[tauri::command]
fn open_settings(pane: Pane) -> Result<(), String> {
    let name = match pane { Pane::Disk => "Privacy_AllFiles", Pane::Photos => "Privacy_Photos" };
    std::process::Command::new("/usr/bin/open").arg(format!("x-apple.systempreferences:com.apple.preference.security?{name}")).status().map_err(|e| e.to_string())?;
    Ok(())
}

fn history_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("history.jsonl"))
}

#[tauri::command]
fn history(app: tauri::AppHandle) -> Result<Vec<Report>, String> {
    Ok(cleanup::history::read(&history_file(&app)?))
}

fn main() {
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            volume, start_scan, cancel_scan, storage_view, reveal, prepare_clean, run_clean, stop_clean, history, find_duplicates, find_photos, thumbnail,
            list_apps, find_leftovers, inspect_app, reveal_item, full_disk_access, open_settings
        ])
        .run(tauri::generate_context!())
        .expect("could not start ReclaimMac");
}
