//! The saarthi wire format: protobuf definitions under `proto/`, and under `src/generated/` the
//! Rust prost and tonic make of them, committed so that a build needs no `protoc`.
//! `tests/generated.rs` holds the two together and writes the Rust again after a change.

/// For a caller that keeps a message as bytes, as the hub keeps a session's background shells.
pub use prost;

pub mod event {
    pub mod v1 {
        include!("generated/saarthi.event.v1.rs");
    }
}

pub mod node {
    // The session record rides in a oneof of these as it is, as prost generates it.
    #[allow(clippy::large_enum_variant)]
    pub mod v1 {
        include!("generated/saarthi.node.v1.rs");
    }
}

pub mod control {
    // The session record rides in a oneof of these as it is, as prost generates it.
    #[allow(clippy::large_enum_variant)]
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
