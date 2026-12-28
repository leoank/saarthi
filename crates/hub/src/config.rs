//! A hub from what it is configured with, the same for `saarthi-hub` and for every test of one.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::accounts::Accounts;
use crate::authz::{Authz, DEFAULT_POLICIES};
use crate::db::Db;
use crate::invites::Invites;
use crate::live::Live;
use crate::node_service::Hub;
use crate::notify::Notifier;
use crate::people::{self, Kind, SecretsKey};
use crate::tokens::Tokens;

pub struct Config {
    pub db: PathBuf,
    pub node_tokens: Tokens,
    pub client_tokens: Tokens,
    pub accounts: Accounts,
    /// Servers of the owner's own, each a provider of accounts (ADR-0108).
    pub servers: crate::servers::Servers,
    pub secrets_key: Option<SecretsKey>,
    /// The bootstrap policies in place of the built-in ones, and where they are from.
    pub policies: Option<(String, String)>,
    pub ntfy: Option<String>,
    /// The kinds of notification not to send.
    pub no_notify: Vec<String>,
    /// Another wait before a held request is alerted, and another least length of a turn that is.
    pub quiet: Option<(Duration, Duration)>,
    /// Where nodes' Claude API requests are relayed to.
    pub upstream: String,
    /// What its first person is called from now on; none for what they are called.
    pub owner: Option<String>,
    /// The admin page's origin, when the hub serves one.
    pub admin_origin: Option<reqwest::Url>,
    /// How the hub is called to whoever joins, where it is reached, and the file with its tailnet's key to hand out.
    pub invites: Invites,
}

impl Config {
    pub fn new(db: PathBuf, node_tokens: Tokens, client_tokens: Tokens) -> Self {
        Self {
            db,
            node_tokens,
            client_tokens,
            accounts: Accounts::default(),
            servers: Default::default(),
            secrets_key: None,
            policies: None,
            owner: None,
            ntfy: None,
            no_notify: Vec::new(),
            quiet: None,
            upstream: crate::claude_api::UPSTREAM.into(),
            admin_origin: None,
            invites: Invites::new("saarthi-hub".into(), None, None),
        }
    }
}

impl Hub {
    /// Opens the record and puts in force what it and the configuration say of who may do what.
    pub async fn build(cfg: Config) -> Result<Self> {
        let Config { node_tokens, client_tokens, accounts, .. } = cfg;
        if !client_tokens.apps().is_empty() {
            bail!("`app=` belongs on a node's line, in the node-token file, and not in the client-token file");
        }
        // A node embedded in an app (phase item 16) names the app's client.
        for (node, app) in node_tokens.apps() {
            if !client_tokens.names().contains(&app) {
                tracing::warn!(%node, %app, "the node-token file names an app with no line in the client-token file");
            }
        }
        if !Db::there(&cfg.db)? {
            tracing::warn!(db = %cfg.db.display(), "there is no record there: a new and empty one is begun");
        }
        let db = Db::open(&cfg.db).await?;
        // Who may do what (ADR-0081): the default policies, the owner with every client in the
        // client-token file as a device of theirs, and every node, session and account recorded.
        let (owner, was) = crate::owner::named(&db, cfg.owner.as_deref()).await?;
        client_tokens.belong_to(&owner);
        node_tokens.belong_to(&owner);
        let authz = Authz::of(
            &owner,
            DEFAULT_POLICIES,
            client_tokens.names().iter().map(String::as_str),
            accounts.names().iter().map(String::as_str),
        )?;
        // The people onboarded, the tokens added from the admin page beside the files' lines
        // (less those revoked), and the accounts sealed there (ADR-0082).
        people::load_people(&db, &authz).await?;
        people::load_tokens(&db, Kind::Client, &client_tokens, &authz).await?;
        people::load_tokens(&db, Kind::Node, &node_tokens, &authz).await?;
        let app_tokens = Tokens::default();
        people::load_tokens(&db, Kind::App, &app_tokens, &authz).await?;
        // Of those let out before this did it, and of lines that are gone from a token file.
        let names = |kind, of: &Tokens| of.names().into_iter().map(move |n| people::heard_as(kind, &n));
        let hear: Vec<_> = names(Kind::Client, &client_tokens).chain(names(Kind::App, &app_tokens)).collect();
        db.forget_endpoints(|client| !hear.iter().any(|h| h == client)).await?;
        crate::apps::tell(&db, &authz, "").await?;
        accounts.load(&db, cfg.secrets_key.as_ref(), &authz, &cfg.servers).await?;
        tracing::info!(names = ?accounts, "accounts");
        authz.fill(&db).await?;
        if let Some((text, source)) = &cfg.policies {
            if was != owner && !authz.is_person(&was) {
                crate::owner::is_not_named(text, source, &was)?;
            }
            authz.set_bootstrap(text, source)?;
        }
        // A stored policy that no longer fits keeps the hub from starting rather than going
        // unenforced: a forbid dropped would allow what it forbade.
        authz.load_stored(&db).await.with_context(|| {
            format!(
                "the stored policies; remove the one named with sqlite3 {} \"DELETE FROM policies WHERE id = '...'\"",
                cfg.db.display()
            )
        })?;
        authz.warn_of_members();
        authz.record_refusals(db.clone());
        let authz = Arc::new(authz);
        let mut notifier = Notifier::new(cfg.ntfy, db.clone(), cfg.no_notify).heard_by(authz.clone());
        if let Some((hold_alerts, long_turn)) = cfg.quiet {
            notifier = notifier.quiet(hold_alerts, long_turn);
        }
        let live = Live::new();
        let whose = {
            let authz = authz.clone();
            Arc::new(move |session: &str, by: &str| authz.person_for(session, by))
        };
        let decides = {
            let authz = authz.clone();
            Arc::new(move |person: &str| authz.decides(person))
        };
        db.knows(crate::labels::People { whose: whose.clone(), decides });
        let missed = db.file_what_was_missed().await?;
        for k in db.sessions_of(&missed).await? {
            authz.set_session(&k.session.node_id, &k.session)?;
        }
        Ok(Self {
            notifier: Arc::new(notifier),
            activity: crate::activity::Activity::new(db.clone()),
            secrets_key: cfg.secrets_key.map(Arc::new),
            quotas: crate::quotas::Quotas::load(db.clone(), live.clone(), whose).await?,
            db,
            node_tokens: Arc::new(node_tokens),
            client_tokens: Arc::new(client_tokens),
            app_tokens: Arc::new(app_tokens),
            authz,
            accounts: Arc::new(accounts),
            servers: cfg.servers,
            asks_servers: crate::servers::client(),
            claude_api: Arc::new(crate::claude_api::ClaudeApi::new(&cfg.upstream)),
            live,
            changing: Default::default(),
            once: Default::default(),
            starting: Default::default(),
            invites: Arc::new(cfg.invites),
            admin_origin: cfg.admin_origin.map(|o| o.origin().ascii_serialization()),
        })
    }
}
