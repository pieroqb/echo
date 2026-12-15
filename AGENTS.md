# Echo

## Project Overview

Echo is a personal, noncommercial Rust CLI application designed
to automate audio downloading from authorized sources, music
metadata tagging, artwork embedding, and file organization.

Its primary goal is to produce consistently tagged M4A files
with accurate metadata, high-quality artwork, clean filenames,
and no unnecessary manual intervention.

The application currently targets Windows.

## Current Status

The application is functional. Its main workflows have been
implemented and tested successfully.

The current development phase is focused on code quality,
maintainability, performance, and idiomatic Rust rather than
introducing new features.

## Technology Stack

- Rust
- clap: CLI argument parsing
- anyhow: error handling
- reqwest: synchronous HTTP requests
- serde and serde_json: API response deserialization
- mp4ameta: M4A metadata and artwork manipulation
- regex: text normalization
- unicode-normalization: Unicode normalization
- yt-dlp: audio downloading
- FFmpeg: audio processing
- Deno: JavaScript runtime for yt-dlp
- MusicBrainz Picard: primary metadata and artwork provider
- iTunes Search API: secondary metadata and artwork provider

## Project Structure

- src/main.rs
  CLI entry point and pipeline orchestration.

- src/downloader.rs
  yt-dlp execution and downloaded file path extraction.

- src/picard.rs
  MusicBrainz Picard execution and matching methods.

- src/metadata.rs
  Metadata reading, writing, normalization, artwork embedding,
  and fallback metadata generation.

- src/itunes.rs
  iTunes API integration, response normalization, candidate
  matching, release selection, and artwork retrieval.

- src/filename.rs
  Filename sanitization and safe file renaming.

- yt-dlp.conf
  Downloading, audio processing, and initial metadata
  normalization configuration.

## CLI Usage

Download and automatically tag an audio file:

    echo.exe download "<URL>"

The download command executes the complete download-and-tag
pipeline. Standalone tagging of existing files is intentionally
unsupported. The internal tag() function remains part of the
download pipeline.

Display available commands:

    echo.exe --help

During development, commands can also be executed using
cargo run:

    cargo run -- download "<URL>"

## Processing Pipeline

### Downloading

Echo invokes yt-dlp using a dedicated configuration file.

The configuration handles initial metadata extraction,
title cleanup, audio format preferences, and removal of
unwanted metadata fields.

SponsorBlock is configured to remove music_offtopic segments.

The resulting file path is obtained using a dedicated
yt-dlp after_move output marker.

Do not replace this mechanism with parsing ordinary yt-dlp
console output. Previous implementations encountered issues
with progress output and carriage returns on Windows.

If reading stdout fails, attempt to terminate and wait for
the yt-dlp child process while preserving the original error.
Process-tree management is outside the current scope.

### Metadata Matching

Metadata providers are attempted in the following order:

1. MusicBrainz Picard Lookup
2. MusicBrainz Picard Scan
3. iTunes Search API
4. Single fallback

A successful MusicBrainz match is inferred from the presence
of a nonempty MusicBrainz recording ID after Picard execution.
Empty and whitespace-only IDs are treated as absent.

This assumes newly downloaded files do not already contain
a valid recording ID. An existing ID is not proof of a new
match, but retagging existing files is outside the intended
scope. Do not clear existing IDs or require IDs to change
between matching attempts.

The iTunes API is only queried when both MusicBrainz
matching methods fail.

Failure to identify a recording is not considered a fatal
application error.

### Final Processing

After metadata matching:

1. Preserve appropriate title capitalization.
2. Normalize artist separators.
3. Read the resulting metadata.
4. Verify that the audio duration has not changed.
5. Sanitize and rename the file using its final title.
6. Display the resulting metadata and processing time.

## Metadata Preferences

### Release Selection

Prefer original standalone single releases when available.

Otherwise, prefer appropriate official album or EP releases.

The album field represents the release name, not necessarily
a full-length album.

Consequently, having identical title and album fields is
valid when the recording belongs to a standalone single.

Do not artificially remove album metadata from singles.

Avoid mixing metadata from one release with artwork from
another release.

### Capitalization

Preserve capitalization from the original metadata when the
matched text is semantically equivalent.

For example:

- La jumpa -> La Jumpa
- Caramelo (remix) -> Caramelo (Remix)
- Aexcit -> AEXCIT

Title capitalization preservation also handles punctuation
differences between the original and matched titles while
retaining matched punctuation. Compare lowercase words using
NFC normalization, including when comparing album and title
for capitalization updates. Normalize comparison keys without
requiring the resulting stored title to be rewritten into NFC.

Do not apply generic title-case transformations because
they can alter intentional artist and song stylization.

### Artist Separators

Normalize lowercase " x " artist separators.

Examples:

- Artist A x Artist B
  -> Artist A & Artist B

- Artist A x Artist B x Artist C
  -> Artist A, Artist B & Artist C

Uppercase " X " must remain untouched.

Existing commas, ampersands, and featured artist separators
should be preserved.

Apply this normalization to artist and album artist fields.

### Featured Artists

Featured artists should generally appear in the artist field
rather than being included in the song title.

The artist and album artist fields are not necessarily
identical, even for standalone singles.

For example:

    Title: Chain Reaction
    Artist: AEXCIT feat. Mick Fousé
    Album Artist: AEXCIT

### Unicode

Normalize Unicode strings using NFC where appropriate.

This is particularly important for artist names containing
accented characters and for metadata comparisons.

## MusicBrainz Picard Integration

MusicBrainz Picard is the primary metadata provider.

Echo invokes Picard through its command-line interface.

Lookup uses existing metadata to identify a recording.

Scan uses acoustic fingerprinting as a secondary matching
method.

Picard is configured externally with preferences for
standalone singles, official releases, digital media,
and appropriate artwork.

Avoid introducing arbitrary sleeps between Picard commands.
Processing times vary considerably between recordings.

Picard configuration is external to the Rust source code
and may need to be reproduced on another machine.

## iTunes Integration

The iTunes Search API is used as a fallback for recordings
that MusicBrainz cannot identify.

### Search Configuration

- Storefront: Peru (PE)
- Entity: song
- Search limit: 25
- Search term: artist followed by song title
- HTTP timeout: 10 seconds

### Candidate Validation

A candidate must satisfy all of the following:

- Equivalent normalized song title.
- Equivalent normalized artist name.
- Audio duration difference of no more than 3 seconds.

Matching is case-insensitive and uses Unicode normalization.

Artist separator normalization is also applied during
candidate comparison.

### Candidate Prioritization

Valid candidates are prioritized by:

1. Standalone single releases.
2. Earliest release date.
3. Smallest audio duration difference.

### Metadata Normalization

The API response is normalized before being written.

Normalization includes:

- Extracting featured artists from song titles.
- Removing release suffixes such as " - Single" and " - EP".
- Extracting the date from ISO timestamps.
- Preserving appropriate original capitalization.
- Preserving track numbers and total track counts.
- Inferring album artist from the primary artist when
  collection artist information is unavailable.

### Known API Limitations

The iTunes Search API sometimes fails to return recordings
that are known to exist in the iTunes catalog.

Alternative search terms, larger result limits, different
storefronts, and additional search parameters were tested
without meaningful improvements.

Direct lookup by track ID can retrieve some recordings
that ordinary search fails to return.

This limitation is accepted because iTunes is only a
secondary metadata provider.

Do not introduce more complicated search strategies unless
there is a demonstrated practical benefit.

## Artwork

The preferred artwork resolution is 1200x1200.

MusicBrainz Picard handles artwork for successful
MusicBrainz matches.

For successful iTunes matches, Echo retrieves the artwork
URL associated with the selected release.

The current implementation requests a larger image using
the iTunes CDN URL.

This URL transformation is undocumented and should not
be assumed to work indefinitely.

Artwork is retrieved directly into memory and embedded
using mp4ameta.

JPEG signatures are validated before embedding.

An earlier implementation used FFmpeg to process artwork,
but this was removed because the tested artwork was already
available in the desired JPEG format and resolution.

Avoid unnecessary image conversion or recompression.

Artwork retrieval failures and invalid JPEG signatures should
preserve existing artwork and should not invalidate successful
metadata matching. Local metadata read and write failures during
artwork embedding must propagate rather than be treated as
recoverable provider failures.

Artwork must only be permanently embedded when its use is
permitted. Personal use does not automatically override
provider terms or copyright restrictions.

## Single Fallback

If neither MusicBrainz nor iTunes identifies a recording,
Echo completes missing metadata using a single-release
organizational assumption.

The fallback:

- Uses the song title as the album name when missing.
- Uses the artist as the album artist when missing.
- Sets track number to 1 when missing.
- Sets total tracks to 1 when missing.
- Preserves existing metadata and artwork.

This is an organizational convention, not confirmation
that the recording was officially released as a single.

Do not invent external recording IDs, labels, ISRCs,
or other unverifiable metadata.

## Filename Handling

The final filename is based on the resulting song title.

Filename handling must:

- Remove or replace invalid Windows filename characters.
- Handle reserved Windows filenames, including COM and LPT
  names ending in superscript digits ¹, ², and ³.
- Support case-only filename changes.
- Avoid overwriting existing files.
- Handle Unicode correctly.

Duplicate detection using a database or persistent index
was deliberately excluded from the project.

The existing filename collision protection is sufficient
for the current scope.

## Portability

Echo resolves external executable and configuration paths
relative to its application directory.

In debug builds, the application directory is resolved
using CARGO_MANIFEST_DIR.

In release builds, it is resolved using the location of
the running executable.

The application should not depend on being launched from
its own directory.

The yt-dlp subprocess working directory is explicitly set
to the application directory. Its configuration uses:

- Music output directory: ./Music
- FFmpeg location: .
- Deno executable: ./deno.exe

These paths rely on the subprocess working directory. Do not
introduce hardcoded installation paths or remove the working
directory configuration. Verify relocation and invocation
from a different working directory.

Expected external files include:

- yt-dlp.exe
- yt-dlp.conf
- ffmpeg.exe
- ffprobe.exe
- deno.exe
- MusicBrainz-Picard-3.0.6.exe

External binaries are not committed to the repository.

## Error Handling

Distinguish between recoverable provider failures and
actual file-processing failures.

Recoverable failures include:

- No metadata match.
- iTunes network or API errors.
- Missing artwork.
- Artwork retrieval errors.
- Invalid JPEG signatures.

These should not prevent the application from completing
the remaining processing stages.

Metadata-writing failures, unexpected duration changes,
and unsafe filename collisions should propagate errors.

Local file read and write errors during artwork embedding
are fatal, even when metadata matching has succeeded.

## Performance Preferences

Echo is intentionally synchronous.

There is currently no demonstrated need for:

- An async runtime.
- Concurrent metadata providers.
- A database.
- Persistent caching.
- A complex provider abstraction.
- Temporary artwork files.
- Additional external image processing.

Prefer simplicity unless benchmarks or concrete
requirements justify additional complexity.

## Testing

Temporary diagnostic and exploratory tests are not retained.
Functional validation is performed manually using the complete
download-and-tag pipeline with authorized audio sources.

Representative manual regression cases include:

- La Jumpa: single release selection and capitalization.
- Del Mar: MusicBrainz matching and artwork.
- Caramelo (Remix): capitalization and artist separators.
- Efecto: title extraction when the source title also
  contains the album name.
- Chain Reaction: iTunes metadata and artwork fallback.
- Unrecognized recordings: single fallback behavior.

Run the following commands after changes:

    cargo fmt
    cargo check
    cargo clippy

Verify CLI changes with cargo run -- --help. The only
application subcommand should be download. Verify functional
changes manually; do not assume previous validation results
apply to the current revision.

## Known Areas for Improvement

- Review ownership, borrowing, and unnecessary allocations.
- Review repeated metadata reads and writes.
- Improve error context and error classification.
- Review regex compilation and reuse.
- Review module responsibilities and coupling.
- Verify release build portability.

These are potential improvements, not confirmed defects.

## Instructions for the Reviewing AI

Review the complete source code before making changes.

The objective is to improve the existing implementation,
not redesign the application from scratch.

Prioritize:

1. Correctness.
2. Idiomatic Rust.
3. Simplicity.
4. Maintainability.
5. Performance.
6. Robust error handling.
7. Portability.

Preserve existing behavior unless a change is explicitly
justified.

Do not introduce unnecessary abstractions, dependencies,
traits, modules, or asynchronous execution.

Do not remove intentional metadata normalization rules
without understanding their purpose.

Identify optimization opportunities and explain their
practical benefits before implementing substantial
architectural changes.

Run formatting, compilation, and linting after modifications.
Perform relevant manual functional validation. Do not reintroduce
standalone tagging or permanent diagnostic tests without an
explicit change in project requirements.

Treat the actual source code as the source of truth if
this document differs from the implementation.