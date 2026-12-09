//! `saarthi`: saarthi as a person uses it. `saarthi tui` is the app in the terminal (ADR-0083),
//! `saarthi ctl` the hub's control service a command at a time, for scripts, and `saarthi
//! run` runs Claude Code under a PTY the node on this machine can interrupt and kill. The
//! node daemon and the shell holder are `saarthi-node`'s.

use std::io::IsTerminal;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};

use saarthi_node::wrapper;

mod ctl;
mod tui;

#[derive(Parser)]
#[command(
    name = "saarthi",
    version,
    about = "saarthi: the hub's sessions on every machine, in the terminal (tui) and for scripts (ctl); and Claude Code run where the node can reach it (run)"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// The hub in the terminal: sessions by node, what waits for you, the Claude accounts,
    /// and a session's conversation full screen; allow, deny, answer, prompt, interrupt, end
    /// and start sessions.
    Tui(TuiArgs),
    /// Talk to the hub's control service as a client.
    Ctl(CtlArgs),
    /// Run Claude Code under a PTY the node daemon can interrupt and kill.
    Run(RunArgs),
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
}

#[derive(Args)]
struct RunArgs {
    /// The program to run.
    #[arg(long, default_value = "claude")]
    command: String,
    /// The node daemon's wrapper socket; the daemon's default when omitted.
    #[arg(long)]
    wrapper_socket: Option<PathBuf>,
    /// Run under this one of the hub's Claude tokens (ADR-0046). Without it the program
    /// runs under the node's default account, as set from the app, or the machine's own
    /// login when the node has none.
    #[arg(long, conflicts_with = "own_login")]
    claude_token: Option<String>,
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
    #[command(subcommand)]
    cmd: ctl::Ctl,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .init();
    match Cli::parse().command {
        Command::Run(mut args) => {
            extract_account_args(&mut args);
            let opts = saarthi_node::run::Options {
                command: args.command,
                args: args.args,
                socket: args.wrapper_socket.unwrap_or_else(wrapper::default_socket),
                account: match (args.own_login, args.claude_token) {
                    (true, _) => saarthi_node::run::Account::OwnLogin,
                    (false, Some(name)) => saarthi_node::run::Account::Named(name),
                    (false, None) => saarthi_node::run::Account::NodeDefault,
                },
            };
            let code = tokio::task::spawn_blocking(move || saarthi_node::run::run(opts)).await??;
            std::process::exit(code)
        }
        Command::Tui(args) => {
            let path = ctl::config_path().context("HOME is not set")?;
            let (hub, token_file) = ctl::Config::load(&path)?.resolve(args.hub, args.token_file, &path)?;
            let token = std::fs::read_to_string(&token_file)
                .with_context(|| format!("reading {}", token_file.display()))?;
            tui::run(&hub, token.trim()).await
        }
        Command::Ctl(args) => {
            let path = ctl::config_path().context("HOME is not set")?;
            let (hub, token_file) = ctl::Config::load(&path)?.resolve(args.hub, args.token_file, &path)?;
            let token = std::fs::read_to_string(&token_file)
                .with_context(|| format!("reading {}", token_file.display()))?;
            ctl::run(&hub, token.trim(), args.cmd).await
        }
    }
}

/// Extracts `--claude-token <name>`, `--claude-token=<name>`, or `--own-login` from the
/// arguments after `--` if `saarthi run` was not given an account option itself (e.g. when
/// invoked via a shell wrapper like `claude "$@"`).
fn extract_account_args(args: &mut RunArgs) {
    if args.claude_token.is_some() || args.own_login {
        return;
    }
    let mut i = 0;
    while i < args.args.len() {
        if args.args[i] == "--own-login" {
            args.own_login = true;
            args.args.remove(i);
            return;
        } else if args.args[i] == "--claude-token" && i + 1 < args.args.len() {
            args.args.remove(i);
            args.claude_token = Some(args.args.remove(i));
            return;
        } else if let Some(token) = args.args[i].strip_prefix("--claude-token=") {
            args.claude_token = Some(token.to_string());
            args.args.remove(i);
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
            claude_token: None,
            own_login: false,
            args: vec!["--claude-token".into(), "work".into(), "--continue".into()],
        };
        extract_account_args(&mut args);
        assert_eq!(args.claude_token.as_deref(), Some("work"));
        assert_eq!(args.args, vec!["--continue"]);

        let mut args = RunArgs {
            command: "claude".into(),
            wrapper_socket: None,
            claude_token: None,
            own_login: false,
            args: vec!["--claude-token=personal".into(), "-p".into(), "hi".into()],
        };
        extract_account_args(&mut args);
        assert_eq!(args.claude_token.as_deref(), Some("personal"));
        assert_eq!(args.args, vec!["-p", "hi"]);

        let mut args = RunArgs {
            command: "claude".into(),
            wrapper_socket: None,
            claude_token: None,
            own_login: false,
            args: vec!["--own-login".into()],
        };
        extract_account_args(&mut args);
        assert!(args.own_login);
        assert!(args.args.is_empty());
    }
}
