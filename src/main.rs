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

    /// Force metadata and artwork from an Apple Music song
    ForceTag {
        /// Filename within the Music folder
        filename: String,

        /// Direct Apple Music song URL
        url: String,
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
        Commands::ForceTag { filename, url } => {
            let path = root.join("Music").join(filename);

            ensure!(path.is_file(), "Music file not found: {}", path.display());

            force_tag(&path, &url)?;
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

    let original_tag = mp4ameta::Tag::read_from_path(path)?;
    let mut partial_match = None;

    let mut method = "MusicBrainz Lookup";

    picard.tag(path, MatchMethod::Lookup)?;

    let mut after = TrackMetadata::read(path)?;
    let mut complete = valid_match(&before, &after);

    if complete && !after.has_artwork {
        println!("Lookup matched metadata but found no artwork.");

        partial_match = Some((mp4ameta::Tag::read_from_path(path)?, method));

        complete = false;
    }

    if !complete {
        println!("No complete Lookup match. Trying Scan...");

        original_tag.write_to_path(path)?;

        method = "MusicBrainz Scan";

        picard.tag(path, MatchMethod::Scan)?;

        after = TrackMetadata::read(path)?;
        complete = valid_match(&before, &after);

        if complete && !after.has_artwork {
            println!("Scan matched metadata but found no artwork.");

            if partial_match.is_none() {
                partial_match = Some((mp4ameta::Tag::read_from_path(path)?, method));
            }

            complete = false;
        }
    }

    if !complete {
        println!("No complete Scan match. Trying iTunes...");

        original_tag.write_to_path(path)?;

        let itunes_matched = try_itunes(path, &before)?;

        after = TrackMetadata::read(path)?;

        if itunes_matched && after.has_artwork {
            method = "iTunes";
        } else if let Some((tag, matched_method)) = partial_match {
            println!("Restoring valid MusicBrainz metadata without artwork.");

            tag.write_to_path(path)?;

            method = matched_method;
        } else if itunes_matched {
            method = "iTunes";
        } else {
            original_tag.write_to_path(path)?;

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

    TrackMetadata::normalize_metadata(path, &title)?;

    after = TrackMetadata::read(path)?;

    ensure!(
        before.duration == after.duration,
        "Audio duration changed unexpectedly"
    );

    finish_tagging(path, &after)
}

fn force_tag(path: &Path, url: &str) -> Result<()> {
    let before = TrackMetadata::read(path)?;

    println!("Force tagging: {}", before.title);

    let itunes = ITunes::new()?;
    let track = itunes.lookup(url)?;

    println!("Selected: {} - {}", track.artist, track.title);
    println!("Album: {}", track.album);

    let artwork_url = track
        .artwork_url
        .as_deref()
        .context("Selected track has no artwork")?;

    let artwork = itunes.fetch_artwork(artwork_url)?;

    ensure!(
        artwork.starts_with(&[0xFF, 0xD8, 0xFF]),
        "Invalid artwork JPEG signature"
    );

    TrackMetadata::force_itunes(path, &track, artwork)?;

    let after = TrackMetadata::read(path)?;

    ensure!(
        before.duration == after.duration,
        "Audio duration changed unexpectedly"
    );

    println!("Metadata and artwork replaced successfully.");

    finish_tagging(path, &after)
}

fn finish_tagging(path: &Path, after: &TrackMetadata) -> Result<()> {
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

fn try_apply_artwork(path: &Path, artwork: Vec<u8>) -> Result<()> {
    if !artwork.starts_with(&[0xFF, 0xD8, 0xFF]) {
        println!("Artwork update skipped: invalid JPEG signature.");
        return Ok(());
    }

    TrackMetadata::apply_artwork(path, artwork)?;

    println!("Artwork updated successfully.");

    Ok(())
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
            Ok(artwork) => try_apply_artwork(path, artwork)?,
            Err(error) => {
                println!("Artwork retrieval failed: {error}");
            }
        }
    }

    Ok(true)
}

fn valid_match(original: &TrackMetadata, candidate: &TrackMetadata) -> bool {
    if candidate.musicbrainz_recording_id.is_none() {
        return false;
    }

    if candidate.is_compilation {
        println!(
            "Rejected compilation: {}",
            candidate.album.as_deref().unwrap_or("Unknown")
        );

        return false;
    }

    if candidate.album.as_deref().is_none_or(|album| {
        album.trim().is_empty() || album.trim().eq_ignore_ascii_case("[standalone recordings]")
    }) {
        println!("Rejected match: no valid release");

        return false;
    }

    if !original.matches_recording(candidate) {
        println!("Rejected match: {} - {}", candidate.artist, candidate.title);

        return false;
    }

    true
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
