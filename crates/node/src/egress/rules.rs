//! What a sandboxed session may reach, by its profile's `allow`: names, names below one, and addresses, each with a port. What is not
//! on the list is refused; and whatever is, some addresses are closed, so that a name that is allowed does not lead to this
//! machine or into the network around it.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Lists of the usual tools, by the word that stands for each in `allow`.
pub const TOOLS: [(&str, &[&str]); 5] = [
    (
        "github",
        &[
            "github.com:443",
            "github.com:22",
            "api.github.com:443",
            "codeload.github.com:443",
            "raw.githubusercontent.com:443",
            "objects.githubusercontent.com:443",
            "release-assets.githubusercontent.com:443",
        ],
    ),
    ("cargo", &["index.crates.io:443", "static.crates.io:443"]),
    ("npm", &["registry.npmjs.org:443"]),
    ("pypi", &["pypi.org:443", "files.pythonhosted.org:443"]),
    ("nix", &["cache.nixos.org:443", "channels.nixos.org:443", "releases.nixos.org:443"]),
];

/// Where a connection is to go, as its program wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Host {
    /// In small letters, with no dot at its end.
    Name(String),
    Addr(IpAddr),
}

impl std::fmt::Display for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Name(n) => f.write_str(n),
            Self::Addr(IpAddr::V6(a)) => write!(f, "[{a}]"),
            Self::Addr(a) => write!(f, "{a}"),
        }
    }
}

impl Host {
    /// A name or an address in the one spelling that each has here. What a resolver could take for an address, `0x7f.1` or
    /// `2130706433`, is no name, and is refused with every other spelling than the usual.
    pub fn parse(s: &str) -> Result<Self, String> {
        let bare = s.strip_prefix('[').and_then(|s| s.strip_suffix(']')).unwrap_or(s);
        if bare.contains(':') {
            let a: Ipv6Addr = bare.parse().map_err(|_| format!("{} is no address", shown(s)))?;
            return Ok(Self::Addr(a.to_canonical()));
        }
        let name = s.strip_suffix('.').unwrap_or(s).to_ascii_lowercase();
        let last = name.rsplit('.').next().unwrap_or_default();
        let number = last.bytes().all(|b| b.is_ascii_digit()) || last.starts_with("0x");
        if number {
            let a: Ipv4Addr = name.parse().map_err(|_| format!("{} is an address in no usual spelling", shown(s)))?;
            return Ok(Self::Addr(a.into()));
        }
        let label = |l: &str| {
            (1..=63).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        };
        match name.len() <= 253 && name.split('.').all(label) {
            true => Ok(Self::Name(name)),
            false => Err(format!("{} is no name of a host", shown(s))),
        }
    }
}

/// Something that a session said, for a person to read.
fn shown(s: &str) -> String {
    let short: String = s.chars().take(80).collect();
    format!("{short:?}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum To {
    Name(String),
    /// Every name below this one, and not itself.
    Below(String),
    /// An address and how many of its bits count.
    Net(IpAddr, u8),
}

#[derive(Debug, Clone)]
struct Entry {
    /// As the profile has it.
    text: String,
    to: To,
    port: u16,
}

/// Why a connection was let through, or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// By the entry of the list that is named.
    Allowed(String),
    Refused(String),
}

#[derive(Debug, Clone, Default)]
pub struct Rules {
    entries: Vec<Entry>,
    /// Let through what would be refused, and only tell of it.
    pub audit: bool,
}

/// An address that is closed: always, or until the list has an entry for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    Never(&'static str),
    UnlessNamed(&'static str),
}

impl Rules {
    pub fn parse(allow: &[String], audit: bool) -> Result<Self, String> {
        let mut entries = Vec::new();
        for text in allow {
            match TOOLS.iter().find(|(word, _)| word == text) {
                Some((word, list)) => {
                    for one in *list {
                        entries.push(Entry { text: format!("{word}: {one}"), ..entry(one)? });
                    }
                }
                None => entries.push(entry(text)?),
            }
        }
        let rules = Self { entries, audit };
        // Each is a socket in the box, on Linux.
        if rules.ports().len() > 64 {
            return Err("the list has more than 64 ports".into());
        }
        Ok(rules)
    }

    /// The ports that any entry has.
    pub fn ports(&self) -> Vec<u16> {
        let mut all: Vec<u16> = self.entries.iter().map(|e| e.port).collect();
        all.sort();
        all.dedup();
        all
    }

    fn by(&self, port: u16, is: impl Fn(&To) -> bool) -> Option<&Entry> {
        self.entries.iter().find(|e| e.port == port && is(&e.to))
    }

    /// Whether a connection to `host` is on the list. Of a name only the name is: each address that it turns out to have goes
    /// through [`Self::closed`].
    pub fn decide(&self, host: &Host, port: u16) -> Verdict {
        let found = match host {
            Host::Name(name) => self.by(port, |to| names(to, name)),
            Host::Addr(a) => {
                if let Some(Closed::Never(what)) = closed(*a) {
                    return Verdict::Refused(format!("{what} is closed to every sandbox"));
                }
                self.by(port, |to| holds(to, *a))
            }
        };
        match found {
            Some(e) => Verdict::Allowed(e.text.clone()),
            None => Verdict::Refused(self.why_not(host)),
        }
    }

    fn why_not(&self, host: &Host) -> String {
        let of = |e: &&Entry| match host {
            Host::Name(n) => names(&e.to, n),
            Host::Addr(a) => holds(&e.to, *a),
        };
        let mut ports: Vec<String> = self.entries.iter().filter(of).map(|e| e.port.to_string()).collect();
        ports.sort();
        ports.dedup();
        match ports.is_empty() {
            true => "it is not on this profile's list".into(),
            false => format!("this profile's list has it with port {} alone", ports.join(", ")),
        }
    }

    /// Whether any entry has the name, whatever the port.
    pub fn knows(&self, name: &str) -> bool {
        self.entries.iter().any(|e| names(&e.to, name))
    }

    /// Why an address that an allowed name has is not dialled.
    pub fn closed(&self, a: IpAddr, port: u16) -> Option<String> {
        match closed(a)? {
            Closed::Never(what) => Some(format!("its address {a} is {what}, closed to every sandbox")),
            Closed::UnlessNamed(_) if self.by(port, |to| holds(to, a)).is_some() => None,
            Closed::UnlessNamed(what) => {
                Some(format!("its address {a} is {what}, which the list has to name too: \"{}:{port}\"", Host::Addr(a)))
            }
        }
    }
}

fn names(to: &To, name: &str) -> bool {
    match to {
        To::Name(n) => n == name,
        To::Below(top) => name.strip_suffix(top.as_str()).is_some_and(|below| below.ends_with('.')),
        To::Net(..) => false,
    }
}

fn holds(to: &To, a: IpAddr) -> bool {
    match to {
        To::Net(net, bits) => net.is_ipv4() == a.is_ipv4() && first(*net, *bits) == first(a, *bits),
        _ => false,
    }
}

/// The first `n` bits of an address, of which there is one at least.
fn first(a: IpAddr, n: u8) -> u128 {
    match a {
        IpAddr::V4(a) => u128::from(u32::from(a) >> (32 - n)),
        IpAddr::V6(a) => u128::from(a) >> (128 - n),
    }
}

fn entry(text: &str) -> Result<Entry, String> {
    let words = || TOOLS.map(|(w, _)| w).join(", ");
    let bad = |why: &str| format!("allow = {text:?}: {why}");
    let (to, port) = text
        .rsplit_once(':')
        .filter(|(to, _)| !to.contains(':') || to.starts_with('['))
        .ok_or_else(|| bad(&format!("write a host with its port, as github.com:443, or one of {}", words())))?;
    let port: u16 = port.parse().ok().filter(|p| *p > 0).ok_or_else(|| bad("the port is a number"))?;
    let parsed =
        |s: &str| Host::parse(s).map_err(|why| bad(&format!("{why} (a name in other letters is written xn--…)")));
    let to = if let Some(top) = to.strip_prefix("*.") {
        match parsed(top)? {
            // All of `com` is no list.
            Host::Name(n) if n.contains('.') => To::Below(n),
            _ => return Err(bad("a star stands before a name of two parts or more, as *.example.com")),
        }
    } else if let Some((net, bits)) = to.split_once('/') {
        let (net, bits) = match net.strip_prefix('[') {
            Some(net) => (net, bits.strip_suffix(']').ok_or_else(|| bad("a network is written [fd00::/8]:443"))?),
            None => (net, bits),
        };
        let Host::Addr(a) = parsed(net)? else {
            return Err(bad("a network is an address and how many of its bits count"));
        };
        let most = if a.is_ipv4() { 32 } else { 128 };
        let bits =
            bits.parse().ok().filter(|b| (1..=most).contains(b)).ok_or_else(|| bad("so many bits are no network"))?;
        To::Net(a, bits)
    } else {
        match parsed(to)? {
            Host::Name(n) => To::Name(n),
            Host::Addr(a) => To::Net(a, if a.is_ipv4() { 32 } else { 128 }),
        }
    };
    if let To::Net(a, _) = &to
        && let Some(Closed::Never(what)) = closed(*a)
    {
        return Err(bad(&format!("{what} is closed to every sandbox")));
    }
    Ok(Entry { text: text.to_string(), to, port })
}

const THIS: Closed = Closed::Never("this machine");
const LINK: Closed = Closed::Never("an address of the local link");
const PRIVATE: Closed = Closed::UnlessNamed("an address of a private network");

/// Whether an address is one of those that are no host of the internet.
pub fn closed(a: IpAddr) -> Option<Closed> {
    match a {
        IpAddr::V4(a) => {
            let [x, y, z, _] = a.octets();
            match (x, y) {
                (0 | 127, _) => Some(THIS),
                (169, 254) => Some(LINK),
                (224.., _) => Some(Closed::Never("no address of one host")),
                (10, _) | (192, 168) | (172, 16..=31) | (100, 64..=127) | (198, 18 | 19) => Some(PRIVATE),
                (192, 0) if z == 0 => Some(PRIVATE),
                _ => None,
            }
        }
        IpAddr::V6(a) => {
            let s = a.segments();
            // One that carries an IPv4 address is as closed as that: mapped, compatible, NAT64's and 6to4's.
            let within = |hi: u16, lo: u16| Some(Ipv4Addr::from((u32::from(hi) << 16) | u32::from(lo)));
            let v4 = match s {
                [0, 0, 0, 0, 0, 0xffff, hi, lo] => within(hi, lo),
                [0, 0, 0, 0, 0, 0, hi, lo] if hi != 0 => within(hi, lo),
                [0x64, 0xff9b, 0, 0, 0, 0, hi, lo] => within(hi, lo),
                [0x2002, hi, lo, ..] => within(hi, lo),
                _ => None,
            };
            if let Some(v4) = v4 {
                return closed(v4.into());
            }
            match s[0] {
                0 => Some(THIS),
                0xfe80..=0xfebf => Some(LINK),
                0xff00.. => Some(Closed::Never("no address of one host")),
                0xfc00..=0xfdff | 0xfec0..=0xfeff => Some(PRIVATE),
                // NAT64's for a network's own use.
                0x64 => Some(PRIVATE),
                _ => None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(allow: &[&str]) -> Rules {
        Rules::parse(&allow.iter().map(|s| s.to_string()).collect::<Vec<_>>(), false).unwrap()
    }

    fn allowed(r: &Rules, host: &str, port: u16) -> bool {
        Host::parse(host).is_ok_and(|h| matches!(r.decide(&h, port), Verdict::Allowed(_)))
    }

    #[test]
    fn a_list_lets_through_what_it_names_and_nothing_that_looks_like_it() {
        let r = rules(&["github", "Example.com:443", "*.cdn.example:443", "10.1.0.0/16:8443", "[2001:db8::7]:443"]);
        // A pattern lets data out in the names that are asked for: whoever wants one writes it.
        assert!(TOOLS.iter().all(|(_, list)| !list.iter().any(|e| e.contains('*'))));
        for (host, port, is) in [
            ("github.com", 22, true),
            ("github.com", 80, false),
            ("raw.githubusercontent.com", 443, true),
            ("data.githubusercontent.com", 443, false),
            ("githubusercontent.com", 443, false),
            ("evilgithubusercontent.com", 443, false),
            ("github.com.evil.example", 443, false),
            ("GitHub.COM.", 443, true),
            ("example.com", 443, true),
            ("www.example.com", 443, false),
            ("a.b.cdn.example", 443, true),
            ("cdn.example", 443, false),
            ("10.1.2.3", 8443, true),
            ("::ffff:10.1.2.3", 8443, true),
            ("10.2.0.1", 8443, false),
            ("10.1.2.3", 443, false),
            ("2001:db8::7", 443, true),
            ("[2001:0db8:0::7]", 443, true),
            ("2001:db8::8", 443, false),
            ("1.1.1.1", 443, false),
        ] {
            assert_eq!(allowed(&r, host, port), is, "{host}:{port}");
        }
        let by = |host: &str, port| r.decide(&Host::parse(host).unwrap(), port);
        assert_eq!(by("api.github.com", 443), Verdict::Allowed("github: api.github.com:443".into()));
        let Verdict::Refused(why) = by("github.com", 80) else { panic!() };
        assert_eq!(why, "this profile's list has it with port 22, 443 alone");
    }

    /// What some resolver would take for an address is never looked up as a name.
    #[test]
    fn an_address_has_one_spelling() {
        for odd in [
            "2130706433",
            "0x7f000001",
            "0x7f.0.0.1",
            "0177.0.0.1",
            "127.1",
            "127.0.0.1.1",
            "1.2.3.0x4",
            "127.0.0.01",
            "",
            ".",
            "a..b",
            "a b",
            "a/b",
            "exämple.com",
            "ＧitHub.com",
            "fe80::1%en0",
            "[::1",
            "a:b",
            "host\0",
            "github.com..",
            "1.2.3.4..",
        ] {
            assert!(Host::parse(odd).is_err(), "{odd}: {:?}", Host::parse(odd));
        }
        assert_eq!(Host::parse("127.0.0.1."), Ok(Host::Addr("127.0.0.1".parse().unwrap())));
        assert_eq!(Host::parse("xn--exmple-cua.com"), Ok(Host::Name("xn--exmple-cua.com".into())));
        assert_eq!(Host::parse("::FFFF:7f00:1"), Ok(Host::Addr("127.0.0.1".parse().unwrap())));
    }

    #[test]
    fn this_machine_and_the_networks_around_it_are_closed_in_every_dress() {
        let never = |a: &str| matches!(closed(a.parse().unwrap()), Some(Closed::Never(_)));
        for a in [
            "127.0.0.1",
            "127.9.9.9",
            "0.0.0.0",
            "169.254.169.254",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "::",
            "fe80::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::127.0.0.1",
            "64:ff9b::7f00:1",
            "2002:7f00:1::",
            "64:ff9b::a9fe:a9fe",
        ] {
            assert!(never(a), "{a}");
        }
        let private = |a: &str| matches!(closed(a.parse().unwrap()), Some(Closed::UnlessNamed(_)));
        for a in [
            "10.0.0.1",
            "172.16.0.1",
            "172.31.255.1",
            "192.168.1.1",
            "100.100.100.100",
            "fd7a:115c:a1e0::1",
            "fc00::1",
            "::ffff:192.168.0.1",
            "64:ff9b::c0a8:1",
            "2002:a00:1::",
            "198.18.0.5",
        ] {
            assert!(private(a), "{a}");
        }
        for a in ["1.1.1.1", "172.32.0.1", "100.128.0.1", "2606:4700::1111", "64:ff9b::101:101", "::ffff:8.8.8.8"] {
            assert_eq!(closed(a.parse().unwrap()), None, "{a}");
        }

        // An allowed name's address: a private one only when the list has it as well.
        let r = rules(&["git.corp.example:443", "10.0.0.7:443"]);
        assert_eq!(r.closed("10.0.0.7".parse().unwrap(), 443), None);
        let why = r.closed("10.0.0.8".parse().unwrap(), 443).unwrap();
        assert!(why.ends_with("the list has to name too: \"10.0.0.8:443\""), "{why}");
        assert!(r.closed("::ffff:127.0.0.1".parse().unwrap(), 443).unwrap().contains("this machine"));
        assert_eq!(r.closed("93.184.215.14".parse().unwrap(), 443), None);
    }

    #[test]
    fn a_list_that_is_none_says_what_to_write() {
        for (text, why) in [
            ("github.com", "write a host with its port"),
            ("gitlab", "or one of github, cargo, npm, pypi, nix"),
            ("github.com:https", "the port is a number"),
            ("github.com:0", "the port is a number"),
            ("*:443", "is no name"),
            ("*.com:443", "a name of two parts"),
            ("a.*.com:443", "is no name"),
            ("https://github.com:443", "write a host"),
            ("bücher.example:443", "xn--"),
            ("127.0.0.1:80", "this machine is closed"),
            ("169.254.169.254:80", "closed to every sandbox"),
            ("10.0.0.0/33:80", "no network"),
            ("0.0.0.0/0:443", "no network"),
            ("0177.0.0.1:80", "no usual spelling"),
            ("::1:80", "write a host"),
        ] {
            let e = Rules::parse(&[text.to_string()], false).unwrap_err();
            assert!(e.contains(why), "{text}: {e}");
        }
        let every: Vec<String> = TOOLS.iter().map(|(w, _)| w.to_string()).collect();
        assert_eq!(Rules::parse(&every, false).unwrap().ports(), [22, 443]);
    }
}
