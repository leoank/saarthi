//! What a sandboxed session reaches of the internet when its profile has a list (ADR-0105, rule 5): the node carries each
//! connection itself, so it resolves the name, looks at the address that it dials, and tells what it refused.
//!
//! How a connection comes to the node is a system's own: on macOS by a proxy a session on a loopback port, the one address that
//! its sandbox may dial, with a password that it alone is told ([`proxy`]); on Linux by the node's sockets inside the box
//! (`inside`). All that is decided and told is in [`Way`], whichever it came by. The Claude API is no part of it: that goes by the session's own socket (`claude_api`).

mod hello;
#[cfg(target_os = "linux")]
pub mod inside;
mod log;
mod proxy;
pub mod rules;

use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use log::Log;
pub use log::{Line, Told, What, all, dir};
pub use proxy::reach;
use rules::{Closed, Host, Rules, Verdict};

use crate::outbox::Outbox;

/// How long the addresses of a host may take to answer, all of them together.
const DIAL: Duration = Duration::from_secs(20);

/// The most connections that a session has at once: each is two descriptors of the node's.
const MOST: usize = 256;

/// The way out of one session, which ends when this is dropped, and with it all that goes through it.
pub struct Egress {
    #[cfg(target_os = "linux")]
    way: Arc<Way>,
    /// The proxy's port and password, where there is one.
    proxy: Option<(u16, String)>,
    tasks: std::sync::Mutex<Vec<tokio::task::JoinHandle<()>>>,
}

impl Drop for Egress {
    fn drop(&mut self) {
        self.tasks.lock().unwrap().iter().for_each(|t| t.abort());
    }
}

impl std::fmt::Debug for Egress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Egress")
    }
}

/// Whose way out it is.
pub struct Whose<'a> {
    pub id: &'a str,
    pub profile: &'a str,
    pub cwd: &'a Path,
    pub state_dir: &'a Path,
}

impl Egress {
    pub async fn start(rules: Rules, whose: Whose<'_>, outbox: Outbox) -> std::io::Result<Self> {
        let cwd = whose.cwd.to_string_lossy();
        let log = Log::new(outbox, whose.id, &dir(whose.state_dir), whose.profile, &cwd, rules.audit)?;
        let way = Arc::new(Way { rules, log: log.clone(), room: Arc::new(tokio::sync::Semaphore::new(MOST)) });
        let mut tasks = vec![tokio::spawn(log.keep())];
        let mut proxy = None;
        if cfg!(target_os = "macos") {
            let password = uuid::Uuid::new_v4().simple().to_string();
            let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
            proxy = Some((listener.local_addr()?.port(), password.clone()));
            tasks.push(tokio::spawn(proxy::serve(listener, way.clone(), password)));
        }
        Ok(Self {
            #[cfg(target_os = "linux")]
            way,
            proxy,
            tasks: tasks.into(),
        })
    }

    pub fn port(&self) -> Option<u16> {
        self.proxy.as_ref().map(|(port, _)| *port)
    }

    /// Opens it to the box that these namespaces are of, before anything of the session runs there.
    #[cfg(target_os = "linux")]
    pub fn open(&self, user: &impl std::os::fd::AsRawFd, net: &impl std::os::fd::AsRawFd) -> std::io::Result<()> {
        let tasks = inside::open(self.way.clone(), user, net)?;
        self.tasks.lock().unwrap().extend(tasks);
        Ok(())
    }

    /// What tells a session's programs of it. `reach` is the program that ssh goes through it by.
    pub fn env(&self, reach: Option<&Path>) -> Vec<(String, String)> {
        // On Linux nothing needs to be told.
        let Some((port, password)) = &self.proxy else { return Vec::new() };
        let url = format!("http://s:{password}@127.0.0.1:{port}");
        let names = ["http_proxy", "https_proxy", "all_proxy", "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"];
        let mut env: Vec<(String, String)> = names.iter().map(|n| (n.to_string(), url.clone())).collect();
        // node's own fetch looks at them when it is told to.
        env.push(("NODE_USE_ENV_PROXY".into(), "1".into()));
        if let Some(reach) = reach {
            let reach = reach.display();
            env.push(("GIT_SSH_COMMAND".into(), format!("ssh -o 'ProxyCommand=\"{reach}\" reach %h %p'")));
        }
        env
    }
}

/// What every connection of a session goes through.
struct Way {
    rules: Rules,
    log: Arc<Log>,
    room: Arc<tokio::sync::Semaphore>,
}

/// Has `one` take each connection of `listener`, as many at once as a session may have. Those that are open go with this.
async fn each<F: Future<Output = ()> + Send + 'static>(
    listener: TcpListener,
    way: Arc<Way>,
    one: impl Fn(TcpStream, Arc<Way>) -> F,
) {
    let mut open = tokio::task::JoinSet::new();
    loop {
        let conn = tokio::select! {
            conn = listener.accept() => conn,
            Some(_) = open.join_next() => continue,
        };
        let Ok((conn, _)) = conn else {
            // Out of descriptors, as a rule: some will be free.
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        // One waits here and the others in the kernel, or a session could take every descriptor that the node may have.
        let Ok(room) = way.room.clone().acquire_owned().await else { return };
        let one = one(conn, way.clone());
        open.spawn(async move {
            let _room = room;
            one.await;
        });
    }
}

impl Way {
    /// Connects to `host`, as the program inside wrote it, or says why not in words for that program.
    async fn dial(&self, host: &str, port: u16) -> Result<(TcpStream, Host), String> {
        let parsed = match Host::parse(host) {
            Ok(h) => h,
            // Of what is no host there is nothing to be let through.
            Err(why) => {
                let short: String = host.chars().filter(|c| c.is_ascii_graphic()).take(80).collect();
                self.log.told(format!("{short}:{port}"), &short, &Verdict::Refused(why.clone()), None).await;
                return Err(why);
            }
        };
        let (to, name) = (format!("{parsed}:{port}"), parsed.to_string());
        let mut verdict = self.rules.decide(&parsed, port);
        if let (Verdict::Refused(why), false) = (&verdict, self.rules.audit) {
            self.log.told(to.clone(), &name, &verdict, None).await;
            return Err(format!("{to} is refused by the sandbox: {why}"));
        }
        let addrs: Vec<IpAddr> = match &parsed {
            Host::Addr(a) => vec![*a],
            Host::Name(n) => match tokio::time::timeout(DIAL, tokio::net::lookup_host((n.as_str(), port))).await {
                Ok(Ok(all)) => all.map(|a| a.ip().to_canonical()).collect(),
                other => {
                    let why = match other {
                        Ok(Err(e)) => format!("its name was not found: {e}"),
                        _ => "its name was not found in time".into(),
                    };
                    self.log.told(to.clone(), &name, &verdict, Some(why.clone())).await;
                    return Err(format!("{to}: {why}"));
                }
            },
        };
        // Those addresses alone are dialled that were looked at here: a name may have others the next moment.
        let (mut open, mut shut) = (Vec::new(), None);
        for a in addrs {
            let never = matches!(rules::closed(a), Some(Closed::Never(_)));
            let why = match is_ours(a) {
                true => Some(format!("its address {a} is this machine's own, closed to every sandbox")),
                false => self.rules.closed(a, port),
            };
            match why {
                // An audit lets through what an open network would, which this machine is not.
                Some(why) if never || is_ours(a) || !self.rules.audit => shut = Some(why),
                Some(why) => {
                    verdict = Verdict::Refused(why);
                    open.push(a);
                }
                None => open.push(a),
            }
        }
        if open.is_empty() {
            let why = shut.unwrap_or_else(|| "its name has no address".into());
            self.log.told(to.clone(), &name, &Verdict::Refused(why.clone()), None).await;
            return Err(format!("{to} is refused by the sandbox: {why}"));
        }
        let first = async {
            let mut last = None;
            for a in open {
                match TcpStream::connect(SocketAddr::new(a, port)).await {
                    Ok(s) => return Ok(s),
                    Err(e) => last = Some(e),
                }
            }
            Err(last.expect("one was tried"))
        };
        let why = match tokio::time::timeout(DIAL, first).await {
            Ok(Ok(s)) => {
                let _ = s.set_nodelay(true);
                self.log.told(to, &name, &verdict, None).await;
                return Ok((s, parsed));
            }
            Ok(Err(e)) => e.to_string(),
            Err(_) => "it did not answer in time".into(),
        };
        self.log.told(to.clone(), &name, &verdict, Some(why.clone())).await;
        Err(format!("{to}: {why}"))
    }

    /// Carries what goes between a program and `host` until both have ended it. TLS that asks for another name than one on
    /// the list goes no further.
    async fn carry(
        &self,
        mut from: impl AsyncRead + Unpin,
        mut back: impl AsyncWrite + Unpin,
        up: TcpStream,
        host: &Host,
        port: u16,
    ) {
        let (mut up_from, mut up_to) = up.into_split();
        let out = async {
            let (mut hello, mut sent, mut buf) = (hello::Reader::default(), Vec::new(), vec![0; 16 << 10]);
            loop {
                match hello.read(&sent) {
                    hello::Said::More => {}
                    hello::Said::Other => break,
                    said => {
                        if let Err(why) = self.asks_for(said, host, port) {
                            let host = host.to_string();
                            self.log.told(format!("{host}:{port}"), &host, &Verdict::Refused(why), None).await;
                            if !self.rules.audit {
                                return Err(());
                            }
                        }
                        break;
                    }
                }
                let n = from.read(&mut buf).await.map_err(|_| ())?;
                if n == 0 {
                    break;
                }
                sent.extend_from_slice(&buf[..n]);
            }
            up_to.write_all(&sent).await.map_err(|_| ())?;
            tokio::io::copy(&mut from, &mut up_to).await.map_err(|_| ())?;
            let _ = up_to.shutdown().await;
            Ok(())
        };
        let into = async {
            tokio::io::copy(&mut up_from, &mut back).await.map_err(|_| ())?;
            let _ = back.shutdown().await;
            Ok(())
        };
        let _ = tokio::try_join!(out, into);
    }

    /// Whether the name that a TLS connection asks for is on the list, when it was the name of `host` that let it out.
    fn asks_for(&self, said: hello::Said, host: &Host, port: u16) -> Result<(), String> {
        let hello::Said::Tls(name) = said else { return Err("its TLS begins in no way that is known".into()) };
        let (Host::Name(host), Some(name)) = (host, name) else { return Ok(()) };
        let asked = Host::parse(&name).map_err(|why| format!("its TLS asks for a name that is none: {why}"))?;
        match self.rules.decide(&asked, port) {
            _ if asked == Host::Name(host.clone()) => Ok(()),
            Verdict::Allowed(_) => Ok(()),
            Verdict::Refused(_) => Err(format!("its TLS asks for {asked}, which is not on this profile's list")),
        }
    }
}

/// Whether an address is one of this machine's: from it, the kernel would answer itself. Nothing is sent.
fn is_ours(a: IpAddr) -> bool {
    let any: IpAddr = if a.is_ipv4() { [0; 4].into() } else { [0u16; 8].into() };
    let asked = std::net::UdpSocket::bind((any, 0)).and_then(|s| {
        s.connect((a, 9))?;
        Ok(s.local_addr()?.ip().to_canonical())
    });
    asked.is_ok_and(|from| from == a)
}
