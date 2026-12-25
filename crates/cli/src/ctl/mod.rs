//! `saarthi ctl`: a command-line client of the hub's control service, for trying intervention
//! before the phone app exists and for scripts. A node is named by its name or its hub id.

mod args;
mod config;
mod print;
mod run;
#[cfg(test)]
mod tests;

pub use args::Ctl;
pub use config::{Config, config_path};
pub use print::{amount, span};
pub use run::run;
/// The hub's control service as this client: the crate apps use too (phase item 14).
pub(crate) use saarthi_client::Client;
