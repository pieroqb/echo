mod downloader;
mod filename;
mod itunes;
mod metadata;
mod picard;

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use downloader::Downloader;
use itunes::ITunes;
use metadata::{TrackMetadata, preserve_title_capitalization};
use picard::{MatchMethod, Picard};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Parser)]
#[command(
    name = "echo",
    version,
    about = "Download and organize music with automatic metadata and artwork tagging."
)]
struct Args {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Download audio and automatically tag and rename it
    Download {
        /// URL of the audio source
        url: String,
    },

    /// Tag and rename an existing audio file
    Tag {
        /// Path to the existing audio file
        path: PathBuf,
    },
}

fn main() -> Result<()> {
    let started = Instant::now();
    let args = Args::parse();
    let root = app_dir()?;

    match args.command {
        Commands::Download { url } => {
            let downloader = Downloader::new(root.join("yt-dlp.exe"), root.join("yt-dlp.conf"))?;

            println!("Downloading audio...");

            let download_started = Instant::now();
            let path = downloader.download(&url)?;

            println!(
                "Downloaded in {:.2}s",
                download_started.elapsed().as_secs_f64()
            );

            tag(&path, &root)?;
        }
        Commands::Tag { path } => {
            tag(&path, &root)?;
        }
    }

    println!("\nCompleted in {:.2}s", started.elapsed().as_secs_f64());

    Ok(())
}

fn tag(path: &Path, root: &Path) -> Result<()> {
    let before = TrackMetadata::read(path)?;

    println!("Tagging: {}", before.title);

    let picard = Picard::new(root.join("MusicBrainz-Picard-3.0.6.exe"))?;

    let started = Instant::now();
    let mut method = "MusicBrainz Lookup";

    picard.tag(path, MatchMethod::Lookup)?;

    let mut after = TrackMetadata::read(path)?;

    if after.musicbrainz_recording_id.is_none() {
        println!("Lookup found no match. Trying Scan...");

        method = "MusicBrainz Scan";

        picard.tag(path, MatchMethod::Scan)?;

        after = TrackMetadata::read(path)?;
    }

    if after.musicbrainz_recording_id.is_none() {
        println!("Scan found no match. Trying iTunes...");

        if try_itunes(path, &after)? {
            method = "iTunes";
        } else {
            method = "Single fallback";

            TrackMetadata::apply_single_fallback(path)?;
        }

        after = TrackMetadata::read(path)?;
    }

    if method == "Single fallback" {
        println!(
            "Fallback completed in {:.2}s",
            started.elapsed().as_secs_f64()
        );
    } else {
        println!(
            "Matched using {} in {:.2}s",
            method,
            started.elapsed().as_secs_f64()
        );
    }

    let title = preserve_title_capitalization(&before.title, &after.title);

    if title != after.title {
        TrackMetadata::set_title(path, &title)?;
    }

    TrackMetadata::normalize_artists(path)?;

    after = TrackMetadata::read(path)?;

    ensure!(
        before.duration == after.duration,
        "Audio duration changed unexpectedly"
    );

    let final_path = filename::rename(path, &after.title)?;
    let seconds = after.duration.as_secs();
    let display_path = final_path.to_string_lossy();

    println!("\nResult");
    println!("------");
    println!("Title:       {}", after.title);
    println!("Artist:      {}", after.artist);
    println!(
        "Album:       {}",
        after.album.as_deref().unwrap_or("Unknown")
    );
    println!("Duration:    {}:{:02}", seconds / 60, seconds % 60);
    println!(
        "Artwork:     {}",
        if after.has_artwork { "Yes" } else { "No" }
    );
    println!(
        "File:        {}",
        display_path.strip_prefix(r"\\?\").unwrap_or(&display_path)
    );

    Ok(())
}

fn try_apply_artwork(path: &Path, artwork: Vec<u8>) {
    match TrackMetadata::apply_artwork(path, artwork) {
        Ok(()) => println!("Artwork updated successfully."),
        Err(error) => println!("Artwork update failed: {error}"),
    }
}

fn try_itunes(path: &Path, metadata: &TrackMetadata) -> Result<bool> {
    let itunes = match ITunes::new() {
        Ok(itunes) => itunes,
        Err(error) => {
            println!("iTunes initialization failed: {error}");
            return Ok(false);
        }
    };

    let track = match itunes.find_match(metadata) {
        Ok(Some(track)) => track,
        Ok(None) => {
            println!("iTunes found no match.");
            return Ok(false);
        }
        Err(error) => {
            println!("iTunes search failed: {error}");
            return Ok(false);
        }
    };

    TrackMetadata::apply_itunes(path, &track)?;

    if let Some(url) = &track.artwork_url {
        match itunes.fetch_artwork(url) {
            Ok(artwork) => try_apply_artwork(path, artwork),
            Err(error) => {
                println!("Artwork retrieval failed: {error}");
            }
        }
    }

    Ok(true)
}

fn app_dir() -> Result<PathBuf> {
    if cfg!(debug_assertions) {
        return Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    }

    std::env::current_exe()?
        .parent()
        .map(Path::to_path_buf)
        .context("Failed to resolve application directory")
}
