//! What a session in a sandbox reaches of the network, by its profile's `network` and `nix`, and which of the machine's
//! sockets.

mod common;

use std::path::Path;

use common::{NO_WAY, Session, World, get, program};
use tokio::io::AsyncWriteExt;

#[test]
fn a_sandbox_has_as_much_of_the_network_as_its_profile_says() {
    let Some(world) = World::new() else { return };
    let (named, unnamed) = (world.home.join("agent.sock"), world.home.join("tmux.sock"));
    let late = world.home.join("late.sock");
    let env = format!("env = {{ SSH_AUTH_SOCK = \"{}\", LATE = \"{}\" }}", named.display(), late.display());
    let profiles = [
        world.profile("open", &env),
        world.profile("none", &format!("network = \"none\"\n{env}")),
        world.profile("leaky", "network = \"none\"\nnix = true"),
        world.profile("noix", "nix = false"),
    ];
    let node = world.node(&profiles.concat(), "");
    // Both answer whoever comes, and so does a port of this machine.
    let _guard = world.rt.enter();
    let mut listening = Vec::new();
    for socket in [&named, &unnamed] {
        listening.push(tokio::net::UnixListener::bind(socket).unwrap());
    }
    let mut locals = Vec::new();
    for at in ["127.0.0.1:0", "[::1]:0"] {
        let port = world.rt.block_on(tokio::net::TcpListener::bind(at)).unwrap();
        let addr = port.local_addr().unwrap();
        locals.push(format!("http://{addr}/"));
        if addr.is_ipv4() {
            // The same address, as an IPv6 socket writes it.
            locals.push(format!("http://[::ffff:127.0.0.1]:{}/", addr.port()));
        }
        world.rt.spawn(async move {
            while let Ok((mut c, _)) = port.accept().await {
                let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi").await;
            }
        });
    }

    let curl = program("curl");
    let ask = |url: &str| format!("{} -sS -m 10 -o /dev/null '{url}'", curl.display());
    let outside = |command: &str| {
        std::process::Command::new("sh").arg("-c").arg(command).output().unwrap().status.code() == Some(0)
    };
    for local in &locals {
        assert!(outside(&ask(local)), "{local} is not there to be tried");
    }
    // Another machine, by its name; where there is none in reach, only that `none` has none is seen.
    let host = std::env::var("SAARTHI_BOXES_HOST").unwrap_or("https://example.com/".into());
    let there = outside(&ask(&host));
    assert!(there || std::env::var_os("SAARTHI_BOXES").is_none(), "{host} is not in reach");
    let daemon = Path::new("/nix/var/nix/daemon-socket/socket");

    for (profile, network, nix) in
        [("open", true, true), ("none", false, false), ("leaky", false, true), ("noix", true, false)]
    {
        let session = Session::start(&world, &node, profile, profile);
        let reaches = |socket: &Path| session.run(&get(socket)).0 != NO_WAY;
        for local in &locals {
            assert_ne!(session.run(&ask(local)).0, 0, "{profile}: this machine's port by {local}");
        }
        assert_eq!(session.run(&ask(&host)).0 == 0, network && there, "{profile}: {host}");
        assert!(!reaches(&unnamed), "{profile}: a socket nobody named");
        assert_eq!(reaches(&named), profile == "open", "{profile}: the one its environment names");
        if cfg!(target_os = "macos") {
            // An agent that is started after the session. On Linux what is not there cannot be given.
            let _late = tokio::net::UnixListener::bind(&late).unwrap();
            assert_eq!(reaches(&late), profile == "open", "{profile}: one that came later");
            std::fs::remove_file(&late).unwrap();
        }
        if daemon.exists() {
            assert_eq!(reaches(daemon), nix, "{profile}: the Nix daemon");
        }
        // What it has whatever the network: the node's two, and a scratch to listen in.
        let own = session.run("echo $ANTHROPIC_UNIX_SOCKET; echo $SAARTHI_HOOK_SOCK").1;
        assert!(own.lines().count() == 2 && own.lines().all(|s| reaches(Path::new(s))), "{profile}: {own}");
    }
    let shown = node.spawner().launch_profiles();
    let shown: Vec<_> = shown.iter().map(|p| (p.name.as_str(), p.network.as_str(), p.nix)).collect();
    assert_eq!(
        shown,
        [("leaky", "none", true), ("noix", "open", false), ("none", "none", false), ("open", "open", true)]
    );
    world.rt.block_on(node.stop());
}
