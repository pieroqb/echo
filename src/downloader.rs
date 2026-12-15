use anyhow::{Context, Result, ensure};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
pub struct Downloader {
    executable: PathBuf,
    config: PathBuf,
}

impl Downloader {
    pub fn new(executable: PathBuf, config: PathBuf) -> Result<Self> {
        let executable = executable.canonicalize()?;
        let config = config.canonicalize()?;

        Ok(Self { executable, config })
    }
    pub fn download(&self, url: &str) -> Result<PathBuf> {
        let mut child = Command::new(&self.executable)
            .current_dir(
                self.config
                    .parent()
                    .context("Failed to resolve configuration directory")?,
            )
            .arg("--ignore-config")
            .arg("--config-locations")
            .arg(&self.config)
            .arg("--encoding")
            .arg("utf-8")
            .args(["--print", "after_move:ECHO_FILEPATH:%(filepath)s"])
            .arg("--no-simulate")
            .arg("--no-progress")
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .arg("--")
            .arg(url)
            .spawn()
            .context("Failed to execute yt-dlp")?;

        let stdout = child
            .stdout
            .take()
            .context("Failed to capture yt-dlp stdout")?;

        let reader = BufReader::new(stdout);
        let mut downloaded_path = None;

        for line in reader.lines() {
            let line = match line {
                Ok(line) => line,
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();

                    return Err(error.into());
                }
            };

            if let Some(path) = line.strip_prefix("ECHO_FILEPATH:") {
                downloaded_path = Some(PathBuf::from(path.trim()));
            } else {
                println!("{line}");
            }
        }

        let status = child.wait()?;

        ensure!(status.success(), "yt-dlp exited with {status}");

        let path = downloaded_path
            .context("No downloaded file path returned")?
            .canonicalize()
            .context("Failed to resolve downloaded path")?;

        ensure!(
            path.is_file(),
            "Downloaded file not found: {}",
            path.display()
        );

        Ok(path)
    }
}
