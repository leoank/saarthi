//! `saarthi-node`: saarthi on a machine that runs sessions. `saarthi-node serve` runs the
//! daemon, `saarthi-node hooks` prints the settings block that points Claude Code's hooks at
//! it, and `saarthi-node shells serve` the shell holder (ADR-0078). What a person types,
//! `saarthi run`, `saarthi ctl` and `saarthi tui`, is the `saarthi` binary's.

use std::io::IsTerminal;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};

use saarthi_node::containment::Profiles;
use saarthi_node::identity;
use saarthi_node::link::HubAddr;
use saarthi_node::node::{self, HOOK_TIMEOUT_SECS};
use saarthi_node::{hooks, spawner, usage, wrapper};

#[derive(Parser)]
#[command(
    name = "saarthi-node",
    version,
    about = "saarthi-node: the node daemon that observes and gates agent sessions on this machine, and the shell holder"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the daemon. Until the hub link exists, everything it observes goes to stdout as
    /// JSON lines.
    Serve(Box<Serve>),
    /// Print the `hooks` block for ~/.claude/settings.json.
    Hooks {
        #[arg(long, default_value = "127.0.0.1:7777")]
        hook_addr: SocketAddr,
        /// Seconds Claude waits for a hook before giving up on it.
        #[arg(long, default_value_t = HOOK_TIMEOUT_SECS)]
        timeout: u32,
    },
    /// Connects stdin and stdout to a host by a sandboxed session's proxy: what ssh there is given as its ProxyCommand.
    #[command(hide = true)]
    Reach { host: String, port: u16 },
    /// Becomes the command, a claude under this machine's own login, whose requests then go by the way that the person set and
    /// by none that the project names.
    #[command(hide = true)]
    Hold {
        /// Its settings.
        file: PathBuf,
        #[arg(last = true)]
        command: Vec<String>,
    },
    /// The shell holder (ADR-0078).
    #[command(subcommand)]
    Shells(Shells),
}

#[derive(Subcommand)]
enum Shells {
    /// Keep the shells clients open on this machine, apart from the node, so they outlive
    /// its restarts: each until it exits or is killed. The node starts one when none answers;
    /// the node module runs it as a service of its own.
    Serve {
        /// Where to listen. Defaults to `$XDG_RUNTIME_DIR/saarthi/shells.sock`, else
        /// `~/.local/state/saarthi/shells.sock`.
        #[arg(long)]
        socket: Option<PathBuf>,
    },
}

#[derive(Args)]
struct Serve {
    #[arg(long, default_value = "127.0.0.1:7777")]
    hook_addr: SocketAddr,
    /// Claude Code's config directory: `sessions/` and `projects/` live here.
    #[arg(long, env = "CLAUDE_CONFIG_DIR")]
    claude_dir: Option<PathBuf>,
    /// Claude Code's global state file, which holds the cached usage utilization. Defaults to
    /// `.claude.json` in the home directory, or inside `--claude-dir` when that is given.
    #[arg(long)]
    claude_json: Option<PathBuf>,
    #[arg(long, default_value_t = 30)]
    health_secs: u64,
    #[arg(long, default_value_t = 2)]
    registry_secs: u64,
    #[arg(long, default_value_t = 500)]
    transcript_poll_ms: u64,
    /// The hub's node service, `http://host:port`. Without it the machine is who its identity says; until it has one
    /// everything goes to stdout as JSON lines, and waits.
    #[arg(long, requires = "token_file")]
    hub: Option<String>,
    /// A file holding this node's pre-shared hub token.
    #[arg(long)]
    token_file: Option<PathBuf>,
    /// Who this machine is, where a secrets manager puts it (ADR-0109): used where it lies, and read again when it
    /// changes. Without it, and without `--hub`, that is `identity.toml` in the state directory, which `saarthi join`
    /// writes; the node waits for it.
    #[arg(long, conflicts_with = "hub")]
    identity_file: Option<PathBuf>,
    /// Reach the hub through a tailnet identity of the node's own instead of the host's
    /// network (ADR-0048); `--hub` then names the hub as on that tailnet,
    /// `http://saarthi-hub:7700`.
    #[arg(long, requires = "hub")]
    tailnet: bool,
    /// The auth key for the first join, and again if the tailnet logs the node out; it
    /// may be deleted between.
    #[arg(long, requires = "tailnet")]
    tailnet_authkey_file: Option<PathBuf>,
    /// The node's machine name on the tailnet. Defaults to `saarthi-<name>`.
    #[arg(long, requires = "tailnet")]
    tailnet_hostname: Option<String>,
    /// Where the identity keeps its state. Defaults to `tailnet` in the state directory.
    #[arg(long, requires = "tailnet")]
    tailnet_state: Option<PathBuf>,
    /// The name this node registers under; the hub keys nodes by token, not by name.
    #[arg(long)]
    name: Option<String>,
    /// Unacked events kept while the hub is unreachable.
    #[arg(long, default_value_t = 200_000)]
    buffer_events: usize,
    /// Seconds a permission dialog of an unwrapped session waits for a decision from the hub
    /// before it falls through to the terminal. Keep it below the hooks' `--timeout`.
    #[arg(long, default_value_t = 120)]
    hold_secs: u64,
    /// The same for a session under `saarthi run`, where a keystroke at its terminal releases
    /// the hold at once. Keep it below the hooks' `--timeout`.
    #[arg(long, default_value_t = 540)]
    wrapped_hold_secs: u64,
    /// The unix socket `saarthi run` wrappers connect to.
    #[arg(long)]
    wrapper_socket: Option<PathBuf>,
    /// Where the node keeps its own files, and the lock that keeps a second node off them
    /// (ADR-0080): the sandbox-hook socket, photos sent to sessions and the tailnet
    /// identity, unless given apart.
    #[arg(long)]
    state_dir: Option<PathBuf>,
    /// A glob over working directories whose sessions are not tracked at all: not listed,
    /// not tailed, their dialogs not held (ADR-0028). Repeatable.
    #[arg(long = "ignore-cwd")]
    ignore_cwd: Vec<String>,
    /// Report the account's rate-limit utilisation as health, from Anthropic's usage
    /// endpoint with the access token read from Claude Code's credential store, read only
    /// (ADR-0030). Off by default.
    #[arg(long)]
    claude_usage: bool,
    /// How often to poll the usage endpoint; after a 429 the daemon waits longer (it refused
    /// once-a-minute polls for half an hour, EXP-20261025-25f6vm).
    #[arg(long, default_value_t = 300)]
    claude_usage_secs: u64,
    /// The usage endpoint; overridden in tests.
    #[arg(long, default_value = usage::ENDPOINT, hide = true)]
    claude_usage_url: String,
    /// The keychain service name to read instead of Claude Code's own; for tests.
    #[arg(long, hide = true)]
    claude_usage_service: Option<String>,
    /// Keep the machine from idle-sleeping while a session is busy (`caffeinate -i` on
    /// macOS, a `systemd-inhibit` lock on Linux where polkit allows it), reported as the
    /// health metric `node.keep_awake` (ADR-0031, ADR-0045). The state at
    /// start; a client can switch it.
    #[arg(long)]
    keep_awake: bool,
    /// Do not ask the sessions this node starts for a suggested next prompt after each turn
    /// (one more request on the session's account per turn, EXP-20261209-krtvaq).
    #[arg(long)]
    no_prompt_suggestions: bool,
    /// A directory clients may spawn headless sessions under, itself or any directory
    /// below it (ADR-0034). Repeatable; without one, spawning is off.
    #[arg(long = "spawn-root")]
    spawn_roots: Vec<PathBuf>,
    /// The claude binary spawned sessions run, resolved by the login shell (`$SHELL -l`)
    /// they start through.
    #[arg(long, default_value = "claude")]
    claude: String,
    /// The same of Pi. Where there is one of 1.11 or later, sessions of it can be started too.
    #[arg(long, default_value = "pi")]
    pi: String,
    /// The same of Codex, 0.180 or later, which is run under a sandboxed profile alone.
    #[arg(long, default_value = "codex")]
    codex: String,
    /// A TOML file of launch profiles a spawn may name, such as a sandbox (ADR-0038,
    /// ADR-0105). Without it every spawned session runs on the host.
    #[arg(long)]
    profiles: Option<PathBuf>,
    /// A TOML file of local HTTP services on unix sockets that the owner's clients reach
    /// through the hub, such as yajna's notebook server (ADR-0052). A sandbox is denied
    /// their sockets.
    #[arg(long)]
    services: Option<PathBuf>,
    /// Let clients open a shell on this machine (ADR-0054): the owner's login shell in their
    /// home directory, kept by the shell holder until it exits or is killed (ADR-0078). Off by
    /// default: a shell is this account's everything, to anyone with a client token.
    #[arg(long)]
    terminal: bool,
    /// The shell holder's socket (`saarthi-node shells serve`), started when none answers.
    /// Defaults to `$XDG_RUNTIME_DIR/saarthi/shells.sock`, else
    /// `~/.local/state/saarthi/shells.sock`.
    #[arg(long)]
    shells_socket: Option<PathBuf>,
    /// Until 0.29 where sandboxed sessions posted their hooks; each has a socket of its own now (ADR-0105), and this
    /// is taken and passed over.
    #[arg(long, hide = true)]
    hook_socket: Option<PathBuf>,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().with_writer(std::io::stderr).with_ansi(std::io::stderr().is_terminal()).init();
    match Cli::parse().command {
        Command::Hooks { hook_addr, timeout } => {
            println!("{}", serde_json::to_string_pretty(&hooks::settings(hook_addr, timeout))?);
            Ok(())
        }
        Command::Serve(args) => serve(*args).await,
        Command::Reach { host, port } => saarthi_node::egress::reach(&host, port).await,
        Command::Hold { file, command } => {
            Err(saarthi_node::held::start(&file, &command)).context("starting the session")
        }
        Command::Shells(Shells::Serve { socket }) => {
            saarthi_node::shells::serve(&socket.unwrap_or_else(saarthi_node::shells::default_socket)).await
        }
    }
}

async fn serve(args: Serve) -> Result<()> {
    let home = std::env::var_os("HOME").map(PathBuf::from).context("HOME is not set")?;
    let claude_json = match (&args.claude_json, &args.claude_dir) {
        (Some(path), _) => path.clone(),
        (None, Some(dir)) => dir.join(".claude.json"),
        (None, None) => home.join(".claude.json"),
    };
    let default_claude_dir = args.claude_dir.is_none();
    let claude_dir = args.claude_dir.unwrap_or_else(|| home.join(".claude"));
    let ignore = args
        .ignore_cwd
        .iter()
        .map(|g| glob::Pattern::new(g).with_context(|| format!("--ignore-cwd {g}")))
        .collect::<Result<Vec<_>>>()?;
    let profiles = match &args.profiles {
        // A bad profiles file costs the profiles, not the node (ADR-0044).
        Some(path) => Profiles::load(path, &home).unwrap_or_else(|e| {
            tracing::error!(path = %path.display(), error = %e, "launch profiles left out");
            Profiles::default()
        }),
        None => Profiles::default(),
    };
    if args.hook_socket.is_some() {
        tracing::warn!("--hook-socket is no longer used: each sandboxed session has a socket of its own");
    }
    let services = match &args.services {
        // A bad services file costs the services, not the node (ADR-0044).
        Some(path) => saarthi_node::services::Services::load(path, &home).unwrap_or_else(|e| {
            tracing::error!(path = %path.display(), error = %format!("{e:#}"), "local services left out");
            Default::default()
        }),
        None => Default::default(),
    };
    let mut tokens: Vec<_> = args.token_file.iter().chain(&args.tailnet_authkey_file).cloned().collect();
    let hub = match (args.hub, args.token_file) {
        (Some(hub), Some(token_file)) => {
            let token = std::fs::read_to_string(&token_file)
                .with_context(|| format!("reading {}", token_file.display()))?
                .trim()
                .to_string();
            let mut link = node::Hub::direct(hub.clone(), token);
            if args.tailnet {
                link.addr = HubAddr::via_tailnet(hub);
                link.tailnet = node::Tailnet {
                    authkey: args.tailnet_authkey_file.map(node::AuthKey::File),
                    hostname: args.tailnet_hostname,
                    state: args.tailnet_state,
                };
            }
            Some(link)
        }
        _ => None,
    };
    let usage = args.claude_usage.then(|| node::Usage {
        store: match &args.claude_usage_service {
            Some(service) => usage::Store::Keychain { service: service.clone() },
            None => usage::Store::for_dir(&claude_dir, default_claude_dir),
        },
        url: args.claude_usage_url.clone(),
        every: Duration::from_secs(args.claude_usage_secs),
    });
    let state_dir = args.state_dir.unwrap_or_else(|| home.join(".local/state/saarthi"));
    let joined = state_dir.join(identity::FILE);
    if joined.exists() && (hub.is_some() || args.identity_file.is_some()) {
        let instead = if hub.is_some() { "--hub and --token-file" } else { "--identity-file" };
        tracing::warn!(file = %joined.display(), "this machine has joined by an invite too, and goes by {instead}");
    }
    // No sandbox may read them, used or not.
    tokens.extend([joined.clone(), state_dir.join(identity::JOINING)]);
    let opts = node::Options {
        hub,
        name: args.name.or_else(sysinfo::System::host_name).unwrap_or_else(|| "node".to_string()),
        state_dir,
        hook_addr: args.hook_addr,
        claude: args.claude,
        spawn_roots: args.spawn_roots,
        profiles,
        services,
        claude_files: Vec::new(),
        prompt_suggestions: !args.no_prompt_suggestions,
        tuning: node::Tuning {
            shell: spawner::login_shell(),
            transcript_poll: Duration::from_millis(args.transcript_poll_ms),
            health_every: Duration::from_secs(args.health_secs),
            hold: Duration::from_secs(args.hold_secs),
            wrapped_hold: Duration::from_secs(args.wrapped_hold_secs),
            buffer_events: args.buffer_events,
            ..Default::default()
        },
        machine: Some(node::Machine {
            home: home.clone(),
            claude_dir,
            claude_json,
            registry_every: Duration::from_secs(args.registry_secs),
            wrapper_socket: args.wrapper_socket.unwrap_or_else(wrapper::default_socket),
            terminal: args.terminal,
            shells_socket: args.shells_socket.unwrap_or_else(saarthi_node::shells::default_socket),
            usage,
            identity: Some(args.identity_file.unwrap_or(joined)),
            pi: args.pi,
            codex: args.codex,
            ignore_cwd: ignore,
            keep_awake: args.keep_awake,
            reach: std::env::current_exe().and_then(|p| p.canonicalize()).ok(),
            tokens,
        }),
    };
    let mut node = node::Node::start(opts).await?;
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let failed = tokio::select! {
        _ = tokio::signal::ctrl_c() => false,
        _ = term.recv() => false,
        _ = node.finished() => true,
    };
    tracing::info!("stopping");
    node.stop().await;
    // systemd starts again only what failed.
    anyhow::ensure!(!failed, "the link to the hub broke off by a fault of the node's own, which is said above");
    Ok(())
}
