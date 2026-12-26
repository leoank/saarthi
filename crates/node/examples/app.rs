//! An example app: a node embedded in the app and a client of the hub in one process, both by the app's one credential
//! (ADR-0110). It starts its node, begins a session there under one of the hub's accounts, labelled for its job, collects the
//! turn's reply without following the stream, and stops the node.
//!
//! ```console
//! $ saarthi invite app reports --own-node --accounts work --credential   # its token, once
//! $ SAARTHI_HUB=http://hub:7700 SAARTHI_TOKEN_FILE=/run/secrets/reports-token \
//!   APP_STATE=/var/lib/reports/node APP_ROOT=/srv/reports APP_ACCOUNT=work \
//!   cargo run -p saarthi-node --example app -- "Summarise yesterday's failures"
//! ```
//!
//! `crates/hub/tests/example_app.rs` runs [`run`] against a test hub.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use saarthi_client::On;
use saarthi_client::facts::Reason;
use saarthi_node::node::{Hub, Node, Options};

/// What the app needs: where the hub is, its token, where its node keeps its files and
/// may start sessions, the hub's Claude account to run under, and the work to do.
pub struct Config {
    pub hub: String,
    pub token: String,
    pub state: PathBuf,
    pub root: PathBuf,
    pub account: String,
    pub job: String,
    pub prompt: String,
    /// The `claude` to run; Claude Code's own when empty.
    pub claude: String,
}

/// Runs one job and returns Claude's reply.
pub async fn run(config: Config) -> Result<String> {
    let mut options = Options::new("example-app", config.state.clone());
    options.hub = Some(Hub::direct(config.hub.clone(), config.token.clone()));
    options.spawn_roots = vec![config.root.clone()];
    if !config.claude.is_empty() {
        options.claude = config.claude.clone();
    }
    let node = Node::start(options).await.context("starting the node")?;
    let result = job(&node, &config).await;
    // The node ends the sessions it started when it stops.
    node.stop().await;
    result
}

async fn job(node: &Node, config: &Config) -> Result<String> {
    // Once the hub has it, or why it does not take it.
    let on = On::node(node.linked().await?).dir(config.root.join(&config.job).to_string_lossy());
    let hub = node.client().await?;
    let start = hub.start(on).create().prompt(&config.prompt).account(&config.account);
    let turn = start.label("job", &config.job).await?.wait().await?;
    if turn.end != Reason::Done {
        bail!("the turn ended {:?} without a reply: {}", turn.end, turn.error);
    }
    Ok(turn.reply)
}

#[allow(dead_code)] // the test includes this file for `run` alone
#[tokio::main]
async fn main() -> Result<()> {
    let var = |name: &str| std::env::var(name).with_context(|| format!("{name} is not set"));
    let token = var("SAARTHI_TOKEN_FILE")?;
    let token = std::fs::read_to_string(&token).with_context(|| format!("reading {token}"))?;
    let config = Config {
        hub: var("SAARTHI_HUB")?,
        token: token.trim().to_string(),
        state: var("APP_STATE")?.into(),
        root: var("APP_ROOT")?.into(),
        account: var("APP_ACCOUNT")?,
        job: std::env::var("APP_JOB").unwrap_or_else(|_| "example".into()),
        prompt: std::env::args().nth(1).context("the prompt is the first argument")?,
        claude: String::new(),
    };
    println!("{}", run(config).await?);
    Ok(())
}
