//! Apps on saarthi: start sessions of a coding agent on your machines, say something to them, wait for what
//! they answer, follow what they do, and decide what they ask a person.
//!
//! ```no_run
//! use saarthi_client::{On, connect};
//!
//! #[tokio::main]
//! async fn main() -> Result<(), saarthi_client::Failure> {
//!     let hub = connect().await?; // the hub of this machine's node, or $SAARTHI_HUB and $SAARTHI_TOKEN_FILE
//!     let mut s = hub.start(On::node("ghost001").dir("/srv/x")).prompt("go").label("job", "42").await?;
//!     println!("{}", s.wait().await?.reply);
//!     s.send("now open a ticket for each").await?;
//!     println!("{}", s.wait().await?.reply);
//!     Ok(())
//! }
//! ```
//!
//! # What it takes care of
//!
//! - **Nothing is done twice.** A start, a resume, a prompt and a question have an id of their own, random unless you
//!   give one. When the hub does not answer, the same is asked for again by the same id, and is done once however
//!   often that is.
//! - **A hub that is away for a moment is waited for**, longer each time it does not answer: a call for 30 seconds
//!   ([`Hub::patience`]), and what follows for as long as you hold it. [`Session::wait`], [`Follow`] and [`Watch`] go on
//!   from where they were.
//! - **A wait after a prompt is for that prompt's turn**, and not for the one before it.
//! - **What changed while a [`Watch`] was cut off is told as changes**, a session's end among it.
//!
//! What it cannot take care of is a [`Failure`], which says what became of the call, and so what you can do about it.
//! What a right ends, as a token that is revoked, ends what follows too, with that failure and for good.
//!
//! # What else there is
//!
//! Every call of `saarthi.control.v2` is there with its messages ([`v2`]): [`Hub::ask`] and [`Hub::act`] make one with the
//! same care.
//!
//! ```no_run
//! # use saarthi_client::{Failure, Hub, v2};
//! # async fn of(hub: Hub) -> Result<(), Failure> {
//! let accounts = hub.ask(v2::ListAccountsRequest {}, |c, r| async move { c.accounts().list(r).await }).await?.accounts;
//! # Ok(())
//! # }
//! ```
//!
//! # Without a hub at hand
//!
//! `connect_to` and [`Hub::at`] take an address and a [`Token`]; [`Hub::over`] a channel made otherwise, as through a
//! tailnet identity of the app's own. All of it needs a tokio runtime.

mod failure;
mod follow;
mod hub;
mod machine;
mod session;
mod start;
mod v1;
mod watch;

pub use failure::Failure;
pub use follow::{Follow, Read};
pub use hub::{Calls, Hub, Token, Wire, connect, connect_to};
pub use machine::{machines_socket, over_socket};
pub use saarthi_proto as proto;
/// The messages of `saarthi.control.v2`, and its generated clients.
pub use saarthi_proto::control::v2;
/// What a session does, in no harness's words.
pub use saarthi_proto::event::v2 as facts;
pub use session::{Ask, Asked, Prompt, Sent, Session, Turn, Waited};
pub use start::{Answered, On, Resume, Start, new_id, question};
pub use tonic;
pub use v1::*;
pub use watch::{Again, Change, Seen, Watch};

/// The sessions that this client launched, to list and to watch.
pub fn mine() -> v2::Filter {
    v2::Filter { launched_by: "me".into(), ..Default::default() }
}
