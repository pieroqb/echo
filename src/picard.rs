use anyhow::{Context, Result, ensure};
use std::path::{Path, PathBuf};
use std::process::Command;

pub enum MatchMethod {
    Lookup,
    Scan,
}

impl MatchMethod {
    fn command(&self) -> &'static str {
        match self {
            Self::Lookup => "LOOKUP",
            Self::Scan => "SCAN",
        }
    }
}

pub struct Picard {
    executable: PathBuf,
}

impl Picard {
    pub fn new(executable: PathBuf) -> Result<Self> {
        let executable = executable
            .canonicalize()
            .context("Failed to resolve Picard executable path")?;

        ensure!(
            executable.is_file(),
            "Picard executable not found: {}",
            executable.display()
        );

        Ok(Self { executable })
    }

    pub fn tag(&self, path: &Path, method: MatchMethod) -> Result<()> {
        let path = path.canonicalize()?;

        let status = Command::new(&self.executable)
            .env("QT_QPA_PLATFORM", "offscreen")
            .arg("-s")
            .arg("-M")
            .arg(&path)
            .args([
                "-e",
                method.command(),
                "-e",
                "SAVE_MATCHED",
                "-e",
                "QUIT force",
            ])
            .status()
            .context("Failed to execute Picard")?;

        ensure!(status.success(), "Picard exited with {status}");

        Ok(())
    }
}
