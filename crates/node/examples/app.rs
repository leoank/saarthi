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
//!   APP_STATE=/var/lib/reports/node APP_ROOT=/srv/reports APP_CLAUDE_TOKEN=work \
//!   cargo run -p saarthi-node --example app -- "Summarise yesterday's failures"
//! ```
//!
//! The hub needs the app's client token in its client-token file (`reports <token>`) and
//! the node's in its node-token file with the app named (`reports-node <token> app=reports`).
//! `crates/hub/tests/example_app.rs` runs [`run`] against a test hub.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use saarthi_client::Client;
use saarthi_client::control::{ListNodesRequest, SpawnRequest};
use saarthi_node::node::{Hub, Node, Options};

/// What the app needs: where the hub is, its two tokens, where its node keeps its files and
/// may start sessions, the hub's Claude account to run under, and the work to do.
pub struct Config {
    pub hub: String,
    pub client_token: String,
    pub node_token: String,
    pub state: PathBuf,
    pub root: PathBuf,
    pub claude_token: String,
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
    let mut hub = Client::connect(&config.hub, &config.client_token).await?;

    // This app's node: the one the hub records as embedded in the app this client is.
    let mut node_id = None;
    for _ in 0..100 {
        let nodes = hub.list_nodes(ListNodesRequest {}).await?.into_inner();
        node_id = nodes.nodes.into_iter().find(|n| n.connected && n.app == nodes.you).map(|n| n.id);
        if node_id.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let Some(node_id) = node_id else {
        bail!("the hub lists no node of this app's: is `app=` on the node's line in its node-token file?");
    };

    let spawned = hub
        .spawn(SpawnRequest {
            node_id: node_id.clone(),
            cwd: config.root.join(&config.job).to_string_lossy().into_owned(),
            create: true,
            prompt: config.prompt.clone(),
            claude_token: Some(config.claude_token.clone()),
            labels: [("job".to_string(), config.job.clone())].into(),
            ..Default::default()
        })
        .await?
        .into_inner();
    if !spawned.ok {
        bail!("the spawn was refused: {}", spawned.error);
    }
    let turn = hub.collect_turn(&node_id, &spawned.session_id, 0).await?;
    if turn.end != "stopped" {
        bail!("the turn ended {} without a reply", turn.end);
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
        claude_token: var("APP_CLAUDE_TOKEN")?,
        job: std::env::var("APP_JOB").unwrap_or_else(|_| "example".into()),
        prompt: std::env::args().nth(1).context("the prompt is the first argument")?,
        claude: String::new(),
    };
    println!("{}", run(config).await?);
    Ok(())
}
