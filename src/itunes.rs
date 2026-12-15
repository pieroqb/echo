use crate::metadata::{TrackMetadata, normalize_artist_separators};
use anyhow::Result;
use regex::Regex;
use reqwest::blocking::Client;
use serde::Deserialize;
use std::sync::LazyLock;
use std::time::Duration;
use unicode_normalization::UnicodeNormalization;

#[derive(Debug)]
pub struct NormalizedTrack {
    pub title: String,
    pub artist: String,
    pub album_artist: String,
    pub album: String,
    pub date: String,
    pub track_number: u32,
    pub track_count: u32,
    pub duration: Duration,
    pub artwork_url: Option<String>,
    pub is_single: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub track_name: String,
    pub artist_name: String,
    pub collection_name: String,
    pub collection_artist_name: Option<String>,
    pub release_date: String,
    pub track_number: u32,
    pub track_count: u32,
    pub track_time_millis: u64,
    pub artwork_url100: Option<String>,
}

impl Track {
    pub fn normalize(&self) -> NormalizedTrack {
        let (title, featured) = extract_featured(&self.track_name);

        let artist = match featured {
            Some(featured) => {
                format!("{} feat. {}", self.artist_name, featured)
            }
            None => self.artist_name.clone(),
        };

        let album = self
            .collection_name
            .trim_end_matches(" - Single")
            .trim_end_matches(" - EP");

        let (album, _) = extract_featured(album);

        NormalizedTrack {
            title,
            artist: artist.nfc().collect(),
            album_artist: self
                .collection_artist_name
                .as_ref()
                .unwrap_or(&self.artist_name)
                .nfc()
                .collect(),
            album,
            date: self
                .release_date
                .split('T')
                .next()
                .unwrap_or_default()
                .to_owned(),
            track_number: self.track_number,
            track_count: self.track_count,
            duration: Duration::from_millis(self.track_time_millis),
            artwork_url: self
                .artwork_url100
                .as_ref()
                .map(|url| url.replace("/100x100bb.jpg", "/1200x1200bb.jpg")),
            is_single: self.collection_name.ends_with(" - Single"),
        }
    }
}

fn extract_featured(value: &str) -> (String, Option<String>) {
    static REGEX: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\s*[\(\[]feat\.\s+([^\)\]]+)[\)\]]").unwrap());

    let featured = REGEX
        .captures(value)
        .map(|captures| captures[1].trim().nfc().collect());

    let title = REGEX.replace_all(value, "").trim().nfc().collect();

    (title, featured)
}

#[derive(Debug, Deserialize)]
struct SearchResponse {
    results: Vec<Track>,
}

pub struct ITunes {
    client: Client,
}

impl ITunes {
    pub fn new() -> Result<Self> {
        let client = Client::builder().timeout(Duration::from_secs(10)).build()?;

        Ok(Self { client })
    }

    pub fn search(&self, artist: &str, title: &str) -> Result<Vec<Track>> {
        let term = format!("{artist} {title}");

        let response = self
            .client
            .get("https://itunes.apple.com/search")
            .query(&[
                ("term", term.as_str()),
                ("entity", "song"),
                ("country", "PE"),
                ("limit", "25"),
            ])
            .send()?
            .error_for_status()?
            .json::<SearchResponse>()?;

        Ok(response.results)
    }

    pub fn find_match(&self, metadata: &TrackMetadata) -> Result<Option<NormalizedTrack>> {
        let mut candidates: Vec<NormalizedTrack> = self
            .search(&metadata.artist, &metadata.title)?
            .iter()
            .map(Track::normalize)
            .filter(|track| matches(track, metadata))
            .collect();

        candidates.sort_by(|a, b| {
            b.is_single
                .cmp(&a.is_single)
                .then_with(|| a.date.cmp(&b.date))
                .then_with(|| {
                    a.duration
                        .abs_diff(metadata.duration)
                        .cmp(&b.duration.abs_diff(metadata.duration))
                })
        });

        Ok(candidates.into_iter().next())
    }

    pub fn fetch_artwork(&self, url: &str) -> Result<Vec<u8>> {
        let artwork = self
            .client
            .get(url)
            .send()?
            .error_for_status()?
            .bytes()?
            .to_vec();

        Ok(artwork)
    }
}

fn comparison_key(value: &str) -> String {
    value.trim().to_lowercase().nfc().collect()
}

fn matches(track: &NormalizedTrack, metadata: &TrackMetadata) -> bool {
    comparison_key(&track.title) == comparison_key(&metadata.title)
        && comparison_key(&normalize_artist_separators(&track.artist))
            == comparison_key(&normalize_artist_separators(&metadata.artist))
        && track.duration.abs_diff(metadata.duration) <= Duration::from_secs(3)
}
