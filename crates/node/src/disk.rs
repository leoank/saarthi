//! The reads a harness asks for, done on this machine ([`Files`]).

use std::io::Read;
use std::path::{Path, PathBuf};

use saarthi_harness::Files;

pub struct Disk;

impl Files for Disk {
    fn head(&self, path: &Path, max: usize) -> Option<String> {
        let mut bytes = Vec::new();
        std::fs::File::open(path).ok()?.take(max as u64).read_to_end(&mut bytes).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn list(&self, dir: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect()
    }
}
