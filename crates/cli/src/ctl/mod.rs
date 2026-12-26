//! `saarthi ctl`: a command-line client of the hub's control service, for trying intervention
//! before the phone app exists and for scripts. A node is named by its name or its hub id.

mod args;
mod config;
mod print;
mod run;
#[cfg(test)]
mod tests;

pub use args::{Ctl, label, since_ms};
pub use config::{Config, config_path};
pub use print::quota_line;
pub use run::run;
