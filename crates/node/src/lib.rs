//! The node side of saarthi: everything `saarthi-node serve` runs, as a library. An app
//! builds and runs a node of its own with [`node::Node`] (ADR-0080); the hub's end-to-end
//! tests drive a real node from its parts. Its heavy parts are cargo features an app leaves
//! out (ADR-0094).

mod asked;
pub mod awake;
pub mod claude_api;
mod commands;
pub mod exec;
pub mod fork;
// A profile's sandbox runs only on macOS, with the feature.
#[cfg_attr(not(all(target_os = "macos", feature = "sandbox")), allow(dead_code))]
pub mod containment;
pub mod control;
pub mod dialog;
pub mod disk;
pub mod health;
pub mod hooks;
pub mod hub_client;
pub mod ids;
pub mod link;
pub mod node;
pub mod outbox;
pub mod pending;
pub mod questions;
pub mod queue;
pub mod refusal;
pub mod registry;
pub mod restore;
#[cfg(feature = "daemon")]
pub mod run;
pub mod services;
pub mod sessions;
pub mod shells;
pub mod sink;
pub mod sockets;
pub mod spawner;
pub mod tasks;
pub mod terminal;
pub mod transcript;
pub mod tunnel;
mod unacked;
pub mod uploads;
#[cfg(feature = "daemon")]
pub mod usage;
pub mod wrapper;
