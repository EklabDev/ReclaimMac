//! Turns a scan into things that can be reclaimed, and reclaims the ones the user picked.
//!
//! `findings` and `probe` only read. `engine` is the only module that changes the disk, and
//! it asks `policy` about every path immediately before touching it.

mod engine;
mod findings;
pub mod history;
mod policy;
mod probe;
mod tools;

pub use engine::{execute, prepare, Plan, Report, Status, Step, StepResult};
pub use findings::{findings, Act, Area, Group, Item, Risk};
pub use policy::Kind;
pub use probe::probe;
pub use tools::Env;
