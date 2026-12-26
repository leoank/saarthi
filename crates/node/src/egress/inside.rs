//! The way in on Linux: sockets of the node's inside the box's own network namespace, which has nothing else
//! ([[EXP-20261226-7bbc2e]]). Every address there is the box's own, and the node listens on each port of the list at all of them.
//! A resolver of the node's gives each name on the list an address, so the address that was dialled says which name is meant.
//! Nobody in the box can take the ports, the resolver's place or the route, as the box has no right over its namespace.
//!
//! For an audit the box has an open network, and the node only looks on: which names were found at which addresses, and where
//! a connection went.

use std::collections::HashMap;
use std::io::{Error, Result};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::sync::{Arc, Mutex};

use tokio::io::unix::AsyncFd;

use super::Way;
use super::rules::{Host, Verdict};

/// Where the box finds its resolver.
pub const RESOLVER: Ipv4Addr = Ipv4Addr::new(169, 254, 1, 1);

/// The first of the addresses that stand for names, of a range that is nobody's, and how many are given out.
const FIRST: Ipv4Addr = Ipv4Addr::new(198, 18, 0, 1);
const NAMES: usize = 4096;

const LOOPBACK: libc::c_int = 1;

/// The names by the addresses that stand for them, or, in an audit, at which they were found.
#[derive(Default)]
struct Names {
    by: HashMap<IpAddr, String>,
    of: HashMap<String, Ipv4Addr>,
}

impl Names {
    /// The address of `name`, a new one while there are any.
    fn address(&mut self, name: &str) -> Option<Ipv4Addr> {
        if let Some(a) = self.of.get(name) {
            return Some(*a);
        }
        if self.of.len() == NAMES {
            return None;
        }
        let a = Ipv4Addr::from(u32::from(FIRST) + self.of.len() as u32);
        self.of.insert(name.into(), a);
        self.by.insert(a.into(), name.into());
        Some(a)
    }

    fn at(&self, a: IpAddr) -> Host {
        self.by.get(&a).map_or(Host::Addr(a), |n| Host::Name(n.clone()))
    }
}

struct Sockets {
    listeners: Vec<TcpListener>,
    resolver: Option<std::net::UdpSocket>,
    packets: OwnedFd,
}

/// Opens the way out of the box whose namespaces these are, before anything of it runs. For an audit it has another, and
/// is watched.
pub(super) fn open(way: Arc<Way>, user: &impl AsRawFd, net: &impl AsRawFd) -> Result<Vec<tokio::task::JoinHandle<()>>> {
    let looks_on = way.rules.audit;
    let ports = if looks_on { Vec::new() } else { way.rules.ports() };
    let sockets = made_there(user.as_raw_fd(), net.as_raw_fd(), &ports, looks_on)?;
    let names = Arc::new(Mutex::new(Names::default()));
    let mut tasks = Vec::new();
    for listener in sockets.listeners {
        listener.set_nonblocking(true)?;
        let listener = tokio::net::TcpListener::from_std(listener)?;
        tasks.push(tokio::spawn(accept(listener, way.clone(), names.clone())));
    }
    if let Some(socket) = sockets.resolver {
        socket.set_nonblocking(true)?;
        tasks.push(tokio::spawn(resolve(tokio::net::UdpSocket::from_std(socket)?, way.clone(), names.clone())));
    }
    // SAFETY: nothing closes or replaces it while it is there.
    let packets = unsafe { AsyncFd::register(sockets.packets)? };
    tasks.push(tokio::spawn(watch(packets, way, names, ports, looks_on)));
    Ok(tasks)
}

async fn accept(listener: tokio::net::TcpListener, way: Arc<Way>, names: Arc<Mutex<Names>>) {
    super::each(listener, way, move |mut conn, way| {
        let names = names.clone();
        async move {
            let Ok(to) = conn.local_addr() else { return };
            // To the box itself, where nobody listens on it.
            if to.ip().is_loopback() {
                return;
            }
            let host = names.lock().unwrap().at(to.ip());
            if let Ok((up, host)) = way.dial(&host.to_string(), to.port()).await {
                let _ = conn.set_nodelay(true);
                let (from, back) = conn.split();
                way.carry(from, back, up, &host, to.port()).await;
            }
        }
    })
    .await;
}

/// Answers what the box asks for names, of which none is asked of anybody else here.
async fn resolve(socket: tokio::net::UdpSocket, way: Arc<Way>, names: Arc<Mutex<Names>>) {
    let mut buf = [0; 1500];
    loop {
        let Ok((n, from)) = socket.recv_from(&mut buf).await else { continue };
        let Some(q) = Question::read(&buf[..n]) else { continue };
        let (found, why) = match (Host::parse(&q.name), way.rules.knows(&q.name)) {
            (Ok(Host::Name(name)), true) => match names.lock().unwrap().address(&name) {
                Some(a) => (Some(a), ""),
                None => (None, "it asks for more names than are told apart"),
            },
            _ => (None, "it is not on this profile's list"),
        };
        if found.is_none() {
            way.log.told(q.name.clone(), &q.name, &Verdict::Refused(why.into()), None).await;
        }
        let _ = socket.send_to(&q.answer(found), from).await;
    }
}

/// A question of a resolver's, and its bytes for the answer.
#[derive(Debug, PartialEq)]
struct Question {
    /// In small letters, with no dot at its end.
    name: String,
    kind: u16,
    id: [u8; 2],
    asked: Vec<u8>,
}

const A: u16 = 1;
const AAAA: u16 = 28;

fn two(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

/// The name that begins at `at`, and where it ends. No pointers: a question has none.
fn name_at(b: &[u8], mut at: usize) -> Option<(String, usize)> {
    let mut name = String::new();
    loop {
        let len = usize::from(*b.get(at)?);
        at += 1;
        if len == 0 {
            return Some((name, at));
        }
        // Letters that would read as another name, a dot among them, make it none.
        let label = b.get(at..at + len).filter(|_| len < 64 && name.len() < 254)?;
        if !label.iter().all(|c| c.is_ascii_alphanumeric() || b"-_".contains(c)) {
            return None;
        }
        if !name.is_empty() {
            name.push('.');
        }
        name.extend(label.iter().map(|c| c.to_ascii_lowercase() as char));
        at += len;
    }
}

impl Question {
    fn read(b: &[u8]) -> Option<Self> {
        // A query of the usual kind, with one question.
        if *b.get(2)? & 0xf8 != 0 || two(b, 4)? != 1 {
            return None;
        }
        let (name, at) = name_at(b, 12)?;
        Some(Self { name, kind: two(b, at)?, id: [b[0], b[1]], asked: b.get(12..at + 4)?.to_vec() })
    }

    fn answer(&self, found: Option<Ipv4Addr>) -> Vec<u8> {
        // There is no such name; or there is, and only an IPv4 address of it.
        let a = found.filter(|_| self.kind == A);
        let code = if found.is_some() { 0 } else { 3 };
        let mut out = vec![self.id[0], self.id[1], 0x81, 0x80 | code, 0, 1, 0, a.is_some().into(), 0, 0, 0, 0];
        out.extend_from_slice(&self.asked);
        if let Some(a) = a {
            out.extend_from_slice(&[0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4]);
            out.extend_from_slice(&a.octets());
        }
        out
    }
}

/// The addresses that an answer has, and the name that was asked for.
fn found(b: &[u8]) -> Option<(String, Vec<IpAddr>)> {
    if b.get(2)? & 0x80 == 0 || two(b, 4)? != 1 {
        return None;
    }
    let (name, at) = name_at(b, 12)?;
    let (mut at, mut all) = (at + 4, Vec::new());
    for _ in 0..two(b, 6)? {
        // Whose record it is, a pointer as a rule: an alias on the way is not told apart.
        while *b.get(at)? != 0 && b[at] < 0xc0 {
            at += 1 + usize::from(b[at]);
        }
        at += if b[at] == 0 { 1 } else { 2 };
        let (kind, len) = (two(b, at)?, usize::from(two(b, at + 8)?));
        let data = b.get(at + 10..at + 10 + len)?;
        match (kind, len) {
            (A, 4) => all.push(IpAddr::from(<[u8; 4]>::try_from(data).ok()?)),
            (AAAA, 16) => all.push(IpAddr::from(<[u8; 16]>::try_from(data).ok()?)),
            _ => {}
        }
        at += 10 + len;
    }
    Some((name, all))
}

/// What a packet says of where its program goes.
#[derive(Debug, PartialEq)]
enum Packet<'a> {
    /// The first of a connection.
    Begins(SocketAddr),
    Udp {
        from: SocketAddr,
        to: SocketAddr,
        data: &'a [u8],
    },
}

fn packet(b: &[u8]) -> Option<Packet<'_>> {
    let (kind, from, to, rest): (u8, IpAddr, IpAddr, &[u8]) = match b.first()? >> 4 {
        4 => {
            let at = |i: usize| Some(IpAddr::from(<[u8; 4]>::try_from(b.get(i..i + 4)?).ok()?));
            // Not a piece of one that is not its first.
            if two(b, 6)? & 0x1fff != 0 {
                return None;
            }
            (*b.get(9)?, at(12)?, at(16)?, b.get(usize::from(b[0] & 15) * 4..)?)
        }
        6 => {
            let at = |i: usize| Some(IpAddr::from(<[u8; 16]>::try_from(b.get(i..i + 16)?).ok()?));
            (*b.get(6)?, at(8)?, at(24)?, b.get(40..)?)
        }
        _ => return None,
    };
    let (from, to) = (SocketAddr::new(from, two(rest, 0)?), SocketAddr::new(to, two(rest, 2)?));
    match kind {
        // SYN and not ACK.
        6 if rest.get(13)? & 0x12 == 2 => Some(Packet::Begins(to)),
        17 => Some(Packet::Udp { from, to, data: rest.get(8..)? }),
        _ => None,
    }
}

/// Tells what goes nowhere: what the box sends to an address or a port where the node does not listen. In an audit, where
/// everything goes.
async fn watch(socket: AsyncFd<OwnedFd>, way: Arc<Way>, names: Arc<Mutex<Names>>, listening: Vec<u16>, looks_on: bool) {
    // A name, of the resolver that the box has.
    let asks = |to: SocketAddr| to.port() == 53 && (looks_on || to.ip() == IpAddr::from(RESOLVER));
    let mut buf = [0; 1500];
    loop {
        let Ok(mut ready) = socket.readable().await else { return };
        let Ok(got) = ready.try_io(|s| receive(s.as_raw_fd(), &mut buf)) else { continue };
        let Ok((n, outgoing, device)) = got else { continue };
        // On the loopback each packet comes twice; on another device it is the box's when it goes out.
        let answer = looks_on && !outgoing;
        if looks_on == (device == LOOPBACK) || (outgoing && !looks_on) {
            continue;
        }
        let Some(packet) = packet(&buf[..n]) else { continue };
        let quiet = |a: IpAddr| a.is_loopback() || a.is_multicast() || a == IpAddr::from(Ipv4Addr::BROADCAST);
        match packet {
            Packet::Udp { from, data, .. } if answer && from.port() == 53 => {
                if let Some((name, all)) = found(data) {
                    let mut names = names.lock().unwrap();
                    if names.by.len() + all.len() <= NAMES {
                        names.by.extend(all.into_iter().map(|a| (a.to_canonical(), name.clone())));
                    }
                }
            }
            _ if answer => {}
            Packet::Begins(to) if !quiet(to.ip()) && !listening.contains(&to.port()) => {
                let (ip, port) = (to.ip().to_canonical(), to.port());
                let host = names.lock().unwrap().at(ip);
                let mut verdict = way.rules.decide(&host, port);
                if let (true, Verdict::Allowed(_), Some(why)) = (looks_on, &verdict, way.rules.closed(ip, port)) {
                    verdict = Verdict::Refused(why);
                }
                way.log.told(format!("{host}:{port}"), &host.to_string(), &verdict, None).await;
            }
            Packet::Udp { from, to, .. } if !quiet(to.ip()) && from.port() != 53 && !asks(to) => {
                let host = names.lock().unwrap().at(to.ip().to_canonical());
                // Only counted: a program that tries QUIC goes on by TCP.
                let why = Verdict::Refused("UDP has no way out of a sandbox with a list".into());
                way.log.count(format!("{host}:{} by UDP", to.port()), &why, None);
            }
            _ => {}
        }
    }
}

/// How long a packet is, whether the box's side sent it, and over which device.
fn receive(fd: RawFd, buf: &mut [u8]) -> Result<(usize, bool, libc::c_int)> {
    // SAFETY: the buffers are as long as is said, and the address is only read when the call filled it.
    unsafe {
        let mut from: libc::sockaddr_ll = std::mem::zeroed();
        let mut len = size_of::<libc::sockaddr_ll>() as libc::socklen_t;
        let (at, addr) = (buf.as_mut_ptr().cast(), (&raw mut from).cast());
        match libc::recvfrom(fd, at, buf.len(), libc::MSG_DONTWAIT, addr, &mut len) {
            n if n < 0 => Err(Error::last_os_error()),
            n => Ok((n as usize, from.sll_pkttype == libc::PACKET_OUTGOING, from.sll_ifindex)),
        }
    }
}

/// `local 0.0.0.0/0 dev lo`: every address is the box's own.
fn route() -> Vec<u8> {
    let mut body = vec![libc::AF_INET as u8, 0, 0, 0, libc::RT_TABLE_LOCAL, 4, libc::RT_SCOPE_HOST, libc::RTN_LOCAL];
    body.extend_from_slice(&0u32.to_ne_bytes());
    body.extend_from_slice(&8u16.to_ne_bytes());
    body.extend_from_slice(&libc::RTA_OIF.to_ne_bytes());
    body.extend_from_slice(&LOOPBACK.to_ne_bytes());
    let flags = libc::NLM_F_REQUEST | libc::NLM_F_CREATE | libc::NLM_F_EXCL | libc::NLM_F_ACK;
    let mut out = (16 + body.len() as u32).to_ne_bytes().to_vec();
    out.extend_from_slice(&libc::RTM_NEWROUTE.to_ne_bytes());
    out.extend_from_slice(&(flags as u16).to_ne_bytes());
    out.extend_from_slice(&[0; 8]);
    out.extend_from_slice(&body);
    out
}

/// The most sockets that are made in a box.
const MOST: usize = 64 + 2;

/// Makes the sockets in the namespaces, where a process with threads cannot go itself.
fn made_there(user: RawFd, net: RawFd, ports: &[u16], looks_on: bool) -> Result<Sockets> {
    let tcp = ports.len();
    let all = tcp + if looks_on { 1 } else { 2 };
    if all > MOST {
        return Err(Error::other("the list has more ports than a sandbox may have"));
    }
    let route = route();
    let mut pair = [0; 2];
    // SAFETY: plain system calls. The child has one thread, and until it ends makes system calls alone, with memory that
    // was there before: another thread of the node's may have held a lock when it was forked.
    unsafe {
        if libc::socketpair(libc::AF_UNIX, libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC, 0, pair.as_mut_ptr()) < 0 {
            return Err(Error::last_os_error());
        }
        let (ours, theirs) = (OwnedFd::from_raw_fd(pair[0]), OwnedFd::from_raw_fd(pair[1]));
        let child = libc::fork();
        if child == 0 {
            let done = there(user, net, tcp, looks_on, &route, theirs.as_raw_fd());
            libc::_exit(if done { 0 } else { *libc::__errno_location() });
        }
        if child < 0 {
            return Err(Error::last_os_error());
        }
        drop(theirs);
        let mut status = 0;
        while libc::waitpid(child, &mut status, 0) < 0 {
            let e = Error::last_os_error();
            if e.kind() != std::io::ErrorKind::Interrupted {
                return Err(e);
            }
        }
        if status != 0 {
            let e = Error::from_raw_os_error(libc::WEXITSTATUS(status));
            return Err(Error::other(format!("its sockets could not be made in the sandbox: {e}")));
        }
        let mut made = handed(ours.as_raw_fd(), all)?;
        let packets = made.pop().expect("as many as were asked for");
        let resolver = if looks_on { None } else { made.pop() };
        let bind = |fd: &OwnedFd, a: Ipv4Addr, port: u16| {
            let addr = libc::sockaddr_in {
                sin_family: libc::AF_INET as u16,
                sin_port: port.to_be(),
                sin_addr: libc::in_addr { s_addr: u32::from(a).to_be() },
                sin_zero: [0; 8],
            };
            let len = size_of::<libc::sockaddr_in>() as libc::socklen_t;
            match libc::bind(fd.as_raw_fd(), (&raw const addr).cast(), len) {
                0 => Ok(()),
                _ => Err(Error::last_os_error()),
            }
        };
        for (fd, port) in made.iter().zip(ports) {
            bind(fd, Ipv4Addr::UNSPECIFIED, *port)?;
            if libc::listen(fd.as_raw_fd(), 1024) < 0 {
                return Err(Error::last_os_error());
            }
        }
        if let Some(fd) = &resolver {
            bind(fd, RESOLVER, 53)?;
        }
        let listeners = made.into_iter().map(TcpListener::from).collect();
        Ok(Sockets { listeners, resolver: resolver.map(Into::into), packets })
    }
}

/// In the child. Whether all went well; else `errno` says what did not.
unsafe fn there(user: RawFd, net: RawFd, tcp: usize, looks_on: bool, route: &[u8], to: RawFd) -> bool {
    // SAFETY: as its caller has it.
    unsafe {
        if libc::setns(user, libc::CLONE_NEWUSER) < 0 || libc::setns(net, libc::CLONE_NEWNET) < 0 {
            return false;
        }
        if !looks_on {
            let nl = libc::socket(libc::AF_NETLINK, libc::SOCK_RAW, libc::NETLINK_ROUTE);
            let mut said = [0u8; 256];
            if nl < 0
                || libc::send(nl, route.as_ptr().cast(), route.len(), 0) < 0
                || libc::recv(nl, said.as_mut_ptr().cast(), said.len(), 0) < 20
            {
                return false;
            }
            let error = i32::from_ne_bytes([said[16], said[17], said[18], said[19]]);
            if error != 0 {
                *libc::__errno_location() = -error;
                return false;
            }
        }
        let mut made = [-1; MOST];
        let mut n = 0;
        while n < tcp {
            made[n] = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
            n += 1;
        }
        if !looks_on {
            made[n] = libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0);
            n += 1;
        }
        let every = (libc::ETH_P_ALL as u16).to_be();
        made[n] = libc::socket(libc::AF_PACKET, libc::SOCK_DGRAM, i32::from(every));
        n += 1;
        if made[..n].iter().any(|fd| *fd < 0) {
            return false;
        }
        let mut space = [0u64; 64];
        let mut byte = 0u8;
        let mut data = libc::iovec { iov_base: (&raw mut byte).cast(), iov_len: 1 };
        let mut msg: libc::msghdr = std::mem::zeroed();
        (msg.msg_iov, msg.msg_iovlen) = (&mut data, 1);
        let len = (n * size_of::<RawFd>()) as u32;
        (msg.msg_control, msg.msg_controllen) = (space.as_mut_ptr().cast(), libc::CMSG_SPACE(len) as _);
        let head = libc::CMSG_FIRSTHDR(&msg);
        ((*head).cmsg_level, (*head).cmsg_type) = (libc::SOL_SOCKET, libc::SCM_RIGHTS);
        (*head).cmsg_len = libc::CMSG_LEN(len) as _;
        std::ptr::copy_nonoverlapping(made.as_ptr(), libc::CMSG_DATA(head).cast(), n);
        libc::sendmsg(to, &msg, 0) == 1
    }
}

/// So many descriptors that the child sent before it ended.
// The length is another type with musl.
#[allow(clippy::unnecessary_cast)]
fn handed(from: RawFd, n: usize) -> Result<Vec<OwnedFd>> {
    // SAFETY: the buffers are as long as is said, and each descriptor is new and nobody else's.
    unsafe {
        let (mut space, mut byte) = ([0u64; 64], 0u8);
        let mut data = libc::iovec { iov_base: (&raw mut byte).cast(), iov_len: 1 };
        let mut msg: libc::msghdr = std::mem::zeroed();
        (msg.msg_iov, msg.msg_iovlen) = (&mut data, 1);
        (msg.msg_control, msg.msg_controllen) = (space.as_mut_ptr().cast(), size_of_val(&space) as _);
        if libc::recvmsg(from, &mut msg, libc::MSG_CMSG_CLOEXEC) != 1 {
            return Err(Error::last_os_error());
        }
        let head = libc::CMSG_FIRSTHDR(&msg);
        if head.is_null() || (*head).cmsg_len as usize != libc::CMSG_LEN((n * size_of::<RawFd>()) as u32) as usize {
            return Err(Error::other("the sandbox's sockets did not come"));
        }
        let all = libc::CMSG_DATA(head).cast::<RawFd>();
        Ok((0..n).map(|i| OwnedFd::from_raw_fd(all.add(i).read_unaligned())).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::super::rules::{Closed, closed};
    use super::*;

    fn asked(name: &str, kind: u16) -> Vec<u8> {
        let mut b = vec![7, 9, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for l in name.split('.') {
            b.push(l.len() as u8);
            b.extend_from_slice(l.as_bytes());
        }
        b.push(0);
        b.extend_from_slice(&kind.to_be_bytes());
        b.extend_from_slice(&[0, 1]);
        b
    }

    #[test]
    fn a_name_has_its_address_and_another_kind_of_it_none() {
        let q = Question::read(&asked("GitHub.com", A)).unwrap();
        assert_eq!((q.name.as_str(), q.kind), ("github.com", A));
        let a = q.answer(Some(FIRST));
        assert_eq!(found(&a), Some(("github.com".into(), vec![FIRST.into()])));
        assert_eq!((&a[..2], a[3] & 15), (&[7, 9][..], 0));
        let six = Question::read(&asked("github.com", AAAA)).unwrap().answer(Some(FIRST));
        assert_eq!((found(&six).unwrap().1.len(), six[3] & 15), (0, 0));
        assert_eq!(q.answer(None)[3] & 15, 3, "no such name");
        for bad in ["a b", "a\0", &"x".repeat(64)] {
            assert_eq!(Question::read(&asked(bad, A)), None, "{bad:?}");
        }
        // A dot within a label, a pointer to itself, an end too soon.
        let mut dot = asked("a-b.example", A);
        dot[14] = b'.';
        assert_eq!(Question::read(&dot), None);
        let mut pointer = asked("a", A);
        (pointer[12], pointer[13]) = (0xc0, 12);
        assert_eq!(Question::read(&pointer), None);
        let whole = asked("github.com", A);
        assert!((0..whole.len()).all(|n| Question::read(&whole[..n]).is_none()));
        assert!((0..a.len()).all(|n| found(&a[..n]).is_none()));

        let mut names = Names::default();
        for n in 0..NAMES {
            assert!(names.address(&format!("{n}.example")).is_some());
        }
        assert_eq!((names.address("more.example"), names.address("0.example")), (None, Some(FIRST)));
        let last = *names.of.values().max().unwrap();
        assert!(matches!(closed(last.into()), Some(Closed::UnlessNamed(_))), "{last} is somebody's");
        assert_eq!(names.at(FIRST.into()), Host::Name("0.example".into()));
    }

    #[test]
    fn the_first_packet_of_a_connection_says_where_it_goes() {
        let mut tcp = vec![0x45, 0, 0, 40, 0, 0, 0x40, 0, 64, 6, 0, 0, 10, 0, 0, 1, 1, 2, 3, 4];
        tcp.extend_from_slice(&[0x80, 0, 1, 0xbb, 0, 0, 0, 0, 0, 0, 0, 0, 0x50, 2, 0, 0, 0, 0, 0, 0]);
        assert_eq!(packet(&tcp), Some(Packet::Begins("1.2.3.4:443".parse().unwrap())));
        tcp[33] = 0x12;
        assert_eq!(packet(&tcp), None, "an answer");
        assert!((0..tcp.len()).all(|n| packet(&tcp[..n]).is_none()));
        let mut six = vec![0x60, 0, 0, 0, 0, 9, 17, 64];
        six.extend_from_slice(&[0; 32]);
        six.extend_from_slice(&[0, 53, 0, 99, 0, 9, 0, 0, 5]);
        let is = Packet::Udp { from: "[::]:53".parse().unwrap(), to: "[::]:99".parse().unwrap(), data: &[5] };
        assert_eq!(packet(&six), Some(is));
    }
}
