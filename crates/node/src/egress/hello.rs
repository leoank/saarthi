//! The name that a TLS connection asks for as it begins, in the clear: a connection that was allowed by one name is not to be
//! one to another that happens to be served at the same address.

/// What the first bytes that a program sent say.
#[derive(Debug, PartialEq, Eq)]
pub enum Said {
    /// Not enough of them yet.
    More,
    /// It is TLS and asks for this name; for none when it names none.
    Tls(Option<String>),
    /// It is something else.
    Other,
    /// It begins as TLS and does not go on as that.
    Broken,
}

/// The most that a client's hello has: with the keys of today's exchanges some 2 kB.
pub const MOST: usize = 1 << 16;

/// Reads it as it comes, each byte once: a program may send it one by one.
#[derive(Default)]
pub struct Reader {
    /// The hello, out of its records, and how far of what was sent it goes.
    hello: Vec<u8>,
    at: usize,
}

impl Reader {
    /// What `sent` says, which is all that came until now.
    pub fn read(&mut self, sent: &[u8]) -> Said {
        if sent.first().is_none_or(|b| *b != 22) {
            return if sent.is_empty() { Said::More } else { Said::Other };
        }
        // The hello may be cut into several records.
        loop {
            let len = length(&self.hello);
            if let Some(len) = len
                && self.hello.len() >= 4 + len
            {
                return match self.hello[0] {
                    1 => name(&self.hello[4..4 + len]).map_or(Said::Broken, Said::Tls),
                    _ => Said::Broken,
                };
            }
            if len.is_some_and(|l| l > MOST) {
                return Said::Broken;
            }
            let Some((head, body)) = sent[self.at..].split_at_checked(5) else { break };
            if head[0] != 22 || head[1] != 3 {
                return Said::Broken;
            }
            let Some(body) = body.get(..two(&head[3..])) else { break };
            self.hello.extend_from_slice(body);
            self.at += 5 + body.len();
        }
        if sent.len() >= MOST { Said::Broken } else { Said::More }
    }
}

fn two(b: &[u8]) -> usize {
    usize::from(b[0]) << 8 | usize::from(b[1])
}

fn length(hello: &[u8]) -> Option<usize> {
    let h = hello.get(..4)?;
    Some(usize::from(h[1]) << 16 | two(&h[2..]))
}

/// Takes what a length of `n` bytes at the start says, and gives it with what follows.
fn part(b: &[u8], n: usize) -> Option<(&[u8], &[u8])> {
    let (len, rest) = b.split_at_checked(n)?;
    rest.split_at_checked(len.iter().fold(0, |all, b| all << 8 | usize::from(*b)))
}

/// The name in a hello's body; `None` when it is not one.
fn name(body: &[u8]) -> Option<Option<String>> {
    let (_, rest) = part(body.get(34..)?, 1)?;
    let (_, rest) = part(rest, 2)?;
    let (_, rest) = part(rest, 1)?;
    if rest.is_empty() {
        return Some(None);
    }
    let (mut all, _) = part(rest, 2)?;
    let mut found = None;
    while !all.is_empty() {
        let (kind, rest) = all.split_at_checked(2)?;
        let (ext, rest) = part(rest, 2)?;
        all = rest;
        if two(kind) == 0 {
            // One list with one name in it, as every client sends; two would leave it to the server which is meant.
            let (list, after) = part(ext, 2)?;
            let (0, one) = (*list.first()?, &list[1..]) else { return None };
            let (host, more) = part(one, 2)?;
            if !after.is_empty() || !more.is_empty() || found.is_some() {
                return None;
            }
            found = Some(String::from_utf8(host.to_vec()).ok()?);
        }
    }
    Some(found)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn read(sent: &[u8]) -> Said {
        Reader::default().read(sent)
    }

    fn sized(n: usize, b: &[u8]) -> Vec<u8> {
        let len = b.len().to_be_bytes();
        [&len[len.len() - n..], b].concat()
    }

    pub fn hello(names: &[&str], cut: usize) -> Vec<u8> {
        let ext = |n: &&str| {
            let list = [&[0][..], &sized(2, n.as_bytes())].concat();
            [&[0, 0][..], &sized(2, &sized(2, &list))].concat()
        };
        let other = [&[0, 43][..], &sized(2, &[2, 3, 4])].concat();
        let exts = [other, names.iter().flat_map(ext).collect()].concat();
        let body =
            [&[3, 3][..], &[7; 32], &sized(1, &[1; 32]), &sized(2, &[0x13, 1]), &sized(1, &[0]), &sized(2, &exts)]
                .concat();
        let hello = [&[1][..], &sized(3, &body)].concat();
        hello.chunks(cut).flat_map(|c| [&[22, 3, 1][..], &sized(2, c)].concat()).collect()
    }

    #[test]
    fn a_hello_says_its_name_however_it_is_cut() {
        for cut in [1, 7, 60, 4096] {
            let whole = hello(&["evil.example"], cut);
            assert_eq!(read(&whole), Said::Tls(Some("evil.example".into())), "in records of {cut}");
            let mut as_it_comes = Reader::default();
            for n in 1..whole.len() {
                assert_eq!(read(&whole[..n]), Said::More, "{n} bytes of it, in records of {cut}");
                assert_eq!(as_it_comes.read(&whole[..n]), Said::More, "{n} bytes of it, in records of {cut}");
            }
            assert_eq!(as_it_comes.read(&whole), Said::Tls(Some("evil.example".into())));
        }
        assert_eq!(read(&hello(&[], 4096)), Said::Tls(None));
        assert_eq!(read(&hello(&["a.example", "b.example"], 4096)), Said::Broken, "two names");
        assert_eq!(read(b"SSH-2.0-x\r\n"), Said::Other);
        assert_eq!(read(b"GET / HTTP/1.1\r\n"), Said::Other);
        assert_eq!(read(b""), Said::More);
        // Never without an end, and nothing that is only called TLS.
        assert_eq!(read(&[22, 3, 1, 0, 4, 1, 255, 255, 255]), Said::Broken);
        assert_eq!(read(&[22, 9, 1, 0, 4, 1, 0, 0, 0]), Said::Broken);
        assert_eq!(read(&[22, 3, 1, 0, 4, 2, 0, 0, 0]), Said::Broken);
        assert_eq!(read(&vec![22; MOST]), Said::Broken);
        let mut empty = [22, 3, 1, 0, 0].repeat(MOST / 5 + 1);
        assert_eq!(read(&empty), Said::Broken);
        empty.truncate(50);
        assert_eq!(read(&empty), Said::More);
    }
}
