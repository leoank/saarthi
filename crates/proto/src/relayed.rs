//! What of the Claude API is asked for with an account's token: its `/v1/` and nothing else of the account.

/// Whether a request for `path`, with its query, is one for the API's `/v1/`, however whoever sends it on reads it.
/// The library that sends it takes `..` out of a path, also when it is written `%2e%2e`, and the server may read more than
/// that; so what could be read as another path is refused and not mended. The API's own paths have none of it.
pub fn is_v1(path: &str) -> bool {
    let Some(rest) = path.split('?').next().and_then(|p| p.strip_prefix("/v1/")) else { return false };
    let printed = path.bytes().all(|b| b.is_ascii_graphic() && !matches!(b, b'\\' | b'#'));
    printed
        && rest.split('/').all(|part| {
            decoded(part).is_some_and(|p| {
                p != b"." && p != b".." && !p.iter().any(|b| b.is_ascii_control() || matches!(b, b'/' | b'\\' | b'%'))
            })
        })
}

/// With what is written as `%2e` read once; none when that is no such thing.
fn decoded(part: &str) -> Option<Vec<u8>> {
    let (mut out, mut bytes) = (Vec::new(), part.bytes());
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'%' => {
                let mut digit = || (bytes.next()? as char).to_digit(16);
                (digit()? * 16 + digit()?) as u8
            }
            b => b,
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::is_v1;

    #[test]
    fn only_what_nobody_can_read_as_another_path_is_the_apis() {
        for path in [
            "/v1/messages",
            "/v1/messages?beta=true",
            "/v1/messages/count_tokens?beta=true",
            "/v1/models/claude-opus-5-6%5B1m%5D",
            "/v1/models?after_id=a/../b&limit=1000",
            "/v1/files/file_01.a..b",
            "/v1/",
        ] {
            assert!(is_v1(path), "{path}");
        }
        for path in [
            "",
            "/v1",
            "v1/messages",
            "//v1/messages",
            "/V1/messages",
            "/api/oauth/profile",
            "/v1/../api/oauth/profile",
            "/v1/%2e%2E/api",
            "/v1/%2e./api",
            "/v1/a/../../api",
            "/v1/..",
            "/v1/..?x",
            "/v1/./messages",
            "/v1/..%2fapi",
            "/v1/..%5Capi",
            "/v1/..\\api",
            "/v1/%252e%252e/api",
            "/v1/.\t./api",
            "/v1/.\n./api",
            "/v1/%00",
            "/v1/%2",
            "/v1/%zz",
            "/v1/messages#/../x",
            "/v1/messages ",
            "/v1/mess\u{e4}ges",
        ] {
            assert!(!is_v1(path), "{path:?}");
        }
    }
}
