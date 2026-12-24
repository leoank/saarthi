//! What a running identity shows once the control server expires or deletes it, and what brings
//! it back: `logout <state directory> <expire|delete>`, beside `with-headscale.sh`.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sandhi_tailnet::{AuthKey, Options, Tailnet};

async fn start(dir: &Path) -> anyhow::Result<Arc<Tailnet>> {
    Tailnet::start(Options {
        name: "probe".into(),
        dir: dir.into(),
        hostname: "probe".into(),
        authkey: Some(AuthKey::File(std::env::var("SAARTHI_TAILNET_AUTHKEY_FILE")?.into())),
        ephemeral: false,
        give_up_after: Some(Duration::from_secs(40)),
        stall_after: None,
    })
    .await
}

async fn state(t: &Arc<Tailnet>) -> String {
    let s = t.status().await.unwrap();
    format!(
        "{} auth_url={} expired={} health={}",
        s["BackendState"].as_str().unwrap_or("?"),
        !s["AuthURL"].as_str().unwrap_or("").is_empty(),
        s["Self"]["Expired"].as_bool().unwrap_or(false),
        s["Health"]
    )
}

fn headscale(args: &str) -> String {
    let out = Command::new("sh").arg("-c").arg(format!("$HEADSCALE {args}")).output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned() + String::from_utf8_lossy(&out.stderr).as_ref()
}

fn nodes() -> Vec<(String, String)> {
    let v: serde_json::Value = serde_json::from_str(&headscale("nodes list -o json")).unwrap_or_default();
    v.as_array()
        .into_iter()
        .flatten()
        .map(|n| (n["id"].to_string(), n["given_name"].as_str().unwrap_or("?").to_string()))
        .collect()
}

/// Prints the state each time it changes, for `secs`.
async fn watch(t: &Arc<Tailnet>, secs: u64) {
    let (began, mut last) = (Instant::now(), String::new());
    while began.elapsed() < Duration::from_secs(secs) {
        let now = state(t).await;
        if now != last {
            println!("  {:5.1} s  {now}", began.elapsed().as_secs_f32());
            last = now;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let (dir, how) = (std::env::args().nth(1).unwrap(), std::env::args().nth(2).unwrap());
    let dir = Path::new(&dir);
    let t = start(dir).await?;
    println!("joined: {} at headscale {:?}", t.ips(), nodes());
    watch(&t, 3).await;
    let id = nodes()[0].0.clone();
    println!("{how}: {}", headscale(&format!("nodes {how} -i {id} --force")).trim());
    watch(&t, 30).await;
    drop(t);
    for n in 1..=2 {
        println!("closed and started again on its state with the key, {n}");
        let began = Instant::now();
        match start(dir).await {
            Ok(again) => {
                println!("  joined after {:.1} s: {} at headscale {:?}", began.elapsed().as_secs_f32(), again.ips(), nodes());
                watch(&again, 5).await;
                return Ok(());
            }
            Err(e) => println!("  not after {:.1} s: {e:#}", began.elapsed().as_secs_f32()),
        }
    }
    Ok(())
}
