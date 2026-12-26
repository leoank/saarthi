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

    /// Everybody whom it acts for, itself first. Each of them has to be allowed what it does (ADR-0110).
    pub(crate) fn chain(&self) -> Vec<EntityUid> {
        vec![self.principal()]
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
