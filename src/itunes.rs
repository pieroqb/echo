use crate::metadata::{TrackMetadata, normalize_artist_separators};
use anyhow::{Context, Result, ensure};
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
    pub artwork_url: Option<String>,
    duration: Duration,
    is_single: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Track {
    track_id: u64,
    track_name: String,
    artist_name: String,
    collection_name: String,
    collection_artist_name: Option<String>,
    release_date: String,
    track_number: u32,
    track_count: u32,
    track_time_millis: u64,
    artwork_url100: Option<String>,
}

impl Track {
    fn normalize(&self) -> NormalizedTrack {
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

    fn search(&self, artist: &str, title: &str) -> Result<Vec<Track>> {
        let term = format!("{artist} {title}");

        let response = self
            .client
            .get("https://itunes.apple.com/search")
            .query(&[
                ("term", term.as_str()),
                ("entity", "song"),
                ("country", "US"),
                ("limit", "25"),
            ])
            .send()?
            .error_for_status()?
            .json::<SearchResponse>()?;

        Ok(response.results)
    }

    pub fn find_match(&self, metadata: &TrackMetadata) -> Result<Option<NormalizedTrack>> {
        let artist = normalize_artist_separators(&metadata.artist);

        let title_key = comparison_key(&metadata.title);
        let artist_key = comparison_key(&artist);

        let candidates: Vec<NormalizedTrack> = self
            .search(&artist, &metadata.title)?
            .iter()
            .map(Track::normalize)
            .collect();

        let select_best = |order_independent: bool| {
            candidates
                .iter()
                .enumerate()
                .filter(|(_, track)| {
                    matches(
                        track,
                        &title_key,
                        &artist_key,
                        metadata.duration,
                        order_independent,
                    )
                })
                .min_by(|(_, a), (_, b)| {
                    b.is_single
                        .cmp(&a.is_single)
                        .then_with(|| a.date.cmp(&b.date))
                        .then_with(|| {
                            a.duration
                                .abs_diff(metadata.duration)
                                .cmp(&b.duration.abs_diff(metadata.duration))
                        })
                })
                .map(|(index, _)| index)
        };

        let selected = select_best(false).or_else(|| select_best(true));

        Ok(selected.and_then(|index| candidates.into_iter().nth(index)))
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

    pub fn lookup(&self, url: &str) -> Result<NormalizedTrack> {
        let url = reqwest::Url::parse(url).context("Invalid Apple Music URL")?;

        ensure!(
            url.scheme() == "https" && url.host_str() == Some("music.apple.com"),
            "Expected an Apple Music URL"
        );

        let segments: Vec<&str> = url
            .path_segments()
            .context("Invalid Apple Music URL path")?
            .collect();

        ensure!(
            segments.len() == 4 && segments[1] == "song",
            "Expected a direct Apple Music song URL"
        );

        let country = segments[0].to_uppercase();

        ensure!(
            country.len() == 2 && country.bytes().all(|b| b.is_ascii_alphabetic()),
            "Invalid Apple Music storefront"
        );

        let track_id: u64 = segments[3]
            .parse()
            .context("Invalid Apple Music track ID")?;

        let response = self
            .client
            .get("https://itunes.apple.com/lookup")
            .query(&[("id", track_id.to_string()), ("country", country)])
            .send()?
            .error_for_status()?
            .json::<SearchResponse>()?;

        response
            .results
            .iter()
            .find(|track| track.track_id == track_id)
            .map(Track::normalize)
            .context("Apple Music track not found")
    }
}

fn comparison_key(value: &str) -> String {
    value.trim().to_lowercase().nfc().collect()
}

fn artist_comparison_key(value: &str) -> Vec<String> {
    let mut artists: Vec<String> = value
        .split(" & ")
        .flat_map(|artist| artist.split(", "))
        .map(comparison_key)
        .collect();

    artists.sort_unstable();

    artists
}

fn matches(
    track: &NormalizedTrack,
    title_key: &str,
    artist_key: &str,
    duration: Duration,
    order_independent: bool,
) -> bool {
    let candidate_artist = comparison_key(&normalize_artist_separators(&track.artist));

    let artist_matches = if order_independent {
        artist_comparison_key(&candidate_artist) == artist_comparison_key(artist_key)
    } else {
        candidate_artist == artist_key
    };

    !track
        .album_artist
        .trim()
        .eq_ignore_ascii_case("Various Artists")
        && comparison_key(&track.title) == title_key
        && artist_matches
        && track.duration.abs_diff(duration) <= Duration::from_secs(5)
}
