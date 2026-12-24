//! `saarthi-hub`: records what every node observes.

use std::io::IsTerminal;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use clap::Parser;
use saarthi_hub::claude_tokens::ClaudeTokens;
use saarthi_hub::db::Db;
use saarthi_hub::live::Live;
use saarthi_hub::node_service::Hub;
use saarthi_hub::notify::Notifier;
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
    serve: Serve,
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
    /// Reads the lines and hooks the hub keeps again, after an upgrade that reads them better, with the
    /// hub stopped.
    Reindex {
        /// The hub's database.
        db: PathBuf,
        /// This session's only, by its id.
        #[arg(long)]
        session: Option<String>,
    },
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
    #[arg(long)]
    node_tokens: PathBuf,
    /// A file of `<client name> <token>` lines, for the phone and `saarthi ctl`.
    #[arg(long)]
    client_tokens: PathBuf,
    /// The bootstrap Cedar policies (ADR-0081), in place of the built-in defaults: read at
    /// start and again whenever the file changes. A version that does not fit the schema is
    /// refused and the one in force stays.
    #[arg(long)]
    policies: Option<PathBuf>,
    /// A file of `<name> <token>` lines: `claude setup-token` tokens that spawned sessions
    /// may run under (ADR-0039). Read at start. No value leaves the hub: it adds the token
    /// to the Claude API requests nodes relay for those sessions (ADR-0051); clients and
    /// nodes see the names only.
    #[arg(long)]
    claude_tokens: Option<PathBuf>,
    /// A file holding the 32-byte key (64 hex digits, `openssl rand -hex 32`, or base64)
    /// that Claude tokens added from the admin page are sealed under (ADR-0082). Without it
    /// the page adds none, and those added before are left out.
    #[arg(long)]
    secrets_key_file: Option<PathBuf>,
    /// The node that runs usage probes: one throwaway Haiku turn under each Claude token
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
    /// A notification kind not to send: `permission`, `question`, `turn`, `ended`, `usage`
    /// or `token` (a Claude token about to expire). Repeatable (ADR-0029, ADR-0032).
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
    admin_listen: Option<SocketAddr>,
    /// The admin page's address as the browser opens it, `https://<name>[:port]`: the
    /// certificate's name, and the passkeys' relying party. Enrolment links begin with it.
    #[arg(long)]
    admin_origin: Option<String>,
    /// The admin page's certificate chain, PEM; read again every hour, so a renewal needs
    /// no restart.
    #[arg(long, requires = "admin_key")]
    admin_cert: Option<PathBuf>,
    /// The certificate's private key, PEM.
    #[arg(long, requires = "admin_cert")]
    admin_key: Option<PathBuf>,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().with_writer(std::io::stderr).with_ansi(std::io::stderr().is_terminal()).init();
    let cli = Cli::parse();
    match cli.task {
        Some(Task::MigrateV1 { old, new }) => {
            let report = saarthi_hub::migrate::run(&old, &new).await?;
            print!("{report}");
            return Ok(());
        }
        Some(Task::Reindex { db, session }) => {
            if !db.is_file() {
                anyhow::bail!("there is no database at {}", db.display());
            }
            let (sessions, events) = saarthi_hub::reindex::run(&Db::open(&db).await?, session.as_deref()).await?;
            println!("{sessions} sessions read again, {events} events say something else now");
            return Ok(());
        }
        None => {}
    }
    let cli = cli.serve;
    let db = Db::open(&cli.db).await?;
    let claude_tokens = match &cli.claude_tokens {
        // A bad file costs the Claude tokens, not the hub: sessions run under each node's
        // own login until it is fixed and the hub restarted (ADR-0044).
        Some(path) => ClaudeTokens::load(path).unwrap_or_else(|e| {
            tracing::error!(error = %format!("{e:#}"), "Claude tokens left out");
            ClaudeTokens::default()
        }),
        None => ClaudeTokens::default(),
    };
    let secrets_key = match &cli.secrets_key_file {
        Some(path) => Some(Arc::new(saarthi_hub::people::SecretsKey::load(path)?)),
        None => None,
    };
    let client_tokens = Tokens::load(&cli.client_tokens)?;
    if !client_tokens.apps().is_empty() {
        anyhow::bail!("{}: `app=` belongs on a node's line, in the node-token file", cli.client_tokens.display());
    }
    let node_tokens = Tokens::load(&cli.node_tokens)?;
    // A node embedded in an app (phase item 16) names the app's client.
    for (node, app) in node_tokens.apps() {
        if !client_tokens.names().contains(&app) {
            tracing::warn!(%node, %app, "the node-token file names an app with no line in the client-token file");
        }
    }
    // Who may do what (ADR-0081): the default policies, the owner with every client in the
    // client-token file as a device of theirs, and every node, session and account recorded.
    let authz = saarthi_hub::authz::Authz::new(
        saarthi_hub::authz::DEFAULT_POLICIES,
        client_tokens.names().iter().map(String::as_str),
        claude_tokens.names().iter().map(String::as_str),
    )?;
    // The people onboarded, the tokens added from the admin page beside the files' lines
    // (less those revoked), and the Claude tokens sealed there (ADR-0082).
    use saarthi_hub::people::{self, Kind};
    people::load_people(&db, &authz).await?;
    people::load_tokens(&db, Kind::Client, &client_tokens, &authz).await?;
    people::load_tokens(&db, Kind::Node, &node_tokens, &authz).await?;
    people::load_claude(&db, &claude_tokens, secrets_key.as_deref(), &authz).await?;
    db.sync_claude_tokens(&claude_tokens.fingerprints(), saarthi_hub::node_service::now_ms()).await?;
    tracing::info!(names = ?claude_tokens, "Claude tokens");
    authz.fill(&db).await?;
    if let Some(path) = &cli.policies {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        authz.set_bootstrap(&text, &path.display().to_string())?;
    }
    // A stored policy that no longer fits keeps the hub from starting rather than going
    // unenforced: a forbid dropped would allow what it forbade.
    authz.load_stored(&db).await.with_context(|| {
        format!(
            "the stored policies; remove the one named with sqlite3 {} \"DELETE FROM policies WHERE id = '...'\"",
            cli.db.display()
        )
    })?;
    authz.record_refusals(db.clone());
    let authz = Arc::new(authz);
    let admin_origin = match &cli.admin_origin {
        Some(o) => Some(saarthi_hub::admin::origin(o)?),
        None => None,
    };
    let admin_tls = match (&cli.admin_cert, &cli.admin_key) {
        (Some(cert), Some(key)) => Some(saarthi_hub::admin::Tls { cert: cert.clone(), key: key.clone() }),
        _ => None,
    };
    if let Some(o) = &admin_origin
        && o.scheme() == "https"
        && admin_tls.is_none()
    {
        anyhow::bail!(
            "--admin-origin {} is HTTPS: give the page its certificate with --admin-cert and --admin-key",
            o.origin().ascii_serialization()
        );
    }
    let mut hub = Hub {
        notifier: Arc::new(Notifier::new(cli.ntfy.clone(), db.clone(), cli.no_notify.clone()).heard_by(authz.clone())),
        activity: saarthi_hub::activity::Activity::new(db.clone()),
        secrets_key,
        db,
        node_tokens: Arc::new(node_tokens),
        client_tokens: Arc::new(client_tokens),
        authz,
        claude_tokens: Arc::new(claude_tokens),
        claude_api: Arc::new(saarthi_hub::claude_api::ClaudeApi::new(saarthi_hub::claude_api::UPSTREAM)),
        live: Live::new(),
        admin_origin: None,
    };
    hub.admin_origin = admin_origin.as_ref().map(|o| o.origin().ascii_serialization());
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
                tracing::warn!(error = %format!("{e:#}"), "checking Claude token expiry failed");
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
    tokio::select! {
        r = saarthi_hub::serve(listener, hub) => r,
        _ = tokio::signal::ctrl_c() => {
            tracing::info!("stopping");
            Ok(())
        }
    }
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
