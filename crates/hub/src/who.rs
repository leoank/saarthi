//! Who calls the hub. A layer before every call finds it out, once, from the credential ([`crate::activity`]) or from the
//! admin page's cookie, and hands it on with the request. What is done for them takes it from there, and
//! [`crate::authz`] asks it for everybody whom the call is made for.

use std::fmt;

use cedar_policy::EntityUid;

use crate::authz::uid;

#[derive(Debug, Clone, PartialEq)]
pub enum Who {
    /// A device or a program of a person's.
    Client { name: String, person: String },
    /// One signed in to the admin page.
    Person(String),
}

impl Who {
    pub fn client(name: &str, person: &str) -> Self {
        Self::Client { name: name.into(), person: person.into() }
    }

    /// The person whom it is of.
    pub fn person(&self) -> &str {
        match self {
            Self::Client { person, .. } | Self::Person(person) => person,
        }
    }

    /// As a session has it that launched it: `client:phone`.
    pub fn launcher(&self) -> String {
        match self {
            Self::Client { name, .. } => format!("client:{name}"),
            Self::Person(name) => format!("person:{name}"),
        }
    }

    /// Itself as the policies and the record of who changed what name it: `Saarthi::Client::"phone"`.
    pub fn principal(&self) -> EntityUid {
        match self {
            Self::Client { name, .. } => uid("Client", name),
            Self::Person(name) => uid("Person", name),
        }
    }

    /// Itself, and then whomever it acts for: each of them has to be allowed what it does (ADR-0110). It is never empty:
    /// with nobody to ask, nothing would be refused.
    pub(crate) fn chain(&self) -> impl Iterator<Item = EntityUid> {
        std::iter::once(self.principal()).chain(self.acts_for())
    }

    /// Whom it acts for beside itself. A client is in its person, whose rights the policies give it by that.
    fn acts_for(&self) -> Vec<EntityUid> {
        match self {
            Self::Client { .. } | Self::Person(_) => Vec::new(),
        }
    }
}

/// Its own name.
impl fmt::Display for Who {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Client { name, .. } | Self::Person(name) => f.write_str(name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of nobody everybody would be allowed everything.
    #[test]
    fn whoever_calls_is_asked_for_first() {
        for who in [Who::client("phone", "ana"), Who::Person("ana".into())] {
            assert_eq!(who.chain().next(), Some(who.principal()), "{who:?}");
        }
    }
}
