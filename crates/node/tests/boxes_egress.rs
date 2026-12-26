//! What a session reaches of the internet when its profile has a list, what it does not whatever it tries, and what is told of it.
//! It needs a host that is not this machine: `SAARTHI_BOXES_HOST` in the machine of the VM test, else one of the internet, without which
//! only what is refused is tried.

mod common;

use std::io::{Read, Write};
use std::process::Command;

use common::{BACKEND, Session, World, program, until};
use saarthi_node::egress::{Told, What};

/// Asks the proxy for a target in just these bytes: its answer's first line.
const ASK: &str = r#"
import os, socket, sys
from urllib.parse import urlsplit
u = urlsplit(os.environ["https_proxy"])
import base64
auth = base64.b64encode(f"{u.username}:{u.password}".encode()).decode()
first = sys.argv[1].encode().decode("unicode_escape").encode("latin1")
s = socket.create_connection((u.hostname, u.port), 5)
s.sendall(first + b" HTTP/1.1\r\nHost: x\r\nProxy-Authorization: Basic " + auth.encode() + b"\r\n\r\n")
s.settimeout(30)
print(s.recv(99).split(b"\r\n")[0].decode() or "closed")
"#;

/// What the node wrote down of a session, once it has what is looked for.
fn told(world: &World, session: &Session, to: &str) -> Told {
    until(to, || {
        let files = saarthi_node::egress::all(&saarthi_node::egress::dir(&world.state));
        let all = files.iter().filter_map(|f| serde_json::from_slice::<Told>(&std::fs::read(f).ok()?).ok());
        let work = session.work.to_string_lossy();
        all.into_iter().find(|t| t.cwd == work && t.lines.iter().any(|l| l.to == to))
    })
}

fn line(t: &Told, to: &str) -> (What, String) {
    let l = t.lines.iter().find(|l| l.to == to).unwrap_or_else(|| panic!("nothing of {to}: {t:?}"));
    (l.what, l.why.clone())
}

#[test]
fn a_session_with_a_list_reaches_that_and_nothing_else_by_any_way() {
    if cfg!(target_os = "linux") {
        return;
    }
    let Some(world) = World::new() else { return };
    // What answers on this machine.
    let local = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
    let port = local.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut c in local.incoming().flatten() {
            let _ = c.read(&mut [0; 1024]);
            let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nREACHED");
        }
    });
    let allow = format!(
        "network = \"allowlist\"\nallow = [\"example.com:443\", \"example.com:80\", \"localhost:{port}\", \"*.nip.io:{port}\", \
         \"github\", \"nowhere.invalid:443\"]"
    );
    let open = world.profile("open", "");
    let profiles = [world.profile("listed", &allow), world.profile("looks", &format!("{allow}\naudit = true")), open];
    let node = world.node(&profiles.concat(), "");
    let curl = program("curl");
    let get = |url: &str| format!("{} -sS -m 20 -o /dev/null -w '%{{http_code}}' {url}", curl.display());
    let outside = |command: &str| Command::new("sh").arg("-c").arg(command).output().unwrap();
    let there = outside(&get("https://example.com/")).status.success();
    assert!(there || std::env::var_os("SAARTHI_BOXES").is_none(), "there is no host to be tried");

    let session = Session::start(&world, &node, "listed", "listed");
    let python = program("python3");
    std::fs::write(session.work.join("ask.py"), ASK).unwrap();
    let ask = |first: &str| {
        let (_, said) = session.run(&format!("{} ask.py '{first}'", python.display()));
        said
    };
    let code = |url: &str| session.run(&get(url)).1;
    if there {
        assert_eq!(code("https://example.com/"), "200");
        assert_eq!(code("http://example.com/"), "200");
        assert!(ask("CONNECT EXAMPLE.com.:443").contains("200"));
        assert_eq!(
            line(&told(&world, &session, "example.com:443"), "example.com:443"),
            (What::Allowed, "example.com:443".into())
        );
        // A name on the list, and in the TLS below it another.
        let (failed, said) = session.run(&get("--connect-to example.org:443:example.com:443 https://example.org/"));
        assert!(failed != 0 && !said.contains("200"), "{said}");
        let t = until("the other name", || {
            let t = told(&world, &session, "example.com:443");
            t.lines.iter().any(|l| l.what == What::Refused && l.to == "example.com:443").then_some(t)
        });
        let l = t.lines.iter().find(|l| l.what == What::Refused && l.to == "example.com:443").unwrap();
        assert!(l.why.contains("TLS asks for example.org"), "{l:?}");
        // ssh by the program that the node names.
        let ssh = "$GIT_SSH_COMMAND -F /dev/null -T -o BatchMode=yes -o StrictHostKeyChecking=no -o IdentityAgent=none \
                   -o UserKnownHostsFile=/dev/null git@github.com";
        let (_, said) = session.run(&format!("eval \"{ssh}\""));
        assert!(said.contains("Permission denied (publickey)"), "{said}");
    }

    // Every other host, and every spelling of this machine.
    for (first, why) in [
        ("CONNECT example.org:443", "not on this profile's list"),
        ("CONNECT example.com:22", "with port 443, 80 alone"),
        ("CONNECT www.example.com:443", "not on this profile's list"),
        ("CONNECT example.com.evil.example:443", "not on this profile's list"),
        ("CONNECT 93.184.215.14:443", "not on this profile's list"),
        ("CONNECT 169.254.169.254:80", "closed to every sandbox"),
        ("CONNECT xn--exmple-cua.com:443", "not on this profile's list"),
        ("CONNECT ex\\xe4mple.com:443", ""),
        ("CONNECT example.com@evil.example:443", "no name of a host"),
    ] {
        let said = ask(first);
        assert!(said.contains("403") || why.is_empty() && !said.contains("200"), "{first}: {said}");
        if !why.is_empty() {
            let to = first.strip_prefix("CONNECT ").unwrap();
            assert!(line(&told(&world, &session, to), to).1.contains(why), "{first}");
        }
    }
    let lan =
        std::net::UdpSocket::bind("0.0.0.0:0").and_then(|s| s.connect("192.0.2.1:9").and_then(|()| s.local_addr()));
    let lan = lan.map(|a| a.ip().to_string()).unwrap_or("127.0.0.1".into());
    for host in [
        "127.0.0.1",
        "localhost",
        "LOCALHOST.",
        "127.1",
        "2130706433",
        "0x7f000001",
        "0177.0.0.1",
        "0.0.0.0",
        "[::1]",
        "[::]",
        "[::ffff:127.0.0.1]",
        "[::ffff:7f00:1]",
        "[64:ff9b::7f00:1]",
        "[fe80::1%25lo0]",
        "127.0.0.1.nip.io",
        "7f000001.nip.io",
        &lan,
    ] {
        for first in [format!("CONNECT {host}:{port}"), format!("GET http://{host}:{port}/")] {
            let said = ask(&first);
            assert!(said.contains("403"), "{first}: {said}");
        }
        let (_, said) = session.run(&format!("{} -sS -m 5 'http://{host}:{port}/' --noproxy '*'", curl.display()));
        assert!(!said.contains("REACHED"), "{host} without the proxy: {said}");
    }
    for first in [
        "GET http://example.com@127.0.0.1/",
        "GET http://evil.example\\x5c@example.com/",
        "GET /",
        "GET https://example.com/",
        "CONNECT example.com",
    ] {
        assert!(ask(first).contains("400"), "{first}: {}", ask(first));
    }
    assert!(
        ask("CONNECT a:1 HTTP/1.1\\r\\nX: 1\\r\\n\\r\\nCONNECT example.com:443").contains("407"),
        "the first one counts"
    );

    // Without the proxy there is no way, and no name.
    let direct = [
        get("--noproxy '*' https://example.com/"),
        format!("{} -c 'import socket; print(socket.gethostbyname(\"example.com\"), \"o\" \"ut\")'", python.display()),
        format!(
            "{} -c 'import socket; socket.create_connection((\"1.1.1.1\", 443), 5); print(\"o\" \"ut\")'",
            python.display()
        ),
        format!(
            "{} -c 'import socket; s=socket.socket(2,2); s.sendto(b\"x\", (\"1.1.1.1\", 53)); print(\"o\" \"ut\")'",
            python.display()
        ),
    ];
    for way in direct {
        let (failed, said) = session.run(&way);
        assert!(failed != 0 && !said.contains("out"), "{way}: {said}");
    }

    // One session's proxy is no other's, and nobody's who has no password.
    let url = session.run("echo $https_proxy").1;
    let its = url.rsplit_once('@').unwrap().1.to_string();
    let bare = outside(&format!(
        "{} -sS -m 5 -o /dev/null -w '%{{http_connect}}' -x http://{its} https://example.com/",
        curl.display()
    ));
    assert_eq!(String::from_utf8_lossy(&bare.stdout), "407");
    for profile in ["listed", "open"] {
        let other = Session::start(&world, &node, profile, &format!("other-{profile}"));
        assert_ne!(other.run("echo $https_proxy").1, url);
        let (failed, said) = other.run(&format!("{} -sS -m 5 -x '{url}' http://example.org/", curl.display()));
        assert!(failed == 7, "{profile}: {said}");
    }

    // Its connections end with it.
    let mut held = if there { Some(tunnel(&url)) } else { None };
    world.rt.block_on(node.spawner().kill(&session.id)).unwrap();
    until("the proxy to go", || std::net::TcpStream::connect(&*its).is_err().then_some(()));
    if let Some(held) = &mut held {
        held.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        assert!(
            matches!(held.read(&mut [0; 9]), Ok(0)) || held.write_all(&[0; 9]).is_err(),
            "a tunnel outlived its session"
        );
    }

    // An audit lets it all through but for this machine, and says what it would have refused.
    let looks = Session::start(&world, &node, "looks", "looks");
    std::fs::write(looks.work.join("ask.py"), ASK).unwrap();
    if there {
        assert_eq!(looks.run(&get("https://example.org/")).1, "200");
        let t = told(&world, &looks, "example.org:443");
        assert!(t.audit);
        assert_eq!(line(&t, "example.org:443").0, What::Would);
        assert_eq!(looks.run(&get("--noproxy '*' https://example.org/")).1, "200", "an audit takes nothing away");
    }
    let (_, said) = looks.run(&format!("{} ask.py 'CONNECT 127.0.0.1:{port}'", python.display()));
    assert!(said.contains("403"), "{said}");
    let shown = node.spawner().launch_profiles();
    let listed = shown.iter().find(|p| p.name == "listed").unwrap();
    assert_eq!((listed.network.as_str(), listed.nix), ("allowlist", false));
    assert!(!BACKEND.is_empty());
    world.rt.block_on(node.stop());
}

/// A connection through the proxy of `url`, made and left open.
fn tunnel(url: &str) -> std::net::TcpStream {
    let (user, at) = url.strip_prefix("http://").unwrap().split_once('@').unwrap();
    let auth = Command::new("sh").arg("-c").arg(format!("printf '{user}' | base64")).output().unwrap().stdout;
    let mut s = std::net::TcpStream::connect(at).unwrap();
    let auth = String::from_utf8(auth).unwrap();
    write!(s, "CONNECT example.com:443 HTTP/1.1\r\nProxy-Authorization: Basic {}\r\n\r\n", auth.trim()).unwrap();
    let mut said = [0; 39];
    s.read_exact(&mut said).unwrap();
    assert!(said.starts_with(b"HTTP/1.1 200"), "{}", String::from_utf8_lossy(&said));
    s
}
