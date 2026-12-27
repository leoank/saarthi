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

/// Serves `app` to the programs of this user. Whose a connection is, is looked up as it is taken and before anything of it is
/// read, by a thread that does nothing else: Linux forgets it 40 ms after the program is gone, which may post and go.
pub async fn serve(listener: TcpListener, app: Router) -> std::io::Result<()> {
    let listener = listener.into_std()?;
    let (taken, connections) = mpsc::unbounded_channel();
    let alone = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let thread =
        std::thread::Builder::new().name("hook-port".into()).spawn(move || alone.block_on(take(listener, taken)))?;
    // Joined when this is over or dropped, after `connections` is gone, by which the thread ends: the port is free then.
    let _taking = Joins(Some(thread));
    let app = app.layer(axum::middleware::from_fn(ours_only));
    axum::serve(Taken { connections }, app.into_make_service_with_connect_info::<Caller>()).await
}

async fn take(listener: std::net::TcpListener, taken: mpsc::UnboundedSender<(std::net::TcpStream, Caller)>) {
    let Ok(mut listener) = TcpListener::from_std(listener) else { return };
    let tells = can_be_told().await;
    if !tells {
        tracing::warn!("the system does not say whose a connection is: every user of this machine can post hooks here");
    }
    loop {
        let (stream, from) = tokio::select! {
            () = taken.closed() => return,
            // As axum's own: what cannot be taken now is tried again.
            next = Listener::accept(&mut listener) => next,
        };
        let taken = taken.clone();
        let pass = move || {
            // Its own address here, which the listener's need not name.
            let caller = match stream.local_addr() {
                Ok(at) if tells => look(from, at),
                _ if tells => Caller::Gone,
                _ => Caller::Ours,
            };
            if let Ok(stream) = stream.into_std() {
                let _ = taken.send((stream, caller));
            }
        };
        // Linux forgets, and is asked for this one alone. A Mac forgets nothing, and its list takes longer than others who connect should
        // wait.
        if cfg!(target_os = "linux") {
            pass();
        } else {
            tokio::task::spawn_blocking(pass);
        }
    }
}

struct Joins(Option<std::thread::JoinHandle<()>>);

impl Drop for Joins {
    fn drop(&mut self) {
        let _ = self.0.take().map(std::thread::JoinHandle::join);
    }
}

/// Whose program has the other end of a connection.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Caller {
    Ours,
    Another,
    /// The system no longer knows whose it was.
    Gone,
}

/// The connections whose other end was looked up.
struct Taken {
    connections: mpsc::UnboundedReceiver<(std::net::TcpStream, Caller)>,
}

/// How long the end of a connection is kept from the server, which drops what it has not answered when it comes, even what it
/// has not begun with. Within it a hook is begun with, though who posted it is gone; one that is held is let go this much later.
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
    type Addr = Caller;

    async fn accept(&mut self) -> (Lingers, Caller) {
        while let Some((stream, caller)) = self.connections.recv().await {
            if let Ok(stream) = TcpStream::from_std(stream) {
                return (Lingers { stream, over: None }, caller);
            }
        }
        std::future::pending().await
    }

    fn local_addr(&self) -> std::io::Result<Caller> {
        Ok(Caller::Ours)
    }
}

impl Connected<IncomingStream<'_, Taken>> for Caller {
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
        Some(look(from.local_addr().ok()?, at) == Caller::Ours)
    };
    tried.await.unwrap_or(false)
}

/// Lets a request pass that a program of this user's sent. What cannot be told is refused: a stranger could post and go too.
async fn ours_only(ConnectInfo(caller): ConnectInfo<Caller>, request: Request, next: Next) -> Response {
    // A browser says where a page's request comes from, and lets every page post here. No harness has such a header.
    let page = ["origin", "sec-fetch-site"].iter().any(|name| request.headers().contains_key(*name));
    match caller {
        _ if page => tracing::warn!("refused what a web page sent to the hook port"),
        Caller::Ours => return next.run(request).await,
        Caller::Another => tracing::warn!("refused what another user of this machine sent to the hook port"),
        Caller::Gone => {
            tracing::warn!("lost a hook: its program was gone before the system could be asked whose it is")
        }
    }
    StatusCode::FORBIDDEN.into_response()
}

/// Whose program has the end `from` of a connection to `at` on this machine.
fn look(from: SocketAddr, at: SocketAddr) -> Caller {
    // SAFETY: it takes nothing and cannot fail.
    let me = unsafe { libc::geteuid() };
    match system::user(from, at) {
        Some(user) if user == me => Caller::Ours,
        Some(_) => Caller::Another,
        None => Caller::Gone,
    }
}

fn plain(at: SocketAddr) -> (IpAddr, u16) {
    (at.ip().to_canonical(), at.port())
}

#[cfg(target_os = "linux")]
mod system {
    use std::os::fd::{AsRawFd, FromRawFd};

    use super::*;

    /// The user of the socket with these ends, its own first. What is left of one whose program is gone has none once this side
    /// has said that it knows, 40 ms later, and before Linux 6.17 at once: it says 0, for root, and has no inode.
    pub fn user(from: SocketAddr, at: SocketAddr) -> Option<u32> {
        let (from, at) = (plain(from), plain(at));
        let (user, inode) = asked(from, at).or_else(|| (0..3).find_map(|_| listed(from, at)))?;
        (user != 0 || inode != 0).then_some(user)
    }

    /// The user and the inode by a question for this one (`sock_diag(7)`): an `inet_diag_req_v2`, answered by an `inet_diag_msg`.
    fn asked(from: (IpAddr, u16), at: (IpAddr, u16)) -> Option<(u32, u32)> {
        const SOCK_DIAG_BY_FAMILY: u16 = 20;
        const HEAD: usize = 16;
        let family = if from.0.is_ipv4() { libc::AF_INET } else { libc::AF_INET6 } as u8;
        let mut ask = Vec::with_capacity(HEAD + 56);
        ask.extend(72u32.to_ne_bytes());
        ask.extend(SOCK_DIAG_BY_FAMILY.to_ne_bytes());
        ask.extend((libc::NLM_F_REQUEST as u16).to_ne_bytes());
        ask.extend([0; 8]);
        // In every state.
        ask.extend([family, libc::IPPROTO_TCP as u8, 0, 0, 255, 255, 255, 255]);
        ask.extend(from.1.to_be_bytes());
        ask.extend(at.1.to_be_bytes());
        for ip in [from.0, at.0] {
            let mut four = [0; 16];
            match ip {
                IpAddr::V4(ip) => four[..4].copy_from_slice(&ip.octets()),
                IpAddr::V6(ip) => four = ip.octets(),
            }
            ask.extend(four);
        }
        // On any interface, and with no cookie of an answer before.
        ask.extend([0; 4]);
        ask.extend([255; 8]);
        let mut said = [0u8; 1024];
        // SAFETY: the descriptor is new and nobody else's; both buffers are as long as is said.
        let got = unsafe {
            let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, libc::NETLINK_SOCK_DIAG);
            let fd = (fd >= 0).then(|| std::os::fd::OwnedFd::from_raw_fd(fd))?;
            if libc::send(fd.as_raw_fd(), ask.as_ptr().cast(), ask.len(), 0) < 0 {
                return None;
            }
            // The answer is there when it was sent.
            libc::recv(fd.as_raw_fd(), said.as_mut_ptr().cast(), said.len(), libc::MSG_DONTWAIT)
        };
        let number = |at: usize| Some(u32::from_ne_bytes(said[at..at + 4].try_into().ok()?));
        let answers = got >= 88 && said[4..6] == SOCK_DIAG_BY_FAMILY.to_ne_bytes();
        answers.then(|| Some((number(HEAD + 64)?, number(HEAD + 68)?)))?
    }

    /// The same by `/proc/net/tcp`, which has every socket, where the system answers no such question. It is read while it
    /// changes, which can hide one.
    fn listed(from: (IpAddr, u16), at: (IpAddr, u16)) -> Option<(u32, u32)> {
        ["/proc/net/tcp", "/proc/net/tcp6"].iter().filter_map(|f| std::fs::read_to_string(f).ok()).find_map(|all| {
            all.lines().skip(1).find_map(|line| {
                let field: Vec<&str> = line.split_whitespace().take(10).collect();
                let its = field.len() == 10 && read(field[1]) == Some(from) && read(field[2]) == Some(at);
                its.then(|| Some((field[7].parse().ok()?, field[9].parse().ok()?)))?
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
    fn the_question_and_the_list_say_the_same() {
        // SAFETY: it takes nothing and cannot fail.
        let me = unsafe { libc::geteuid() };
        for here in ["127.0.0.1:0", "[::1]:0"] {
            let Ok(listener) = std::net::TcpListener::bind(here) else { continue };
            let at = listener.local_addr().unwrap();
            let from = std::net::TcpStream::connect(at).unwrap();
            let ends = (plain(from.local_addr().unwrap()), plain(at));
            let told = listed(ends.0, ends.1).unwrap();
            assert!(told.0 == me && told.1 != 0, "{here} {told:?}");
            assert_eq!(asked(ends.0, ends.1), Some(told), "{here}");
            // The other way round it is the end of the listener's, which nobody has taken.
            assert_ne!(asked(ends.1, ends.0), Some(told), "{here}");
        }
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

    pub fn user(from: SocketAddr, at: SocketAddr) -> Option<u32> {
        ends(&list(), (plain(from), plain(at)))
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
    pub fn user(_: super::SocketAddr, _: super::SocketAddr) -> Option<u32> {
        None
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
            assert_eq!(look(seen, at), Caller::Ours, "{here}");
            let mut other = seen;
            other.set_port(if seen.port() == 1 { 2 } else { 1 });
            assert_eq!((look(other, at), look(seen, other)), (Caller::Gone, Caller::Gone), "{here}");
            drop(from);
        }
    }
}
