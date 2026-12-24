//! The part of `Spawner::fork` between the hub's lines and claude, with nothing around it: the
//! hub's lines on stdin; the fork's transcript and the memory it adds written under <out>.
//! fixed <out> <from memory dir> <from cwd> <from home> <from id> <to cwd> <to home> <to root> <id>
use std::io::Read;
use std::path::Path;

use saarthi_node::{fork, transcript};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [out, memory, from_cwd, from_home, from_id, to_cwd, to_home, to_root, id] = &a[..] else { panic!("nine arguments") };
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).unwrap();
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut moves = fork::moves(from_cwd, to_cwd, from_home, to_home);
    moves.extend(fork::name_moves(fork::recorded_memory(&lines).as_deref(), Path::new(to_root), (from_cwd, from_id), (to_cwd, id)));
    let mut to = fork::Relocation::new(&moves);
    let moved: Vec<String> = lines.iter().filter_map(|l| to.line(l)).collect();
    std::fs::write(Path::new(out).join("fork.jsonl"), transcript::rebuild(&moved)).unwrap();
    let dir = Path::new(out).join("memory");
    let n = fork::add_memory(&dir, &fork::read_memory(Path::new(memory)), &moves).unwrap();
    println!("{} lines, {} moved, {n} memory files", lines.len(), moved.len());
}
