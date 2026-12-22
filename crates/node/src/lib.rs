//! The node side of saarthi: everything `saarthi-node serve` runs, as a library. An app
//! builds and runs a node of its own with [`node::Node`] (ADR-0080); the hub's end-to-end
//! tests drive a real node from its parts. Its heavy parts are cargo features an app leaves
//! out (ADR-0094).

pub mod awake;
#[cfg(feature = "changes")]
pub mod changes;
pub mod exec;
pub mod fork;
pub mod claude_api;
// A profile's sandbox runs only on macOS, with the feature.
#[cfg_attr(not(all(target_os = "macos", feature = "sandbox")), allow(dead_code))]
pub mod containment;
pub mod defaults;
pub mod dialog;
pub mod health;
pub mod hooks;
pub mod link;
pub mod node;
pub mod outbox;
pub mod pending;
pub mod prompt;
pub mod questions;
pub mod queue;
pub mod registry;
#[cfg(feature = "daemon")]
pub mod run;
pub mod services;
pub mod shells;
pub mod sessions;
pub mod sink;
pub mod spawner;
pub mod tasks;
pub mod terminal;
pub mod transcript;
#[cfg(feature = "daemon")]
pub mod usage;
pub mod uploads;
pub mod wrapper;
