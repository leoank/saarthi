//! EXP-20261227-b85b7e, H8: how long it takes to walk a folder for `.claude` and `.mcp.json` by names alone, and what is there.
//! `rustc -O walk.rs && ./walk <threads> <folder>...`
use std::path::PathBuf;
use std::sync::{Condvar, Mutex};

struct Todo {
    dirs: Vec<PathBuf>,
    busy: usize,
    seen: usize,
    hits: Vec<PathBuf>,
}

fn walk(top: PathBuf, threads: usize) -> (usize, Vec<PathBuf>) {
    let todo = Mutex::new(Todo { dirs: vec![top], busy: 0, seen: 0, hits: vec![] });
    let more = Condvar::new();
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let mut t = todo.lock().unwrap();
                while t.dirs.is_empty() && t.busy > 0 {
                    t = more.wait(t).unwrap();
                }
                let n = t.dirs.len().div_ceil(threads).min(64);
                if n == 0 {
                    return more.notify_all();
                }
                let at = t.dirs.len() - n;
                let mine = t.dirs.split_off(at);
                t.busy += 1;
                drop(t);
                let (mut dirs, mut hits, mut seen) = (vec![], vec![], 0);
                for e in mine.iter().flat_map(std::fs::read_dir).flatten().flatten() {
                    seen += 1;
                    let name = e.file_name();
                    let is = |n: &str| name.eq_ignore_ascii_case(n);
                    if is(".claude") || is(".mcp.json") {
                        hits.push(e.path());
                    }
                    if e.file_type().is_ok_and(|t| t.is_dir()) && !is(".git") {
                        dirs.push(e.path());
                    }
                }
                let mut t = todo.lock().unwrap();
                t.busy -= 1;
                t.seen += seen;
                t.dirs.append(&mut dirs);
                t.hits.append(&mut hits);
                more.notify_all();
            });
        }
    });
    let t = todo.into_inner().unwrap();
    (t.seen, t.hits)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let threads = args.next().unwrap().parse().unwrap();
    for dir in args {
        let mut times = vec![];
        let mut found = (0, vec![]);
        for _ in 0..4 {
            let start = std::time::Instant::now();
            found = walk(dir.clone().into(), threads);
            times.push(start.elapsed().as_millis());
        }
        println!("{dir}: {} names, {} found, {threads} threads, ms {times:?}", found.0, found.1.len());
    }
}
