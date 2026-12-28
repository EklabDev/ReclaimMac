//! Turns a scan into things that can be reclaimed, and reclaims the ones the user picked.
//!
//! `findings` and `probe` only read. `engine` is the only module that changes the disk, and
//! it asks `policy` about every path immediately before touching it.

mod apps;
mod duplicates;
mod engine;
mod findings;
mod image;
pub mod history;
pub mod library;
mod photos;
mod policy;
mod probe;
mod system;
mod tools;
mod walk;

pub use apps::{inspect, leftovers, list as list_apps, startup_items, App};
pub use duplicates::duplicates;
pub use engine::{execute, prepare, Plan, Report, Status, Step, StepResult};
pub use findings::{findings, Act, Area, Group, Item, Risk};
pub use image::thumbnail;
pub use photos::photos;
pub use policy::{Bin, Kind};
pub use probe::probe;
pub use system::{shared_temporary, full_disk_access, system_data, temporary, Part};
pub use tools::Env;
