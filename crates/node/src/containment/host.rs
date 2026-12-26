//! No box: the user's own login shell, with all that the user may.

use std::path::PathBuf;
use std::process::Stdio;

use super::{Child, Containment, Prepared};

pub struct Host {
    pub shell: PathBuf,
}

#[async_trait::async_trait]
impl Containment for Host {
    async fn spawn(&self, at: &Prepared, program: &str, args: &[String]) -> Result<Child, String> {
        let mut command = tokio::process::Command::new(&self.shell);
        command.envs(at.env.iter().map(|(k, v)| (k, v)));
        for name in &at.without {
            command.env_remove(name);
        }
        // The login's profile sets the PATH, so the launch profile's goes before it after that.
        let run = if at.path.is_empty() {
            command.args(["-l", "-c", r#"exec "$0" "$@""#]);
            command.arg(program)
        } else {
            command.args(["-l", "-c", r#"export PATH="$0:$PATH"; exec "$@""#]);
            command.arg(at.path.join(":")).arg(program)
        };
        let child = run
            .args(args)
            .current_dir(&at.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("starting {}: {e}", self.shell.display()))?;
        Ok(Child::of(child))
    }
}
