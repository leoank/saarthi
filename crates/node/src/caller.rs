//! Who is at the other end of a connection to the hook port (ADR-0115): only this user's programs may post there, and no web
//! page in their browser. The system says whose program has the other end ([[EXP-20261226-sazn08]]), so no hook has a word in it.

use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, Request};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

/// Whether the system lets this node know its callers, tried on a connection of its own. One that it cannot tell of anybody
/// (an app in a sandbox of its own) would shut everybody out.
pub async fn can_be_told() -> bool {
    let tried = async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.ok()?;
        let at = listener.local_addr().ok()?;
        let from = tokio::net::TcpStream::connect(at).await.ok()?;
        Some(is_ours(from.local_addr().ok()?, at).await)
    };
    tried.await.unwrap_or(false)
}

/// Lets a request pass that a program of this user's sent. What cannot be told is refused: a stranger who holds many
/// connections open could bring that about.
pub async fn ours_only(at: SocketAddr, request: Request, next: Next) -> Response {
    // A browser says where a page's request comes from, and lets every page post here. No harness has such a header.
    let page = ["origin", "sec-fetch-site"].iter().any(|name| request.headers().contains_key(*name));
    let from = request.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    match from {
        Some(from) if !page && is_ours(from, at).await => next.run(request).await,
        _ => {
            tracing::warn!(page, "refused what another user of this machine, or a web page, sent to the hook port");
            StatusCode::FORBIDDEN.into_response()
        }
    }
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

    /// `/proc/net/tcp` has every socket of this network with its user. One that no program has any more says 0, for root, and
    /// has no inode.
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
                    && field[9] != "0"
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

    /// `struct socket_fdinfo` of `<sys/proc_info.h>`, which `libc` has not: its size, and where in it are the socket's kind,
    /// its ports and its addresses, as `spikes/45-hook-port/peer.c` has them from the compiler.
    const SIZE: usize = 792;
    const KIND: usize = 256;
    const THEIR_PORT: usize = 264;
    const OWN_PORT: usize = 268;
    const VERSION: usize = 288;
    const THEIR_ADDRESS: usize = 296;
    const OWN_ADDRESS: usize = 312;
    const SOCKINFO_TCP: u8 = 2;
    const PROC_PIDFDSOCKETINFO: libc::c_int = 3;
    const PROC_UID_ONLY: u32 = 4;

    /// The system shows a program the sockets of its own user's programs alone, so one that is found is ours.
    pub fn has(from: SocketAddr, at: SocketAddr) -> bool {
        // SAFETY: it takes nothing and cannot fail.
        let me = unsafe { libc::geteuid() };
        let pids: Vec<libc::pid_t> = list(|to, size| {
            // SAFETY: `to` has room for `size` bytes, or is null and `size` 0.
            unsafe { libc::proc_listpids(PROC_UID_ONLY, me, to, size) }
        });
        pids.into_iter().any(|pid| {
            let files: Vec<[i32; 2]> = list(|to, size| {
                // SAFETY: as above.
                unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, to, size) }
            });
            let sockets = files.into_iter().filter(|f| f[1] == libc::PROX_FDTYPE_SOCKET);
            sockets.filter_map(|[fd, _]| ends(pid, fd)).any(|ends| ends == (plain(from), plain(at)))
        })
    }

    /// What a call that fills a list has to say, asked first how long that is.
    fn list<T: Default + Clone>(ask: impl Fn(*mut libc::c_void, libc::c_int) -> libc::c_int) -> Vec<T> {
        let one = std::mem::size_of::<T>();
        // Some more, for those that come meanwhile.
        let room = usize::try_from(ask(std::ptr::null_mut(), 0)).unwrap_or(0) / one + 32;
        let mut all = vec![T::default(); room];
        let filled = ask(all.as_mut_ptr().cast(), libc::c_int::try_from(room * one).unwrap_or(0));
        all.truncate(usize::try_from(filled).unwrap_or(0) / one);
        all
    }

    /// The two ends of a TCP socket, its own first.
    fn ends(pid: libc::pid_t, fd: i32) -> Option<((IpAddr, u16), (IpAddr, u16))> {
        let mut it = [0u8; SIZE];
        // SAFETY: `it` has room for the whole of it.
        let got =
            unsafe { libc::proc_pidfdinfo(pid, fd, PROC_PIDFDSOCKETINFO, it.as_mut_ptr().cast(), SIZE as libc::c_int) };
        if got != SIZE as libc::c_int || it[KIND] != SOCKINFO_TCP {
            return None;
        }
        let end = |address: usize, port: usize| {
            let ip: [u8; 16] = it[address..address + 16].try_into().expect("sixteen");
            let v4: [u8; 4] = ip[12..].try_into().expect("four");
            let ip = if it[VERSION] & 1 == 1 { IpAddr::from(v4) } else { IpAddr::from(ip).to_canonical() };
            (ip, u16::from_be_bytes([it[port], it[port + 1]]))
        };
        Some((end(OWN_ADDRESS, OWN_PORT), end(THEIR_ADDRESS, THEIR_PORT)))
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
    use super::*;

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
            // Whoever sent it and went away is nobody that can be told.
            drop(from);
            while is_ours(seen, at).await {
                tokio::task::yield_now().await;
            }
        }
    }
}
