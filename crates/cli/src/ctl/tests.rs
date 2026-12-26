use std::path::PathBuf;

use saarthi_proto::control::v1::{StatsGroup, StatsResponse, StatsSplit, TokenCounts};

use super::args::since_ms;
use super::config::{Config, TAILNET_HUB};
use super::print::{profile_word, quota_line, stats_table};
use super::run::pair_link;

#[test]
fn a_profile_says_what_its_sandbox_has_of_the_network() {
    let word = |network: &str, nix| {
        let network = network.into();
        profile_word(&saarthi_proto::event::v1::LaunchProfile {
            name: "box".into(),
            network,
            nix,
            ..Default::default()
        })
    };
    // Of a node before 0.30 nothing is known.
    assert_eq!((word("open", true), word("", false)), ("box".into(), "box".into()));
    assert_eq!(word("none", false), "box (no network)");
    assert_eq!(word("allowlist", false), "box (a list of hosts)");
    assert_eq!(word("none", true), "box (no network, but what the Nix daemon fetches)");
}

#[test]
fn periods_and_the_stats_table_read_as_people_write_them() {
    let now = 1_800_000_000_000;
    assert_eq!(since_ms("7d", now).unwrap(), now - 7 * 86_400_000);
    assert_eq!(since_ms("12h", now).unwrap(), now - 12 * 3_600_000);
    assert_eq!(since_ms("all", now).unwrap(), 0);
    assert_eq!(since_ms("2026-12-01", now).unwrap(), 1_796_083_200_000);
    assert!(since_ms("soon", now).is_err());
    let split = |k: &str, out: u64| StatsSplit {
        key: k.into(),
        messages: 1,
        tokens: Some(TokenCounts { output: out, ..Default::default() }),
    };
    let g = StatsGroup {
        key: "saarthi".into(),
        sessions: 2,
        turns: 5,
        active_ms: 3_900_000,
        turn_ms_p50: 120_000,
        turn_ms_p90: 600_000,
        tokens: Some(TokenCounts { input: 1_000, output: 40_000, cache_read: 2_000_000, cache_write: 9_000 }),
        by_account: vec![split("mrclmb", 30_000), split("bodygram", 10_000)],
        by_model: vec![split("claude-opus-5-5", 40_000)],
        ..Default::default()
    };
    let r = StatsResponse { groups: vec![g.clone()], total: Some(g), group_by: "label:project".into() };
    let table = stats_table(&r, "30d");
    let lines: Vec<&str> = table.lines().collect();
    assert_eq!(lines[0], "by label:project, since 30d");
    assert!(
        lines[2].starts_with("saarthi ") && lines[2].ends_with("mrclmb 75% · bodygram 25% · opus-5-5 100%"),
        "{table}"
    );
    assert!(lines[2].contains(" 1h 05m ") && lines[2].contains(" 2m/10m ") && lines[2].contains(" 40k "), "{table}");
    assert!(lines[3].starts_with("total "));
}

#[test]
fn a_pairing_link_carries_every_value_encoded() {
    let link = pair_link("My hub", "http://saarthi-hub:7700", "t+/=", Some("tskey-auth-k"));
    assert_eq!(
        link,
        "saarthi://pair?v=1&address=http%3A%2F%2Fsaarthi-hub%3A7700&token=t%2B%2F%3D&name=My%20hub&tailnet_key=tskey-auth-k"
    );
    assert!(!pair_link("", "a", "b", None).contains("name="));
}

#[test]
fn config_fills_what_the_flags_leave_out() {
    use crate::route::Via;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ctl.toml");
    std::fs::write(&path, "hub = \"http://hub:7700\"\ntoken_file = \"~/.config/saarthi/client-token\"\n").unwrap();
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());

    // directly: `hub`
    let (route, token) = Config::load(&path).unwrap().resolve(None, None, true, &path).unwrap();
    assert!(matches!(route.via, Via::Direct));
    assert_eq!(route.address, "http://hub:7700");
    assert_eq!(token, home.join(".config/saarthi/client-token"));

    // by default through the tailnet: the hub's own name there, and the node's key
    let (route, _) = Config::load(&path).unwrap().resolve(None, None, false, &path).unwrap();
    assert_eq!(route.address, TAILNET_HUB);
    assert!(matches!(&route.via, Via::Agent(Some(k)) if *k == home.join(".config/saarthi/tailnet-authkey")));

    // `tailnet_hub` and `tailnet_authkey_file` when set, and `--hub` over either
    std::fs::write(&path, "hub = \"http://hub:7700\"\ntoken_file = \"/t\"\ntailnet_hub = \"http://hub.ts:7700\"\ntailnet_authkey_file = \"~/k\"\n").unwrap();
    let (route, _) = Config::load(&path).unwrap().resolve(None, None, false, &path).unwrap();
    assert_eq!(route.address, "http://hub.ts:7700");
    assert!(matches!(&route.via, Via::Agent(Some(k)) if *k == home.join("k")));
    // `direct = true` in the file, as `--direct`
    std::fs::write(&path, "hub = \"http://hub:7700\"\ntoken_file = \"/t\"\ndirect = true\n").unwrap();
    let (route, _) = Config::load(&path).unwrap().resolve(None, None, false, &path).unwrap();
    assert!(matches!(route.via, Via::Direct));
    let (route, token) = Config::load(&path)
        .unwrap()
        .resolve(Some("http://other:7700".into()), Some("/tmp/t".into()), true, &path)
        .unwrap();
    assert_eq!((route.address.as_str(), token), ("http://other:7700", PathBuf::from("/tmp/t")));
}

#[test]
fn no_config_and_no_flags_names_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ctl.toml");
    assert_eq!(Config::load(&path).unwrap(), Config::default());
    let err = Config::default().resolve(None, Some("/t".into()), true, &path).unwrap_err().to_string();
    assert!(err.contains("--hub") && err.contains("ctl.toml"), "{err}");
    std::fs::write(&path, "hubb = \"x\"\n").unwrap();
    assert!(Config::load(&path).is_err());
}

#[test]
fn a_quota_is_set_and_read_as_people_write_it() {
    use clap::Parser;
    use saarthi_proto::control::v2::{Quota, quota};
    #[derive(Parser)]
    struct Args {
        #[command(subcommand)]
        ctl: super::args::Ctl,
    }
    let of = |line: &str| {
        let args = Args::try_parse_from(std::iter::once("ctl").chain(line.split(' '))).map_err(|e| e.to_string())?;
        let super::args::Ctl::SetQuota { whom, much, .. } = args.ctl else { panic!("another command") };
        much.pick().map(|much| (whom.pick(), much)).map_err(|e| e.to_string())
    };
    let label = |key: &str, value: Option<&str>| {
        quota::Whom::Label(quota::OfLabel { key: key.into(), value: value.map(Into::into) })
    };
    for (line, whom, much) in [
        ("--project demo --percent 30", label("project", Some("demo")), (30.0, quota::Period::SevenDays)),
        ("--label job=7 --percent 5 --per five-hours", label("job", Some("7")), (5.0, quota::Period::FiveHours)),
        ("--without project --tokens 500k --per day", label("project", None), (500e3, quota::Period::Day)),
        ("--client ci --tokens 2.5M --per month", quota::Whom::Client("ci".into()), (2.5e6, quota::Period::Month)),
    ] {
        assert_eq!(of(&format!("set-quota work {line}")).unwrap(), (whom, much), "{line}");
    }
    for bad in [
        "--project demo",
        "--percent 30",
        "--project demo --client ci --percent 3",
        "--project demo --percent 3 --tokens 5",
        "--project demo --percent 3 --per day",
        "--project demo --tokens 5 --per five-hours",
        "--project demo --tokens many",
    ] {
        assert!(of(&format!("set-quota work {bad}")).is_err(), "{bad}");
    }
    let q = Quota {
        id: "q_1".into(),
        account: "work".into(),
        whom: Some(label("project", Some("demo"))),
        period: quota::Period::SevenDays.into(),
        most: 30.0,
        used: 12.34,
        ..Default::default()
    };
    assert_eq!(quota_line(&q), "q_1  work  project=demo  used 12.3% of the week, may use 30%");
    let whom = Some(label("project", None));
    let q = Quota { whom, period: quota::Period::Day.into(), most: 2.5e6, used: 1234.0, only_warns: true, ..q };
    assert_eq!(quota_line(&q), "q_1  work  without project  used 1.2k tokens today, may use 2.5m  only warns");
}
