use crate::itunes::NormalizedTrack;
use anyhow::Result;
use mp4ameta::{ReadConfig, Tag};
use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;
use unicode_normalization::UnicodeNormalization;

#[derive(Debug)]
pub struct TrackMetadata {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration: Duration,
    pub has_artwork: bool,
    pub is_compilation: bool,
    pub musicbrainz_recording_id: Option<String>,
}

impl TrackMetadata {
    pub fn read(path: &Path) -> Result<Self> {
        let config = ReadConfig {
            read_image_data: false,
            ..ReadConfig::DEFAULT
        };

        let tag = Tag::read_with_path(path, &config)?;

        let recording_id =
            mp4ameta::FreeformIdent::new_static("com.apple.iTunes", "MusicBrainz Track Id");

        let album_type =
            mp4ameta::FreeformIdent::new_static("com.apple.iTunes", "MusicBrainz Album Type");

        Ok(Self {
            title: tag.title().unwrap_or_default().to_owned(),
            artist: tag.artist().unwrap_or_default().to_owned(),
            album: tag.album().map(str::to_owned),
            duration: tag.duration(),
            has_artwork: tag.artwork().is_some(),
            is_compilation: tag
                .strings_of(&album_type)
                .any(|value| value.trim().eq_ignore_ascii_case("compilation")),
            musicbrainz_recording_id: tag
                .strings_of(&recording_id)
                .next()
                .filter(|id| !id.trim().is_empty())
                .map(str::to_owned),
        })
    }

    pub fn normalize_metadata(path: &Path, title: &str) -> Result<()> {
        let mut tag = Tag::read_from_path(path)?;
        let mut changed = false;

        if tag.title() != Some(title) {
            tag.set_title(title);

            if let Some(album) = tag.album()
                && album.to_lowercase().nfc().eq(title.to_lowercase().nfc())
            {
                tag.set_album(title);
            }

            changed = true;
        }

        if let Some(artist) = tag.artist() {
            let normalized = normalize_artist_separators(artist);

            if normalized != artist {
                tag.set_artist(normalized);
                changed = true;
            }
        }

        if let Some(album_artist) = tag.album_artist() {
            let normalized = normalize_artist_separators(album_artist);

            if normalized != album_artist {
                tag.set_album_artist(normalized);
                changed = true;
            }
        }

        if changed {
            tag.write_to_path(path)?;
        }

        Ok(())
    }

    pub fn matches_recording(&self, candidate: &Self) -> bool {
        !self.title.trim().is_empty()
            && !self.artist.trim().is_empty()
            && comparison_key(&self.title) == comparison_key(&candidate.title)
            && comparison_key(&normalize_artist_separators(&self.artist))
                == comparison_key(&normalize_artist_separators(&candidate.artist))
    }

    pub fn apply_itunes(path: &Path, track: &NormalizedTrack) -> Result<()> {
        let mut tag = mp4ameta::Tag::read_from_path(path)?;

        let title = preserve_capitalization(tag.title(), &track.title);
        let artist = preserve_capitalization(tag.artist(), &track.artist);
        let album = preserve_capitalization(tag.album(), &track.album);

        let primary_artist = artist
            .split_once(" feat. ")
            .map(|(primary, _)| primary)
            .unwrap_or(&artist);

        let album_artist = preserve_capitalization(tag.album_artist(), &track.album_artist);

        let album_artist = preserve_capitalization(Some(primary_artist), &album_artist);

        tag.set_title(title);
        tag.set_artist(artist);
        tag.set_album(album);
        tag.set_album_artist(album_artist);
        tag.set_year(&track.date);
        tag.set_track_number(u16::try_from(track.track_number)?);
        tag.set_total_tracks(u16::try_from(track.track_count)?);

        tag.write_to_path(path)?;

        Ok(())
    }

    pub fn apply_artwork(path: &Path, artwork: Vec<u8>) -> Result<()> {
        let mut tag = mp4ameta::Tag::read_from_path(path)?;

        tag.set_artwork(mp4ameta::Img::jpeg(artwork));
        tag.write_to_path(path)?;

        Ok(())
    }

    pub fn apply_single_fallback(path: &Path) -> Result<()> {
        let mut tag = Tag::read_from_path(path)?;
        let mut changed = false;

        if tag.album().is_none()
            && let Some(title) = tag.title().map(str::to_owned)
        {
            tag.set_album(title);
            changed = true;
        }

        if tag.album_artist().is_none()
            && let Some(artist) = tag.artist().map(str::to_owned)
        {
            tag.set_album_artist(artist);
            changed = true;
        }

        if tag.track_number().is_none() {
            tag.set_track_number(1);
            changed = true;
        }

        if tag.total_tracks().is_none() {
            tag.set_total_tracks(1);
            changed = true;
        }

        if changed {
            tag.write_to_path(path)?;
        }

        Ok(())
    }

    pub fn force_itunes(path: &Path, track: &NormalizedTrack, artwork: Vec<u8>) -> Result<()> {
        let mut tag = Tag::default();

        tag.set_title(&track.title);
        tag.set_artist(normalize_artist_separators(&track.artist));
        tag.set_album(&track.album);
        tag.set_album_artist(normalize_artist_separators(&track.album_artist));
        tag.set_year(&track.date);
        tag.set_track_number(u16::try_from(track.track_number)?);
        tag.set_total_tracks(u16::try_from(track.track_count)?);
        tag.set_artwork(mp4ameta::Img::jpeg(artwork));

        tag.write_to_path(path)?;

        Ok(())
    }
}

fn preserve_capitalization(original: Option<&str>, replacement: &str) -> String {
    if let Some(original) = original {
        let original_key: String = original.to_lowercase().nfc().collect();

        let replacement_key: String = replacement.to_lowercase().nfc().collect();

        if original_key == replacement_key {
            return original.nfc().collect();
        }
    }

    replacement.nfc().collect()
}

pub fn preserve_title_capitalization(original: &str, matched: &str) -> String {
    static REGEX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{M}\p{N}]+").unwrap());

    let original_words: Vec<&str> = REGEX.find_iter(original).map(|m| m.as_str()).collect();

    let matched_words: Vec<&str> = REGEX.find_iter(matched).map(|m| m.as_str()).collect();

    if original_words.len() != matched_words.len()
        || !original_words
            .iter()
            .zip(&matched_words)
            .all(|(a, b)| a.to_lowercase().nfc().eq(b.to_lowercase().nfc()))
    {
        return matched.to_owned();
    }

    let mut words = original_words.into_iter();

    REGEX
        .replace_all(matched, |_: &regex::Captures<'_>| words.next().unwrap())
        .into_owned()
}

pub fn normalize_artist_separators(artist: &str) -> String {
    match artist.rsplit_once(" x ") {
        Some((artists, last)) => {
            format!("{} & {}", artists.replace(" x ", ", "), last)
        }
        None => artist.to_owned(),
    }
}

fn comparison_key(value: &str) -> String {
    value
        .nfkc()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .collect()
}
