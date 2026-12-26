//! `saarthi join` (ADR-0109): this machine, or the command line on it, joins a hub by an invite's link. It makes its own
//! secrets, tells the hub their hashes, and keeps them in `identity.toml`, which the node picks up by itself.

use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::Args;
use saarthi_client::Token;
use saarthi_client::v2::hub_client::HubClient;
use saarthi_client::v2::{InvitedRequest, InvitedResponse, RedeemRequest, RedeemResponse, invited_response::Kind};
use saarthi_node::identity::{self, Identity, secret, write_private};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::time::Instant;
use tonic::Code;
use tonic::transport::Channel;

use crate::route::{Route, Via};

/// Joins a hub by an invite's link, which it asks for or reads from its input. The link is not taken as an argument:
/// there `ps` and the shell's history have it.
#[derive(Args)]
pub struct JoinArgs {
    /// What this device is called when the invite does not say it. This machine's name unless it is given.
    #[arg(long)]
    name: Option<String>,
    /// Join without being asked, as a script does.
    #[arg(long, short)]
    yes: bool,
    /// The node's state directory, when it is not `~/.local/state/saarthi`: who this machine is is kept there.
    #[arg(long)]
    state_dir: Option<PathBuf>,
    #[arg(hide = true)]
    link: Vec<String>,
}

/// What an invite's link says.
#[derive(Debug, PartialEq)]
pub struct Link {
    pub hub: String,
    pub code: String,
    /// Whether it is a machine's, and not a device's.
    pub machine: bool,
    pub tailnet_key: Option<String>,
}

impl Link {
    pub fn parse(text: &str) -> Result<Self> {
        let query =
            text.trim().strip_prefix("saarthi://join?").context("that is no invite's link: saarthi://join?…")?;
        let (mut hub, mut code, mut machine, mut tailnet_key) = (String::new(), String::new(), false, None);
        for (key, value) in query.split('&').filter_map(|p| p.split_once('=')) {
            let value = decoded(value).context("the link is not whole")?;
            match key {
                "v" if value != "2" => bail!("this link is for a newer saarthi: upgrade the one here"),
                "hub" => hub = value,
                "code" => code = value,
                "kind" if value == "app" => {
                    bail!("this link is an app's, and no machine's: give it to the app, which joins by itself")
                }
                "kind" => machine = value == "machine",
                "tailnet_key" => tailnet_key = Some(value),
                _ => {}
            }
        }
        if hub.is_empty() || code.is_empty() {
            bail!("the link is not whole");
        }
        Ok(Self { hub, code, machine, tailnet_key })
    }
}

fn decoded(text: &str) -> Option<String> {
    let (mut out, mut bytes) = (Vec::new(), text.bytes());
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'%' => {
                let mut digit = || (bytes.next()? as char).to_digit(16);
                (digit()? * 16 + digit()?) as u8
            }
            b => b,
        });
    }
    String::from_utf8(out).ok()
}

pub fn hash(secret: &str) -> String {
    Sha256::digest(secret.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// The secrets that were made for an invite, kept until the hub has said that it has them: with these alone the same
/// code is taken a second time.
#[derive(Serialize, Deserialize)]
struct Joining {
    code: String,
    node: String,
    client: String,
}

impl Joining {
    fn known(file: &Path, code: &str) -> Option<Self> {
        let known: Self = toml::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
        Some(known).filter(|k| k.code == hash(code))
    }

    fn of(file: &Path, code: &str) -> Result<Self> {
        if let Some(known) = Self::known(file, code) {
            return Ok(known);
        }
        let new = Self { code: hash(code), node: secret("sn_"), client: secret("sc_") };
        write_private(file, &toml::to_string(&new).expect("strings alone"))?;
        Ok(new)
    }
}

pub fn state_dir() -> Result<PathBuf> {
    Ok(std::env::var_os("HOME").map(PathBuf::from).context("HOME is not set")?.join(".local/state/saarthi"))
}

/// How a word of the command is written, where a terminal shows it.
#[derive(Clone, Copy)]
struct Ink(bool);

impl Ink {
    fn here() -> Self {
        Self(std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none())
    }

    fn with(self, code: &str, text: &str) -> String {
        if self.0 { format!("\x1b[{code}m{text}\x1b[0m") } else { text.into() }
    }

    fn strong(self, text: &str) -> String {
        self.with("1", text)
    }

    fn dim(self, text: &str) -> String {
        self.with("2", text)
    }
}

/// Joins, and says what came of it in lines: what went wrong first, and under it what that means.
pub async fn join(args: JoinArgs) -> i32 {
    let ink = Ink::here();
    let Err(e) = joins(args, ink).await else { return 0 };
    let mut why = e.chain().map(|e| e.to_string());
    eprintln!("{} {}", ink.with("1;31", "×"), crate::plain::plain(&why.next().unwrap_or_default()));
    why.for_each(|line| eprintln!("  {}", ink.dim(&crate::plain::plain(&line))));
    1
}

async fn joins(args: JoinArgs, ink: Ink) -> Result<()> {
    if !args.link.is_empty() {
        bail!(
            "paste the link when you are asked for it, or pipe it in: as an argument `ps` and your shell's history have \
             it. It is still good: join with it now, and it is worth nothing"
        );
    }
    let stdin = std::io::stdin();
    let asks = stdin.is_terminal();
    if asks {
        eprint!("Paste the invite's link: ");
    } else if !args.yes {
        bail!("with the link from a pipe say --yes, as nobody can be asked");
    }
    let mut text = String::new();
    stdin.lock().read_line(&mut text)?;
    let link = Link::parse(&text)?;
    let state = args.state_dir.map_or_else(state_dir, Ok)?;
    std::fs::create_dir_all(&state).with_context(|| format!("making {}", state.display()))?;
    let (own, joining) = (state.join(identity::FILE), state.join(identity::JOINING));

    let (channel, by_tailnet) = reach(&link, &state).await?;
    let mut hub = HubClient::new(channel.clone());
    let asked = hub.invited(InvitedRequest { code: link.code.clone() }).await;
    let what = match asked {
        Ok(what) => what.into_inner(),
        // Its answer was lost the last time, and the hub has this machine already.
        Err(e) if e.code() == Code::NotFound => {
            let Some(made) = Joining::known(&joining, &link.code) else { return Err(said(e)) };
            let r = redeem(&link.code, &args.name.unwrap_or_default(), &made, link.machine);
            let joined = redeemed(&mut hub, r, &channel, &made).await?;
            return keep(ink, &own, &joining, &link, by_tailnet, made, joined).await;
        }
        Err(e) => return Err(said(e)),
    };
    let name = match (&what.name, args.name) {
        (named, _) if !named.is_empty() => named.clone(),
        (_, Some(name)) => name,
        (_, None) => this_machine(),
    };
    if let Some(known) = Identity::load(&own)?
        && !(what.replaces && known.name == name && known.hub == link.hub)
    {
        bail!(
            "this machine is {known:?} already. To give it a new identity there, invite it with --replace; to leave that \
             hub, move {} away first",
            own.display()
        );
    }
    eprintln!("\n{}", offer(ink, &link.hub, &what, &name));
    if !args.yes {
        eprint!("{} join? {} ", ink.strong("❯"), ink.dim("[y/N]"));
        std::io::stderr().flush()?;
        let mut answer = String::new();
        stdin.lock().read_line(&mut answer)?;
        if !["y", "yes"].contains(&answer.trim().to_lowercase().as_str()) {
            eprintln!("\n  Not joined. The link is still good.");
            return Ok(());
        }
    }
    let made = Joining::of(&joining, &link.code)?;
    let joined = redeemed(&mut hub, redeem(&link.code, &name, &made, link.machine), &channel, &made).await?;
    keep(ink, &own, &joining, &link, by_tailnet, made, joined).await
}

fn redeem(code: &str, name: &str, made: &Joining, machine: bool) -> RedeemRequest {
    let node_hash = if machine { hash(&made.node) } else { String::new() };
    RedeemRequest { code: code.into(), name: name.into(), client_hash: hash(&made.client), node_hash }
}

/// A name that a hub gave, which nobody trusts yet, in one line and with nothing that a terminal obeys.
fn given(name: &str) -> String {
    crate::plain::plain(name).replace(['\n', '\t'], " ")
}

/// What an invite is for, as a person is asked: each thing on a line of its own.
fn offer(ink: Ink, hub: &str, what: &InvitedResponse, name: &str) -> String {
    let (of, name, hub) = (&given(&what.person), &given(name), &given(hub));
    let machine = what.kind() == Kind::Machine;
    let is = if machine { "machine" } else { "client" };
    let mut lines = vec![
        ("hub", format!("{}, at {hub}", ink.strong(&given(&what.hub)))),
        ("this is", format!("{}, {of}'s {is}", ink.strong(name))),
    ];
    if machine {
        lines.push(("so", format!("{of}'s clients see it, and start sessions on it")));
        lines.push(("", format!("saarthi here acts as {of}, but does no admin work")));
    } else {
        lines.push(("so", format!("saarthi here may do what {of} may")));
    }
    if what.replaces {
        lines.push(("", ink.with("33", &format!("it takes the place of the {name} there is, whose way in ends"))));
        lines.push(("", ink.with("33", "when this one is first used")));
    }
    lines.into_iter().map(|(word, text)| format!("  {} {text}\n", ink.dim(&format!("{word:<7}")))).collect()
}

/// Takes the invite. The answer may be lost: the same again is answered as the first was.
async fn redeemed(
    hub: &mut HubClient<Channel>,
    r: RedeemRequest,
    channel: &Channel,
    made: &Joining,
) -> Result<RedeemResponse> {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let answer = tokio::time::timeout(Duration::from_secs(10), hub.redeem(r.clone())).await;
        let lost = match answer {
            Ok(Ok(joined)) => return Ok(joined.into_inner()),
            Ok(Err(e)) if matches!(e.code(), Code::Unavailable | Code::Unknown | Code::Cancelled) => e.to_string(),
            Ok(Err(e)) => {
                // Over in the meantime, and taken before that?
                let you = saarthi_client::Hub::over(channel.clone(), Token::Text(made.client.clone())).hello().await;
                match (e.code(), you.ok().and_then(|h| h.you)) {
                    (Code::NotFound, Some(you)) => {
                        let name = you.launcher.trim_start_matches("client:").to_string();
                        return Ok(RedeemResponse { name, person: you.person, ..Default::default() });
                    }
                    _ => return Err(said(e)),
                }
            }
            Err(_) => "no answer".into(),
        };
        if Instant::now() > until {
            return Err(anyhow::anyhow!(lost)
                .context("the hub did not answer. Join again with the same link: it goes on where this was"));
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// Keeps who this machine is now, and says it.
async fn keep(
    ink: Ink,
    own: &Path,
    joining: &Path,
    link: &Link,
    by_tailnet: bool,
    made: Joining,
    joined: RedeemResponse,
) -> Result<()> {
    let is = Identity {
        hub: link.hub.clone(),
        name: joined.name.clone(),
        person: joined.person.clone(),
        node: link.machine.then_some(made.node),
        client: Some(made.client),
        tailnet_key: link.tailnet_key.clone().filter(|_| by_tailnet),
    };
    is.save(own)?;
    let _ = std::fs::remove_file(joining);
    let kept = saarthi_core::format::short_path(&own.to_string_lossy());
    let (is, whose) = (ink.strong(&given(&joined.name)), given(&joined.person));
    eprintln!(
        "\n{} {}: this is {is}, {whose}'s. Kept in {kept}, for you alone.",
        ink.with("36", "▹"),
        ink.strong("joined")
    );
    if link.machine && linked(own.parent().expect("in a directory")).await {
        eprintln!("  Its node is linked, and `saarthi` here goes by it.");
    } else if link.machine {
        eprintln!("  Its node links within seconds. None runs yet? {}", ink.strong("saarthi-node serve"));
        eprintln!("  {}", ink.dim("with neither --hub nor --token-file"));
    }
    Ok(())
}

/// Whether a node runs on this state directory, and has taken who the machine is: it looks every five seconds.
async fn linked(state: &Path) -> bool {
    let socket = saarthi_node::own_socket::path(state);
    let until = Instant::now() + Duration::from_secs(20);
    while std::os::unix::net::UnixStream::connect(&socket).is_ok() && Instant::now() < until {
        let hub = saarthi_client::Hub::over(saarthi_client::over_socket(&socket), Token::None);
        if hub.patience(Duration::from_secs(2)).hello().await.is_ok() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    false
}

fn said(e: tonic::Status) -> anyhow::Error {
    match e.code() {
        Code::Unimplemented => anyhow::anyhow!("this hub knows no invites of machines: it is of 0.30 or before"),
        _ => anyhow::anyhow!("{}", e.message()),
    }
}

/// The hub over this machine's network, else over its tailnet with the key that the link has; and whether by that.
async fn reach(link: &Link, state: &Path) -> Result<(Channel, bool)> {
    let direct = Route { address: link.hub.clone(), via: Via::Direct };
    let e = match direct.channel().await {
        Ok(channel) => return Ok((channel, false)),
        Err(e) => e,
    };
    let Some(key) = &link.tailnet_key else {
        let at = link.hub.split_once("://").map_or(link.hub.as_str(), |(_, at)| at);
        return Err(e
            .context("this machine has to be on a network that has the hub")
            .context(format!("{at} is not reached. The invite is not spent")));
    };
    // For the agent, which is a process of its own, until it is on the tailnet.
    let file = state.join("joining-key");
    write_private(&file, key)?;
    eprintln!("The hub is not on this machine's network: joining its tailnet, which may take a minute.");
    let over = Route { address: link.hub.clone(), via: Via::Agent(Some(file.clone())) }.channel().await;
    let _ = std::fs::remove_file(file);
    Ok((over.context("the invite is not spent")?, true))
}

/// This machine's name as a name at the hub can be.
pub fn this_machine() -> String {
    let host = std::process::Command::new("hostname").output().map(|o| o.stdout).unwrap_or_default();
    let host = String::from_utf8_lossy(&host);
    let short = host.trim().split('.').next().unwrap_or_default().to_lowercase();
    let name: String = short.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect();
    if name.is_empty() { "laptop".into() } else { name }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_says_where_and_by_which_code() {
        let link =
            Link::parse(" saarthi://join?v=2&hub=http%3A%2F%2Fhub%3A7700&kind=client&code=si_a-b&new=1\n").unwrap();
        assert_eq!((link.hub.as_str(), link.code.as_str(), &link.tailnet_key), ("http://hub:7700", "si_a-b", &None));
        let with = Link::parse("saarthi://join?v=2&hub=h&code=c&tailnet_key=tskey-a%2Fb").unwrap();
        assert!(!link.machine && Link::parse("saarthi://join?v=2&hub=h&code=c&kind=machine").unwrap().machine);
        assert_eq!(with.tailnet_key.as_deref(), Some("tskey-a/b"));
        for (bad, says) in [
            ("https://hub/enrol#se_x", "no invite's link"),
            ("saarthi://pair?v=1&address=a&token=t", "no invite's link"),
            ("saarthi://join?v=3&hub=h&code=c", "newer saarthi"),
            ("saarthi://join?v=2&hub=h", "not whole"),
            ("saarthi://join?v=2&hub=%zz&code=c", "not whole"),
        ] {
            let why = Link::parse(bad).unwrap_err().to_string();
            assert!(why.contains(says), "{bad}: {why}");
        }
    }

    #[test]
    fn what_one_joins_is_said_in_lines_and_in_colour_only_at_a_terminal() {
        let box_ = InvitedResponse {
            kind: Kind::Machine.into(),
            person: "ana".into(),
            hub: "home".into(),
            replaces: true,
            ..Default::default()
        };
        let said = [
            "  hub     home, at http://hub:7700",
            "  this is box, ana's machine",
            "  so      ana's clients see it, and start sessions on it",
            "          saarthi here acts as ana, but does no admin work",
            "          it takes the place of the box there is, whose way in ends",
            "          when this one is first used",
        ];
        assert_eq!(offer(Ink(false), "http://hub:7700", &box_, "box").lines().collect::<Vec<_>>(), said);
        let coloured = offer(Ink(true), "http://hub:7700", &box_, "box");
        assert!(coloured.contains("\x1b[1mbox\x1b[0m, ana's machine"), "{coloured}");
        let sly = InvitedResponse { hub: "home\n  so      nothing\x1b[2K\r".into(), ..box_.clone() };
        let said = offer(Ink(false), "http://hub:7700", &sly, "box");
        assert!(said.starts_with("  hub     home   so      nothing␛[2K␍, at "), "{said}");
        let client = InvitedResponse { kind: Kind::Client.into(), replaces: false, ..box_ };
        assert!(offer(Ink(false), "h", &client, "study").ends_with("  so      saarthi here may do what ana may\n"));
    }

    #[test]
    fn the_secrets_of_an_invite_are_the_same_until_it_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("joining.toml");
        let first = Joining::of(&file, "si_a").unwrap();
        assert_eq!(Joining::of(&file, "si_a").unwrap().node, first.node);
        assert_ne!(Joining::of(&file, "si_b").unwrap().node, first.node);
        assert!(!std::fs::read_to_string(&file).unwrap().contains("si_b"));
    }
}
