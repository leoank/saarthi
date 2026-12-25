//! EXP-20261225-bey2j1's first arm, built by tools.nix as an example of sandhi at b307505, unchanged: a TUN whose
//! descriptor a helper in the sandbox's namespace hands over, served by sandhi's `tun` and `dns`, with the internet as
//! a backend of ours and its rules deciding each flow.
//!
//!     tun <state dir> <helper's socket> <host:port>...
//!
//! The resolver is a peer of the backend too, `dns.box33`, so that a query is a flow like any
//! other and needs no path from the namespace to the host. Its address is printed; then, at each line on
//! stdin, sandhi's status as JSON.

use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use sandhi::backend::BoxFuture;
use sandhi::rules::{Direction, Entry, Mode, RouterConfig};
use sandhi::{Backend, BoxDatagrams, BoxIo, Datagrams, Inbound, InboundUdp, Node, Peer, PeerInfo, Probe, TunConfig};
use tokio::io::AsyncBufReadExt;
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::mpsc::Receiver;

const RESOLVER: &str = "dns.box33";

struct Internet {
    hosts: Vec<String>,
    dns: SocketAddr,
}

struct Udp(UdpSocket);

impl Datagrams for Udp {
    fn send<'a>(&'a self, b: &'a [u8]) -> BoxFuture<'a, io::Result<usize>> {
        Box::pin(self.0.send(b))
    }
    fn recv<'a>(&'a self, b: &'a mut [u8]) -> BoxFuture<'a, io::Result<usize>> {
        Box::pin(self.0.recv(b))
    }
}

fn no<T>() -> io::Result<T> {
    Err(io::Error::other("not on the internet's side"))
}

impl Backend for Internet {
    fn dial<'a>(&'a self, host: &'a str, port: u16) -> BoxFuture<'a, io::Result<BoxIo>> {
        Box::pin(async move {
            let s = TcpStream::connect((host, port)).await?;
            s.set_nodelay(true)?;
            Ok(Box::new(s) as BoxIo)
        })
    }
    fn dial_udp<'a>(&'a self, host: &'a str, port: u16) -> BoxFuture<'a, io::Result<BoxDatagrams>> {
        Box::pin(async move {
            let s = UdpSocket::bind("0.0.0.0:0").await?;
            match host == RESOLVER {
                true => s.connect(self.dns).await?,
                false => s.connect((host, port)).await?,
            }
            Ok(Box::new(Udp(s)) as BoxDatagrams)
        })
    }
    fn peers(&self) -> BoxFuture<'_, io::Result<Option<Vec<Peer>>>> {
        let peer = |name: &String| Peer {
            name: name.clone(),
            online: true,
            identity: Some(format!("host:{name}")),
            // The rules take no identity but a tailnet's or iroh's, so a host is named by what its network says of it.
            tags: vec![name.clone()],
            ..Default::default()
        };
        let all = self.hosts.iter().map(peer).collect();
        Box::pin(async move { Ok(Some(all)) })
    }
    fn listen(&self, _: u16) -> io::Result<Receiver<Inbound>> {
        no()
    }
    fn listen_udp(&self, _: u16) -> io::Result<Receiver<InboundUdp>> {
        no()
    }
    fn ping<'a>(&'a self, _: &'a str, _: Duration) -> BoxFuture<'a, io::Result<Option<Duration>>> {
        Box::pin(async { Ok(None) })
    }
    fn peer_info(&self) -> BoxFuture<'_, io::Result<Vec<PeerInfo>>> {
        Box::pin(async { no() })
    }
    fn probe<'a>(&'a self, _: &'a str, _: Duration) -> BoxFuture<'a, io::Result<Probe>> {
        Box::pin(async { no() })
    }
    fn this_machine(&self) -> BoxFuture<'_, io::Result<Option<String>>> {
        Box::pin(async { Ok(None) })
    }
    fn describe(&self) -> String {
        "the internet".into()
    }
}

/// The address sandhi's DNS gives `name`, asked as anyone would.
async fn address(dns: SocketAddr, name: &str) -> io::Result<String> {
    let mut q = vec![0, 7, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in name.split('.') {
        q.push(label.len() as u8);
        q.extend(label.as_bytes());
    }
    q.extend([0, 0, 1, 0, 1]);
    let s = UdpSocket::bind("127.0.0.1:0").await?;
    s.send_to(&q, dns).await?;
    let mut a = [0; 512];
    let n = tokio::time::timeout(Duration::from_secs(5), s.recv(&mut a)).await??;
    assert!(a[7] == 1, "no address for {name}: {:?}", &a[..n]);
    Ok(a[n - 4..n].iter().map(u8::to_string).collect::<Vec<_>>().join("."))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [state, helper, allow @ ..] = args.as_slice() else { panic!("tun <state dir> <helper's socket> <host:port>...") };
    let dns = std::net::UdpSocket::bind("127.0.0.1:0")?.local_addr()?;
    let entry = |to: &str, port: &str| Entry {
        direction: Some(Direction::Out),
        to: vec![format!("net:{to}")],
        ports: if port == "*" { vec![] } else { vec![port.into()] },
        ..Default::default()
    };
    let mut rules = vec![entry(RESOLVER, "53")];
    let mut hosts = vec![RESOLVER.to_string()];
    for a in allow {
        let (host, port) = a.rsplit_once(':').ok_or("host:port")?;
        rules.push(entry(host, port));
        hosts.push(host.to_string());
    }
    hosts.sort();
    hosts.dedup();
    let mut builder = Node::builder()
        .state_dir(state)
        .router(RouterConfig { mode: Mode::Enforce, allow: rules, ..Default::default() })
        .backend("internet", Arc::new(Internet { hosts: hosts.clone(), dns }));
    let mut tops: Vec<&str> = hosts.iter().filter_map(|h| h.rsplit('.').next()).collect();
    tops.sort();
    tops.dedup();
    for top in tops {
        builder = builder.domain("internet", top);
    }
    let node = builder.start().await?;
    node.ready("internet").await?;
    node.serve_dns(dns).await?;
    let resolver = address(dns, RESOLVER).await?;
    node.serve_tun(&TunConfig { device: None, helper: Some(PathBuf::from(helper)) })?;
    println!("{resolver}");
    let mut lines = tokio::io::BufReader::new(tokio::io::stdin()).lines();
    while lines.next_line().await?.is_some() {
        println!("{}", node.status());
    }
    Ok(())
}
