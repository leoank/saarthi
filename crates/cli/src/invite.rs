//! `saarthi invite` (ADR-0109): an invite's link for a person, a device, a machine or an app, as an admin's own client makes it.

use std::io::IsTerminal;

use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use saarthi_client::v2::hub_client::HubClient;
use saarthi_client::v2::{Grant, InviteRequest, RedeemRequest, RedeemResponse, invite_request as r};
use saarthi_client::{Failure, Token};
use saarthi_node::identity::{Identity, secret};

use saarthi_core::join::{join_link, secret_hash};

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
    /// A program that starts sessions of its own and sees no others. It may what is said here and, of that, what its
    /// owner may on the day.
    App {
        name: String,
        #[arg(long)]
        person: Option<String>,
        /// The machines where it may start sessions.
        #[arg(long, required_unless_present = "own_node", value_delimiter = ',')]
        nodes: Vec<String>,
        /// The profiles there. `host`, outside any, is as much as the machine's user.
        #[arg(long, value_delimiter = ',')]
        profiles: Vec<String>,
        /// The accounts that its sessions run under. It never has the machine's own login.
        #[arg(long, value_delimiter = ',')]
        accounts: Vec<String>,
        /// It may have a shell on those machines.
        #[arg(long)]
        terminal: bool,
        /// It may add a system prompt, and allow and forbid tools.
        #[arg(long)]
        bounds: bool,
        /// It may lend its sessions variables and MCP servers.
        #[arg(long)]
        extras: bool,
        /// It may run a node of its own, embedded in it, and start there what it likes.
        #[arg(long)]
        own_node: bool,
        /// Joins for the app here and now, and prints its token, to be put where the app reads it.
        #[arg(long)]
        credential: bool,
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

/// The revision of control v2 from which on a hub is 0.31's: of a call that an older one has, with less in it.
pub const SINCE_0_31: u32 = 2;

pub async fn invite(route: crate::route::Route, token: Token, args: InviteArgs) -> Result<()> {
    let channel = route.channel().await?;
    let hub = saarthi_client::Hub::over(channel.clone(), token);
    let me = async || anyhow::Ok(hub.hello().await?.you.unwrap_or_default().person);
    let (mut own, mut token) = (false, false);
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
        What::App { name, person, nodes, profiles, accounts, terminal, bounds, extras, own_node, credential } => {
            token = credential;
            let person = if let Some(p) = person { p } else { me().await? };
            let grant = Some(Grant { nodes, profiles, accounts, terminal, bounds, extras, own_node });
            r::Kind::App(r::NewApp { person, name, grant })
        }
    };
    // That of 0.30 knows a person's alone, and asks who the others are for.
    if !matches!(kind, r::Kind::Person(_)) && hub.hello().await?.revision < SINCE_0_31 {
        anyhow::bail!("the hub is older than this program, and invites people alone: update the hub");
    }
    let ask = InviteRequest {
        kind: Some(kind),
        minutes: args.minutes.unwrap_or_default(),
        tailnet: args.tailnet,
        address: args.address.unwrap_or_default(),
    };
    let made = hub.ask(ask, |c, r| async move { c.admin().invite(r).await }).await.map_err(|e| match e {
        // The machine's own socket says as much.
        Failure::Refused { .. } if !e.to_string().contains("saarthi-hub invite") => anyhow::anyhow!(
            "{e}. A machine's client invites nobody: do it on the hub's page, or on the hub's machine with `saarthi-hub invite`"
        ),
        e => e.into(),
    })?;
    if own {
        let link = join_link(&made.link)?;
        let (node, client) = (secret("sn_"), secret("sc_"));
        let joined = redeem(channel, link.code, secret_hash(&client), secret_hash(&node)).await?;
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
    if token {
        let secret = secret("sa_");
        let joined = redeem(channel, code(&made.link)?, secret_hash(&secret), String::new()).await?;
        eprintln!("The app is {}, {}'s. Its token is printed this once:", joined.name, joined.person);
        println!("{secret}");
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

async fn redeem(
    channel: tonic::transport::Channel,
    code: String,
    client_hash: String,
    node_hash: String,
) -> Result<RedeemResponse> {
    let r = RedeemRequest { code, name: String::new(), client_hash, node_hash };
    Ok(HubClient::new(channel).redeem(r).await.map_err(|e| anyhow::anyhow!("{}", e.message()))?.into_inner())
}

/// The code in an app's link, which [`join_link`] is not for.
fn code(link: &str) -> Result<String> {
    link.split(['?', '&']).find_map(|p| p.strip_prefix("code=")).map(str::to_string).context("the link has no code")
}

/// A QR code of light blocks, for a terminal with a dark ground.
pub fn qr(text: &str) -> Result<String> {
    use qrcode::render::unicode::Dense1x2;
    let code = qrcode::QrCode::new(text.as_bytes()).context("making the QR code")?;
    let mut art = code.render::<Dense1x2>();
    art.dark_color(Dense1x2::Light).light_color(Dense1x2::Dark).quiet_zone(true);
    Ok(art.build())
}
