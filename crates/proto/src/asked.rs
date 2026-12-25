//! One id for what a client asks for by an id of its own, the same at the hub and at a machine's node (ADR-0103, 3).

use sha2::{Digest, Sha256};

/// The id of the command by which it is done. `caller` is whom the hub has it launched by, `client:<name>`, at a
/// machine's own socket too, where it is the name of the machine's client. `call` is its kind, as `Start`: a client
/// may use one id for a start and for a prompt.
pub fn command_id(caller: &str, call: &str, request_id: &str) -> String {
    let of = Sha256::digest(format!("{caller}\n{call}\n{request_id}"));
    of[..16].iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_same_id_is_another_for_another_caller_or_call_and_the_same_for_good() {
        let id = super::command_id;
        let one = id("client:ghost001", "Start", "r1");
        // A node and a hub of two versions meet over it: it does not change.
        assert_eq!(one, "d53639e7722878c1d3a3b30ae7da4ec6");
        for other in [
            id("client:phone", "Start", "r1"),
            id("client:ghost001", "Send", "r1"),
            id("client:ghost001", "Start", "r2"),
        ] {
            assert_ne!(one, other);
        }
    }
}
