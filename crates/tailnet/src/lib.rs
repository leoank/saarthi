//! Embedded tsnet for the hub and the node (ADR-0048): one tailnet identity inside this
//! process, through libtailscale's C API declared by hand (ADR-0015). It serves tonic over
//! connections accepted on the tailnet, dials the tailnet for tonic's client, and names
//! the peer behind an address from the identity's own status ([[EXP-20261112-rq8kgc]]).

mod ffi;

use std::io;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::task::{Context, Poll};

use anyhow::{Context as _, Result, bail};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::UnixStream;
use tokio::sync::mpsc;
use tokio_stream::Stream;
use tonic::transport::Uri;
use tonic::transport::server::Connected;

/// What an identity is started with.
#[derive(Clone, Debug)]
pub struct Options {
    /// The tailnet's name in saarthi's own records and logs.
    pub name: String,
    /// The node key and the rest of tsnet's state; created if missing.
    pub dir: PathBuf,
    /// The machine name on the tailnet, and so its MagicDNS name.
    pub hostname: String,
    /// The auth key, if any.
    pub authkey: Option<AuthKey>,
    /// The tailnet removes the machine soon after it goes offline: for tests.
    pub ephemeral: bool,
    /// How long a join may take before [`Tailnet::start`] gives up, or None to wait as long
    /// as tsnet does, saying in the log when it waits for a person, and to take a new auth key
    /// when one is there. A join the tailnet will not let through without a person (a login,
    /// an admin's approval) is given up within seconds either way when this is set. What was
    /// given up is left, and touches the state directory no more.
    pub give_up_after: Option<std::time::Duration>,
}

/// Where an identity's auth key comes from.
#[derive(Clone)]
pub enum AuthKey {
    /// A file, read on each start while it exists; it is needed only until the first
    /// join of a hub or a node, and again if the tailnet logs the identity out.
    File(PathBuf),
    /// The key itself, as the phone keeps it (ADR-0016).
    Value(String),
}

impl AuthKey {
    fn read(&self) -> io::Result<String> {
        let key = match self {
            AuthKey::File(p) => std::fs::read_to_string(p)?,
            AuthKey::Value(key) => key.clone(),
        };
        Ok(key.trim().to_string())
    }

    /// Whether there is a key to join with now: a file may be gone after the first join.
    pub fn is_there(&self) -> bool {
        match self {
            AuthKey::File(p) => p.exists(),
            AuthKey::Value(_) => true,
        }
    }
}

impl std::fmt::Debug for AuthKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthKey::File(p) => f.debug_tuple("File").field(p).finish(),
            AuthKey::Value(_) => f.write_str("Value(..)"),
        }
    }
}

/// How often [`Tailnet::logged_out`] looks.
const LOGIN_CHECK: std::time::Duration = std::time::Duration::from_secs(30);

/// How often a join without a limit looks whether it waits for a person.
const JOIN_CHECK: std::time::Duration = std::time::Duration::from_secs(5);

/// One tailnet identity. Dropping the last handle leaves the tailnet; a connection accepted on
/// it is a handle too, a listener is not.
pub struct Tailnet {
    name: String,
    sd: ffi::Server,
    closed: AtomicBool,
    listeners: Mutex<Vec<Weak<OwnedFd>>>,
}

impl std::fmt::Debug for Tailnet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tailnet").field("name", &self.name).finish()
    }
}

/// Where a connection accepted on a tailnet came from; tonic puts it in each request's
/// extensions.
#[derive(Clone, Debug)]
pub struct Remote {
    tailnet: Arc<Tailnet>,
    /// The caller's tailnet IP.
    pub addr: String,
}

impl Remote {
    pub fn tailnet_name(&self) -> &str {
        &self.tailnet.name
    }

    /// Who the tailnet says the caller is.
    pub async fn peer(&self) -> Option<Peer> {
        self.tailnet.whois(&self.addr).await
    }
}

/// Who holds a tailnet address, as the identity's own status names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub host: String,
    /// The owner's login, or the tags for a tagged machine.
    pub login: String,
}

impl std::fmt::Display for Peer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.host, self.login)
    }
}

/// Whether tsnet has already joined from `dir`: it keeps its node key in this file.
fn joined(dir: &Path) -> bool {
    dir.join("tailscaled.state").exists()
}

impl Tailnet {
    /// Joins the tailnet and waits until it is usable. The first join needs the auth key;
    /// later starts use the state in `dir`.
    pub async fn start(opts: Options) -> Result<Arc<Tailnet>> {
        Self::start_unless(opts, std::future::pending()).await
    }

    /// The same, until `left` ends: then the join is given up, however far it is.
    pub async fn start_unless(opts: Options, left: impl Future<Output = ()>) -> Result<Arc<Tailnet>> {
        let mut left = std::pin::pin!(left);
        loop {
            if let Some(joined) = Self::join(&opts, left.as_mut()).await? {
                return Ok(joined);
            }
        }
    }

    /// One try; None when it was left for another with a key that has come.
    async fn join(opts: &Options, mut left: Pin<&mut impl Future<Output = ()>>) -> Result<Option<Arc<Tailnet>>> {
        std::fs::create_dir_all(&opts.dir).with_context(|| format!("creating {}", opts.dir.display()))?;
        restrict(&opts.dir)?;
        // tsnet uses the key only when the identity has to log in: the first join, or
        // after the tailnet logged it out. A file may be gone after the first join.
        let authkey = match &opts.authkey {
            Some(key) => match key.read() {
                Ok(key) => Some(key),
                Err(_) if joined(&opts.dir) => None,
                Err(e) => return Err(e).with_context(|| format!("reading {key:?}")),
            },
            None if joined(&opts.dir) => None,
            None => bail!("tailnet {}: {} holds no state and no auth key was given", opts.name, opts.dir.display()),
        };
        // tsnet logs a lot; it goes to a file beside its state, not to ours.
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(opts.dir.join("tsnet.log"))
            .context("opening the tsnet log")?;
        let dir = opts.dir.to_str().context("the tailnet state path is not UTF-8")?;
        // Android gives tsnet no default place for its log state; the identities share
        // the directory above their own.
        #[cfg(target_os = "android")]
        if let Some(parent) = opts.dir.parent().and_then(|p| p.to_str()) {
            ffi::set_logs_dir(parent)?;
        }
        let sd = ffi::Server::new(dir, &opts.hostname, authkey.as_deref(), opts.ephemeral, log.into())
            .with_context(|| format!("tailnet {}", opts.name))?;
        let tailnet = Tailnet::over(opts.name.clone(), sd);
        let up = tailnet.clone();
        // A thread of its own, not the runtime's: this may never end, and a runtime waits for its own.
        let (done, mut joining) = tokio::sync::oneshot::channel();
        std::thread::Builder::new().name(format!("tailnet-up-{}", opts.name)).spawn(move || {
            let _ = done.send(up.sd.up());
        })?;
        match opts.give_up_after {
            None => {
                let mut said = None;
                loop {
                    tokio::select! {
                        r = &mut joining => {
                            r?.with_context(|| format!("joining tailnet {}", opts.name))?;
                            break;
                        }
                        _ = &mut left => {
                            tailnet.leave().await;
                            bail!("joining tailnet {}: left", opts.name);
                        }
                        _ = tokio::time::sleep(JOIN_CHECK) => {
                            let why = waits_for_a_person(&tailnet.sd);
                            if why == Some(LOG_IN)
                                && let Some(Ok(key)) = opts.authkey.as_ref().map(AuthKey::read)
                                && authkey.as_ref() != Some(&key)
                            {
                                tracing::info!(tailnet = %opts.name, "joining again with the auth key that is there now");
                                tailnet.leave().await;
                                return Ok(None);
                            }
                            if let Some(why) = why
                                && said != Some(why)
                            {
                                let key = if authkey.is_none() { "; there is no auth key to log in with" } else { "" };
                                tracing::error!(tailnet = %opts.name, "not on the tailnet: {why}{key}; waiting for it");
                                said = Some(why);
                            }
                        }
                    }
                }
            }
            Some(limit) => {
                let deadline = tokio::time::Instant::now() + limit;
                // When the tailnet first asked for a person, so a login with the key that is
                // already under way gets a moment to finish.
                let mut asked: Option<tokio::time::Instant> = None;
                loop {
                    tokio::select! {
                        r = &mut joining => {
                            r?.with_context(|| format!("joining tailnet {}", opts.name))?;
                            break;
                        }
                        _ = &mut left => {
                            tailnet.leave().await;
                            bail!("joining tailnet {}: left", opts.name);
                        }
                        _ = tokio::time::sleep(std::time::Duration::from_millis(500)) => {
                            if let Some(why) = waits_for_a_person(&tailnet.sd) {
                                let since = *asked.get_or_insert_with(tokio::time::Instant::now);
                                if since.elapsed() >= std::time::Duration::from_secs(3) {
                                    tailnet.leave().await;
                                    let anew = "; forget this device's tailnet identity and join with a new key";
                                    bail!("joining tailnet {}: {why}{}", opts.name, if why == LOG_IN { anew } else { "" });
                                }
                            } else {
                                asked = None;
                            }
                            if tokio::time::Instant::now() >= deadline {
                                tailnet.leave().await;
                                bail!("joining tailnet {}: no answer in {} s; the phone may be offline or the tailnet unreachable", opts.name, limit.as_secs());
                            }
                        }
                    }
                }
            }
        }
        tracing::info!(tailnet = %opts.name, hostname = %opts.hostname, ips = %tailnet.sd.ips().unwrap_or_default(), "on the tailnet");
        Ok(Some(tailnet))
    }

    fn over(name: String, sd: ffi::Server) -> Arc<Tailnet> {
        Arc::new(Tailnet { name, sd, closed: Default::default(), listeners: Default::default() })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The identity's tailnet addresses, comma-separated.
    pub fn ips(&self) -> String {
        self.sd.ips().unwrap_or_default()
    }

    /// Connections accepted on `port`, for tonic's `serve_with_incoming`. The stream ends
    /// when accepting fails or the identity is closed; it does not keep the identity, which
    /// the caller holds for as long as it serves. Dropping the stream frees the port.
    pub fn incoming(self: &Arc<Self>, port: u16) -> Result<Incoming> {
        let listener = Arc::new(self.sd.listen(&format!(":{port}"))?);
        let mut listeners = self.listeners.lock().unwrap();
        listeners.retain(|l| l.strong_count() > 0);
        listeners.push(Arc::downgrade(&listener));
        drop(listeners);
        let (tx, rx) = mpsc::channel(16);
        let incoming = Incoming { rx, listener: listener.clone() };
        let (me, name) = (Arc::downgrade(self), self.name.clone());
        let rt = tokio::runtime::Handle::current();
        // `tailscale_accept` blocks, so it gets a thread of its own.
        std::thread::Builder::new().name(format!("tailnet-accept-{}", self.name)).spawn(move || {
            let _rt = rt.enter();
            loop {
                let accepted = ffi::accept(&listener);
                let Some(tailnet) = me.upgrade() else { return };
                let conn = match accepted {
                    Ok((fd, addr)) => stream(fd).map(|io| Conn { io, remote: Remote { tailnet, addr } }),
                    Err(e) => {
                        if !tx.is_closed() && !tailnet.closed.load(Ordering::SeqCst) {
                            tracing::warn!(tailnet = %name, error = %format!("{e:#}"), "accepting stopped");
                        }
                        return;
                    }
                };
                if tx.blocking_send(conn).is_err() {
                    return;
                }
            }
        })?;
        Ok(incoming)
    }

    /// A TCP connection to `host:port` on the tailnet. Right after a start from saved
    /// state the name may not resolve yet; the caller retries as for any failed connect.
    pub async fn dial(self: &Arc<Self>, addr: &str) -> io::Result<UnixStream> {
        let me = self.clone();
        let addr = addr.to_string();
        let fd = tokio::task::spawn_blocking(move || me.sd.dial(&addr))
            .await
            .map_err(io::Error::other)?
            .map_err(|e| io::Error::other(format!("{e:#}")))?;
        stream(fd)
    }

    /// A connector for tonic's `Endpoint::connect_with_connector`: dials the endpoint's
    /// host and port on this tailnet.
    pub fn connector(
        self: &Arc<Self>,
    ) -> impl tower::Service<
        Uri,
        Response = TokioIo<UnixStream>,
        Error = io::Error,
        Future = impl Future<Output = io::Result<TokioIo<UnixStream>>> + Send,
    > + Clone
    + Send
    + 'static {
        let me = self.clone();
        tower::service_fn(move |uri: Uri| {
            let me = me.clone();
            async move {
                let host = uri.host().ok_or_else(|| io::Error::other("no host in the address"))?;
                let port = uri.port_u16().unwrap_or(80);
                Ok(TokioIo::new(me.dial(&format!("{host}:{port}")).await?))
            }
        })
    }

    /// Who holds `addr` on this tailnet, or None when the status does not name it.
    pub async fn whois(self: &Arc<Self>, addr: &str) -> Option<Peer> {
        let me = self.clone();
        let status = tokio::task::spawn_blocking(move || me.sd.status()).await.ok()?.ok()?;
        peer_in(&status, addr)
    }

    /// Returns once the tailnet has logged this identity out: its node key expired, or the
    /// machine was removed. tsnet then stays off the tailnet for good, whatever key it was
    /// started with; an identity closed and started again on the same state joins again with
    /// the key ([[EXP-20261224-hd4vct]]).
    pub async fn logged_out(self: &Arc<Self>) {
        loop {
            tokio::time::sleep(LOGIN_CHECK).await;
            let me = self.clone();
            let status = tokio::task::spawn_blocking(move || me.sd.status()).await;
            if status.is_ok_and(|s| s.is_ok_and(|s| s["BackendState"] == "NeedsLogin")) {
                return;
            }
        }
    }

    /// Leaves the tailnet now, whoever still holds a handle: two identities on one state
    /// displace each other ([[EXP-20261211-j444nn]]), so the old one goes before a new one
    /// starts.
    pub async fn leave(self: Arc<Self>) {
        let _ = tokio::task::spawn_blocking(move || self.close()).await;
    }

    fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        for listener in self.listeners.lock().unwrap().iter().filter_map(Weak::upgrade) {
            ffi::stop_listening(&listener);
        }
        self.sd.close();
    }
}

const LOG_IN: &str = "the tailnet wants this device to log in again: its auth key was not accepted (revoked, expired \
    or used up), its login expired or the device was removed";

/// Why a join is stuck waiting for a person, from tsnet's status: a login it cannot do with
/// the key it has, or an admin's approval. None while it is getting on with it.
fn waits_for_a_person(sd: &ffi::Server) -> Option<&'static str> {
    let status = sd.status().ok()?;
    match status["BackendState"].as_str()? {
        "NeedsLogin" if status["AuthURL"].as_str().is_some_and(|u| !u.is_empty()) => Some(LOG_IN),
        "NeedsMachineAuth" => Some("the tailnet's admin has to approve this device first"),
        _ => None,
    }
}

impl Drop for Tailnet {
    fn drop(&mut self) {
        self.close();
    }
}

/// The state holds the node key: only this user may read it.
fn restrict(dir: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
        .with_context(|| format!("restricting {}", dir.display()))
}

/// libtailscale's connections are stream sockets ([[EXP-20261112-rq8kgc]]).
fn stream(fd: OwnedFd) -> io::Result<UnixStream> {
    let s = std::os::unix::net::UnixStream::from(fd);
    s.set_nonblocking(true)?;
    UnixStream::from_std(s)
}

/// Finds `addr` among the peers of a `tailscale_status_json` document.
fn peer_in(status: &serde_json::Value, addr: &str) -> Option<Peer> {
    let ip = addr
        .parse::<std::net::SocketAddr>()
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| addr.trim_matches(['[', ']']).to_string());
    let peer = status["Peer"].as_object()?.values().find(|p| {
        p["TailscaleIPs"].as_array().is_some_and(|ips| ips.iter().any(|i| i.as_str() == Some(ip.as_str())))
    })?;
    let tags: Vec<&str> = peer["Tags"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).collect();
    let login = if tags.is_empty() {
        status["User"][peer["UserID"].to_string()]["LoginName"].as_str().unwrap_or_default().to_string()
    } else {
        tags.join(",")
    };
    Some(Peer { host: peer["HostName"].as_str().unwrap_or_default().to_string(), login })
}

/// Connections as they are accepted on a tailnet's port ([`Tailnet::incoming`]).
pub struct Incoming {
    rx: mpsc::Receiver<io::Result<Conn>>,
    listener: Arc<OwnedFd>,
}

impl Stream for Incoming {
    type Item = io::Result<Conn>;
    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.rx.poll_recv(cx)
    }
}

impl Drop for Incoming {
    fn drop(&mut self) {
        ffi::stop_listening(&self.listener);
    }
}

/// A connection accepted on a tailnet.
pub struct Conn {
    io: UnixStream,
    remote: Remote,
}

impl Connected for Conn {
    type ConnectInfo = Remote;
    fn connect_info(&self) -> Remote {
        self.remote.clone()
    }
}

impl AsyncRead for Conn {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_read(cx, buf)
    }
}

impl AsyncWrite for Conn {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.io).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio_stream::StreamExt;

    /// Held by a test that makes a server: libtailscale numbers them for the whole process.
    pub static HANDLES: Mutex<()> = Mutex::new(());

    /// A listener needs no join: tsnet listens before it is on the tailnet.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_listener_goes_with_its_stream_and_with_its_tailnet() {
        let dir = tempfile::tempdir().unwrap();
        let log = std::fs::File::create(dir.path().join("tsnet.log")).unwrap();
        let tailnet = {
            let _alone = HANDLES.lock().unwrap();
            let sd = ffi::Server::new(dir.path().to_str().unwrap(), "saarthi-test", None, true, log.into()).unwrap();
            sd.set_control_url("http://127.0.0.1:1").unwrap();
            Tailnet::over("test".into(), sd)
        };
        let ends = |mut incoming: Incoming| async move {
            tokio::time::timeout(std::time::Duration::from_secs(10), incoming.next()).await.expect("still listening")
        };

        // The port is taken for as long as the stream is there, and free soon after.
        let first = tailnet.incoming(7700).unwrap();
        assert!(tailnet.incoming(7700).is_err());
        drop(first);
        let mut again = tailnet.incoming(7700);
        for _ in 0..100 {
            if again.is_ok() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            again = tailnet.incoming(7700);
        }
        let incoming = again.expect("the port was never freed");

        // Nobody holds the tailnet but this: it leaves, and its listener with it.
        let listener = Arc::downgrade(&incoming.listener);
        assert_eq!(Arc::strong_count(&tailnet), 1, "a listener holds its tailnet");
        tokio::task::spawn_blocking(move || drop(tailnet)).await.unwrap();
        assert!(ends(incoming).await.is_none());
        while listener.upgrade().is_some() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }

    fn status() -> serde_json::Value {
        json!({
            "Peer": {
                "nodekey:a": {"HostName": "rogue", "TailscaleIPs": ["100.1.2.3", "fd7a::1"], "UserID": 7, "Tags": null},
                "nodekey:b": {"HostName": "ci", "TailscaleIPs": ["100.9.9.9"], "UserID": 8, "Tags": ["tag:ci", "tag:x"]}
            },
            "User": {"7": {"LoginName": "me@github"}, "8": {"LoginName": "tagged-devices"}}
        })
    }

    #[test]
    fn a_peer_is_named_by_its_address_with_or_without_a_port() {
        let want = Some(Peer { host: "rogue".into(), login: "me@github".into() });
        assert_eq!(peer_in(&status(), "100.1.2.3"), want);
        assert_eq!(peer_in(&status(), "100.1.2.3:52011"), want);
        assert_eq!(peer_in(&status(), "[fd7a::1]:7700"), want);
        assert_eq!(peer_in(&status(), "fd7a::1"), want);
    }

    #[test]
    fn a_tagged_peer_is_named_by_its_tags_and_a_stranger_not_at_all() {
        assert_eq!(peer_in(&status(), "100.9.9.9").unwrap().login, "tag:ci,tag:x");
        assert_eq!(peer_in(&status(), "100.4.4.4"), None);
        assert_eq!(peer_in(&json!({}), "100.1.2.3"), None);
    }

    #[tokio::test]
    async fn a_first_start_without_a_key_is_refused_before_touching_the_network() {
        let dir = tempfile::tempdir().unwrap();
        let err = Tailnet::start(Options {
            name: "home".into(),
            dir: dir.path().join("home"),
            hostname: "saarthi-test".into(),
            authkey: None,
            ephemeral: true,
            give_up_after: None,
        })
        .await
        .unwrap_err();
        assert!(format!("{err:#}").contains("no auth key"), "{err:#}");
    }

    /// Against Tailscale's control plane, so not in the default run: a join whose key the
    /// tailnet refuses, with a limit set, ends with why instead of waiting for ever.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs the network"]
    async fn a_refused_join_is_given_up_with_why() {
        let dir = tempfile::tempdir().unwrap();
        let started = std::time::Instant::now();
        let err = Tailnet::start(Options {
            name: "refused".into(),
            dir: dir.path().join("id"),
            hostname: "saarthi-refused-test".into(),
            authkey: Some(AuthKey::Value("tskey-auth-kNotARealKey-0000000000000000000000000000000000".into())),
            ephemeral: true,
            give_up_after: Some(std::time::Duration::from_secs(30)),
        })
        .await
        .expect_err("a made-up key is refused");
        let took = started.elapsed();
        eprintln!("given up after {took:?}: {err:#}");
        assert!(took < std::time::Duration::from_secs(35), "took {took:?}");
    }
}
