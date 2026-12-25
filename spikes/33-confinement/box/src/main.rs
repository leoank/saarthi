//! box <policy.json> -- <command> [args...]
//!
//! Runs a command in mxc's sandbox with its own stdin, stdout and stderr, as `containment::spawn_seatbelt`
//! does: the same request, but for what the policy names. The last line on stderr is `box: pid <n>` at the start.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, OwnedFd};

use mxc_sdk::v1::policy::{
    FilesystemPolicy, NetworkAction, NetworkEgressPolicy, NetworkIngressPolicy, NetworkPolicy, NetworkRuntimeConfig,
};
use mxc_sdk::v1::{self, ContainerRequest, Containment};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    #[serde(default)]
    readwrite: Vec<String>,
    #[serde(default)]
    readonly: Vec<String>,
    #[serde(default)]
    denied: Vec<String>,
    /// `open`, `none`, or a proxy's URL, which alone is then in reach.
    network: String,
    env: BTreeMap<String, String>,
    cwd: String,
}

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// A pipe's end as a file whose reads and writes wait: mxc hands them over for an async runtime.
fn waits(fd: OwnedFd) -> File {
    // SAFETY: plain calls on a descriptor that is open.
    unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFL, libc::fcntl(fd.as_raw_fd(), libc::F_GETFL) & !libc::O_NONBLOCK) };
    File::from(fd)
}

/// Everything from `from` to `to`, at once.
fn pump(mut from: impl Read + Send + 'static, mut to: impl Write + Send + 'static) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut buf = [0; 65536];
        while let Ok(n) = from.read(&mut buf) {
            if n == 0 || to.write_all(&buf[..n]).and_then(|()| to.flush()).is_err() {
                break;
            }
        }
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert!(args.len() > 2 && args[1] == "--", "box <policy.json> -- <command> [args...]");
    let p: Policy = serde_json::from_str(&std::fs::read_to_string(&args[0]).expect("the policy")).expect("the policy");
    #[cfg(target_os = "macos")]
    let containment = {
        let mut seatbelt = mxc_sdk::v1::configs::SeatbeltConfig::default();
        seatbelt.extra_mach_lookups = vec!["com.apple.system.opendirectoryd.libinfo".into()];
        Containment::Seatbelt(seatbelt)
    };
    #[cfg(not(target_os = "macos"))]
    let containment = Containment::Bubblewrap;
    let open = p.network == "open";
    let request = ContainerRequest {
        containment,
        filesystem: Some(FilesystemPolicy {
            readwrite_paths: p.readwrite,
            readonly_paths: p.readonly,
            denied_paths: p.denied,
            ..Default::default()
        }),
        network: Some(NetworkPolicy {
            egress: Some(NetworkEgressPolicy {
                default: Some(if open { NetworkAction::Allow } else { NetworkAction::Deny }),
                ..Default::default()
            }),
            ingress: Some(NetworkIngressPolicy {
                default: Some(NetworkAction::Deny),
                host_loopback: Some(NetworkAction::Deny),
            }),
            runtime_config: p
                .network
                .starts_with("http")
                .then(|| NetworkRuntimeConfig { network_proxy: Some(p.network.clone()) }),
        }),
        environment: Some(p.env.into_iter().collect()),
        inherit_default_environment: Some(false),
        working_directory: Some(p.cwd),
        ..ContainerRequest::new(format!("exec {}", args[2..].iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ")))
    };
    let mut proc = v1::spawn(request, Default::default()).unwrap_or_else(|e| {
        eprintln!("box: could not start: {e}");
        std::process::exit(97);
    });
    eprintln!("box: pid {}", proc.id());
    let io = proc.take_native_stdio().expect("its pipes").expect("its pipes");
    pump(std::io::stdin(), waits(io.stdin.expect("stdin")));
    let out = pump(waits(io.stdout.expect("stdout")), std::io::stdout());
    let err = pump(waits(io.stderr.expect("stderr")), std::io::stderr());
    let code = loop {
        match proc.try_wait() {
            Ok(Some(code)) => break code,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(e) => {
                eprintln!("box: {e}");
                break 98;
            }
        }
    };
    // What a process left behind holds open is not waited for.
    std::thread::sleep(std::time::Duration::from_millis(100));
    drop((out, err));
    std::process::exit(code);
}
