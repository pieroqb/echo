use crate::metadata::{TrackMetadata, normalize_artist_separators};
use anyhow::Result;
use regex::Regex;
use reqwest::blocking::Client;
use serde::Deserialize;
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
    let regex = Regex::new(r"(?i)\s*[\(\[]feat\.\s+([^\)\]]+)[\)\]]").unwrap();

    let featured = regex
        .captures(value)
        .map(|captures| captures[1].trim().nfc().collect());

    let title = regex.replace_all(value, "").trim().nfc().collect();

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore]
    fn search_chain_reaction() -> Result<()> {
        let itunes = ITunes::new()?;
        let started = std::time::Instant::now();

        let tracks = itunes.search("AEXCIT", "Chain Reaction")?;

        println!(
            "Search completed in {:.2}s",
            started.elapsed().as_secs_f64()
        );

        for track in tracks {
            println!("{:#?}", track.normalize());
        }

        Ok(())
    }

    #[test]
    #[ignore]
    fn match_chain_reaction() -> Result<()> {
        let path = std::path::Path::new("Music/Chain Reaction.m4a");
        let metadata = TrackMetadata::read(path)?;

        let itunes = ITunes::new()?;
        let started = std::time::Instant::now();

        let result = itunes.find_match(&metadata)?;

        println!(
            "Matching completed in {:.2}s",
            started.elapsed().as_secs_f64()
        );

        println!("{result:#?}");

        assert!(result.is_some(), "No matching track found");

        Ok(())
    }

    #[test]
    #[ignore]
    fn apply_chain_reaction() -> Result<()> {
        let original = std::path::Path::new("Music/Chain Reaction.m4a");

        let path = std::path::Path::new("Music/Chain Reaction Test.m4a");

        std::fs::copy(original, path)?;

        let before = TrackMetadata::read(path)?;
        let itunes = ITunes::new()?;

        let track = itunes
            .find_match(&before)?
            .expect("No matching track found");

        TrackMetadata::apply_itunes(path, &track)?;

        let after = TrackMetadata::read(path)?;

        assert_eq!(before.duration, after.duration);

        println!("{after:#?}");

        Ok(())
    }

    #[test]
    fn apply_chain_reaction_artwork() -> Result<()> {
        let original = std::path::Path::new("Music/Chain Reaction.m4a");

        let path = std::path::Path::new("Music/Chain Reaction Test.m4a");

        std::fs::copy(original, path)?;

        let before = TrackMetadata::read(path)?;
        let artwork = std::fs::read("cover.jpg")?;

        TrackMetadata::apply_artwork(path, artwork.clone())?;

        let tag = mp4ameta::Tag::read_from_path(path)?;
        let embedded = tag.artwork().expect("Missing artwork");

        assert_eq!(embedded.data, artwork.as_slice());

        let after = TrackMetadata::read(path)?;

        assert_eq!(before.duration, after.duration);

        println!("Artwork successfully replaced");
        println!("Artwork size: {} bytes", artwork.len());

        Ok(())
    }

    #[test]
    #[ignore]
    fn benchmark_matching() -> Result<()> {
        use std::path::Path;
        use std::time::Instant;

        let itunes = ITunes::new()?;

        let songs = [
            "Del Mar",
            "Caramelo (Remix)",
            "La Jumpa",
            "Efecto",
            "Years & Years - Desire (Gryffin Remix)",
            "Chain Reaction",
            "All My Love",
        ];

        for song in songs {
            let filename = format!("Music/{song}.m4a");
            let path = Path::new(&filename);

            if !path.exists() {
                println!("\n{song}: File not found");
                continue;
            }

            let metadata = TrackMetadata::read(path)?;
            let started = Instant::now();

            let result = itunes.find_match(&metadata)?;

            println!("\n{song}");
            println!("Elapsed: {:.2}s", started.elapsed().as_secs_f64());

            match result {
                Some(track) => println!("{track:#?}"),
                None => println!("No match found"),
            }
        }

        Ok(())
    }

    #[test]
    #[ignore]
    fn diagnose_matching() -> Result<()> {
        use std::path::Path;

        let itunes = ITunes::new()?;

        let songs = ["Del Mar", "Caramelo (Remix)", "La Jumpa", "Efecto"];

        for song in songs {
            let filename = format!("Music/{song}.m4a");
            let metadata = TrackMetadata::read(Path::new(&filename))?;

            println!("\n========== {song} ==========");
            println!("Input title:    {}", metadata.title);
            println!("Input artist:   {}", metadata.artist);
            println!("Input duration: {:?}", metadata.duration);

            let candidates = itunes.search(&metadata.artist, &metadata.title)?;

            println!("Candidates found: {}", candidates.len());

            for candidate in candidates {
                let track = candidate.normalize();

                let title_match = comparison_key(&track.title) == comparison_key(&metadata.title);

                let artist_match =
                    comparison_key(&track.artist) == comparison_key(&metadata.artist);

                let duration_diff = track.duration.abs_diff(metadata.duration);

                println!("\nTitle:    {}", track.title);
                println!("Artist:   {}", track.artist);
                println!("Album:    {}", track.album);
                println!("Duration: {:?}", track.duration);

                println!("Title match:    {title_match}");
                println!("Artist match:   {artist_match}");
                println!("Duration diff:  {duration_diff:?}");
            }
        }

        Ok(())
    }

    #[test]
    #[ignore]
    fn compare_search_strategies() -> Result<()> {
        let itunes = ITunes::new()?;

        let songs = [
            ("Del Mar", "Ozuna", "Ozuna, Doja Cat & Sia"),
            ("Caramelo (Remix)", "Ozuna", "Ozuna, KAROL G & Myke Towers"),
            ("La Jumpa", "Arcángel", "Arcángel & Bad Bunny"),
            ("Efecto", "Bad Bunny", "Bad Bunny"),
        ];

        for (title, primary_artist, artist) in songs {
            println!("\n========== {title} ==========");

            let strategies = [
                ("Current search", format!("{artist} {title}"), "", "25"),
                ("Title first", format!("{title} {artist}"), "", "25"),
                (
                    "Primary artist only",
                    format!("{title} {primary_artist}"),
                    "",
                    "25",
                ),
                ("Higher limit", format!("{artist} {title}"), "", "100"),
                ("Song attribute", title.to_owned(), "songTerm", "100"),
            ];

            for (name, term, attribute, limit) in strategies {
                let mut params = vec![
                    ("term", term.as_str()),
                    ("entity", "song"),
                    ("country", "PE"),
                    ("limit", limit),
                ];

                if !attribute.is_empty() {
                    params.push(("attribute", attribute));
                }

                let started = std::time::Instant::now();

                let response = itunes
                    .client
                    .get("https://itunes.apple.com/search")
                    .query(&params)
                    .send()?
                    .error_for_status()?
                    .json::<SearchResponse>()?;

                println!(
                    "\n{name}: {} candidates ({:.2}s)",
                    response.results.len(),
                    started.elapsed().as_secs_f64()
                );

                for candidate in response.results {
                    let track = candidate.normalize();

                    if comparison_key(&track.title) == comparison_key(title) {
                        println!(
                            "  {} | {} | {} | {:?}",
                            track.title, track.artist, track.album, track.duration
                        );
                    }
                }
            }
        }

        Ok(())
    }

    #[test]
    #[ignore]
    fn compare_storefronts() -> Result<()> {
        let itunes = ITunes::new()?;

        let songs = [
            ("Del Mar", "Ozuna, Doja Cat & Sia"),
            ("Caramelo (Remix)", "Ozuna, KAROL G & Myke Towers"),
            ("La Jumpa", "Arcángel & Bad Bunny"),
            ("Efecto", "Bad Bunny"),
        ];

        let countries = ["PE", "US", "ES", "MX"];

        for (title, artist) in songs {
            println!("\n========== {title} ==========");

            let term = format!("{artist} {title}");

            for country in countries {
                let started = std::time::Instant::now();

                let response = itunes
                    .client
                    .get("https://itunes.apple.com/search")
                    .query(&[
                        ("term", term.as_str()),
                        ("entity", "song"),
                        ("country", country),
                        ("limit", "25"),
                    ])
                    .send()?
                    .error_for_status()?
                    .json::<SearchResponse>()?;

                println!(
                    "\n{country}: {} candidates ({:.2}s)",
                    response.results.len(),
                    started.elapsed().as_secs_f64()
                );

                for candidate in response.results {
                    let track = candidate.normalize();

                    if comparison_key(&track.title) == comparison_key(title)
                        && comparison_key(&normalize_artist_separators(&track.artist))
                            == comparison_key(&normalize_artist_separators(artist))
                    {
                        println!(
                            "  {} | {} | {} | {:?}",
                            track.title, track.artist, track.album, track.duration
                        );
                    }
                }
            }
        }

        Ok(())
    }

    #[test]
    #[ignore]
    fn compare_search_parameters() -> Result<()> {
        let itunes = ITunes::new()?;

        let songs = [
            ("Del Mar", "Ozuna, Doja Cat & Sia"),
            ("Caramelo (Remix)", "Ozuna, KAROL G & Myke Towers"),
            ("La Jumpa", "Arcángel & Bad Bunny"),
            ("Efecto", "Bad Bunny"),
        ];

        let strategies = [
            ("Explicit enabled", false, true),
            ("Music media", true, false),
            ("Both parameters", true, true),
        ];

        for (title, artist) in songs {
            println!("\n========== {title} ==========");

            let term = format!("{artist} {title}");

            for (name, music, explicit) in strategies {
                let mut params = vec![
                    ("term", term.as_str()),
                    ("entity", "song"),
                    ("country", "PE"),
                    ("limit", "25"),
                ];

                if music {
                    params.push(("media", "music"));
                }

                if explicit {
                    params.push(("explicit", "Yes"));
                }

                let started = std::time::Instant::now();

                let response = itunes
                    .client
                    .get("https://itunes.apple.com/search")
                    .query(&params)
                    .send()?
                    .error_for_status()?
                    .json::<SearchResponse>()?;

                println!(
                    "\n{name}: {} candidates ({:.2}s)",
                    response.results.len(),
                    started.elapsed().as_secs_f64()
                );

                for candidate in response.results {
                    let track = candidate.normalize();

                    if comparison_key(&track.title) == comparison_key(title) {
                        println!(
                            "  {} | {} | {} | {:?}",
                            track.title, track.artist, track.album, track.duration
                        );
                    }
                }
            }
        }

        Ok(())
    }

    #[test]
    #[ignore]
    fn fetch_chain_reaction_artwork() -> Result<()> {
        use std::path::Path;
        use std::time::Instant;

        let metadata = TrackMetadata::read(Path::new("Music/Chain Reaction.m4a"))?;

        let itunes = ITunes::new()?;

        let track = itunes
            .find_match(&metadata)?
            .expect("No matching track found");

        let url = track.artwork_url.as_deref().expect("No artwork URL found");

        let started = Instant::now();

        let artwork = itunes.fetch_artwork(url)?;

        assert!(artwork.starts_with(&[0xFF, 0xD8, 0xFF]));

        println!("Artwork URL: {url}");
        println!("Artwork size: {} bytes", artwork.len());
        println!("Elapsed: {:.2}s", started.elapsed().as_secs_f64());

        Ok(())
    }
}
