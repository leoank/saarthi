//! `saarthi invite` (ADR-0109): an invite's link for a person, a device or a machine, as an admin's own client makes it.

use std::io::IsTerminal;

use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use saarthi_client::v2::hub_client::HubClient;
use saarthi_client::v2::{InviteRequest, RedeemRequest, invite_request as r};
use saarthi_client::{Failure, Token};
use saarthi_node::identity::{Identity, secret};

use crate::join::{Link, hash};

/// Makes an invite: a link that is good once, printed as text and, at a terminal, as a QR code. It takes a client that
/// may manage clients, an admin's or one's own; a machine's client may not, and there it is done on the hub's page or, on
/// the hub's machine, by `saarthi-hub invite`.
#[derive(Args)]
pub struct InviteArgs {
    #[command(subcommand)]
    what: What,
    /// How long the link is good, `30m` or `24h`, a day at most. Ten minutes unless it is said.
    #[arg(long = "for", global = true, value_parser = minutes)]
    minutes: Option<u32>,
    /// Where whoever joins reaches the hub, when that is not where the hub says it is.
    #[arg(long, global = true)]
    address: Option<String>,
    /// Put the key of the hub's tailnet in the link, for whoever is on no network that has the hub. The key outlives
    /// the invite.
    #[arg(long, global = true)]
    tailnet: bool,
}

#[derive(Subcommand)]
enum What {
    /// A passkey for the admin page.
    Person { person: String },
    /// A phone, a laptop or a program.
    Client {
        /// Whose it is; yours unless it is said.
        #[arg(long)]
        person: Option<String>,
        /// What it is called; else whoever joins says it.
        #[arg(long)]
        name: Option<String>,
    },
    /// A machine: its node, and its person's client there.
    Machine {
        name: String,
        #[arg(long)]
        person: Option<String>,
        /// In place of the machine of this name, which keeps its record. Its credentials end when the new ones are first
        /// used.
        #[arg(long)]
        replace: bool,
        /// Joins for the machine here and now, and prints its `identity.toml`, to be put into a secrets manager.
        #[arg(long)]
        identity: bool,
    },
}

/// `90`, `30m` or `24h` as minutes.
fn minutes(text: &str) -> Result<u32, String> {
    let (n, each) = match text.strip_suffix('h') {
        Some(n) => (n, 60),
        None => (text.strip_suffix('m').unwrap_or(text), 1),
    };
    let n: u32 = n.parse().map_err(|_| "say it as 30m or 24h")?;
    let whole = n.checked_mul(each).filter(|m| (1..=24 * 60).contains(m));
    whole.ok_or("a minute at least, and a day at most".into())
}

pub async fn invite(route: crate::route::Route, token: String, args: InviteArgs) -> Result<()> {
    let channel = route.channel().await?;
    let hub = saarthi_client::Hub::over(channel.clone(), Token::Text(token));
    let me = async || anyhow::Ok(hub.hello().await?.you.unwrap_or_default().person);
    let mut own = false;
    let kind = match args.what {
        What::Person { person } => r::Kind::Person(person),
        What::Client { person, name } => {
            let person = if let Some(p) = person { p } else { me().await? };
            r::Kind::Client(r::Device { person, name: name.unwrap_or_default(), device: String::new() })
        }
        What::Machine { name, person, replace, identity } => {
            own = identity;
            r::Kind::Machine(r::Machine { person: if let Some(p) = person { p } else { me().await? }, name, replace })
        }
    };
    let ask = InviteRequest {
        kind: Some(kind),
        minutes: args.minutes.unwrap_or_default(),
        tailnet: args.tailnet,
        address: args.address.unwrap_or_default(),
    };
    let made = hub.ask(ask, |c, r| async move { c.admin().invite(r).await }).await.map_err(|e| match e {
        Failure::Refused { .. } => anyhow::anyhow!(
            "{e}. A machine's client invites nobody: do it on the hub's page, or on the hub's machine with `saarthi-hub invite`"
        ),
        e => e.into(),
    })?;
    if own {
        let link = Link::parse(&made.link)?;
        let (node, client) = (secret("sn_"), secret("sc_"));
        let r =
            RedeemRequest { code: link.code, name: String::new(), client_hash: hash(&client), node_hash: hash(&node) };
        let joined =
            HubClient::new(channel).redeem(r).await.map_err(|e| anyhow::anyhow!("{}", e.message()))?.into_inner();
        let is = Identity {
            hub: link.hub,
            name: joined.name,
            person: joined.person,
            node: Some(node),
            client: Some(client),
            tailnet_key: link.tailnet_key,
        };
        if std::io::stdout().is_terminal() {
            eprintln!("What follows are secrets, printed this once:");
        }
        print!("{}", is.text());
        return Ok(());
    }
    if std::io::stdout().is_terminal() && !made.link.starts_with("https:") {
        println!("{}", qr(&made.link)?);
    }
    println!("{}", made.link);
    let left = (made.expires_ms - jiff::Timestamp::now().as_millisecond() + 30_000) / 60_000;
    eprintln!("Good once, for {left} minutes. Whoever has the link first is in: show it to no one else.");
    Ok(())
}

/// A QR code of light blocks, for a terminal with a dark ground.
pub fn qr(text: &str) -> Result<String> {
    use qrcode::render::unicode::Dense1x2;
    let code = qrcode::QrCode::new(text.as_bytes()).context("making the QR code")?;
    let mut art = code.render::<Dense1x2>();
    art.dark_color(Dense1x2::Light).light_color(Dense1x2::Dark).quiet_zone(true);
    Ok(art.build())
}
