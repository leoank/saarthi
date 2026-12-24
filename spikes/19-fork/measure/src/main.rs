//! EXP-20261224-g67txn P8: how long a fork's transcript takes to build, and the peak memory.
//! `today.rs` is `rebuild` (transcript.rs) and `moves`, `rewrite` (fork.rs), cut out of
//! crates/node by run-6.sh. One mode a process, since the peak is the process's.
use std::collections::HashSet;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::time::Instant;

use serde_json::Value;

mod today;

fn peak_mb() -> f64 {
    let mut u: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) };
    u.ru_maxrss as f64 * if cfg!(target_os = "macos") { 1.0 } else { 1024.0 } / 1e6
}

/// The moves in the parsed line, thinking and encoded data left alone.
fn fields(v: &mut Value, moves: &[(String, String)]) {
    match v {
        Value::String(s) => {
            if moves.iter().any(|(f, _)| s.contains(f.as_str())) {
                *s = today::rewrite(s, moves);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|x| fields(x, moves)),
        Value::Object(o) => {
            if !matches!(o.get("type").and_then(Value::as_str), Some("thinking" | "redacted_thinking" | "base64")) {
                o.values_mut().for_each(|x| fields(x, moves));
            }
        }
        _ => {}
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mode, src, out, from_cwd, from_home) = (&a[1], &a[2], &a[3], &a[4], &a[5]);
    let size = std::fs::metadata(src).unwrap().len() as f64 / 1e6;
    let moves = today::moves(from_cwd, "/home/ank/work/proj", from_home, "/home/ank");
    let read = || BufReader::new(std::fs::File::open(src).unwrap()).lines().map(|l| l.unwrap());
    let t;
    match mode.as_str() {
        // as Spawner::fork: the hub's lines in memory, the whole text rebuilt, then moved
        "today" => {
            let lines: Vec<String> = read().collect();
            println!("  holding the hub's lines: {:.0} MB", peak_mb());
            t = Instant::now();
            let transcript = today::rebuild(&lines);
            let rebuilt = t.elapsed();
            let transcript = today::rewrite(&transcript, &moves);
            std::fs::write(out, transcript.as_bytes()).unwrap();
            println!("  rebuild {:.2} s", rebuilt.as_secs_f64());
            drop(lines);
        }
        // each line parsed, moved field by field and written before the next is read
        "stream" => {
            t = Instant::now();
            let mut w = BufWriter::new(std::fs::File::create(out).unwrap());
            let (mut seen, mut last) = (HashSet::new(), None::<String>);
            for line in read() {
                let mut v: Value = serde_json::from_str(&line).unwrap();
                if v["isSidechain"].as_bool() == Some(true) { continue }
                let Some(uuid) = v["uuid"].as_str().map(str::to_string) else { continue };
                if !seen.insert(uuid.clone()) { continue }
                if v["parentUuid"].as_str().is_some_and(|p| !seen.contains(p)) {
                    v["parentUuid"] = last.clone().map_or(Value::Null, Value::String);
                }
                fields(&mut v, &moves);
                serde_json::to_writer(&mut w, &v).unwrap();
                w.write_all(b"\n").unwrap();
                last = Some(uuid);
            }
            w.flush().unwrap();
        }
        _ => panic!("mode"),
    }
    let (secs, peak) = (t.elapsed().as_secs_f64(), peak_mb());
    println!("===RESULT=== {{\"mode\": \"{mode}\", \"os\": \"{}\", \"source_mb\": {size:.1}, \"seconds\": {secs:.2}, \"peak_mb\": {peak:.0}, \"times_source\": {:.1}}}", std::env::consts::OS, peak / size);
}
