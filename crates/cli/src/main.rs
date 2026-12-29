//! `saarthi`: saarthi as a person uses it. `saarthi tui` is the app in the terminal (ADR-0083),
//! `saarthi ctl` the hub's control service a command at a time, for scripts, and `saarthi
//! run` runs Claude Code under a PTY the node on this machine can interrupt and kill. The
//! node daemon and the shell holder are `saarthi-node`'s.

use std::io::IsTerminal;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};

use saarthi_client::Token;
use saarthi_node::wrapper;

#[macro_use]
mod plain;

mod agent;
mod connect;
mod ctl;
mod invite;
mod join;
mod route;
mod tui;
mod verbs;
mod why;

#[derive(Parser)]
#[command(
    name = "saarthi",
    version,
    about = "saarthi: sessions of a coding agent on every machine: start, send, wait, show and answer them, from a shell or a script (--json), in the terminal (tui), or for an agent (mcp); and Claude Code run where the node can reach it (run)"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(flatten)]
    Verb(Box<verbs::Verb>),
    /// The hub in the terminal: sessions by node, what waits for you, the accounts,
    /// and a session's conversation full screen; allow, deny, answer, prompt, interrupt, end
    /// and start sessions.
    Tui(TuiArgs),
    /// Talk to the hub's control service as a client, by the names that scripts had before the verbs above; and what is an
    /// admin's.
    Ctl(CtlArgs),
    Join(join::JoinArgs),
    Invite(Inviting),
    /// Claude Code at this terminal, which the app and the TUI can then steer too; Pi and Codex: `saarthi start --harness`
    ///
    /// As `claude` itself, and besides it can be prompted, interrupted, switched and ended from the app and the TUI. No other
    /// agent can be run at a terminal so: start a session of Pi or Codex with `saarthi start --harness pi`, or with `n` in
    /// `saarthi tui`.
    Run(RunArgs),
    /// A shell on a machine, or a command run there, through the hub, as ssh would
    /// (ADR-0084): for a machine whose node is linked when ssh cannot reach it. Its exit
    /// status is the command's. Works as rsync's `-e` and git's `GIT_SSH_COMMAND`.
    Connect(ConnectArgs),
    /// Copy files to or from a machine through the hub, as scp does: `saarthi cp a.txt
    /// lgspark1:dir/`, `saarthi cp -r lgspark1:results .`.
    Cp(CpArgs),
    /// The CLI's own identity on the hub's tailnet, held for every `saarthi` command of this
    /// user (ADR-0085). Started on demand by the first command that needs it, and gone after
    /// ten idle minutes; run by hand only to watch it, or to stop it.
    Agent(AgentArgs),
    /// What a session on this machine reached from a sandbox whose profile has a list of hosts, and by
    /// which entry of the list, or why not. For another machine: `saarthi connect <host> saarthi why`.
    Why(WhyArgs),
}

#[derive(Args)]
struct WhyArgs {
    /// The session, by the beginning of its id; none for the last one.
    #[arg(default_value = "")]
    session: String,
    /// The node's state directory, when it is not `~/.local/state/saarthi`.
    #[arg(long)]
    state_dir: Option<PathBuf>,
}

#[derive(Args)]
struct AgentArgs {
    /// The auth key for the identity's first join; the agent started by a command is given
    /// `tailnet_authkey_file` from ctl.toml.
    #[arg(long)]
    authkey_file: Option<PathBuf>,
    /// Stop the running agent.
    #[arg(long)]
    stop: bool,
}

#[derive(Args)]
struct ConnectArgs {
    #[command(flatten)]
    hub: HubArgs,
    /// Rejoin a shell the machine keeps: the latest no one is on, or the one named.
    #[arg(long, num_args = 0..=1, default_missing_value = "")]
    attach: Option<String>,
    /// List the shells the machine keeps.
    #[arg(long)]
    list: bool,
    /// ssh's login name, as rsync and git pass it: taken and not used, as the shell is the
    /// node's owner's.
    #[arg(short = 'l', hide = true)]
    login: Option<String>,
    /// The machine, by its node's name: `lgspark1` (`user@lgspark1` is taken as well).
    host: String,
    /// A command to run there, with no terminal; none for a shell.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    command: Vec<String>,
}

#[derive(Args)]
struct CpArgs {
    #[command(flatten)]
    hub: HubArgs,
    /// Copy folders, and what is in them.
    #[arg(short = 'r')]
    recursive: bool,
    /// Sources, then the destination; `host:path` for a path on a machine.
    #[arg(required = true, num_args = 2..)]
    paths: Vec<String>,
}

#[derive(Args, Clone)]
struct HubArgs {
    /// The hub, `http://host:port`. Defaults to `hub` in `~/.config/saarthi/ctl.toml`.
    #[arg(long, env = "SAARTHI_HUB")]
    hub: Option<String>,
    /// A file holding this client's hub token. Defaults to `token_file` in
    /// `~/.config/saarthi/ctl.toml`.
    #[arg(long, env = "SAARTHI_TOKEN_FILE")]
    token_file: Option<PathBuf>,
    /// Reach the hub over this machine's own network (`hub` in ctl.toml) instead of through
    /// the CLI's own identity on its tailnet (`tailnet_hub`), the default (ADR-0085).
    #[arg(long, env = "SAARTHI_DIRECT")]
    direct: bool,
}

/// The way to the hub and this client's token (ADR-0109, 11): `--hub`, `--token-file` and `--direct`; else the socket that
/// `SAARTHI_SOCKET` names; else `ctl.toml` when it names a token file; else this machine's node, by its own socket; else who
/// this machine joined as. The first that is there is the one: when it fails no other is tried in its place.
fn to_the_hub(hub: Option<String>, token_file: Option<PathBuf>, direct: bool) -> Result<(route::Route, Token)> {
    let given = hub.is_some() || token_file.is_some() || direct;
    let by = |address: Option<String>, socket: PathBuf| {
        let address = address.unwrap_or_else(|| "this machine's node".into());
        Ok((route::Route { address, via: route::Via::Socket(socket) }, Token::None))
    };
    if let Some(socket) = std::env::var_os("SAARTHI_SOCKET").filter(|_| !given) {
        return by(None, socket.into());
    }
    let path = ctl::config_path().context("HOME is not set")?;
    let config = ctl::Config::load(&path)?;
    if token_file.is_none() && config.token_file.is_none() {
        let own = std::env::var_os("SAARTHI_IDENTITY_FILE").map(PathBuf::from);
        let file = own.map_or_else(|| Ok(join::state_dir()?.join(saarthi_node::identity::FILE)), anyhow::Ok)?;
        let own = saarthi_node::identity::Identity::load(&file)?;
        // Of one that joined as a command line alone no node knows.
        let alone = own.as_ref().is_some_and(|own| own.node.is_none());
        if !given
            && !alone
            && let Some(socket) = saarthi_client::machines_socket()
        {
            return by(own.map(|own| own.hub), socket);
        }
        if let Some(own) = own
            && let Some(token) = own.client
        {
            // Without a key of its tailnet the machine's own network has the hub.
            let via = match own.tailnet_key.is_some() && !direct && !config.direct {
                true => route::Via::Agent(Some(file)),
                false => route::Via::Direct,
            };
            return Ok((route::Route { address: hub.unwrap_or(own.hub), via }, Token::Text(token)));
        }
    }
    let (route, token_file) = config.resolve(hub, token_file, direct, &path)?;
    Ok((route, Token::File(token_file)))
}

/// A client of the hub that `--hub`, `--token-file` and `--direct` name, else as [`to_the_hub`] finds it.
async fn hub_client(args: HubArgs) -> Result<saarthi_client::Client> {
    let (route, token) = to_the_hub(args.hub, args.token_file, args.direct)?;
    route.client(&token).await
}

#[derive(Args)]
struct Inviting {
    #[command(flatten)]
    hub: HubArgs,
    #[command(flatten)]
    invite: invite::InviteArgs,
}

#[derive(Args)]
struct TuiArgs {
    /// The hub, `http://host:port`. Defaults to `hub` in `~/.config/saarthi/ctl.toml`.
    #[arg(long, env = "SAARTHI_HUB")]
    hub: Option<String>,
    /// A file holding this client's hub token. Defaults to `token_file` in
    /// `~/.config/saarthi/ctl.toml`.
    #[arg(long, env = "SAARTHI_TOKEN_FILE")]
    token_file: Option<PathBuf>,
    /// Reach the hub over this machine's own network (`hub` in ctl.toml) instead of through
    /// the CLI's own identity on its tailnet (`tailnet_hub`), the default (ADR-0085).
    #[arg(long, env = "SAARTHI_DIRECT")]
    direct: bool,
    /// How it looks: `terminal`, on the terminal's own ground, or `dusk`, `soot`, `lac`, `day`. Defaults to `theme`
    /// in `~/.config/saarthi/ctl.toml`, else `terminal`.
    #[arg(long, env = "SAARTHI_THEME")]
    theme: Option<String>,
    /// The Hindi in the headings, where the terminal can draw it. Defaults to `hindi` in ctl.toml, else true.
    #[arg(long, env = "SAARTHI_HINDI")]
    hindi: Option<bool>,
}

#[derive(Args)]
struct RunArgs {
    /// The Claude Code to run, by its name or its path.
    #[arg(long, default_value = "claude")]
    command: String,
    /// The node daemon's wrapper socket; the daemon's default when omitted.
    #[arg(long)]
    wrapper_socket: Option<PathBuf>,
    /// Run under this one of the hub's accounts (ADR-0046). Without it the program
    /// runs under the node's default account, as set from the app, or the machine's own
    /// login when the node has none.
    #[arg(long, alias = "claude-token", conflicts_with = "own_login")]
    account: Option<String>,
    /// Run under the machine's own Claude login, whatever the node's default.
    #[arg(long)]
    own_login: bool,
    /// Arguments for the program, after `--`.
    #[arg(last = true)]
    args: Vec<String>,
}

#[derive(Args)]
struct CtlArgs {
    /// The hub, `http://host:port`. Defaults to `hub` in `~/.config/saarthi/ctl.toml`.
    #[arg(long, env = "SAARTHI_HUB")]
    hub: Option<String>,
    /// A file holding this client's hub token. Defaults to `token_file` in
    /// `~/.config/saarthi/ctl.toml`.
    #[arg(long, env = "SAARTHI_TOKEN_FILE")]
    token_file: Option<PathBuf>,
    /// Reach the hub over this machine's own network (`hub` in ctl.toml) instead of through
    /// the CLI's own identity on its tailnet (`tailnet_hub`), the default (ADR-0085).
    #[arg(long, env = "SAARTHI_DIRECT")]
    direct: bool,
    #[command(subcommand)]
    cmd: ctl::Ctl,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().with_writer(std::io::stderr).with_ansi(std::io::stderr().is_terminal()).init();
    match Cli::try_parse().unwrap_or_else(|e| verbs::misread(e)).command {
        Command::Verb(verb) => std::process::exit(verbs::run(*verb).await),
        Command::Run(mut args) => {
            extract_account_args(&mut args);
            let opts = saarthi_node::run::Options {
                command: args.command,
                args: args.args,
                socket: args.wrapper_socket.unwrap_or_else(wrapper::default_socket),
                account: match (args.own_login, args.account) {
                    (true, _) => saarthi_node::run::Account::OwnLogin,
                    (false, Some(name)) => saarthi_node::run::Account::Named(name),
                    (false, None) => saarthi_node::run::Account::NodeDefault,
                },
            };
            let code = tokio::task::spawn_blocking(move || saarthi_node::run::run(opts)).await??;
            std::process::exit(code)
        }
        Command::Connect(args) => {
            let c = connect::Connect { host: args.host, command: args.command, attach: args.attach, list: args.list };
            // Said and over here: what reads the keys waits for one, and a return from `main` for that.
            let code = connect::connect(hub_client(args.hub).await?, c).await.unwrap_or_else(|e| {
                eprintln!("Error: {e:?}");
                1
            });
            std::process::exit(code)
        }
        Command::Cp(args) => {
            let code = connect::cp(hub_client(args.hub).await?, args.recursive, args.paths).await?;
            std::process::exit(code)
        }
        Command::Tui(args) => {
            let (route, token) = to_the_hub(args.hub, args.token_file, args.direct)?;
            let config = ctl::Config::load(&ctl::config_path().context("HOME is not set")?)?;
            let theme = args.theme.filter(|t| !t.is_empty()).or(config.theme);
            tui::run(&route, token, tui::Looks { theme, hindi: args.hindi.or(config.hindi).unwrap_or(true) }).await
        }
        Command::Join(args) => std::process::exit(join::join(args).await),
        Command::Invite(args) => {
            let (route, token) = to_the_hub(args.hub.hub, args.hub.token_file, args.hub.direct)?;
            invite::invite(route, token, args.invite).await
        }
        Command::Ctl(args) => {
            let (route, token) = to_the_hub(args.hub, args.token_file, args.direct)?;
            ctl::run(&route, token, args.cmd).await
        }
        Command::Why(args) => {
            let home = std::env::var_os("HOME").map(PathBuf::from).context("HOME is not set")?;
            why::print(&args.state_dir.unwrap_or_else(|| home.join(".local/state/saarthi")), &args.session)
        }
        Command::Agent(args) => {
            if args.stop {
                if !agent::stop().await? {
                    eprintln!("no agent is running");
                }
                return Ok(());
            }
            agent::serve(args.authkey_file).await
        }
    }
}

/// Extracts `--account <name>`, `--account=<name>`, either as `--claude-token` too, or `--own-login` from the
/// arguments after `--` if `saarthi run` was not given an account option itself (e.g. when
/// invoked via a shell wrapper like `claude "$@"`).
fn extract_account_args(args: &mut RunArgs) {
    if args.account.is_some() || args.own_login {
        return;
    }
    let mut i = 0;
    while i < args.args.len() {
        let (flag, value) = args.args[i].split_once('=').map_or((&*args.args[i], None), |(f, v)| (f, Some(v)));
        let named = matches!(flag, "--account" | "--claude-token");
        if args.args[i] == "--own-login" {
            args.own_login = true;
            args.args.remove(i);
            return;
        } else if let Some(name) = value.filter(|_| named) {
            args.account = Some(name.to_string());
            args.args.remove(i);
            return;
        } else if named && i + 1 < args.args.len() {
            args.args.remove(i);
            args.account = Some(args.args.remove(i));
            return;
        }
        i += 1;
    }
}

#[cfg(test)]
mod run_arg_tests {
    use super::*;

    #[test]
    fn extracts_account_from_wrapped_arguments() {
        let mut args = RunArgs {
            command: "claude".into(),
            wrapper_socket: None,
            account: None,
            own_login: false,
            args: vec!["--account".into(), "work".into(), "--continue".into()],
        };
        extract_account_args(&mut args);
        assert_eq!(args.account.as_deref(), Some("work"));
        assert_eq!(args.args, vec!["--continue"]);

        let mut args = RunArgs {
            command: "claude".into(),
            wrapper_socket: None,
            account: None,
            own_login: false,
            args: vec!["--claude-token=personal".into(), "-p".into(), "hi".into()],
        };
        extract_account_args(&mut args);
        assert_eq!(args.account.as_deref(), Some("personal"));
        assert_eq!(args.args, vec!["-p", "hi"]);

        let mut args = RunArgs {
            command: "claude".into(),
            wrapper_socket: None,
            account: None,
            own_login: false,
            args: vec!["--own-login".into()],
        };
        extract_account_args(&mut args);
        assert!(args.own_login);
        assert!(args.args.is_empty());
    }
}
