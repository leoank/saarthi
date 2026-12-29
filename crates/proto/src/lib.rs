//! The saarthi wire format: protobuf definitions under `proto/`, and under `src/generated/` the
//! Rust prost and tonic make of them, committed so that a build needs no `protoc`.
//! `tests/generated.rs` holds the two together and writes the Rust again after a change.

/// For a caller that keeps a message as bytes, as the hub keeps a session's background shells.
pub use prost;

pub mod asked;
pub mod commands;
pub mod failure;
pub mod ids;
pub mod prices;
pub mod relayed;
pub mod release;
pub mod repository;
pub mod written;

/// The most bytes a message between a node, the hub and a client holds, where a line of a session's is one: a
/// picture or a document is in its line whole. A node leaves out what is larger, or its link would break at
/// it again and again.
pub const MESSAGE_MOST: usize = 64 << 20;

#[allow(clippy::all)] // generated
pub mod event {
    pub mod v1 {
        include!("generated/saarthi.event.v1.rs");
    }
    /// What a session does, in no harness's words (ADR-0101).
    pub mod v2 {
        include!("generated/saarthi.event.v2.rs");
    }
}

#[allow(clippy::all)] // generated
pub mod node {
    pub mod v2 {
        include!("generated/saarthi.node.v2.rs");
    }
}

#[allow(clippy::all)] // generated
pub mod control {
    pub mod v1 {
        include!("generated/saarthi.control.v1.rs");
    }
    /// What takes v1's place (ADR-0103).
    pub mod v2 {
        /// Goes up by one with what is added to the package. 2: `OpenRequest.tool_name`. 3: `Quotas`, `Failure.spent`,
        /// `Session.waits`, `at_quota` of a turn's end and an agent, `Profile.audit`, `OpenRequest.call`, and invites:
        /// `Hub.Invited`, `Hub.Redeem`, `Admin.Invites`, `Admin.Withdraw`; `Nodes.LookAtFolder`, `Nodes.TrustFolder`,
        /// `Session.unfollowed`. 4: `Sessions.Count`, `Filter.remote` of a list,
        /// `Account.harnesses`, `Harness.account`, `SetNodeRequest.harness` and `Session.unanswered`. 5: `Sessions.Commands`.
        pub const REVISION: u32 = 5;

        include!("generated/saarthi.control.v2.rs");
    }
}

/// Between the node and the shell holder on its machine (ADR-0078).
#[allow(clippy::all)] // generated
pub mod shells {
    pub mod v1 {
        include!("generated/saarthi.shells.v1.rs");
    }
}
