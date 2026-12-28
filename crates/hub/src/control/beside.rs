//! What a start is given beside its person's settings (ADR-0103, 6): `Bounds`, kept with the session and given to
//! its node again at every start, and `Extras`, of which the hub keeps the names alone. Each part is a right of its
//! own.

use std::collections::HashMap;

use saarthi_proto::control::v2::{Bounds, Extras};
use saarthi_proto::event::v1::Session;
use serde_json::json;
use tonic::Status;

use crate::authz::{Res, spawn_context};
use crate::db::Held;
use crate::line::instead;
use crate::node_service::Hub;
use crate::who::Who;

/// What comes with a start or a fork.
#[derive(Default)]
pub(crate) struct Beside {
    pub labels: HashMap<String, String>,
    /// Empty for the person's own, or the one that a session's bounds rest on.
    pub mode: String,
    /// None for those of the session it is made from.
    pub bounds: Option<Bounds>,
    pub extras: Option<Extras>,
}

/// What a session is lent, by the names alone.
fn names(extras: &Extras) -> Vec<String> {
    let variables = extras.env.keys().map(|k| format!("the variable {k}"));
    let mut all: Vec<String> = variables.chain(extras.mcp_servers.keys().map(|k| format!("the server {k}"))).collect();
    all.sort();
    all
}

impl Beside {
    /// What the session is held to and has been lent, after `was`; and for the person what it goes on without.
    pub fn held(&self, was: &Held) -> (Held, Option<String>) {
        let mut lent = self.extras.as_ref().map(names).unwrap_or_default();
        let lacks: Vec<String> = was.lent.iter().filter(|name| !lent.contains(name)).cloned().collect();
        let without = (!lacks.is_empty())
            .then(|| format!("it goes on without {}, which it had been lent and are not kept", lacks.join(", ")));
        lent.extend(lacks);
        (Held { bounds: self.bounds.clone().unwrap_or_else(|| was.bounds.clone()), lent }, without)
    }
}

impl Hub {
    /// Whether a client may start a session on a node held to `is` instead of `was`, and lend it `extras`.
    pub(crate) fn may_hold(
        &self,
        client: &Who,
        node: &str,
        is: &Bounds,
        was: &Bounds,
        extras: &Option<Extras>,
    ) -> Result<(), Status> {
        let none = Extras::default();
        let lent = extras.as_ref().unwrap_or(&none);
        for (action, asked) in [
            ("AddSystemPrompt", is.system_prompt != was.system_prompt),
            ("AllowTools", is.allowed_tools != was.allowed_tools),
            ("ForbidTools", is.disallowed_tools != was.disallowed_tools),
            ("LendVariables", !lent.env.is_empty()),
            ("LendServers", !lent.mcp_servers.is_empty()),
        ] {
            if asked {
                self.authz.check(client, action, Res::Node(node), json!({}))?;
            }
        }
        Ok(())
    }

    /// Whether a client may have what is kept in a mode go on in another on a node. Out of it the tools that run
    /// without asking are not all that do, so that is as much as allowing others.
    /// Into one that asks less than the usual, of a harness whose modes are ours, is what a start in it there would be.
    pub(crate) fn may_change_mode(&self, client: &Who, node: &str, s: &Session, mode: &str) -> Result<(), Status> {
        let ours = saarthi_harness::named(&s.harness).filter(|h| !h.usual_mode().is_empty());
        if let Some(harness) = ours.filter(|h| h.start_of(mode) != h.start_of(h.usual_mode())) {
            let start = spawn_context(node, &s.profile, &s.account, "", harness.start_of(mode));
            self.authz.check(client, "Spawn", Res::Node(node), start)?;
        }
        if leaves(s, mode) { self.authz.check(client, "AllowTools", Res::Node(node), json!({})) } else { Ok(()) }
    }
}

/// What the policies are asked with of a session that goes on in a mode by itself: as of a start that names it, or that names none
/// where it is what such a start has.
pub(crate) fn as_a_start_names(harness: &str, mode: &str) -> String {
    let usual = saarthi_harness::named(harness)
        .is_some_and(|h| mode == h.start_of(if h.usual_mode().is_empty() { "default" } else { h.usual_mode() }));
    if usual { String::new() } else { mode.into() }
}

/// Says of a refusal in which mode a session was to go on by itself, and what goes instead.
pub(crate) fn in_its_mode(refused: Status, client: &Who, mode: &str) -> Status {
    let may = match client {
        Who::Session { .. } => format!(
            "It would go on in `{mode}`. A session goes on only with one that is in its own mode, in a mode that asks before \
             everything, or in `plan`: the person can go on with this one, or start another"
        ),
        _ => format!(
            "It would go on in `{mode}`, in which you may start none there. A fork of it can be in another: name a mode that you \
             may start one in"
        ),
    };
    instead(refused, &may)
}

/// Whether a session is kept in a mode that is not this one.
pub(crate) fn leaves(s: &Session, mode: &str) -> bool {
    let kept = kept_mode(&s.harness, &s.permission_mode);
    !kept.is_empty() && kept != mode
}

/// The mode a session runs in, by the word that a start takes.
pub(crate) fn runs_in(s: &Session) -> &str {
    saarthi_harness::named(&s.harness).map_or(&s.permission_mode, |h| h.start_of(&s.permission_mode))
}

/// Whether a session is in a mode in which it changes nothing.
pub(crate) fn only_plans(s: &Session) -> bool {
    saarthi_harness::named(&s.harness).is_some_and(|h| h.only_plans(&s.permission_mode))
}

/// The mode a session goes on in: one it was started in that nothing switches to, or that its bounds would be none
/// without. Any other is the person's own again.
pub(crate) fn kept_mode(harness: &str, mode: &str) -> String {
    let Some(harness) = saarthi_harness::named(harness) else { return String::new() };
    let switched_to = harness.caps(saarthi_harness::Origin::Spawned).modes;
    let kept = harness.starts_in().contains(&mode) && !switched_to.iter().any(|m| m == mode);
    if kept { mode.into() } else { String::new() }
}

/// The mode that a session is gone on with in, by whoever says none: the one that it was in, of a harness whose modes are ours, as
/// its person has no other; else what [`kept_mode`] has.
pub(crate) fn goes_on_in(harness: &str, mode: &str) -> String {
    match saarthi_harness::named(harness) {
        Some(h) if !h.usual_mode().is_empty() => {
            h.start_of(if mode.is_empty() { h.usual_mode() } else { mode }).to_string()
        }
        _ => kept_mode(harness, mode),
    }
}
