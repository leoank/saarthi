//! The saarthi wire format: protobuf definitions under `proto/`, and under `src/generated/` the
//! Rust prost and tonic make of them, committed so that a build needs no `protoc`.
//! `tests/generated.rs` holds the two together and writes the Rust again after a change.

// Nothing here is written by hand.
#![allow(clippy::all)]

/// For a caller that keeps a message as bytes, as the hub keeps a session's background shells.
pub use prost;

/// The most bytes a message between a node, the hub and a client holds, where a line of a session's is one: a
/// picture or a document is in its line whole, and tonic's own 4 MB broke the link at it again and again.
pub const MESSAGE_MOST: usize = 64 << 20;

pub mod event {
    pub mod v1 {
        include!("generated/saarthi.event.v1.rs");
    }
}

pub mod node {
    pub mod v1 {
        include!("generated/saarthi.node.v1.rs");
    }
}

pub mod control {
    pub mod v1 {
        include!("generated/saarthi.control.v1.rs");
    }
}

/// Between the node and the shell holder on its machine (ADR-0078).
pub mod shells {
    pub mod v1 {
        include!("generated/saarthi.shells.v1.rs");
    }
}
