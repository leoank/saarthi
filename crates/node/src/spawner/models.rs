//! Which models a harness has under the login of this machine's person: it is asked as somebody opens a list, as what it is told of
//! them may change any day.

use std::process::Stdio;
use std::time::Duration;

use saarthi_harness::Listed;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::time::Instant;

use super::Spawner;
use crate::refusal::Refusal;

/// How long it may take to say so.
const SAYS_IN: Duration = Duration::from_secs(15);
/// How long what it said counts: one who picks opens the list more than once.
const KEPT: Duration = Duration::from_secs(20);

/// What each harness said last, and when. Held while one is asked, so that two who open a list at once ask once.
pub(super) type Asked = tokio::sync::Mutex<std::collections::HashMap<&'static str, (Instant, Listed)>>;

impl Spawner {
    pub async fn models(&self, harness: &str) -> Result<Listed, Refusal> {
        let harness = self.sessions.harness_wanted(harness).await?;
        let Some(lists) = harness.lists() else {
            return Err(Refusal::unsupported("models", format!("{} does not say which models it has", harness.id())));
        };
        let mut asked = self.asked_models.lock().await;
        if let Some((at, all)) = asked.get(harness.id())
            && at.elapsed() < KEPT
        {
            return Ok(all.clone());
        }
        let invocation = lists.invocation();
        let mut child = crate::containment::as_in_a_terminal(&mut tokio::process::Command::new(&self.shell))
            .args(["-l", "-c", r#"exec "$0" "$@""#])
            .arg(self.program(&*harness))
            .args(invocation.args)
            .envs(invocation.env)
            // Nothing of a project's counts for the list.
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("starting {}: {e}", self.shell.display()))?;
        let (mut stdin, stdout) = (child.stdin.take().expect("piped"), child.stdout.take().expect("piped"));
        let answers = async {
            for line in lists.asks() {
                stdin.write_all((line + "\n").as_bytes()).await?;
            }
            let (mut lines, mut all) = (BufReader::new(stdout).lines(), Listed::default());
            while let Some(line) = lines.next_line().await? {
                if lists.reads(&line, &mut all) {
                    return Ok(Some(all));
                }
            }
            std::io::Result::Ok(None)
        };
        let said = tokio::time::timeout(SAYS_IN, answers).await;
        let _ = child.kill().await;
        match said {
            Ok(Ok(Some(all))) => {
                asked.insert(harness.id(), (Instant::now(), all.clone()));
                Ok(all)
            }
            Ok(Ok(None)) => Err(format!("{} ended before it said which models it has", harness.id()).into()),
            Ok(Err(e)) => Err(format!("asking {} for its models: {e}", harness.id()).into()),
            Err(_) => Err(format!("{} did not say which models it has", harness.id()).into()),
        }
    }
}
