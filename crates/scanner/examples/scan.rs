//! cargo run --release -p scanner --example scan [folder]
use std::path::PathBuf;
fn main() {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let root = std::env::args_os().nth(1).map_or(home.clone(), PathBuf::from);
    let p = scanner::Progress::default();
    let t = std::time::Instant::now();
    let s = scanner::scan(&root, &p).unwrap();
    println!("{:.1} GB, {} files, {} unreadable, {:.1?}", s.tree.size as f64 / 1e9, s.tree.files, s.denied, t.elapsed());
    for g in scanner::findings(&s, &home) {
        println!("{:>7.1} GB  {:?}/{} ({})", g.size as f64 / 1e9, g.area, g.name, g.items.len());
    }
}
