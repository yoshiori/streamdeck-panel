//! Talk to the running herdr server through its CLI.
use std::process::Command;

use anyhow::{Context, bail};

use crate::snapshot::Agent;

pub struct HerdrCli {
    program: String,
}

impl Default for HerdrCli {
    fn default() -> Self {
        Self {
            program: "herdr".into(),
        }
    }
}

impl HerdrCli {
    /// Raw JSON from `herdr api snapshot`.
    pub fn snapshot(&self) -> anyhow::Result<String> {
        let out = self.run(&["api", "snapshot"])?;
        String::from_utf8(out).context("herdr api snapshot printed non-UTF-8 output")
    }

    /// Bring the agent's workspace and tab to the front.
    pub fn focus(&self, agent: &Agent) -> anyhow::Result<()> {
        self.run(&["workspace", "focus", &agent.workspace_id])?;
        self.run(&["tab", "focus", &agent.tab_id])?;
        Ok(())
    }

    fn run(&self, args: &[&str]) -> anyhow::Result<Vec<u8>> {
        let output = Command::new(&self.program)
            .args(args)
            .output()
            .with_context(|| {
                format!(
                    "failed to run `{} {}`: is herdr installed and on PATH?",
                    self.program,
                    args.join(" ")
                )
            })?;
        if !output.status.success() {
            bail!(
                "`{} {}` failed ({}): {} (is the herdr server running?)",
                self.program,
                args.join(" "),
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        Ok(output.stdout)
    }
}
