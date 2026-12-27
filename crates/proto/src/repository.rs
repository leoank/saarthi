//! What a repository is called, the same on every machine that has it (ADR-0117): the host and the path of its address,
//! `github.com/some/app`. Who asks for it, a password that lies in it and the way there are left out, and never told.

/// The name for an address of git's; none for one that is of this machine alone, as a path is.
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
    let whole = plain(host) && !path.is_empty() && !path.contains(|c: char| c.is_control() || matches!(c, '?' | '#'));
    let steps = path.split('/').all(|p| !matches!(p, "" | "." | ".."));
    (whole && steps).then(|| format!("{}/{path}", host.to_lowercase()))
}

fn plain(host: &str) -> bool {
    !host.is_empty() && host.chars().all(|c| c.is_alphanumeric() || ".-_[]:".contains(c)) && host != "." && host != ".."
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
        // Whatever stands before the host is told nobody.
        let odd = name("https://a:b@c:secret@github.com/some/app").unwrap();
        assert_eq!(odd, "github.com/some/app");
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
