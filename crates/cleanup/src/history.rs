//! One JSON report per line, oldest first.

use crate::Report;
use std::fs;
use std::io::Write;
use std::path::Path;

pub fn append(file: &Path, report: &Report) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = fs::OpenOptions::new().create(true).append(true).open(file)?;
    writeln!(f, "{}", serde_json::to_string(report)?)
}

/// Newest first. A damaged line is skipped rather than hiding the rest.
pub fn read(file: &Path) -> Vec<Report> {
    let text = fs::read_to_string(file).unwrap_or_default();
    text.lines().rev().filter_map(|l| serde_json::from_str(l).ok()).take(200).collect()
}
