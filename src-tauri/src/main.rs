#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use scanner::{Group, Progress, Scan, View, Volume};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{atomic::Ordering::Relaxed, Arc, Mutex};
use std::time::Duration;
use tauri::{ipc::Channel, Manager, State};

/// Writable half of the startup disk. "/" itself is the sealed system volume.
const DATA: &str = "/System/Volumes/Data";

#[derive(Default)]
struct AppState {
    scan: Mutex<Option<Arc<Scan>>>,
    running: Mutex<Option<Arc<Progress>>>,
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
    let (root, home) = match scope {
        Scope::Home => (home.clone(), home),
        Scope::Disk => (DATA.into(), Path::new(DATA).join(home.strip_prefix("/").unwrap_or(&home))),
    };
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
                let groups = scanner::findings(&scan, &home);
                (scan, groups)
            })
        })
    })
    .await;
    *state.running.lock().unwrap() = None;

    let (scan, groups) = result.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let summary = Summary { size: scan.tree.size, files: scan.tree.files, denied: scan.denied, finished_at: scan.finished_at, groups };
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

fn main() {
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![volume, start_scan, cancel_scan, storage_view, reveal])
        .run(tauri::generate_context!())
        .expect("could not start ReclaimMac");
}
