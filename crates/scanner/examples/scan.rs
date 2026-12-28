//! cargo run --release -p scanner --example scan [folder]
use std::path::PathBuf;
fn main() {
    let root = std::env::args_os().nth(1).or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap();
    let t = std::time::Instant::now();
    let s = scanner::scan(&root, &scanner::Progress::default()).unwrap();
    println!("{:.1} GB, {} files, {} unreadable, {:.1?}", s.tree.size as f64 / 1e9, s.tree.files, s.denied, t.elapsed());
}
