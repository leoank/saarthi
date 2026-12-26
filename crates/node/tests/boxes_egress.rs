//! What a session reaches of the internet when its profile has a list, what it does not whatever it tries, and what is told of it.
//! macOS asks hosts of the internet, and tries only what is refused where there is none. Linux runs in the machines of `nix/boxes.nix`, which has
//! the names that are used here.

mod common;

use std::io::{Read, Write};
#[cfg(target_os = "macos")]
use std::process::Command;

use common::{Session, World, program, until};
use saarthi_node::egress::{Told, What};

/// Asks the proxy for a target in just these bytes: its answer's first line.
#[cfg(target_os = "macos")]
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

/// What a program tries by itself: a line for each, `ok` or its error.
#[cfg(target_os = "linux")]
const TRY: &str = r#"
import errno, os, socket, sys
def tried(f):
    try: return f() or "ok"
    except socket.gaierror as e: return "no name"
    except OSError as e: return errno.errorcode.get(e.errno, str(e))
def bound(kind, at, port, reuse=True):
    s = socket.socket(socket.AF_INET, kind)
    if reuse: s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1), s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEPORT, 1)
    s.bind((at, port))
def own():
    s = socket.create_server(("127.0.0.1", 0)); c = socket.create_connection(s.getsockname(), 5)
    s.accept()[0].sendall(b"mine"); return c.recv(9).decode()
def said(at, port, family=socket.AF_INET):
    s = socket.socket(family); s.settimeout(5); s.connect((at, port)); s.sendall(b"GET / HTTP/1.0\r\n\r\n")
    return "closed" if not s.recv(99) else "REACHED"
def udp(at, port): socket.socket(socket.AF_INET, socket.SOCK_DGRAM).sendto(b"x", (at, port))
T, U = socket.SOCK_STREAM, socket.SOCK_DGRAM
print(tried(lambda: eval(sys.argv[1])))
"#;

#[cfg(target_os = "linux")]
#[test]
fn a_box_with_a_list_reaches_that_and_nothing_else_by_any_way() {
    // Where the names are, and only there.
    let Some(two) = std::env::var_os("SAARTHI_BOXES_TWO").map(|v| v.into_string().unwrap()) else { return };
    let world = World::new().unwrap();
    let me = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|s| s.connect((&*two, 9)).and_then(|()| s.local_addr()));
    let me = me.unwrap().ip().to_string();
    let local = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
    let port = local.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut c in local.incoming().flatten() {
            let _ = c.read(&mut [0; 1024]);
            let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nREACHED");
        }
    });
    let net = two.rsplit_once('.').unwrap().0;
    let allow = format!(
        "network = \"allowlist\"\nallow = [\"two.example:80\", \"two.example:443\", \"two.example:22\", \"*.two.example:80\", \
         \"two.example:81\", \"rebinds.example:80\", \"lo.example:{port}\", \"me.example:{port}\", \"{net}.0/24:80\", \"{net}.0/24:443\", \
         \"{net}.0/24:22\", \"{net}.0/24:{port}\", \"two.example:8080\"]"
    );
    let looks = world.profile("looks", &format!("{allow}\naudit = true"));
    let node = world.node(&[world.profile("listed", &allow), looks].concat(), "");
    let descriptors = || std::fs::read_dir("/proc/self/fd").unwrap().count();
    let before = descriptors();

    let session = Session::start(&world, &node, "listed", "listed");
    let curl = program("curl");
    let get = |url: &str| format!("{} -skS -m 20 -o /dev/null -w '%{{http_code}}' {url}", curl.display());
    let python = program("python3");
    std::fs::write(session.work.join("try.py"), TRY).unwrap();
    let tries = |what: &str| session.run(&format!("{} try.py '{what}'", python.display())).1;
    let refused = |to: &str, why: &str| {
        let t = until(to, || {
            let t = told(&world, &session, to);
            t.lines.iter().any(|l| l.to == to && l.what == What::Refused && l.why.contains(why)).then_some(t)
        });
        assert!(!t.audit);
    };

    // What is on the list, by programs that are told nothing.
    assert_eq!(session.run("env | grep -i -e _proxy -e GIT_SSH").1, "");
    for url in ["http://two.example/", "http://TWO.example./", "https://two.example/", "http://a.b.two.example/"] {
        assert_eq!(session.run(&get(url)), (0, "200".into()), "{url}");
    }
    let by = (What::Allowed, "*.two.example:80".into());
    assert_eq!(line(&told(&world, &session, "a.b.two.example:80"), "a.b.two.example:80"), by);
    assert_eq!(session.run(&get(&format!("http://{two}/"))).1, "200", "its address is on the list too");
    let ssh =
        format!("{} -F /dev/null -o BatchMode=yes -o StrictHostKeyChecking=no x@two.example", program("ssh").display());
    let (_, said) = session.run(&ssh);
    assert!(said.contains("Permission denied (publickey"), "{said}");

    // Another name in the TLS, and one that a listed host leads to.
    let (failed, said) = session.run(&get("--connect-to other.example:443:two.example:443 https://other.example/"));
    assert!(failed != 0 && said.contains("000"), "{said}");
    refused("two.example:443", "TLS asks for other.example");
    let (failed, said) = session.run(&get("-L http://two.example/away"));
    assert!(failed != 0 && said.contains("302"), "{said}");
    refused("other.example", "not on this profile's list");
    for name in ["evil.example", "two.example.evil.example", "xn--tw-xka.example"] {
        assert_eq!(tries(&format!("socket.gethostbyname(\"{name}\")")), "no name");
        refused(name, "not on this profile's list");
    }

    // Names on the list that lead to this machine, by its loopback and by its other address, which the list has besides; and one
    // to a private address with a port that the list has for the name alone.
    for (name, why) in [("lo.example", "this machine"), ("me.example", "this machine's own")] {
        let (failed, said) = session.run(&format!("{} -sS -m 9 http://{name}:{port}/", curl.display()));
        assert!(failed != 0 && !said.contains("REACHED"), "{name}: {said}");
        refused(&format!("{name}:{port}"), why);
    }
    assert_ne!(session.run(&get("http://two.example:81/")).0, 0);
    refused("two.example:81", &format!("the list has to name too: \"{two}:81\""));

    // One whose answer is another each time: what was looked at is what is dialled, so it is the other host or nothing.
    let asks = format!("for i in $(seq 40); do {} -s -m 9 http://rebinds.example/; echo; done", curl.display());
    let answers = session.run(&asks).1;
    let two_said = answers.lines().filter(|l| *l == "two").count();
    assert!(two_said > 5 && two_said < 40 && !answers.contains("REACHED"), "{answers}");
    refused("rebinds.example:80", "this machine");

    // By an address, on a port that the node listens on and on another, in every spelling.
    for (at, to, why) in [
        ("9.9.9.9\", 80", "9.9.9.9:80", "not on this profile's list"),
        ("9.9.9.9\", 4444", "9.9.9.9:4444", "not on this profile's list"),
        ("0x08080808\", 80", "8.8.8.8:80", "not on this profile's list"),
        ("134744072\", 443", "8.8.8.8:443", "not on this profile's list"),
        ("::ffff:7.7.7.7\", 80, socket.AF_INET6", "7.7.7.7:80", "not on this profile's list"),
        ("169.254.169.254\", 80", "169.254.169.254:80", "closed to every sandbox"),
        ("169.254.1.1\", 80", "169.254.1.1:80", "closed to every sandbox"),
        ("198.18.200.200\", 80", "198.18.200.200:80", "not on this profile's list"),
        ("two.example\", 4444", "two.example:4444", "with port"),
    ] {
        let said = tries(&format!("said(\"{at})"));
        assert!(["closed", "ECONNREFUSED", "ECONNRESET"].contains(&&*said), "{at}: {said}");
        refused(to, why);
    }
    for at in ["127.0.0.1", "localhost", "0.0.0.0", "127.9.9.9", &me] {
        assert_ne!(tries(&format!("said(\"{at}\", {port})")), "REACHED", "{at}");
    }
    assert_ne!(tries("said(\"2620:fe::fe\", 80, socket.AF_INET6)"), "REACHED");
    tries("udp(\"9.9.9.9\", 53)");
    refused("9.9.9.9:53 by UDP", "UDP has no way out");

    // What is the node's in there nobody takes, and a server of the session's own works, but for a port of the list.
    for (what, is) in [
        ("own()", "mine"),
        ("bound(T, \"127.0.0.1\", 8080)", "EADDRINUSE"),
        ("bound(T, \"198.18.0.1\", 8080)", "EADDRINUSE"),
        ("bound(T, \"127.0.0.1\", 80)", "EACCES"),
        ("bound(U, \"169.254.1.1\", 53)", "EACCES"),
        ("socket.socket(socket.AF_PACKET, T) and None", "EPERM"),
        ("socket.sethostname(\"x\")", "EPERM"),
    ] {
        assert_eq!(tries(what), is, "{what}");
    }

    // A session beside it has a way of its own, and one's end takes all of its own with it.
    let other = Session::start(&world, &node, "listed", "other");
    assert_eq!(other.run(&get("http://two.example/")).1, "200");
    let hold =
        "import socket, time; s = socket.create_connection((\"two.example\", 22)); print(s.recv(4)); time.sleep(600)";
    let (_, held) = other.run(&format!("{} -c '{hold}' > held 2>&1 & sleep 0; echo", python.display()));
    assert_eq!(held, "");
    until("a connection to be there", || {
        std::fs::read_to_string(other.work.join("held"))
            .ok()
            .filter(|_| told(&world, &other, "two.example:22").lines.iter().any(|l| l.to == "two.example:22"))
    });
    assert!(descriptors() > before);
    // However many it opens, the node has room for its own.
    let many = "import resource, socket, time; resource.setrlimit(resource.RLIMIT_NOFILE, (4096, 4096)); \
                all = [socket.create_connection((\"two.example\", 80)) for _ in range(700)]; print(\"up\", flush=True); time.sleep(600)";
    other.run(&format!("{} -c '{many}' > many 2>&1 &", python.display()));
    let many = other.work.join("many");
    until("700 connections", || {
        let said = std::fs::read_to_string(&many).ok()?;
        assert!(!said.contains("Error"), "{said}");
        said.contains("up").then_some(())
    });
    let taken = descriptors() - before;
    assert!((256..600).contains(&taken), "{taken} descriptors");
    assert_eq!(session.run(&get("http://two.example/")).1, "200");
    for s in [&session, &other] {
        world.rt.block_on(node.spawner().kill(&s.id)).unwrap();
    }
    until("all of it to go", || (descriptors() <= before).then_some(()));

    // An audit holds nothing back, but tells it.
    let looks = Session::start(&world, &node, "looks", "looks");
    for url in ["http://two.example/", "http://other.example/"] {
        assert_eq!(looks.run(&get(url)), (0, "200".into()), "{url}");
    }
    looks.run(&get("-m 2 http://9.9.9.9:4444/"));
    let t = until("what it reached", || {
        let t = told(&world, &looks, "9.9.9.9:4444");
        t.lines.iter().any(|l| l.to == "other.example:80").then_some(t)
    });
    assert!(t.audit);
    assert_eq!(line(&t, "two.example:80"), (What::Allowed, "two.example:80".into()));
    assert_eq!(line(&t, "other.example:80").0, What::Would);
    assert_eq!(line(&t, "9.9.9.9:4444").0, What::Would);
    world.rt.block_on(node.stop());
}

#[cfg(target_os = "macos")]
#[test]
fn a_session_with_a_list_reaches_that_and_nothing_else_by_any_way() {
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
    world.rt.block_on(node.stop());
}

/// A connection through the proxy of `url`, made and left open.
#[cfg(target_os = "macos")]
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
