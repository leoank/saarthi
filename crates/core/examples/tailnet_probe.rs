//! EXP-20261211-j444nn's probe: the CLI's own tailnet identity, on the app's path
//! (`Hub::connect_via_tailnet`). Starts the identity in a state directory (joining with the
//! auth key in a file when it has no state; the key is never printed), calls `ListNodes`
//! through it, and prints the time to the first answer; with `--hold <secs>` it then calls
//! every 2 s for that long, printing each answer or failure and the counts.
//!
//! Usage: tailnet_probe <state dir> <hostname> <authkey file> <hub address> <client token file>
//!        [--hold <secs>] [--label <name>]

use std::time::{Duration, Instant};

use saarthi_core::{Hub, TailnetLogin};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, dir, hostname, key_file, address, token_file, rest @ ..] = args.as_slice() else {
        eprintln!(
            "usage: tailnet_probe <state dir> <hostname> <authkey file> <hub address> <client token file> [--hold <secs>] [--label <name>]"
        );
        std::process::exit(2);
    };
    let flag = |name: &str| rest.iter().position(|a| a == name).and_then(|i| rest.get(i + 1)).cloned();
    let hold: u64 = flag("--hold").and_then(|s| s.parse().ok()).unwrap_or(0);
    let label = flag("--label").unwrap_or_else(|| "probe".into());
    let had_state = std::fs::read_dir(dir).map(|mut d| d.next().is_some()).unwrap_or(false);
    let authkey = std::fs::read_to_string(key_file).ok().map(|k| k.trim().to_string());
    let token = std::fs::read_to_string(token_file).expect("the client token file").trim().to_string();
    let login = TailnetLogin { dir: dir.clone(), hostname: hostname.clone(), authkey };

    let t0 = Instant::now();
    let hub = match Hub::connect_via_tailnet(address.clone(), token, login).await {
        Ok(h) => h,
        Err(e) => {
            println!(
                "{label} start={} connect_failed_after_ms={} error={e}",
                if had_state { "warm" } else { "cold" },
                t0.elapsed().as_millis()
            );
            std::process::exit(1);
        }
    };
    let connected = t0.elapsed();
    let first = hub.nodes().await;
    let answered = t0.elapsed();
    match &first {
        Ok(nodes) => println!(
            "{label} start={} connected_ms={} first_answer_ms={} nodes={}",
            if had_state { "warm" } else { "cold" },
            connected.as_millis(),
            answered.as_millis(),
            nodes.len()
        ),
        Err(e) => println!(
            "{label} start={} connected_ms={} first_call_failed={e}",
            if had_state { "warm" } else { "cold" },
            connected.as_millis()
        ),
    }
    if hold == 0 {
        return;
    }
    let (mut ok, mut failed) = (0u32, 0u32);
    let until = Instant::now() + Duration::from_secs(hold);
    while Instant::now() < until {
        let at = t0.elapsed().as_secs_f32();
        let call = Instant::now();
        match tokio::time::timeout(Duration::from_secs(10), hub.nodes()).await {
            Ok(Ok(_)) => {
                ok += 1;
                println!("{label} t={at:.1}s ok {}ms", call.elapsed().as_millis());
            }
            Ok(Err(e)) => {
                failed += 1;
                println!("{label} t={at:.1}s failed: {e}");
            }
            Err(_) => {
                failed += 1;
                println!("{label} t={at:.1}s failed: no answer in 10 s");
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    println!("{label} held={hold}s ok={ok} failed={failed}");
}
