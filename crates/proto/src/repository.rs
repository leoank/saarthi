//! What a repository is called, the same on every machine that has it (ADR-0117): the host and the path of its address,
//! `github.com/some/app`. Who asks for it, a password that lies in it and the way there are left out, and never told.

/// The longest that one is, and the longest directory that is taken from a node.
const LONGEST: usize = 300;
const LONGEST_PATH: usize = 4096;

/// Whether this is a name as [`name`] makes them: what a node says is asked, as another may have made it.
pub fn is_name(text: &str) -> bool {
    text.split_once('/').and_then(|(host, path)| of(host, path)).is_some_and(|name| name == text)
}

/// Whether this can be a whole directory of a machine's, to be written down and shown.
pub fn is_dir(text: &str) -> bool {
    text.starts_with('/') && text.len() <= LONGEST_PATH && !text.chars().any(char::is_control)
}

/// The name for an address of git's; none for one that is of this machine alone, as a path is, and none for one that cannot
/// be told from something else: what is mistyped there may be a password.
pub fn name(address: &str) -> Option<String> {
    let address = address.trim();
    let (host, path) = match address.split_once("://") {
        Some((way, _)) if way.eq_ignore_ascii_case("file") => return None,
        Some((_, rest)) => rest.split_once('/')?,
        // As ssh takes it, `git@host:path`; before the colon no slash, or it is a path with one in it.
        None => address.split_once(':').filter(|(host, _)| !host.contains('/'))?,
    };
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    // A port, but not the colons of an address in numbers.
    let host = match host.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => host,
    };
    of(host, path)
}

/// What somebody means who names one in a rule: its name as it is, or what several begin with, or an address of it.
pub fn meant(typed: &str) -> Option<String> {
    let typed = typed.trim();
    if typed.contains(':') {
        return name(typed);
    }
    let (host, path) = typed.split_once('/').unwrap_or((typed, ""));
    match path.trim_matches('/') {
        "" => plain(host).then(|| host.to_lowercase()),
        path => of(host, path),
    }
}

fn of(host: &str, path: &str) -> Option<String> {
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path).trim_end_matches('/');
    // Letters and digits of any script with what stands on them, and of the signs those that no address gives a meaning: an `@`,
    // a `:` or a `=` stands beside what is secret, plain or as its number, and what cannot be seen is a sign of nothing good.
    let sign = |c: char| (c.is_alphanumeric() || marks(c) || "-_.~+%,()".contains(c)) && !shows_nothing(c);
    let hides = |p: &str| ["%40", "%3a", "%3d"].iter().any(|n| p.to_ascii_lowercase().contains(n));
    let step = |p: &str| {
        !matches!(p, "" | "." | "..") && p.chars().all(sign) && !p.chars().next().is_some_and(marks) && !hides(p)
    };
    let whole = plain(host) && host.len() + path.len() < LONGEST && path.split('/').all(step);
    whole.then(|| format!("{}/{path}", host.to_lowercase()))
}

/// What stands on a letter or beside it: a vowel's sign, a virama, an accent that is a character of its own.
fn marks(c: char) -> bool {
    use unicode_general_category::{GeneralCategory::*, get_general_category};
    matches!(get_general_category(c), NonspacingMark | SpacingMark | EnclosingMark)
}

/// Letters and marks of which nothing is seen.
fn shows_nothing(c: char) -> bool {
    matches!(c, '\u{34f}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{3164}'
        | '\u{fe00}'..='\u{fe0f}' | '\u{ffa0}' | '\u{e0100}'..='\u{e01ef}')
}

/// A colon only within the brackets of an address in numbers: else a word before it is a user, and one after it a password.
fn plain(host: &str) -> bool {
    let numbers = host.strip_prefix('[').and_then(|h| h.strip_suffix(']'));
    let signs = match numbers {
        Some(h) => h.chars().all(|c| c.is_ascii_hexdigit() || ".:".contains(c)),
        None => host.chars().all(|c| c.is_alphanumeric() || ".-_".contains(c)) && !host.contains(shows_nothing),
    };
    !host.is_empty() && signs && host != "." && host != ".."
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repository_has_one_name_however_it_is_reached() {
        for address in [
            "git@github.com:some/app.git",
            "ssh://git@github.com:22/some/app",
            "https://me:secret@GitHub.com/some/app.git",
            "https://token@github.com/some/app/",
            "git://github.com/some/app.git",
            "github.com:some/app",
        ] {
            assert_eq!(name(address).as_deref(), Some("github.com/some/app"), "{address}");
        }
        assert_eq!(name("git@github.com:Some/App.git").as_deref(), Some("github.com/Some/App"));
        assert_eq!(name("https://gitlab.com/a/b/c.git").as_deref(), Some("gitlab.com/a/b/c"));
        assert_eq!(name("gh-work:some/app").as_deref(), Some("gh-work/some/app"), "an alias of ssh's");
        for none in
            ["/srv/git/app.git", "file:///srv/app", "../app", "./a:b", "app", "", "https://github.com", "git@h:../x"]
        {
            assert_eq!(name(none), None, "{none}");
        }
        for as_it_is in ["github.com/some/app", "h/a/é-1", "[::1]/x/y", "dev.azure.com/org/My%20Project"] {
            assert!(is_name(as_it_is), "{as_it_is}");
        }
        for not in
            ["github.com", "GitHub.com/x/y", "h/x/", "h/x.git", "h/a\nb", "h/\u{202e}x", "me:pw/x", "/x/y", "", "h//x"]
        {
            assert!(!is_name(not), "{not}");
        }
        for honest in ["h/क्षेत्र/x", "h/cafe\u{301}/x", "h/a/b,c", "h/a/(b)", "h/한국어/x", "h/ไทย/x"]
        {
            assert_eq!(name(&format!("https://{honest}")).as_deref(), Some(honest));
        }
        for unseen in ['\u{3164}', '\u{115f}', '\u{ffa0}', '\u{34f}', '\u{fe0f}', '\u{200d}', '\u{2060}'] {
            assert_eq!(name(&format!("h:a/x{unseen}y")), None, "{unseen:?}");
            assert_eq!(name(&format!("h{unseen}:a/x")), None, "{unseen:?}");
        }
        assert_eq!(name("h:a/\u{301}x"), None, "a mark on nothing");
        let long = format!("h:{}", "x".repeat(1_000_000));
        assert_eq!((name(&long), is_name(&format!("h/{}", "x".repeat(1000)))), (None, false));
        assert!(
            is_dir("/home/ana") && !is_dir("home") && !is_dir("/a\nb") && !is_dir(&format!("/{}", "x".repeat(5000)))
        );
        // Whatever stands before the host is told nobody.
        let odd = name("https://a:b@c:secret@github.com/some/app").unwrap();
        assert_eq!(odd, "github.com/some/app");
        // An address that somebody mistyped has no name, rather than one with what was to stay secret.
        for typed in [
            "me:secret@github.com/some/app.git",
            "me:secret@github.com:some/app.git",
            "https://me:pa/ss-secret@github.com/some/app",
            "https://me:12/ss-secret@github.com/some/app",
            "https:me:secret@github.com/some/app",
            "http:/me:secret@h/x",
            "https//me:secret@github.com/some/app",
            "ext::ssh -i secret h x/y",
            "https://github.com/some/app@secret",
            "https://h/x;token=secret",
            "https://h/some/app.git secret",
            "https://me%3Asecret%40github.com/x/y",
            "https://h/me%3Asecret%40github.com/x",
            "https://github.com\\@me:secret/x",
            "https://me:secret/github.com/x",
            "h:a/\u{202e}b",
            "h:a\u{200b}/b",
        ] {
            let name = name(typed);
            assert!(name.as_deref().is_none_or(|n| n == "github.com/some/app"), "{typed} is called {name:?}");
        }
    }

    #[test]
    fn a_rule_names_one_or_all_below_a_name() {
        let is = |typed: &str| meant(typed);
        assert_eq!(is("github.com/some/").as_deref(), Some("github.com/some"));
        assert_eq!(is("GitHub.com").as_deref(), Some("github.com"));
        assert_eq!(is("git@github.com:some/app.git").as_deref(), Some("github.com/some/app"));
        assert_eq!(is("github.com/some/app.git").as_deref(), Some("github.com/some/app"));
        assert_eq!((is(""), is("/srv/app"), is("a b/c")), (None, None, None));
    }
}
