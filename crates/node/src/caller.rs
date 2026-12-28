//! Who is at the other end of a connection to the hook port (ADR-0115): only this user's programs may post there, and no web
//! page in their browser. The system says whose program has the other end ([[EXP-20261226-sazn08]]), so no hook has a word in it.

use std::collections::HashSet;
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
    serve_by(listener, app, look).await
}

/// The two ends of a connection, that of its caller first.
type Between = (SocketAddr, SocketAddr);

/// Says of each connection whose program has its first end.
type Look = fn(&[Between]) -> Vec<Caller>;

async fn serve_by(listener: TcpListener, app: Router, look: Look) -> std::io::Result<()> {
    let listener = listener.into_std()?;
    let (taken, connections) = mpsc::unbounded_channel();
    let alone = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let thread = std::thread::Builder::new()
        .name("hook-port".into())
        .spawn(move || alone.block_on(take(listener, taken, look)))?;
    // Joined when this is over or dropped, after `connections` is gone, by which the thread ends: the port is free then.
    let _taking = Joins(Some(thread));
    let app = app.layer(axum::middleware::from_fn(ours_only));
    axum::serve(Taken { connections }, app.into_make_service_with_connect_info::<Caller>()).await
}

async fn take(
    listener: std::net::TcpListener,
    taken: mpsc::UnboundedSender<(std::net::TcpStream, Caller)>,
    look: Look,
) {
    let Ok(mut listener) = TcpListener::from_std(listener) else { return };
    let over = taken.clone();
    let tells = can_be_told().await;
    if !tells {
        tracing::warn!("the system does not say whose a connection is: every user of this machine can post hooks here");
    }
    #[cfg(target_os = "macos")]
    if tells {
        tokio::spawn(others_are_told(system::users));
    }
    let (waits, waiting) = std::sync::mpsc::channel::<(TcpStream, SocketAddr)>();
    let answer = move |some: Vec<(TcpStream, SocketAddr)>| {
        // Its own address here, which the listener's need not name.
        let (some, ends): (Vec<_>, Vec<_>) = some
            .into_iter()
            .filter_map(|(stream, from)| Some(((from, stream.local_addr().ok()?), stream)))
            .map(|(e, s)| (s, e))
            .unzip();
        let callers = if tells { look(&ends) } else { vec![Caller::Ours; ends.len()] };
        for (stream, caller) in some.into_iter().zip(callers) {
            // One that was broken off while it was looked for has left its port to anybody.
            let caller = if tells && stream.peer_addr().is_err() { Caller::Untold } else { caller };
            if let Ok(stream) = stream.into_std() {
                let _ = taken.send((stream, caller));
            }
        }
    };
    // Linux forgets, and is asked for each alone as it is taken. A Mac forgets nothing, and its look takes longer than others who
    // connect should wait: one thread does it, for all at once that came since it began with the last. So whoever makes many
    // connections has one core busy, and keeps nobody waiting for longer than two looks.
    if !cfg!(target_os = "linux") {
        let answer = answer.clone();
        tokio::task::spawn_blocking(move || {
            while let Ok(first) = waiting.recv() {
                answer(std::iter::once(first).chain(waiting.try_iter()).collect());
            }
        });
    }
    loop {
        let next = tokio::select! {
            () = over.closed() => return,
            // As axum's own: what cannot be taken now is tried again.
            next = Listener::accept(&mut listener) => next,
        };
        if cfg!(target_os = "linux") {
            answer(vec![next]);
        } else {
            let _ = waits.send(next);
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
    /// The system does not say whose: its program is gone, or it does not tell this one of others.
    Untold,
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
        Some(look(&[(from.local_addr().ok()?, at)]) == [Caller::Ours])
    };
    tried.await.unwrap_or(false)
}

/// What the system told of a connection that another program made.
#[cfg(target_os = "macos")]
#[derive(Debug, PartialEq)]
enum Told {
    Listed,
    /// Its program names it, when it is asked.
    Held,
    Nothing,
}

/// Says in the log when the system tells this node of its own connections alone, as macOS 27 does to some programs: tried with a
/// program that every Mac has. Nothing is opened by it, whatever comes of it.
#[cfg(target_os = "macos")]
async fn others_are_told(users: fn(&[Between]) -> Vec<Option<u32>>) {
    match tried(users, |pid| system::sockets(pid).collect()).await {
        Some(Told::Nothing) => tracing::error!(
            "the system does not tell this node whose the connections of other programs are: every hook is refused, so \
             sessions here ask nobody through saarthi and have no question tool"
        ),
        Some(Told::Held) => {
            tracing::info!("the system lists no connection of another program: each program is asked")
        }
        Some(Told::Listed) | None => {}
    }
}

/// Of the very program that is started here: who else connects has no part in it. None when nothing could be tried.
#[cfg(target_os = "macos")]
async fn tried(users: fn(&[Between]) -> Vec<Option<u32>>, sockets: fn(i32) -> Vec<(End, End)>) -> Option<Told> {
    let listener = TcpListener::bind("127.0.0.1:0").await.ok()?;
    let at = listener.local_addr().ok()?;
    let mut other = tokio::process::Command::new("/usr/bin/curl");
    // `-q` first: without what the person has in ~/.curlrc.
    other.args(["-q", "-s", "-m", "60", "--noproxy", "*", &format!("http://{at}/")]).kill_on_drop(true);
    let mut other = other.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).spawn().ok()?;
    let pid = other.id()? as i32;
    // It is held by not being answered. Any may be its own of those that come.
    let (mut came, mut held) = (Vec::new(), Vec::new());
    let until = tokio::time::Instant::now() + Duration::from_secs(20);
    while tokio::time::Instant::now() < until {
        while let Ok(Ok((stream, from))) = tokio::time::timeout(Duration::from_millis(50), listener.accept()).await {
            came.push((from, at));
            held.push(stream);
            if came.len() > 100 {
                return None;
            }
        }
        let its = tokio::task::spawn_blocking(move || sockets(pid)).await.ok()?;
        if let Some((from, _)) = its.into_iter().find(|(_, to)| *to == plain(at)) {
            let listed = users(&[(from.into(), at)]) != [None];
            return Some(if listed { Told::Listed } else { Told::Held });
        }
        // SAFETY: it takes nothing and cannot fail.
        let me = unsafe { libc::geteuid() };
        if users(&came).contains(&Some(me)) {
            return Some(Told::Listed);
        }
        if other.try_wait().ok()?.is_some() {
            return None;
        }
    }
    (!came.is_empty()).then_some(Told::Nothing)
}

/// Lets a request pass that a program of this user's sent. What cannot be told is refused: a stranger could post and go too.
async fn ours_only(ConnectInfo(caller): ConnectInfo<Caller>, request: Request, next: Next) -> Response {
    // A browser says where a page's request comes from, and lets every page post here. No harness has such a header.
    let page = ["origin", "sec-fetch-site"].iter().any(|name| request.headers().contains_key(*name));
    match caller {
        _ if page => tracing::warn!("refused what a web page sent to the hook port"),
        Caller::Ours => return next.run(request).await,
        Caller::Another => tracing::warn!("refused what another user of this machine sent to the hook port"),
        Caller::Untold => {
            tracing::warn!(
                "refused a hook, as the system does not say whose program sent it: that is gone, or the system does not \
                 tell of it"
            )
        }
    }
    StatusCode::FORBIDDEN.into_response()
}

/// Whose programs have the callers' ends of these connections to this machine.
fn look(all: &[Between]) -> Vec<Caller> {
    whose(system::users(all), all)
}

/// By the users that the system named for them. Where it named none, one of this user's programs may be found to hold it.
fn whose(users: Vec<Option<u32>>, all: &[Between]) -> Vec<Caller> {
    // SAFETY: it takes nothing and cannot fail.
    let me = unsafe { libc::geteuid() };
    // Of all of them at once, and only where it is wanted.
    let held = if users.contains(&None) { system::held(me) } else { Default::default() };
    let whose = |(user, (from, at)): (Option<u32>, &Between)| match user {
        Some(user) if user == me => Caller::Ours,
        Some(_) => Caller::Another,
        None if held.contains(&(plain(*from), plain(*at))) => Caller::Ours,
        None => Caller::Untold,
    };
    users.into_iter().zip(all).map(whose).collect()
}

/// An address and a port, however it is written.
type End = (IpAddr, u16);

fn plain(at: SocketAddr) -> End {
    (at.ip().to_canonical(), at.port())
}

#[cfg(target_os = "linux")]
mod system {
    use std::os::fd::{AsRawFd, FromRawFd};

    use super::*;

    pub fn users(all: &[Between]) -> Vec<Option<u32>> {
        all.iter().map(|(from, at)| user(*from, *at)).collect()
    }

    /// The system says it of every program alike.
    pub fn held(_: u32) -> HashSet<(End, End)> {
        HashSet::new()
    }

    /// The user of the socket with these ends, its own first. What is left of one whose program is gone has none once this side
    /// has said that it knows, 40 ms later, and before Linux 6.17 at once: it says 0, for root, and has no inode.
    fn user(from: SocketAddr, at: SocketAddr) -> Option<u32> {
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
    use std::collections::HashMap;

    use super::*;

    /// The list that `netstat` reads, of every socket with its user, which stays when its program is gone. No public header has
    /// it: each part begins with its length and its kind, and the next begins on eight bytes; `spikes/45-hook-port/peer.c`
    /// reads it too. Should a system come to have another, [`super::can_be_told`] finds that out.
    const LIST: &std::ffi::CStr = c"net.inet.tcp.pcblist_n";
    const SOCKET: u32 = 0x01;
    const USER: usize = 64;
    const ENDS: u32 = 0x10;
    const LISTED_ENDS: Ends = Ends { version: 44, own: (64, 18), theirs: (48, 16) };

    pub fn users(all: &[Between]) -> Vec<Option<u32>> {
        let listed = listed(&list());
        all.iter().map(|(from, at)| listed.get(&(plain(*from), plain(*at))).copied()).collect()
    }

    /// The ends, its own first, of each socket that a program of `user`'s has open, by `libproc.h`: each of them is asked for its
    /// sockets, 3 ms for 550 programs. The list knows those that are gone too, and so goes before it; macOS 27 gives some
    /// programs their own connections alone, by a rule that is not known ([[EXP-20261228-r1475x]]).
    pub fn held(user: u32) -> HashSet<(End, End)> {
        programs(user).into_iter().flat_map(sockets).collect()
    }

    const OF_A_USER: u32 = 4; // PROC_UID_ONLY
    const A_SOCKET: u32 = 2; // PROX_FDTYPE_SOCKET
    const ITS_SOCKET: i32 = 3; // PROC_PIDFDSOCKETINFO
    /// `struct socket_fdinfo` of `sys/proc_info.h`, and what is read of it.
    const SOCKET_INFO: usize = 792;
    const SOCKET_KIND: usize = 256;
    const TCP: u32 = 2; // SOCKINFO_TCP
    const TCP_ENDS: Ends = Ends { version: 288, own: (312, 268), theirs: (296, 264) };

    /// What `ask` writes, in as many parts as there are: it says how many bytes, given room for them.
    fn told<T: Copy>(ask: impl Fn(*mut libc::c_void, i32) -> i32) -> Vec<T> {
        let one = size_of::<T>();
        let mut all: Vec<T> = Vec::with_capacity(ask(std::ptr::null_mut(), 0).max(0) as usize / one + 32);
        loop {
            let room = all.capacity() * one;
            let got = ask(all.as_mut_ptr().cast(), room as i32).max(0) as usize;
            if got < room {
                // SAFETY: that many were written, each of them whole.
                unsafe { all.set_len(got / one) };
                return all;
            }
            // There may be more by now.
            all.reserve(all.capacity() * 2);
        }
    }

    fn programs(user: u32) -> Vec<i32> {
        // SAFETY: `to` has room for `size` bytes, or is null.
        told(|to, size| unsafe { libc::proc_listpids(OF_A_USER, user, to, size) })
    }

    /// The ends of a program's TCP sockets, its own first.
    pub fn sockets(pid: i32) -> impl Iterator<Item = (End, End)> {
        // SAFETY: as above.
        let open = told::<libc::proc_fdinfo>(move |to, size| unsafe {
            libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, to, size)
        });
        open.into_iter().filter(|fd| fd.proc_fdtype == A_SOCKET).filter_map(move |fd| {
            let mut info = [0u8; SOCKET_INFO];
            // SAFETY: `info` is as long as is said.
            let got = unsafe {
                libc::proc_pidfdinfo(pid, fd.proc_fd, ITS_SOCKET, info.as_mut_ptr().cast(), SOCKET_INFO as i32)
            };
            let kind = u32::from_ne_bytes(info[SOCKET_KIND..SOCKET_KIND + 4].try_into().ok()?);
            (got as usize == SOCKET_INFO && kind == TCP).then(|| TCP_ENDS.of(&info))?
        })
    }

    /// Where a socket's two ends stand in what the system says of it: the address in sixteen bytes, of which an IPv4 one has
    /// the last four, and the port in two. One that is neither has no ends any more: it was reset, its program has it open still,
    /// and an IPv6 one shows those that it had, which may be another's by now.
    struct Ends {
        version: usize,
        own: (usize, usize),
        theirs: (usize, usize),
    }

    impl Ends {
        fn of(&self, part: &[u8]) -> Option<(End, End)> {
            let v4 = match part.get(self.version)? & 3 {
                0 => return None,
                version => version & 1 == 1,
            };
            let end = |(address, port): (usize, usize)| {
                let ip: [u8; 16] = part.get(address..address + 16)?.try_into().ok()?;
                let last: [u8; 4] = ip[12..].try_into().ok()?;
                let ip = if v4 { last.into() } else { IpAddr::from(ip).to_canonical() };
                Some((ip, u16::from_be_bytes(part.get(port..port + 2)?.try_into().ok()?)))
            };
            Some((end(self.own)?, end(self.theirs)?))
        }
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

    /// The user of each socket in the list, by its ends, its own first.
    fn listed(all: &[u8]) -> HashMap<(End, End), u32> {
        let number = |at: usize| Some(u32::from_ne_bytes(all.get(at..at + 4)?.try_into().ok()?));
        let after = |at: usize, len: u32| at + (len as usize).next_multiple_of(8);
        let (mut users, mut ends) = (HashMap::new(), None);
        let mut walk = || {
            let mut at = after(0, number(0)?);
            loop {
                let (len, kind) = (number(at)?, number(at + 4)?);
                let part = all.get(at..at + len as usize).filter(|p| p.len() >= 8)?;
                match kind {
                    ENDS => ends = LISTED_ENDS.of(part),
                    SOCKET => {
                        if let Some(ends) = ends.take() {
                            users.entry(ends).or_insert(number(at + USER)?);
                        }
                    }
                    _ => {}
                }
                at = after(at, len);
            }
        };
        // It has no other end than that of the list.
        let _: Option<()> = walk();
        users
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod system {
    use super::*;

    pub fn users(all: &[Between]) -> Vec<Option<u32>> {
        vec![None; all.len()]
    }

    pub fn held(_: u32) -> HashSet<(End, End)> {
        HashSet::new()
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

    #[cfg(target_os = "macos")]
    fn holds(user: u32, from: SocketAddr, at: SocketAddr) -> bool {
        system::held(user).contains(&(plain(from), plain(at)))
    }

    /// Whoever makes many connections has one look done for all that wait, and not one for each beside the others.
    #[cfg(target_os = "macos")]
    #[tokio::test(flavor = "multi_thread")]
    async fn one_look_is_done_at_a_time_for_all_that_wait() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        static AT_ONCE: AtomicUsize = AtomicUsize::new(0);
        static MOST: AtomicUsize = AtomicUsize::new(0);
        static LOOKS: AtomicUsize = AtomicUsize::new(0);
        let slow: Look = |all| {
            MOST.fetch_max(AT_ONCE.fetch_add(1, SeqCst) + 1, SeqCst);
            LOOKS.fetch_add(1, SeqCst);
            std::thread::sleep(Duration::from_millis(50));
            AT_ONCE.fetch_sub(1, SeqCst);
            vec![Caller::Ours; all.len()]
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        let app = Router::new().route("/", axum::routing::get(|| async { "heard" }));
        tokio::spawn(serve_by(listener, app, slow));
        let mut all = tokio::task::JoinSet::new();
        for _ in 0..100 {
            all.spawn(async move {
                let (mut to, mut said) = (TcpStream::connect(at).await.unwrap(), String::new());
                to.write_all(b"GET / HTTP/1.1\r\nHost: h\r\nConnection: close\r\n\r\n").await.unwrap();
                to.read_to_string(&mut said).await.unwrap();
                said
            });
        }
        assert!(all.join_all().await.iter().all(|said| said.ends_with("\r\n\r\nheard")));
        let (most, looks) = (MOST.load(SeqCst), LOOKS.load(SeqCst));
        assert!(most == 1 && looks < 50, "{looks} looks, {most} at once");
    }

    /// The trial by another program says what is so, whoever connects beside it.
    #[cfg(target_os = "macos")]
    #[tokio::test(flavor = "multi_thread")]
    async fn what_is_told_of_another_program_is_found_out() {
        let sockets = |pid| system::sockets(pid).collect();
        assert_eq!(tried(system::users, sockets).await, Some(Told::Listed));
        assert_eq!(tried(|all| vec![None; all.len()], sockets).await, Some(Told::Held));
        assert_eq!(tried(system::users, |_| Vec::new()).await, Some(Told::Listed));
    }

    /// As on macOS 27, whose list may have no connection of another program for this one. That system is played here:
    /// nothing is ever found in the list.
    #[cfg(target_os = "macos")]
    const HIDES: Look = |all| whose(vec![None; all.len()], all);

    #[cfg(target_os = "macos")]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_hook_of_another_program_is_heard_where_the_list_does_not_have_it() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        let app = Router::new().route("/hook", axum::routing::post(|body: String| async move { body }));
        tokio::spawn(serve_by(listener, app, HIDES));
        let posts = async |more: &[&str]| {
            let mut it = tokio::process::Command::new("/usr/bin/curl");
            it.args(["-s", "-w", " %{http_code}", "-d", "heard"]).args(more).arg(format!("http://{at}/hook"));
            String::from_utf8(it.output().await.unwrap().stdout).unwrap()
        };
        for _ in 0..20 {
            assert_eq!(posts(&[]).await, "heard 200");
        }
        assert_eq!(posts(&["-H", "Origin: http://x"]).await, " 403", "a page is refused all the same");
    }

    /// Nobody but who has it open is found to: not by another user's programs, nor by the node's own end, which has the two the
    /// other way round, nor once it is closed.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_connection_is_held_by_the_programs_of_its_user_alone() {
        // SAFETY: it takes nothing and cannot fail.
        let me = unsafe { libc::geteuid() };
        for here in ["127.0.0.1:0", "[::1]:0", "[::ffff:127.0.0.1]:0"] {
            let Ok(listener) = TcpListener::bind(here).await else { continue };
            let at = listener.local_addr().unwrap();
            let mut other = tokio::process::Command::new("/usr/bin/curl");
            let to = format!("http://{}/", SocketAddr::from(plain(at)));
            let mut other = other.args(["-s", "-g", "-m", "60", &to]).kill_on_drop(true).spawn().unwrap();
            let (taken, from) = listener.accept().await.unwrap();
            assert!(holds(me, from, at), "{here}");
            assert_eq!(system::users(&[(from, at)]), [Some(me)], "{here}: as the list says");
            for stranger in [0, me + 1] {
                assert!(!holds(stranger, from, at), "{here}");
            }
            let mut third = from;
            third.set_port(if from.port() == 1 { 2 } else { 1 });
            assert_eq!(
                HIDES(&[(third, at), (from, at), (from, third)]),
                [Caller::Untold, Caller::Ours, Caller::Untold],
                "{here}"
            );
            other.kill().await.unwrap();
            assert!(!holds(me, from, at), "{here}: its program is gone");
            drop(taken);
        }
    }

    /// A program that keeps a connection which was reset has nothing of whoever connects from its port after it.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_connection_that_was_reset_is_held_by_nobody() {
        use std::io::{BufRead, Write};
        use std::os::fd::AsRawFd;
        // SAFETY: it takes nothing and cannot fail.
        let me = unsafe { libc::geteuid() };
        for here in ["127.0.0.1:0", "[::1]:0"] {
            let listener = std::net::TcpListener::bind(here).unwrap();
            let at = listener.local_addr().unwrap();
            // Its port, and each time that it is told to go on, that it has.
            let keeps = "exec 3<>/dev/tcp/$0/$1; read; read <&3; echo x; read";
            let mut other = std::process::Command::new("/bin/bash");
            other.args(["-c", keeps, &at.ip().to_string(), &at.port().to_string()]);
            other.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped());
            let mut other = other.stderr(std::process::Stdio::null()).spawn().unwrap();
            let (taken, from) = listener.accept().unwrap();
            assert!(holds(me, from, at), "{here}");
            let hard = libc::linger { l_onoff: 1, l_linger: 0 };
            // SAFETY: `hard` is as long as is said.
            let set = unsafe {
                let len = size_of::<libc::linger>() as u32;
                libc::setsockopt(taken.as_raw_fd(), libc::SOL_SOCKET, libc::SO_LINGER, (&raw const hard).cast(), len)
            };
            assert_eq!(set, 0);
            drop(taken);
            other.stdin.as_mut().unwrap().write_all(b"\n").unwrap();
            let mut said = String::new();
            std::io::BufReader::new(other.stdout.as_mut().unwrap()).read_line(&mut said).unwrap();
            assert_eq!(said, "x\n", "{here}: it has it open still");
            assert!(!holds(me, from, at), "{here}");
            other.kill().unwrap();
            other.wait().unwrap();
        }
    }

    #[tokio::test]
    async fn a_program_of_this_user_is_told_from_a_connection_that_is_none() {
        assert!(can_be_told().await);
        for here in ["127.0.0.1:0", "[::1]:0"] {
            let Ok(listener) = tokio::net::TcpListener::bind(here).await else { continue };
            let at = listener.local_addr().unwrap();
            let from = tokio::net::TcpStream::connect(at).await.unwrap();
            let (_taken, seen) = listener.accept().await.unwrap();
            assert_eq!(look(&[(seen, at)]), [Caller::Ours], "{here}");
            let mut other = seen;
            other.set_port(if seen.port() == 1 { 2 } else { 1 });
            assert_eq!(
                look(&[(other, at), (seen, other), (seen, at)]),
                [Caller::Untold, Caller::Untold, Caller::Ours],
                "{here}"
            );
            drop(from);
        }
    }
}
