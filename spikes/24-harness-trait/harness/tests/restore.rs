//! A restore pushed line by line, over the transcripts `$TRANSCRIPTS` names, against the one written with
//! the whole conversation in view: how often the memory's name, which only the recorded prompt gives,
//! comes too late for a line before it, and what the largest costs. Prints counts and no text.
//! `TRANSCRIPTS=~/.claude/projects cargo test -p saarthi-harness --test restore -- --ignored --nocapture`

use std::io::{BufRead, BufReader};
use std::path::PathBuf;

use saarthi_harness::claude::Claude;
use saarthi_harness::claude::restore::recorded_memory;
use saarthi_harness::{Harness, Place, Records};
use serde_json::Value;

fn place(machine: &str, session: &str, cwd: &str, home: &str, project: &str) -> Place {
    let s = str::to_string;
    Place { machine: s(machine), session: s(session), cwd: s(cwd), home: s(home), project: s(project) }
}

fn written(lines: impl Iterator<Item = String>, from: &Place) -> impl Iterator<Item = String> {
    let mut restore = Claude.records().unwrap().restore(place("b", "new", "/srv/work", "/home/x", "/srv/repo"));
    restore.from(from);
    lines.filter_map(move |l| restore.line(&l))
}

fn transcripts() -> Vec<PathBuf> {
    let root = std::env::var("TRANSCRIPTS").expect("TRANSCRIPTS names a directory");
    let dirs = std::fs::read_dir(root).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_dir());
    let files = dirs.flat_map(|d| std::fs::read_dir(d).unwrap().flatten().map(|e| e.path()));
    files.filter(|p| p.extension().is_some_and(|e| e == "jsonl")).collect()
}

fn lines(path: &PathBuf) -> impl Iterator<Item = String> + use<> {
    BufReader::new(std::fs::File::open(path).unwrap()).lines().map_while(Result::ok)
}

#[test]
#[ignore = "reads the transcripts under $TRANSCRIPTS"]
fn pushed_line_by_line_it_is_the_same_but_for_what_comes_before_the_recorded_prompt() {
    let home = std::env::var("HOME").unwrap();
    let (mut files, mut recorded, mut late, mut late_lines, mut all_lines) = (0, 0, 0, 0, 0);
    for path in transcripts() {
        // The largest has a test of its own.
        if std::fs::metadata(&path).unwrap().len() > 100 << 20 {
            continue;
        }
        let all: Vec<String> = lines(&path).filter(|l| Claude.read(l, true).is_some_and(|r| r.kept)).collect();
        let Some(cwd) =
            all.iter().find_map(|l| Some(serde_json::from_str::<Value>(l).ok()?["cwd"].as_str()?.to_string()))
        else {
            continue;
        };
        files += 1;
        let id = path.file_stem().unwrap().to_string_lossy().into_owned();
        let memory = recorded_memory(&all);
        recorded += u32::from(memory.is_some());
        let known = place("a", &id, &cwd, &home, memory.as_deref().unwrap_or_default());
        let unknown = Place { project: String::new(), ..known.clone() };
        let (whole, pushed): (Vec<_>, Vec<_>) =
            (written(all.iter().cloned(), &known).collect(), written(all.iter().cloned(), &unknown).collect());
        assert_eq!(whole.len(), pushed.len());
        let unlike = whole.iter().zip(&pushed).filter(|(a, b)| a != b).count();
        all_lines += whole.len();
        late_lines += unlike;
        late += u32::from(unlike > 0);
    }
    println!("{files} transcripts, {all_lines} lines; {recorded} have a recorded prompt that names the memory");
    println!("written otherwise when that name is not known beforehand: {late_lines} lines in {late} transcripts");
}

/// `/usr/bin/time -l` on the test's binary gives the peak.
#[test]
#[ignore = "reads the transcripts under $TRANSCRIPTS"]
fn the_largest_is_written_line_by_line() {
    let path = transcripts().into_iter().max_by_key(|p| std::fs::metadata(p).unwrap().len()).unwrap();
    let size = std::fs::metadata(&path).unwrap().len();
    let from = place("a", "old", "/home/old/work", &std::env::var("HOME").unwrap(), "/home/old/work");
    let start = std::time::Instant::now();
    let (mut n, mut bytes, mut longest) = (0u64, 0u64, 0);
    for l in written(lines(&path), &from) {
        (n, bytes, longest) = (n + 1, bytes + l.len() as u64 + 1, longest.max(l.len()));
    }
    println!(
        "{} MB read, {n} lines and {} MB written in {:.1} s, the longest line {} MB",
        size >> 20,
        bytes >> 20,
        start.elapsed().as_secs_f32(),
        longest >> 20
    );
}
