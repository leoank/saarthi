//! `saarthi-hub`: records what every node observes.

use std::io::IsTerminal;
use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Parser;
use saarthi_hub::accounts::Accounts;
use saarthi_hub::config::Config;
use saarthi_hub::db::Db;
use saarthi_hub::invites::Invites;
use saarthi_hub::node_service::Hub;
use saarthi_hub::tokens::Tokens;

#[derive(Parser)]
#[command(
    name = "saarthi-hub",
    version,
    about = "saarthi hub: records every node's sessions, events and health, and relays decisions",
    args_conflicts_with_subcommands = true,
    subcommand_negates_reqs = true
)]
struct Cli {
    /// What to do with a database instead of serving it.
    #[command(subcommand)]
    task: Option<Task>,
    #[command(flatten)]
    serve: Option<Serve>,
}

#[derive(clap::Subcommand)]
enum Task {
    /// Reads the database of a hub from before 0.30 into a new file of this one's, with the hub stopped.
    /// The old file is only read: to go back, start the old hub on it again.
    MigrateV1 {
        /// The old database.
        old: PathBuf,
        /// The new one, which must not be there yet. It is `<new>.part` until it is whole; a run that
        /// failed is simply run again.
        new: PathBuf,
    },
    /// Lists what nodes sent that the hub could not store, and why.
    SetAside {
        /// The hub's database.
        db: PathBuf,
        /// Tries to store it again, with the hub stopped, as after an upgrade that can: it comes at the end of its
        /// sessions.
        #[arg(long)]
        again: bool,
    },
    /// Deletes in a hub's database the sessions that were deleted in another of the same hub, with the hub stopped:
    /// one that knew more, before a backup was put back or the record moved a second time. Their nodes would
    /// send them again.
    DeleteAgain {
        /// The database that knows what was deleted; it is only read.
        from: PathBuf,
        /// The hub's database.
        db: PathBuf,
    },
    /// Reads the lines and hooks the hub keeps again, after an upgrade that reads them better, with the
    /// hub stopped.
    Reindex {
        /// The hub's database.
        db: PathBuf,
        /// This session's only, by its id.
        #[arg(long)]
        session: Option<String>,
    },
    /// Invites a person, a device or a machine, on the hub's own machine and as its user or root: the first of a new
    /// hub, or the way back in when all else is lost. It prints a link that is good once.
    Invite(Invite),
}

#[derive(clap::Args)]
struct Invite {
    #[command(subcommand)]
    what: What,
    /// The running hub's database: its socket is `hub.sock` beside it.
    #[arg(long, global = true, default_value = "/var/lib/saarthi-hub/hub.db")]
    db: PathBuf,
    /// How long the link is good, `30m` or `24h`, a day at most. Ten minutes unless it is said; a person's always a day.
    #[arg(long = "for", global = true, value_parser = minutes)]
    minutes: Option<u32>,
    /// Where whoever joins reaches the hub, when it was not started with `--address` or is reached otherwise.
    #[arg(long, global = true)]
    address: Option<String>,
    /// Put the key of the hub's tailnet (`--invite-authkey-file`) in the link. It outlives the invite.
    #[arg(long, global = true)]
    tailnet: bool,
}

#[derive(clap::Subcommand)]
enum What {
    /// A passkey for the admin page.
    Person {
        /// Somebody onboarded; the owner unless it is said.
        #[arg(default_value = "", hide_default_value = true)]
        person: String,
    },
    /// A phone, a laptop or a program.
    Client {
        /// Whose it is; the owner's unless it is said.
        #[arg(long, default_value = "", hide_default_value = true)]
        person: String,
        /// What it is called; else whoever joins says it.
        #[arg(long)]
        name: Option<String>,
    },
    /// A machine: its node, and its person's client there.
    Machine {
        name: String,
        /// Whose it is; the owner's unless it is said.
        #[arg(long, default_value = "", hide_default_value = true)]
        person: String,
        /// In place of the machine of this name, whose credentials end when the new ones are first used.
        #[arg(long)]
        replace: bool,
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

async fn invite(i: Invite) -> Result<()> {
    use saarthi_proto::control::v2::{InviteRequest, invite_request as r};
    let kind = match i.what {
        What::Person { person } => r::Kind::Person(person),
        What::Client { person, name } => {
            r::Kind::Client(r::Device { person, name: name.unwrap_or_default(), device: String::new() })
        }
        What::Machine { name, person, replace } => r::Kind::Machine(r::Machine { person, name, replace }),
    };
    let ask = InviteRequest {
        kind: Some(kind),
        minutes: i.minutes.unwrap_or_default(),
        tailnet: i.tailnet,
        address: i.address.unwrap_or_default(),
    };
    let mut hub = saarthi_hub::socket::client(&saarthi_hub::socket::path(&i.db)).await?;
    let made = hub.invite(ask).await.map_err(|e| anyhow::anyhow!("{}", e.message()))?.into_inner();
    // The link alone, to be piped on.
    println!("{}", made.link);
    let left = (made.expires_ms - saarthi_hub::node_service::now_ms() + 30_000) / 60_000;
    eprintln!("good once, for {left} minutes");
    Ok(())
}

#[derive(clap::Args)]
struct Serve {
    /// Where nodes and clients connect over the host's own network.
    #[arg(long, default_value = "127.0.0.1:7700")]
    listen: SocketAddr,
    /// Also serve on a tailnet through an identity of the hub's own (ADR-0048):
    /// `<name>=<auth key file>`, or `<name>` once its state exists. The key is needed for
    /// the first join, and again if the tailnet logs the hub out; it may be deleted
    /// between. Repeatable, one identity per tailnet.
    #[arg(long = "tailnet", value_name = "NAME[=KEY_FILE]")]
    tailnets: Vec<String>,
    /// The hub's machine name on every tailnet it serves.
    #[arg(long, default_value = "saarthi-hub")]
    tailnet_hostname: String,
    /// The port the hub serves on each tailnet.
    #[arg(long, default_value_t = 7700)]
    tailnet_port: u16,
    /// Where each tailnet identity keeps its state, in a directory per name. Defaults to
    /// `tailnet/` beside the database.
    #[arg(long)]
    tailnet_state: Option<PathBuf>,
    /// The SQLite database; created on first start.
    #[arg(long)]
    db: PathBuf,
    /// A file of `<node name> <token>` lines.
    /// Without it nodes join by invites alone.
    #[arg(long)]
    node_tokens: Option<PathBuf>,
    /// A file of `<client name> <token>` lines, for the phone and `saarthi ctl`. Without it clients join by invites
    /// alone, the first by `saarthi-hub invite`.
    #[arg(long)]
    client_tokens: Option<PathBuf>,
    /// What the hub's first person is called, who is its admin: `owner` until it is said. Another name than before is written
    /// into all that is theirs, once; without this it stays as it is.
    #[arg(long, value_name = "NAME")]
    owner: Option<String>,
    /// Where nodes and clients reach this hub, `http://saarthi-hub:7700`, as its invites say it. Unless it is given that is
    /// its name on the tailnet it serves on, or the address it listens on when that is one.
    #[arg(long)]
    address: Option<String>,
    /// A file with a tailnet's auth key that an invite carries when that is asked for, for whoever is on no network that has
    /// the hub. The key outlives the invite: give one whose tag reaches this hub's port and nothing else.
    #[arg(long)]
    invite_authkey_file: Option<PathBuf>,
    /// The bootstrap Cedar policies (ADR-0081), in place of the built-in defaults: read at
    /// start and again whenever the file changes. A version that does not fit the schema is
    /// refused and the one in force stays.
    #[arg(long)]
    policies: Option<PathBuf>,
    /// The accounts sessions may run under (ADR-0039): a file of `<name> <token>` lines, the tokens from
    /// `claude setup-token`, or `<name> <server> <key>` for one at a server of `--model-servers`. Read at start. No token leaves the hub: it adds it to the Claude API requests
    /// that nodes relay for those sessions (ADR-0051); clients and nodes see the names only. Until
    /// 0.29 this was `--claude-tokens`, which goes on working.
    #[arg(long, alias = "claude-tokens")]
    accounts: Option<PathBuf>,
    /// Servers of your own that speak OpenAI's completions, as vLLM does, each a provider of accounts (ADR-0108): a TOML file with
    /// the address and the models of each, and no key. Read at start. The key is an account's, and goes to this address alone.
    #[arg(long)]
    model_servers: Option<PathBuf>,
    /// A file holding the 32-byte key (64 hex digits, `openssl rand -hex 32`, or base64)
    /// that the tokens of accounts added on the admin page are sealed under (ADR-0082). Without it
    /// the page adds none, and those added before are left out.
    #[arg(long)]
    secrets_key_file: Option<PathBuf>,
    /// The node that runs usage probes: one throwaway Haiku turn under each account
    /// about every `--usage-probe-minutes`, so every account's usage stays fresh (ADR-0043).
    /// It must allow headless sessions (`--spawn-root`). Without it, an account's usage
    /// comes only from the sessions that run under its token.
    #[arg(long)]
    usage_probe_node: Option<String>,
    /// Minutes between an account's usage probes, each wait drawn within 15% of it.
    #[arg(long, default_value_t = 30)]
    usage_probe_minutes: u64,
    /// An ntfy topic URL, `http(s)://host/topic`, for notifications when a session waits on
    /// a person or finishes a turn. Without it nothing is pushed.
    #[arg(long)]
    ntfy: Option<String>,
    /// A notification kind not to send: `permission`, `question`, `turn`, `ended`, `usage`,
    /// `sharing` or `token` (a Claude token about to expire). Repeatable (ADR-0029, ADR-0032).
    #[arg(long = "no-notify")]
    no_notify: Vec<String>,
    /// Drop the transcripts of sessions that ended more than this many days ago, keeping
    /// their titles, first prompts and totals (ADR-0065). Without it the hub keeps everything.
    #[arg(long)]
    retain_days: Option<u64>,
    /// Serve the admin page (ADR-0082) on this address, signed in to with passkeys. Needs
    /// `--admin-origin`, and `--admin-cert` and `--admin-key` unless the origin is
    /// `http://localhost`.
    #[arg(long, requires = "admin_origin")]
    #[cfg(feature = "admin")]
    admin_listen: Option<SocketAddr>,
    /// The admin page's address as the browser opens it, `https://<name>[:port]`: the
    /// certificate's name, and the passkeys' relying party. Enrolment links begin with it.
    #[arg(long)]
    #[cfg(feature = "admin")]
    admin_origin: Option<String>,
    /// The admin page's certificate chain, PEM; read again every hour, so a renewal needs
    /// no restart.
    #[arg(long, requires = "admin_key")]
    #[cfg(feature = "admin")]
    admin_cert: Option<PathBuf>,
    /// The certificate's private key, PEM.
    #[arg(long, requires = "admin_cert")]
    #[cfg(feature = "admin")]
    admin_key: Option<PathBuf>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    // A task says in counts what it did; that a statement took its time is no news of one.
    let most = if cli.task.is_some() { tracing::Level::ERROR } else { tracing::Level::INFO };
    tracing_subscriber::fmt()
        .with_max_level(most)
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .init();
    match cli.task {
        Some(Task::MigrateV1 { old, new }) => {
            let report = saarthi_hub::migrate::run(&old, &new).await?;
            print!("{report}");
            return Ok(());
        }
        Some(Task::SetAside { db, again }) => {
            let db = Db::open(&there(db)?).await?;
            if again {
                let (taken, left) = db.take_in_again().await?;
                println!("{taken} stored now, {left} not yet");
            }
            for a in db.set_aside().await? {
                println!("{}  {}  {}  {} bytes  {}", a.time_ms, a.node, a.session, a.bytes, a.why);
            }
            return Ok(());
        }
        Some(Task::DeleteAgain { from, db }) => {
            let sessions = Db::open(&there(db)?).await?.delete_again(&there(from)?).await?;
            println!("{sessions} sessions are deleted here too, and not taken from their nodes again");
            return Ok(());
        }
        Some(Task::Reindex { db, session }) => {
            let db = there(db)?;
            let (sessions, events) = saarthi_hub::reindex::run(&Db::open(&db).await?, session.as_deref()).await?;
            println!("{sessions} sessions read again, {events} events say something else now");
            return Ok(());
        }
        Some(Task::Invite(i)) => return invite(i).await,
        None => {}
    }
    let cli = cli.serve.expect("clap asks for its arguments when no task is named");
    let tokens = |file: &Option<PathBuf>| file.as_deref().map_or(Ok(Tokens::default()), Tokens::load);
    let mut cfg = Config::new(cli.db.clone(), tokens(&cli.node_tokens)?, tokens(&cli.client_tokens)?);
    let on_a_tailnet = || format!("http://{}:{}", cli.tailnet_hostname, cli.tailnet_port);
    let ip = cli.listen.ip();
    let address = cli.address.clone().or_else(|| (!cli.tailnets.is_empty()).then(on_a_tailnet));
    let address =
        address.or_else(|| (!ip.is_loopback() && !ip.is_unspecified()).then(|| format!("http://{}", cli.listen)));
    cfg.owner = cli.owner.clone();
    cfg.invites = Invites::new(cli.tailnet_hostname.clone(), address, cli.invite_authkey_file.clone());
    if let Some(path) = &cli.accounts {
        // A bad file costs its accounts, not the hub: sessions run under each node's
        // own login until it is fixed and the hub restarted (ADR-0044).
        cfg.accounts = Accounts::read(path).unwrap_or_else(|e| {
            tracing::error!(error = %format!("{e:#}"), "the accounts of the file are left out");
            Accounts::default()
        });
    }
    if let Some(path) = &cli.model_servers {
        // As with the accounts: it costs those at a server, and not the hub.
        cfg.servers = saarthi_hub::servers::Servers::read(path).unwrap_or_else(|e| {
            tracing::error!(error = %format!("{e:#}"), "the servers of the file are left out, and the accounts at them");
            Default::default()
        });
    }
    if let Some(path) = &cli.secrets_key_file {
        cfg.secrets_key = Some(saarthi_hub::people::SecretsKey::load(path)?);
    }
    if let Some(path) = &cli.policies {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        cfg.policies = Some((text, path.display().to_string()));
    }
    (cfg.ntfy, cfg.no_notify) = (cli.ntfy.clone(), cli.no_notify.clone());
    #[cfg(feature = "admin")]
    let admin_origin = match &cli.admin_origin {
        Some(o) => Some(saarthi_hub::admin::origin(o)?),
        None => None,
    };
    #[cfg(feature = "admin")]
    let admin_tls = match (&cli.admin_cert, &cli.admin_key) {
        (Some(cert), Some(key)) => Some(saarthi_hub::admin::Tls { cert: cert.clone(), key: key.clone() }),
        _ => None,
    };
    #[cfg(feature = "admin")]
    if let Some(o) = &admin_origin
        && o.scheme() == "https"
        && admin_tls.is_none()
    {
        anyhow::bail!(
            "--admin-origin {} is HTTPS: give the page its certificate with --admin-cert and --admin-key",
            o.origin().ascii_serialization()
        );
    }
    #[cfg(feature = "admin")]
    {
        cfg.admin_origin = admin_origin.clone();
    }
    let hub = Hub::build(cfg).await?;
    #[cfg(feature = "admin")]
    if let (Some(addr), Some(origin)) = (cli.admin_listen, &admin_origin) {
        let admin = saarthi_hub::admin::Admin::new(hub.clone(), origin)?;
        let listener =
            tokio::net::TcpListener::bind(addr).await.with_context(|| format!("binding {addr} for the admin page"))?;
        tracing::info!(listen = %addr, %origin, "admin page serving");
        tokio::spawn(async move {
            if let Err(e) = saarthi_hub::admin::serve(listener, admin, admin_tls).await {
                tracing::error!(error = %format!("{e:#}"), "the admin page stopped");
            }
        });
    }
    let (socket, inviting) = (saarthi_hub::socket::path(&cli.db), hub.clone());
    tokio::spawn(async move {
        // Without it the hub is what it was before there was one.
        if let Err(e) = saarthi_hub::socket::serve(&socket, inviting).await {
            tracing::error!(error = %format!("{e:#}"), "`saarthi-hub invite` does not work: the hub's own socket is not served");
        }
    });
    if let Some(path) = cli.policies.clone() {
        tokio::spawn(saarthi_hub::authz::watch_file(hub.authz.clone(), path));
    }
    let listener =
        tokio::net::TcpListener::bind(cli.listen).await.with_context(|| format!("binding {}", cli.listen))?;
    tracing::info!(listen = %cli.listen, db = %cli.db.display(), "hub serving");
    if let Some(node) = cli.usage_probe_node.clone() {
        tracing::info!(%node, minutes = cli.usage_probe_minutes, "usage probes");
        let every = std::time::Duration::from_secs(cli.usage_probe_minutes.max(1) * 60);
        // The first round after a start comes within five minutes, spread out.
        let first = every.min(std::time::Duration::from_secs(5 * 60));
        tokio::spawn(saarthi_hub::run_usage_probes(hub.clone(), node, every, first));
    }
    if let Some(days) = cli.retain_days {
        tracing::info!(days, "dropping transcripts of sessions ended longer ago");
    }
    tokio::spawn(saarthi_hub::node_service::look_after_agents(hub.clone(), saarthi_hub::node_service::LOOK_EVERY));
    tokio::spawn(saarthi_hub::keep::run_retention(hub.db.clone(), cli.retain_days));
    // Who called the hub, written every minute (phase item 19).
    let activity = hub.activity.clone();
    tokio::spawn(async move {
        let mut minutely = tokio::time::interval(std::time::Duration::from_secs(60));
        loop {
            minutely.tick().await;
            if let Err(e) = activity.flush(saarthi_hub::node_service::now_ms()).await {
                tracing::warn!(error = %format!("{e:#}"), "recording the hub's callers failed");
            }
        }
    });
    let reminders = hub.clone();
    tokio::spawn(async move {
        let mut hourly = tokio::time::interval(std::time::Duration::from_secs(3600));
        loop {
            hourly.tick().await;
            if let Err(e) = saarthi_hub::remind_expiring(&reminders).await {
                tracing::warn!(error = %format!("{e:#}"), "checking the accounts' expiry failed");
            }
        }
    });
    let state = cli
        .tailnet_state
        .clone()
        .unwrap_or_else(|| cli.db.parent().unwrap_or(std::path::Path::new(".")).join("tailnet"));
    for spec in &cli.tailnets {
        let (name, key) = match spec.split_once('=') {
            Some((n, k)) => (n.to_string(), Some(PathBuf::from(k))),
            None => (spec.clone(), None),
        };
        let opts = saarthi_tailnet::Options {
            dir: state.join(&name),
            name,
            hostname: cli.tailnet_hostname.clone(),
            authkey: key.map(saarthi_tailnet::AuthKey::File),
            ephemeral: false,
            give_up_after: None,
        };
        // A tailnet that cannot be joined costs that tailnet, not the hub (ADR-0044).
        tokio::spawn(serve_tailnet(opts, cli.tailnet_port, hub.clone()));
    }
    let db = hub.db.clone();
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let served = tokio::select! {
        r = saarthi_hub::serve(listener, hub) => r,
        _ = tokio::signal::ctrl_c() => Ok(()),
        _ = term.recv() => Ok(()),
    };
    tracing::info!("stopping");
    if tokio::time::timeout(CLOSING, db.close()).await.is_err() {
        tracing::warn!("a query is still running: the last of the record stays in the file beside it, `-wal`");
    }
    served
}

/// How long what still runs has before the hub stops without closing its database.
const CLOSING: std::time::Duration = std::time::Duration::from_secs(5);

fn there(db: PathBuf) -> Result<PathBuf> {
    if !db.is_file() {
        anyhow::bail!("there is no database at {}", db.display());
    }
    Ok(db)
}

/// Joins one tailnet and serves on it; failures are logged and leave the rest running.
async fn serve_tailnet(opts: saarthi_tailnet::Options, port: u16, hub: Hub) {
    let name = opts.name.clone();
    let tailnet = match saarthi_tailnet::Tailnet::start(opts).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!(tailnet = %name, error = %format!("{e:#}"), "tailnet left out");
            return;
        }
    };
    tracing::info!(tailnet = %name, port, "hub serving on the tailnet");
    if let Err(e) = saarthi_hub::serve_tailnet(&tailnet, port, hub).await {
        tracing::error!(tailnet = %name, error = %format!("{e:#}"), "serving on the tailnet stopped");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_serves_unless_a_task_is_named_and_a_task_asks_for_no_token_files() {
        let parse = |args: &str| Cli::try_parse_from(args.split(' '));
        let c = parse("saarthi-hub --db a --node-tokens b --client-tokens c").unwrap();
        assert!(c.task.is_none() && c.serve.unwrap().retain_days.is_none());
        assert!(parse("saarthi-hub --db a").unwrap().serve.unwrap().node_tokens.is_none(), "invites alone");
        for flag in ["--accounts", "--claude-tokens"] {
            let c = parse(&format!("saarthi-hub --db a --node-tokens b --client-tokens c {flag} d")).unwrap();
            assert!(c.serve.unwrap().accounts.is_some_and(|f| f.ends_with("d")), "{flag}");
        }
        assert!(parse("saarthi-hub").is_err());
        let c = parse("saarthi-hub invite machine box --replace --for 24h --db a").unwrap();
        let Some(Task::Invite(i)) = c.task else { panic!() };
        assert!(matches!(i.what, What::Machine { name, person, replace: true } if name == "box" && person.is_empty()));
        assert_eq!((i.minutes, i.db), (Some(1440), "a".into()));
        for bad in ["25h", "0", "x", "4294967295h"] {
            assert!(parse(&format!("saarthi-hub invite person owner --for {bad}")).is_err(), "{bad}");
        }
        let c = parse("saarthi-hub migrate-v1 a b").unwrap();
        assert!(matches!(c.task, Some(Task::MigrateV1 { old, new }) if old.ends_with("a") && new.ends_with("b")));
        assert!(matches!(
            parse("saarthi-hub reindex a --session s_1").unwrap().task,
            Some(Task::Reindex { session: Some(_), .. })
        ));
    }
}
