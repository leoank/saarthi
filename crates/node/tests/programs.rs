//! No test starts the `claude` or the `pi` of the machine that it runs on, which a login shell finds whatever PATH the test
//! has: each names the program of its node, a stand-in or none at all. And a stand-in is written by
//! `write_program`, or Linux may refuse to start it.

use std::path::Path;

/// Starts the real one because that is what it asks of, and is run by hand.
const REAL: [&str; 2] = ["boxes_real.rs", "real_claude.rs"];

fn sources(dir: &Path, found: &mut Vec<(String, String)>) {
    for file in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        if file.is_dir() {
            sources(&file, found);
        } else if name.ends_with(".rs") && name != "programs.rs" && !REAL.contains(&name.as_str()) {
            found.push((file.display().to_string(), std::fs::read_to_string(&file).unwrap()));
        }
    }
}

#[test]
fn every_test_names_the_program_of_its_node() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut found = Vec::new();
    for of in std::fs::read_dir(crates).unwrap().flatten() {
        sources(&of.path().join("tests"), &mut found);
    }
    assert!(found.len() > 40, "{}", found.len());
    let mut wrong = Vec::new();
    for (file, text) in &found {
        // By its bare name it is the login shell's to find, which is a stand-in only in a home of the test's.
        let homes = text.contains(r#"set_var("HOME""#);
        if !homes && ["\"claude\".into()", "\"claude\",", "(\"claude\")"].iter().any(|bare| named(text, bare)) {
            wrong.push(format!("{file}: starts whatever `claude` there is"));
        }
        if text.contains("from_mode(0o7") {
            wrong.push(format!("{file}: writes a program itself, and not by `write_program`"));
        }
        for (at, _) in text.match_indices("Options::new(\"") {
            // What is told in the same function, before or after.
            let from = text[..at].rfind("\nfn ").max(text[..at].rfind("fn ")).unwrap_or(0);
            let to = text[at..].find("\n}\n").map_or(text.len(), |n| at + n);
            let told = ["claude: ", ".claude = "].iter().any(|told| text[from..to].contains(told));
            if !told && !homes {
                wrong.push(format!("{file}: a node that is not told its `claude`"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Whether a program is named so, and not a file or a folder of that name.
fn named(text: &str, bare: &str) -> bool {
    text.match_indices(bare).any(|(at, _)| !text[..at].ends_with("join") && !text[..at].ends_with("set_file_name"))
}
