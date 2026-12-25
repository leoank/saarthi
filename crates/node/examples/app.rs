//! An example app (phase PHS-20261126-f3e51h item 17): a node embedded in the app and a client
//! of the hub in one process. It starts its node, finds it among the hub's nodes as its own
//! (`Node.app`, as the hub's node-token file says, against the hub's `you` for this app),
//! spawns a session there under one of the hub's Claude accounts, labelled for its job,
//! collects the turn's reply without following the stream, and stops the node.
//!
//! ```console
//! $ SAARTHI_HUB=http://hub:7700 \
//!   APP_CLIENT_TOKEN_FILE=/run/secrets/reports-token \
//!   APP_NODE_TOKEN_FILE=/run/secrets/reports-node-token \
//!   APP_STATE=/var/lib/reports/node APP_ROOT=/srv/reports APP_ACCOUNT=work \
//!   cargo run -p saarthi-node --example app -- "Summarise yesterday's failures"
//! ```
//!
//! The hub needs the app's client token in its client-token file (`reports <token>`) and
//! the node's in its node-token file with the app named (`reports-node <token> app=reports`).
//! `crates/hub/tests/example_app.rs` runs [`run`] against a test hub.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use saarthi_client::facts::Reason;
use saarthi_client::{On, Seen, connect_to, mine};
use saarthi_node::node::{Hub, Node, Options};

/// What the app needs: where the hub is, its two tokens, where its node keeps its files and
/// may start sessions, the hub's Claude account to run under, and the work to do.
pub struct Config {
    pub hub: String,
    pub client_token: String,
    pub node_token: String,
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
    options.hub = Some(Hub::direct(config.hub.clone(), config.node_token.clone()));
    options.spawn_roots = vec![config.root.clone()];
    if !config.claude.is_empty() {
        options.claude = config.claude.clone();
    }
    let node = Node::start(options).await.context("starting the node")?;
    let result = job(&config).await;
    // The node ends the sessions it started when it stops.
    node.stop().await;
    result
}

async fn job(config: &Config) -> Result<String> {
    let hub = connect_to(&config.hub, config.client_token.as_str()).await?;

    // This app's node: the one the hub records as embedded in the app this client is.
    let app = hub.hello().await?.you.unwrap_or_default().launcher;
    let mut seen = hub.watch(mine()).keep();
    let its = |seen: &Seen| seen.nodes.values().any(|n| n.connected && n.app == app);
    let linked = tokio::time::timeout(Duration::from_secs(10), seen.wait_for(its)).await;
    let Ok(Ok(node)) = linked.map(|seen| seen.map(|s| s.nodes.values().find(|n| n.app == app).map(|n| n.id.clone())))
    else {
        bail!("the hub lists no node of this app's: is `app=` on the node's line in its node-token file?");
    };

    let on = On::node(node.unwrap_or_default()).dir(config.root.join(&config.job).to_string_lossy());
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
    let read = |name: &str| -> Result<String> {
        let path = var(name)?;
        Ok(std::fs::read_to_string(&path).with_context(|| format!("reading {path}"))?.trim().to_string())
    };
    let config = Config {
        hub: var("SAARTHI_HUB")?,
        client_token: read("APP_CLIENT_TOKEN_FILE")?,
        node_token: read("APP_NODE_TOKEN_FILE")?,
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
