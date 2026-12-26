//! Who calls the hub. A layer before every call finds it out, once, from the credential ([`crate::activity`]) or from the
//! admin page's cookie, and hands it on with the request. What is done for them takes it from there, and
//! [`crate::authz`] asks it for everybody whom the call is made for.

use std::fmt;

use cedar_policy::EntityUid;

use crate::authz::uid;

#[derive(Debug, Clone, PartialEq)]
pub enum Who {
    /// A device or a program of a person's.
    Client {
        name: String,
        person: String,
        /// The row of its credential.
        token: String,
    },
    /// One signed in to the admin page.
    Person(String),
    /// A program that is held to a grant ([`crate::apps`]), and to what its owner may.
    App {
        id: String,
        person: String,
        /// The row of its credential.
        token: String,
    },
    /// The agent in a session that runs, whose machine calls for it (ADR-0110). It is held to itself and to what it started,
    /// then to the app that it is of, if it is of one, and to the person whom it is for.
    Session {
        id: String,
        /// Its machine, by its id.
        node: String,
        person: String,
        app: Option<String>,
        /// Who launched it, or the first of those above it: for whom what it starts is counted.
        first: String,
    },
    /// Whoever can open the hub's own socket, and so could write its record as well (ADR-0109, 6). No policy knows them:
    /// where this is not asked for, they are refused.
    Socket,
}

impl Who {
    pub fn client(name: &str, person: &str) -> Self {
        Self::Client { name: name.into(), person: person.into(), token: String::new() }
    }

    /// The row of the credential that it calls with; empty for none.
    pub fn token(&self) -> &str {
        if let Self::Client { token, .. } | Self::App { token, .. } = self { token } else { "" }
    }

    /// Whether it is a person at a device of theirs, who types.
    pub(crate) fn types(&self) -> bool {
        matches!(self, Self::Client { .. } | Self::Person(_))
    }

    /// As the record says who changed something: `Saarthi::Client::"phone"`, `hub:socket`.
    pub fn recorded(&self) -> String {
        match self {
            Self::Socket => "hub:socket".into(),
            who => who.principal().to_string(),
        }
    }

    /// The person whom it is of.
    pub fn person(&self) -> &str {
        match self {
            Self::Client { person, .. }
            | Self::Person(person)
            | Self::App { person, .. }
            | Self::Session { person, .. } => person,
            Self::Socket => "",
        }
    }

    /// As a session has it that launched it: `client:phone`.
    pub fn launcher(&self) -> String {
        match self {
            Self::Client { name, .. } => format!("client:{name}"),
            Self::Person(name) => format!("person:{name}"),
            Self::App { id, .. } => format!("app:{id}"),
            Self::Session { id, .. } => format!("session:{id}"),
            Self::Socket => "hub:socket".into(),
        }
    }

    /// Itself as the policies and the record of who changed what name it: `Saarthi::Client::"phone"`.
    pub fn principal(&self) -> EntityUid {
        match self {
            Self::Client { name, .. } => uid("Client", name),
            Self::Person(name) => uid("Person", name),
            Self::App { id, .. } => uid("App", id),
            Self::Session { id, node, .. } => uid("Session", &format!("{node}/{id}")),
            Self::Socket => uid("Hub", "hub"),
        }
    }

    /// Itself, and then whomever it acts for: each of them has to be allowed what it does (ADR-0110). It is never empty:
    /// with nobody to ask, nothing would be refused.
    pub(crate) fn chain(&self) -> impl Iterator<Item = EntityUid> {
        std::iter::once(self.principal()).chain(self.acts_for())
    }

    /// Whom it acts for beside itself. A client is in its person, whose rights the policies give it by that; an app and a
    /// session are in nobody.
    fn acts_for(&self) -> Vec<EntityUid> {
        match self {
            Self::Client { .. } | Self::Person(_) | Self::Socket => Vec::new(),
            Self::App { person, .. } => vec![uid("Person", person)],
            Self::Session { person, app, .. } => {
                app.iter().map(|app| uid("App", app)).chain([uid("Person", person)]).collect()
            }
        }
    }
}

/// A client's or a person's own name, which has no `:` in it, and any other's as a launcher: so nobody is by it what
/// somebody else is.
impl fmt::Display for Who {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Client { name, .. } | Self::Person(name) => f.write_str(name),
            Self::App { .. } | Self::Session { .. } => f.write_str(&self.launcher()),
            Self::Socket => f.write_str("the hub's own socket"),
        }
    }
}

/// A launcher as what it launched is counted: a client by its name, an app as it is, and no machine.
pub(crate) fn counted(launcher: &str) -> &str {
    match launcher.split_once(':') {
        Some(("client", name)) => name,
        Some(("app", _)) => launcher,
        _ => "",
    }
}

/// Whoever the record has by [`Who`]'s own name, as a launcher.
pub(crate) fn as_launcher(by: String) -> String {
    if by.is_empty() || by.contains(':') { by } else { format!("client:{by}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of nobody everybody would be allowed everything.
    #[test]
    fn whoever_calls_is_asked_for_first() {
        let app = Who::App { id: "notes.1".into(), person: "ana".into(), token: String::new() };
        assert_eq!(app.chain().count(), 2);
        let session = Who::Session {
            id: "s_1".into(),
            node: "n".into(),
            person: "ana".into(),
            app: Some("notes.1".into()),
            first: "app:notes.1".into(),
        };
        assert_eq!(
            session.chain().map(|u| u.to_string()).collect::<Vec<_>>()[1..],
            [r#"Saarthi::App::"notes.1""#, r#"Saarthi::Person::"ana""#]
        );
        for who in [Who::client("phone", "ana"), Who::Person("ana".into()), app, session, Who::Socket] {
            assert_eq!(who.chain().next(), Some(who.principal()), "{who:?}");
        }
    }
}
