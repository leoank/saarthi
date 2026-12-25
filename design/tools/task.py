"""A long piece of work as an agent does it, for drawing a session with much in it: 42 steps and two replies. Invented."""

PROMPT = "Uploads must survive a restart. Keep the queue on disk, go on with half-sent files, and move the old queue over."
TITLE, WHERE, MACHINE = "Keep uploads across a restart", "parcel:durable-queue on heron", "heron"
PLAN = "The queue lives in memory and its seven callers only push. I will keep one file a job, so that a crash loses at most the job being written."
HALF = "Uploads go on after a restart now, half-sent files from where they stopped. The old queue still has to be moved over."
DONE = """The queue is on disk and uploads survive a restart.

- A job is one file in `queue/`, written before it is sent.
- A half-sent file goes on from the last byte the server has.
- The old `queue.json` is moved over at the first start and kept as `queue.json.old`.

All 42 tests pass. One thing to decide: jobs that failed for good stay on disk. I would drop them after 30 days."""

# (kind, what, result); an edit's result is its lines added and removed, a failure begins with "!"
STEPS = [
    ("read", "src/queue.rs", "212 lines"),
    ("search", "retry in src", "14 matches"),
    ("read", "src/upload.rs", "188 lines"),
    ("read", "docs/queue.md", "64 lines"),
    ("agent", "Find who calls Queue::push", "7 callers in 4 files"),
    ("run", "git log --oneline -8 -- src/queue.rs", "8 lines"),
    ("run", "cargo test queue", "12 passed"),
    ("say", PLAN, ""),
    ("edit", "src/queue.rs", (42, 6)),
    ("write", "src/job.rs", (58, 0)),
    ("run", "cargo check", "!E0277: Instant is not Serialize"),
    ("read", "src/clock.rs", "41 lines"),
    ("edit", "src/job.rs", (3, 2)),
    ("run", "cargo check", "no errors"),
    ("edit", "src/upload.rs", (31, 12)),
    ("run", "cargo check", "!E0382: borrow of moved value: job"),
    ("edit", "src/upload.rs", (2, 1)),
    ("run", "cargo check", "no errors"),
    ("write", "tests/restart.rs", (64, 0)),
    ("run", "cargo test restart", "!1 of 3 failed: half_sent_goes_on"),
    ("read", "src/upload.rs", "61 lines"),
    ("search", "content-range in src", "2 matches"),
    ("agent", "How servers answer a resumed upload", "308 with the last byte it has"),
    ("edit", "src/upload.rs", (14, 5)),
    ("run", "cargo test restart", "!1 of 3 failed: half_sent_goes_on"),
    ("run", "RUST_LOG=debug cargo test half_sent -- --nocapture", "61 lines"),
    ("edit", "src/upload.rs", (1, 1)),
    ("run", "cargo test restart", "3 passed"),
    ("say", HALF, ""),
    ("read", "src/migrate.rs", "77 lines"),
    ("edit", "src/migrate.rs", (26, 0)),
    ("write", "tests/fixtures/queue-v1.json", (18, 0)),
    ("edit", "tests/restart.rs", (22, 0)),
    ("run", "cargo test", "!2 of 41 failed: keeps_order, keeps_tries"),
    ("edit", "src/migrate.rs", (4, 2)),
    ("run", "cargo test", "41 passed"),
    ("run", "cargo clippy", "3 warnings"),
    ("edit", "src/queue.rs", (3, 3)),
    ("run", "cargo clippy", "no warnings"),
    ("edit", "docs/queue.md", (19, 8)),
    ("agent", "Read the change as a reviewer", "2 remarks"),
    ("edit", "src/queue.rs", (6, 1)),
    ("run", "cargo test", "42 passed"),
    ("run", "git diff --stat main", "7 files, +313 −41"),
]
CODE = """use std::{fs, io, path::{Path, PathBuf}};
/// One upload that is still to be done, as it is on disk.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Job {
    pub id: Uuid,
    pub file: PathBuf,
    /// The last byte the server says it has.
    pub sent: u64,
    pub tries: u32,
}
impl Job {
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let at = dir.join(format!("{}.json", self.id));
        let new = at.with_extension("new");
        fs::write(&new, serde_json::to_vec(self)?)?;
        // A crash leaves the old one or the new one, never half of one.
        fs::rename(new, at)
    }
    pub fn load(at: &Path) -> io::Result<Self> {
        Ok(serde_json::from_slice(&fs::read(at)?)?)
    }
}""".splitlines()


def patch(added, removed):
    """So many lines of a change, the code over and over."""
    take = lambda n, k: [CODE[(i + k) % len(CODE)] for i in range(n)]
    return ["-" + l for l in take(removed, 7)] + ["+" + l for l in take(added, 0)]
