//! Numbers, spans and paths as a person reads them, written once for the clients.

/// Tokens in a few characters: 950, 12k, 4.2M, 1.8G.
#[uniffi::export]
pub fn amount(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{:.0}k", n as f64 / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1}M", n as f64 / 1e6),
        _ => format!("{:.1}G", n as f64 / 1e9),
    }
}

/// Tokens where a hundred counts, as a turn's: 950, 12.3k, 4.21M.
#[uniffi::export]
pub fn thousands(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1000..=999_999 => format!("{:.1}k", n as f64 / 1000.0),
        _ => format!("{:.2}M", n as f64 / 1e6),
    }
}

#[uniffi::export]
pub fn dollars(usd: f64) -> String {
    if usd < 0.01 { format!("${usd:.3}") } else { format!("${usd:.2}") }
}

/// What a call took: `120 ms`, `2.3 s`, `1 min 3 s`.
pub fn duration(ms: u64) -> String {
    match ms {
        0..=999 => format!("{ms} ms"),
        1000..=59_999 => format!("{:.1} s", ms as f64 / 1000.0),
        _ => format!("{} min {} s", ms / 60_000, (ms % 60_000) / 1000),
    }
}

/// A turn's time so far, in whole seconds as Claude Code counts it under its box: "45s",
/// "2m 36s", "1h 4m" (phase PHS-20261214-rk9bm8 item 30).
#[uniffi::export]
pub fn elapsed(ms: u64) -> String {
    let s = ms / 1000;
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m {}s", s / 60, s % 60),
        _ => format!("{}h {}m", s / 3600, (s % 3600) / 60),
    }
}

/// A span in a table: 45s, 12m, 3h 05m.
#[uniffi::export]
pub fn span(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m", s / 60),
        _ => format!("{}h {:02}m", s / 3600, s % 3600 / 60),
    }
}

/// How long a session or a shell ran, in a sentence: `40 s`, `12 min`, `3 h 5 min`.
#[uniffi::export]
pub fn lasted(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min", s / 60),
        _ => format!("{} h {} min", s / 3600, (s % 3600) / 60),
    }
}

/// How long until a time, as short as it reads: 45m, 3h10m, 4d2h.
#[uniffi::export]
pub fn until(ms: i64) -> String {
    let m = (ms + 59_999) / 60_000;
    match m {
        0..60 => format!("{m}m"),
        60..1440 => format!("{}h{:02}m", m / 60, m % 60),
        _ => format!("{}d{}h", m / 1440, (m % 1440) / 60),
    }
}

/// How long ago: `just now`, `12 min ago`, `3 h ago`, `5 d ago`.
#[uniffi::export]
pub fn ago(ms: i64, now_ms: i64) -> String {
    let mins = (now_ms - ms).max(0) / 60_000;
    match mins {
        0 => "just now".into(),
        m if m < 60 => format!("{m} min ago"),
        m if m < 48 * 60 => format!("{} h ago", m / 60),
        m => format!("{} d ago", m / (24 * 60)),
    }
}

/// The day a time falls on in UTC, `2027-11-11`: a date that is kept, as an expiry.
pub fn date(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms).map(|t| t.strftime("%Y-%m-%d").to_string()).unwrap_or_else(|_| ms.to_string())
}

/// A path with the home directory as `~`.
#[uniffi::export]
pub fn short_path(path: &str) -> String {
    let mut parts = path.splitn(4, '/');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(""), Some("Users" | "home"), Some(_), rest) => {
            format!("~/{}", rest.unwrap_or("")).trim_end_matches('/').to_string()
        }
        _ => path.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_and_spans_read_as_people_write_them() {
        assert_eq!([950, 12_345, 4_200_000, 1_800_000_000].map(amount), ["950", "12k", "4.2M", "1.8G"]);
        assert_eq!([950, 12_345, 4_210_000].map(thousands), ["950", "12.3k", "4.21M"]);
        assert_eq!([0.004, 1.5].map(dollars), ["$0.004", "$1.50"]);
        assert_eq!([120, 2_300, 63_000].map(duration), ["120 ms", "2.3 s", "1 min 3 s"]);
        assert_eq!([45_000, 156_000, 3_840_000].map(elapsed), ["45s", "2m 36s", "1h 4m"]);
        assert_eq!([45_000, 720_000, 11_100_000].map(span), ["45s", "12m", "3h 05m"]);
        assert_eq!([45_000, 720_000, 11_100_000].map(lasted), ["45 s", "12 min", "3 h 5 min"]);
        assert_eq!([60_000, 11_400_000, 353_000_000].map(until), ["1m", "3h10m", "4d2h"]);
        assert_eq!(date(1_796_083_200_000), "2026-12-01");
    }

    #[test]
    fn paths_and_ages_read_short() {
        assert_eq!(short_path("/Users/ank/workspace/x"), "~/workspace/x");
        assert_eq!(short_path("/home/ank"), "~");
        assert_eq!(short_path("/srv/x"), "/srv/x");
        let since = |ms| ago(0, ms);
        assert_eq!(
            [30_000, 5 * 60_000, 3 * 3_600_000, 3 * 86_400_000].map(since),
            ["just now", "5 min ago", "3 h ago", "3 d ago"]
        );
    }
}
