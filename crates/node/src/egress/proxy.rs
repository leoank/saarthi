//! The proxy: CONNECT, and plain HTTP a request a connection. What a program inside sends is untrusted, and nothing of it is
//! read that is not needed to know where it goes.

use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::Way;

/// The most that a request's head may have, and how long it may take to come.
const HEAD: usize = 64 << 10;
const HEAD_WAIT: Duration = Duration::from_secs(10);

/// How many connections may be here at once that have not shown the password: any program of the machine can make one.
const UNKNOWN: usize = 32;

pub(super) async fn serve(listener: TcpListener, way: Arc<Way>, password: String) {
    let knows = format!("Basic {}", base64(format!("s:{password}").as_bytes()));
    let door = Arc::new(tokio::sync::Semaphore::new(UNKNOWN));
    super::each(listener, way, move |conn, way| {
        let (knows, door) = (knows.clone(), door.clone());
        async move { one(conn, &way, &knows, &door).await }
    })
    .await;
}

struct Head {
    method: String,
    target: String,
    /// The lines below the first one that go on to the host.
    lines: Vec<String>,
    auth: String,
}

async fn one(mut conn: TcpStream, way: &Way, knows: &str, door: &tokio::sync::Semaphore) {
    let _ = conn.set_nodelay(true);
    let Ok(unknown) = door.acquire().await else { return };
    let read = tokio::time::timeout(HEAD_WAIT, head(&mut conn)).await;
    let Ok(Some((head, rest))) = read else { return };
    drop(unknown);
    if head.auth != knows {
        let more = "Proxy-Authenticate: Basic realm=\"saarthi\"\r\n";
        return say(&mut conn, "407 Proxy Authentication Required", more, "this proxy is a sandbox's own").await;
    }
    let asked = match head.method.as_str() {
        "CONNECT" => authority(&head.target, None).map(|(h, p)| (h, p, None)),
        _ => plain(&head.target).map(|(h, p, path)| (h, p, Some(path))),
    };
    let Some((host, port, path)) = asked else {
        return say(&mut conn, "400 Bad Request", "", "neither CONNECT nor http://").await;
    };
    let (mut up, host) = match way.dial(&host, port).await {
        Ok(up) => up,
        Err(why) => return say(&mut conn, "403 Forbidden", "X-Proxy-Error: saarthi-sandbox\r\n", &why).await,
    };
    let sent = match path {
        None => conn.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await,
        Some(path) => {
            // The host that is asked for is the one that was looked at.
            let named = if port == 80 { host.to_string() } else { format!("{host}:{port}") };
            let lines: String = head.lines.iter().map(|l| format!("{l}\r\n")).collect();
            let head = format!("{} {path} HTTP/1.1\r\nHost: {named}\r\n{lines}Connection: close\r\n\r\n", head.method);
            up.write_all(head.as_bytes()).await
        }
    };
    if sent.is_ok() {
        let (from, back) = conn.split();
        way.carry(rest.as_slice().chain(from), back, up, &host, port).await;
    }
}

/// A request's head, and what came after it with it.
async fn head(conn: &mut (impl AsyncRead + Unpin)) -> Option<(Head, Vec<u8>)> {
    let (mut got, mut buf) = (Vec::new(), [0; 4096]);
    let mut from = 0;
    let end = loop {
        // Only where it has not been looked for: a head may come a byte at a time.
        if let Some(at) = got[from..].windows(4).position(|w| w == b"\r\n\r\n") {
            break from + at;
        }
        from = got.len().saturating_sub(3);
        let n = conn.read(&mut buf).await.ok().filter(|n| *n > 0 && got.len() < HEAD)?;
        got.extend_from_slice(&buf[..n]);
    };
    let rest = got.split_off(end + 4);
    let text = String::from_utf8(got).ok()?;
    let mut lines = text[..end].split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target, version) = (first.next()?, first.next()?, first.next()?);
    let token =
        |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
    if !token(method) || !version.starts_with("HTTP/1.") || first.next().is_some() {
        return None;
    }
    let mut head = Head { method: method.into(), target: target.into(), lines: Vec::new(), auth: String::new() };
    for line in lines {
        let (name, value) = line.split_once(':')?;
        // A line that is folded, or ends in the middle, would be another thing to the host than here.
        if !token(name) || value.contains(['\r', '\n', '\0']) {
            return None;
        }
        match name.to_ascii_lowercase().as_str() {
            "proxy-authorization" => head.auth = value.trim().into(),
            "host" | "connection" | "proxy-connection" | "keep-alive" | "te" | "upgrade" => {}
            _ => head.lines.push(line.into()),
        }
    }
    Some((head, rest))
}

/// `host:port`, or `host` where there is a port that is meant.
fn authority(s: &str, or: Option<u16>) -> Option<(String, u16)> {
    let in_brackets = s.starts_with('[');
    match s.rsplit_once(':').filter(|(h, _)| !in_brackets || h.ends_with(']')) {
        Some((host, port)) => Some((host.into(), port.parse().ok()?)),
        None => Some((s.into(), or?)),
    }
}

/// The host, the port and the path of an `http://` address.
fn plain(target: &str) -> Option<(String, u16, String)> {
    let (scheme, rest) = target.split_at_checked(7)?;
    if !scheme.eq_ignore_ascii_case("http://") {
        return None;
    }
    let at = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (to, path) = rest.split_at(at);
    // A user in it could be taken for the host by whoever reads it after us.
    if to.contains(['@', '\\']) {
        return None;
    }
    let (host, port) = authority(to, Some(80))?;
    let path = path.split('#').next().unwrap_or_default();
    Some((host, port, if path.starts_with('/') { path.into() } else { format!("/{path}") }))
}

async fn say(conn: &mut TcpStream, status: &str, more: &str, why: &str) {
    let body = format!("{why}\n");
    let len = body.len();
    let head = format!(
        "HTTP/1.1 {status}\r\n{more}Content-Type: text/plain\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
    );
    let _ = conn.write_all(format!("{head}{body}").as_bytes()).await;
    let _ = conn.shutdown().await;
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - c.len()));
        for i in 0..4 {
            out.push(if i <= c.len() { LETTERS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

/// Connects a program's stdin and stdout to a host by the proxy that `https_proxy` names, for ssh's `ProxyCommand`.
pub async fn reach(host: &str, port: u16) -> anyhow::Result<()> {
    use anyhow::{Context, bail};
    let url = std::env::var("https_proxy").context("https_proxy is not set: this is for a session in a sandbox")?;
    let (user, at) = url.strip_prefix("http://").and_then(|u| u.rsplit_once('@')).context("not a sandbox's proxy")?;
    let mut conn = TcpStream::connect(at).await.context("the sandbox's proxy")?;
    let auth = base64(user.as_bytes());
    let head = format!("CONNECT {host}:{port} HTTP/1.1\r\nProxy-Authorization: Basic {auth}\r\n\r\n");
    conn.write_all(head.as_bytes()).await?;
    let mut said = Vec::new();
    while !said.ends_with(b"\r\n\r\n") && said.len() < HEAD {
        said.push(conn.read_u8().await.context("the sandbox's proxy gave no answer")?);
    }
    if !said.starts_with(b"HTTP/1.1 200") {
        let mut why = String::new();
        let _ = conn.read_to_string(&mut why).await;
        bail!("{}", why.trim());
    }
    let (mut from, mut to) = conn.split();
    let (mut stdin, mut stdout) = (tokio::io::stdin(), tokio::io::stdout());
    let out = async {
        tokio::io::copy(&mut stdin, &mut to).await?;
        to.shutdown().await
    };
    let into = async {
        tokio::io::copy(&mut from, &mut stdout).await?;
        stdout.flush().await?;
        // It is over when the host says so, whatever stdin does.
        std::process::exit(0);
        #[allow(unreachable_code)]
        Ok::<(), std::io::Error>(())
    };
    tokio::try_join!(out, into)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_is_read_one_way_or_not_at_all() {
        let is = |t: &str| plain(t);
        assert_eq!(is("http://a.example/x?y#z"), Some(("a.example".into(), 80, "/x?y".into())));
        assert_eq!(is("HTTP://a.example:81?y"), Some(("a.example".into(), 81, "/?y".into())));
        assert_eq!(is("http://[::1]:8/"), Some(("[::1]".into(), 8, "/".into())));
        for bad in ["http://a@b/", "http://a\\@b/", "https://a/", "/x", "http://a:b/", "http://a:99999/", "ftp://a/"] {
            assert_eq!(is(bad), None, "{bad}");
        }
        assert_eq!(authority("a.example:22", None), Some(("a.example".into(), 22)));
        assert_eq!(authority("a.example", None), None);
        assert_eq!(authority("[::1]", None), None);
        assert_eq!([&b"s:pw"[..], b"a", b"ab", b"abc"].map(base64), ["czpwdw==", "YQ==", "YWI=", "YWJj"]);
    }

    #[tokio::test]
    async fn a_head_that_two_readers_could_read_two_ways_is_none() {
        let of = async |text: &str| head(&mut text.as_bytes()).await;
        let (ok, rest) = of("GET http://a/ HTTP/1.1\r\nHost: evil\r\nX: 1\r\nUpgrade: h2c\r\n\r\nbody").await.unwrap();
        assert_eq!((ok.lines.as_slice(), rest.as_slice()), (&["X: 1".to_string()][..], &b"body"[..]));
        for bad in [
            "GET http://a/ HTTP/1.1\r\nX: 1\r\n folded\r\n\r\n",
            "GET http://a/ HTTP/1.1\r\nHost : evil\r\n\r\n",
            "GET http://a/ HTTP/1.1\r\nX: 1\nHost: evil\r\n\r\n",
            "GET http://a/ b HTTP/1.1\r\n\r\n",
            "GET http://a/ HTTP/2\r\n\r\n",
            "GET http://a/\r\n\r\n",
        ] {
            assert!(of(bad).await.is_none(), "{bad:?}");
        }
        // However it is cut.
        let (mut to, mut from) = tokio::io::duplex(1);
        let sends = tokio::spawn(async move { to.write_all(b"CONNECT a:1 HTTP/1.1\r\nX: 1\r\n\r\nmore").await });
        let (cut, rest) = head(&mut from).await.unwrap();
        assert_eq!((cut.target.as_str(), rest.is_empty()), ("a:1", true));
        sends.abort();
        assert!(of(&format!("GET http://a/ HTTP/1.1\r\nX: {}\r\n\r\n", "x".repeat(HEAD * 2))).await.is_none());
    }
}
