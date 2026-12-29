//! The node side of saarthi: everything `saarthi-node serve` runs, as a library. An app
//! builds and runs a node of its own with [`node::Node`] (ADR-0080); the hub's end-to-end
//! tests drive a real node from its parts. Its heavy parts are cargo features an app leaves
//! out (ADR-0094).

#[cfg(feature = "daemon")]
mod alone;
mod asked;
pub mod awake;
pub mod begun;
#[cfg(feature = "daemon")]
mod beside;
mod caller;
pub mod claude_api;
mod commands;
pub mod containment;
pub mod control;
pub mod dialog;
pub mod disk;
pub mod egress;
pub mod exec;
#[cfg(test)]
#[path = "../tests/common/fate.rs"]
mod fate;
pub mod fork;
mod found;
pub mod health;
pub mod heard;
pub mod hooks;
pub mod hub_client;
pub mod identity;
pub mod ids;
pub mod link;
mod local;
#[cfg(feature = "daemon")]
mod machine;
pub mod node;
pub mod outbox;
pub mod own_socket;
pub mod pending;
#[cfg(test)]
#[path = "../tests/common/program.rs"]
mod program;
pub mod questions;
pub mod queue;
pub mod refusal;
pub mod registry;
mod repository;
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
mod tracked;
pub mod transcript;
mod trust;
pub mod tunnel;
mod unacked;
pub mod unanswered;
pub mod uploads;
#[cfg(feature = "daemon")]
pub mod usage;
pub mod wrapper;
