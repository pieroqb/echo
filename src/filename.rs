use anyhow::{Context, Result, ensure};
use std::fs;
use std::path::{Path, PathBuf};

fn sanitize(title: &str) -> String {
    let sanitized: String = title
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();

    let sanitized = sanitized.trim().trim_end_matches(['.', ' ']);

    let stem = sanitized
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();

    let reserved = matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "COM¹"
            | "COM²"
            | "COM³"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
            | "LPT¹"
            | "LPT²"
            | "LPT³"
    );

    if reserved {
        format!("_{sanitized}")
    } else {
        sanitized.to_owned()
    }
}

pub fn rename(path: &Path, title: &str) -> Result<PathBuf> {
    let title = sanitize(title);

    ensure!(!title.is_empty(), "Invalid filename");

    let extension = path
        .extension()
        .context("File has no extension")?
        .to_string_lossy();

    let destination = path.with_file_name(format!("{title}.{extension}"));

    if path == destination {
        return Ok(path.to_path_buf());
    }

    let same_file = destination.exists() && path.canonicalize()? == destination.canonicalize()?;

    ensure!(
        !destination.exists() || same_file,
        "Destination already exists: {}",
        destination.display()
    );

    fs::rename(path, &destination).context("Failed to rename audio file")?;

    Ok(destination)
}
