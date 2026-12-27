//! Who is at the other end of a connection to the hook port (ADR-0115): only this user's programs may post there, and no web
//! page in their browser. The system says whose program has the other end ([[EXP-20261226-sazn08]]), so no hook has a word in it.

use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use axum::Router;
use axum::extract::connect_info::Connected;
use axum::extract::{ConnectInfo, Request};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::serve::{IncomingStream, Listener};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

/// Serves `app` to the programs of this user. Whose a connection is, is looked up as it is taken, each beside the others, and
/// before anything of it is read, as a program may post and be gone.
pub async fn serve(listener: TcpListener, app: Router) -> std::io::Result<()> {
    let tells = can_be_told().await;
    if !tells {
        tracing::warn!("the system does not say whose a connection is: every user of this machine can post hooks here");
    }
    let (taken, connections) = mpsc::channel(64);
    let mut listener = listener;
    let taking = tokio::spawn(async move {
        loop {
            // As axum's own: what cannot be taken now is tried again.
            let (stream, from) = Listener::accept(&mut listener).await;
            let taken = taken.clone();
            tokio::spawn(async move {
                // Its own address here, which the listener's need not name.
                let ours = match stream.local_addr() {
                    Ok(at) if tells => is_ours(from, at).await,
                    _ => !tells,
                };
                let _ = taken.send((stream, Ours(ours))).await;
            });
        }
    });
    // Nobody else takes any once this is over.
    let _taking = Aborts(taking);
    let app = app.layer(axum::middleware::from_fn(ours_only));
    axum::serve(Taken { connections }, app.into_make_service_with_connect_info::<Ours>()).await
}

struct Aborts(tokio::task::JoinHandle<()>);

impl Drop for Aborts {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Whether a connection is a program's of this user.
#[derive(Debug, Clone, Copy)]
struct Ours(bool);

/// The connections whose other end was looked up.
struct Taken {
    connections: mpsc::Receiver<(TcpStream, Ours)>,
}

/// How long the end of a connection is kept from the server, which drops what it has not answered when it comes, even what it
/// has not begun with. A hook is taken in within it, though who posted it is gone; one that is held is let go this much later.
const LINGER: Duration = Duration::from_secs(1);

/// A connection whose end is told [`LINGER`] after it came.
struct Lingers {
    stream: TcpStream,
    over: Option<Pin<Box<tokio::time::Sleep>>>,
}

impl AsyncRead for Lingers {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, to: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        if self.over.is_none() {
            let had = to.filled().len();
            ready!(Pin::new(&mut self.stream).poll_read(cx, to))?;
            if to.filled().len() > had || to.remaining() == 0 {
                return Poll::Ready(Ok(()));
            }
        }
        self.over.get_or_insert_with(|| Box::pin(tokio::time::sleep(LINGER))).as_mut().poll(cx).map(Ok)
    }
}

impl AsyncWrite for Lingers {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, from: &[u8]) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(cx, from)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

impl Listener for Taken {
    type Io = Lingers;
    type Addr = Ours;

    async fn accept(&mut self) -> (Lingers, Ours) {
        match self.connections.recv().await {
            Some((stream, ours)) => (Lingers { stream, over: None }, ours),
            None => std::future::pending().await,
        }
    }

    fn local_addr(&self) -> std::io::Result<Ours> {
        Ok(Ours(true))
    }
}

impl Connected<IncomingStream<'_, Taken>> for Ours {
    fn connect_info(stream: IncomingStream<'_, Taken>) -> Self {
        *stream.remote_addr()
    }
}

/// Whether the system lets this node know its callers, tried on a connection of its own. One that it cannot tell of anybody
/// (an app in a sandbox of its own) would shut everybody out.
async fn can_be_told() -> bool {
    let tried = async {
        let listener = TcpListener::bind("127.0.0.1:0").await.ok()?;
        let at = listener.local_addr().ok()?;
        let from = TcpStream::connect(at).await.ok()?;
        Some(is_ours(from.local_addr().ok()?, at).await)
    };
    tried.await.unwrap_or(false)
}

/// Lets a request pass that a program of this user's sent. What cannot be told is refused: a stranger who holds many
/// connections open could bring that about.
async fn ours_only(ConnectInfo(Ours(ours)): ConnectInfo<Ours>, request: Request, next: Next) -> Response {
    // A browser says where a page's request comes from, and lets every page post here. No harness has such a header.
    let page = ["origin", "sec-fetch-site"].iter().any(|name| request.headers().contains_key(*name));
    if ours && !page {
        return next.run(request).await;
    }
    tracing::warn!(page, "refused what another user of this machine, or a web page, sent to the hook port");
    StatusCode::FORBIDDEN.into_response()
}

/// Whether the end `from` of a connection to `at` on this machine is a program's of this user.
async fn is_ours(from: SocketAddr, at: SocketAddr) -> bool {
    // The lists are read while they change, which can hide an entry once.
    let look = move || (0..3).any(|_| system::has(from, at));
    tokio::task::spawn_blocking(look).await.unwrap_or(false)
}

fn plain(at: SocketAddr) -> (IpAddr, u16) {
    (at.ip().to_canonical(), at.port())
}

#[cfg(target_os = "linux")]
mod system {
    use super::*;

    /// `/proc/net/tcp` has every socket of this network with its user. One that no program has any more keeps it since Linux
    /// 6.17; before, it says 0, for root, and has no inode.
    pub fn has(from: SocketAddr, at: SocketAddr) -> bool {
        // SAFETY: it takes nothing and cannot fail.
        let me = unsafe { libc::geteuid() };
        ["/proc/net/tcp", "/proc/net/tcp6"].iter().filter_map(|f| std::fs::read_to_string(f).ok()).any(|all| {
            all.lines().skip(1).any(|line| {
                let field: Vec<&str> = line.split_whitespace().take(10).collect();
                field.len() == 10
                    && read(field[1]) == Some(plain(from))
                    && read(field[2]) == Some(plain(at))
                    && field[7].parse() == Ok(me)
                    && (me != 0 || field[9] != "0")
            })
        })
    }

    /// An address as it is written there, `0100007F:1E61`: each four bytes of it as a number of this machine's.
    fn read(text: &str) -> Option<(IpAddr, u16)> {
        let (ip, port) = text.split_once(':')?;
        let words = (0..ip.len() / 8).map(|i| u32::from_str_radix(ip.get(i * 8..i * 8 + 8)?, 16).ok());
        let bytes: Vec<u8> = words.collect::<Option<Vec<u32>>>()?.into_iter().flat_map(u32::to_ne_bytes).collect();
        let ip = match bytes.len() {
            4 => IpAddr::from(<[u8; 4]>::try_from(bytes).ok()?),
            _ => IpAddr::from(<[u8; 16]>::try_from(bytes).ok()?).to_canonical(),
        };
        Some((ip, u16::from_str_radix(port, 16).ok()?))
    }

    #[test]
    fn an_address_is_read() {
        if cfg!(target_endian = "little") {
            let here = Some((IpAddr::from([127, 0, 0, 1]), 7777));
            assert_eq!(read("0100007F:1E61"), here);
            assert_eq!(read("0000000000000000FFFF00000100007F:1E61"), here);
            assert_eq!(read("x"), None);
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;

    /// The list that `netstat` reads, of every socket with its user, which stays when its program is gone. No public header has
    /// it: each part begins with its length and its kind, and the next begins on eight bytes; `spikes/45-hook-port/peer.c`
    /// reads it too. Should a system come to have another, [`super::can_be_told`] finds that out.
    const LIST: &std::ffi::CStr = c"net.inet.tcp.pcblist_n";
    const SOCKET: u32 = 0x01;
    const USER: usize = 64;
    const ENDS: u32 = 0x10;
    const THEIR_PORT: usize = 16;
    const OWN_PORT: usize = 18;
    const VERSION: usize = 44;
    const THEIR_ADDRESS: usize = 48;
    const OWN_ADDRESS: usize = 64;

    pub fn has(from: SocketAddr, at: SocketAddr) -> bool {
        // SAFETY: it takes nothing and cannot fail.
        let me = unsafe { libc::geteuid() };
        ends(&list(), (plain(from), plain(at))) == Some(me)
    }

    fn list() -> Vec<u8> {
        let ask = |to: *mut libc::c_void, size: &mut usize| {
            // SAFETY: `to` has room for `size` bytes, or is null.
            unsafe { libc::sysctlbyname(LIST.as_ptr(), to, size, std::ptr::null_mut(), 0) }
        };
        let mut size = 0;
        if ask(std::ptr::null_mut(), &mut size) != 0 {
            return Vec::new();
        }
        // Some more, for those that come meanwhile.
        size += size / 4 + 4096;
        let mut all = vec![0; size];
        let done = ask(all.as_mut_ptr().cast(), &mut size) == 0;
        all.truncate(if done { size } else { 0 });
        all
    }

    /// The user of the socket with these ends, its own first.
    fn ends(all: &[u8], wanted: ((IpAddr, u16), (IpAddr, u16))) -> Option<u32> {
        let number = |at: usize| Some(u32::from_ne_bytes(all.get(at..at + 4)?.try_into().ok()?));
        let after = |at: usize, len: u32| at + (len as usize).next_multiple_of(8);
        let mut at = after(0, number(0)?);
        let mut found = false;
        loop {
            let (len, kind) = (number(at)?, number(at + 4)?);
            let part = all.get(at..at + len as usize).filter(|p| p.len() >= 8)?;
            match kind {
                ENDS => {
                    let end = |address: usize, port: usize| {
                        let ip: [u8; 16] = part.get(address..address + 16)?.try_into().ok()?;
                        let v4: [u8; 4] = ip[12..].try_into().ok()?;
                        let ip = if part[VERSION] & 1 == 1 { v4.into() } else { IpAddr::from(ip).to_canonical() };
                        Some((ip, u16::from_be_bytes([part[port], part[port + 1]])))
                    };
                    found = (end(OWN_ADDRESS, OWN_PORT)?, end(THEIR_ADDRESS, THEIR_PORT)?) == wanted;
                }
                SOCKET if found => return number(at + USER),
                _ => {}
            }
            at = after(at, len);
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod system {
    pub fn has(_: super::SocketAddr, _: super::SocketAddr) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "macos")]
    use std::sync::Arc;

    use super::*;

    /// Posts the end of a session to the port in `POST_TO` and is gone at once, without its answer.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "a program of the test beside it"]
    fn posts_and_goes() {
        use std::io::Write;
        let body = format!(r#"{{"hook_event_name":"SessionEnd","session_id":"s{}","cwd":"/w"}}"#, std::process::id());
        let head = format!("POST /hook HTTP/1.1\r\nHost: h\r\nContent-Length: {}\r\n\r\n", body.len());
        let mut to = std::net::TcpStream::connect(std::env::var("POST_TO").unwrap()).unwrap();
        to.write_all((head + &body).as_bytes()).unwrap();
        // SAFETY: it ends this program, which has nothing to clean up.
        unsafe { libc::_exit(0) }
    }

    /// Linux forgets whose a socket was before 6.17; there `nix/boxes.nix` tries it on a kernel that is known.
    #[cfg(target_os = "macos")]
    #[tokio::test(flavor = "multi_thread")]
    async fn who_goes_at_once_is_heard() {
        let dir = tempfile::tempdir().unwrap();
        let (outbox, mut rx) = crate::outbox::Outbox::new(64);
        tokio::spawn(async move { while rx.recv().await.is_some() {} });
        let sessions =
            crate::sessions::Sessions::new(dir.path().into(), outbox.clone(), Duration::from_millis(500), Vec::new());
        let sessions = Arc::new(sessions);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        let app = crate::hooks::router(outbox, sessions.clone(), None);
        tokio::spawn(serve(listener, app));
        let me = std::env::current_exe().unwrap();
        for _ in 0..200 {
            let mut it = tokio::process::Command::new(&me);
            it.args(["--exact", "caller::tests::posts_and_goes", "--ignored"]).env("POST_TO", at.to_string());
            it.stdout(std::process::Stdio::null()).status().await.unwrap();
        }
        let all = async {
            while sessions.snapshot().await.len() < 200 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let heard = tokio::time::timeout(Duration::from_secs(30), all).await;
        assert!(heard.is_ok(), "{} of 200", sessions.snapshot().await.len());
    }

    #[tokio::test]
    async fn a_program_of_this_user_is_told_from_a_connection_that_is_none() {
        assert!(can_be_told().await);
        for here in ["127.0.0.1:0", "[::1]:0"] {
            let Ok(listener) = tokio::net::TcpListener::bind(here).await else { continue };
            let at = listener.local_addr().unwrap();
            let from = tokio::net::TcpStream::connect(at).await.unwrap();
            let (_taken, seen) = listener.accept().await.unwrap();
            assert!(is_ours(seen, at).await, "{here}");
            let mut other = seen;
            other.set_port(if seen.port() == 1 { 2 } else { 1 });
            assert!(!is_ours(other, at).await && !is_ours(seen, other).await, "{here}");
            drop(from);
        }
    }
}
