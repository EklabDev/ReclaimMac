//! Read-only: lists what the on-demand searches find. `search apps|temp|shared|duplicates|photos`
//! The two file searches stop after a minute.

use cleanup::{Env, Group};
use scanner::Progress;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

fn show(g: &Group) {
    println!("{} | {} items | {:.2} GB", g.name, g.items.len(), g.size as f64 / 1e9);
    for i in g.items.iter().take(8) {
        println!("  {:>9.1} MB  on={} {}  {}", i.size as f64 / 1e6, i.on, i.path, i.blocked.as_ref().or(i.note.as_ref()).map_or("", |s| s));
    }
}

fn main() {
    let env = Env::new(std::path::Path::new(&std::env::var("HOME").unwrap()));
    let what = std::env::args().nth(1).unwrap_or_default();
    let t = Instant::now();
    let p = Progress::default();
    std::thread::scope(|s| {
        if matches!(what.as_str(), "duplicates" | "photos") {
            let p = &p;
            s.spawn(move || {
                while !p.cancel.load(Relaxed) && t.elapsed() < Duration::from_secs(60) {
                    std::thread::sleep(Duration::from_millis(100));
                }
                p.cancel.store(true, Relaxed);
            });
        }
        let groups = match what.as_str() {
            "apps" => {
                let apps = cleanup::list_apps(&env);
                println!("{} apps, {:?}", apps.len(), t.elapsed());
                for a in apps.iter().take(5) {
                    println!("{} {} {}", a.name, a.id, a.from);
                    cleanup::inspect(&env, std::path::Path::new(&a.path)).map(|g| show(&g)).unwrap_or_else(|e| println!("  {e}"));
                }
                Some([cleanup::leftovers(&env), cleanup::startup_items(&env)].into_iter().flatten().collect())
            }
            "temp" => Some(cleanup::temporary(&env).into_iter().collect()),
            "shared" => Some(cleanup::shared_temporary(&env).into_iter().collect()),
            "duplicates" => cleanup::duplicates(&env, &p).map(|g| vec![g]),
            "photos" => cleanup::photos(&env, &p),
            _ => panic!("apps, temp, duplicates or photos"),
        };
        match groups {
            Some(g) => g.iter().for_each(show),
            None => println!("stopped after a minute"),
        }
        println!("{} files, {:.1} GB read, {:?}", p.files.load(Relaxed), p.bytes.load(Relaxed) as f64 / 1e9, t.elapsed());
        p.cancel.store(true, Relaxed);
    });
}
