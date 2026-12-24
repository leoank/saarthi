//! The repository's own chores: `cargo xtask <command>`.

mod bump;
mod tokens;

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("crates/xtask is two down");
    let done = match args[..] {
        ["bump", version] => bump::run(root, version),
        ["tokens"] => tokens::run(root),
        _ => Err("usage: cargo xtask bump <version> | tokens".into()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: {e}");
            ExitCode::FAILURE
        }
    }
}
