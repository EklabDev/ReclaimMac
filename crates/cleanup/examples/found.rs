//! Lists what could be reclaimed. Changes nothing.
//! cargo run --release -p cleanup --example found
use std::path::PathBuf;
fn main() {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let scan = scanner::scan(&home, &scanner::Progress::default()).unwrap();
    let mut groups = cleanup::findings(&scan, &home, &home);
    let t = std::time::Instant::now();
    cleanup::probe(&mut groups, &cleanup::Env::new(&home));
    println!("probes took {:.1?}", t.elapsed());
    for g in groups {
        println!("\n{:.1} GB  {} [{:?}] {}", g.size as f64 / 1e9, g.name, g.risk, g.method);
        for i in g.items.iter().take(9) {
            println!("   {:>6.1} GB  {}  {}d  {}{}", i.size as f64 / 1e9, i.label.as_ref().unwrap_or(&i.path), i.age_days.unwrap_or(0),
                i.note.as_deref().unwrap_or(""), i.blocked.as_ref().map(|b| format!("  BLOCKED: {b}")).unwrap_or_default());
        }
    }
}
