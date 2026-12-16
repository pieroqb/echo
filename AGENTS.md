# Echo

## Project scope

Echo is a personal, noncommercial Rust CLI for downloading audio from authorized sources and producing consistently tagged M4A files with accurate metadata, official release artwork when available, and clean filenames.

- Windows is the target platform.
- The download command should complete the entire workflow automatically. Standalone tagging of existing files is intentionally unsupported.
- Preserve audio quality and avoid unnecessary transcoding. Metadata processing must not change audio duration.
- Keep the application synchronous and lightweight. Do not introduce a database, persistent cache, concurrent providers, duplicate index, or complex provider abstraction without a concrete requirement.

## Development guidelines

- Read the relevant source and configuration before proposing changes. Review the complete source for project-wide reviews.
- Prioritize correctness, idiomatic Rust, simplicity, maintainability, performance, robust error handling, and portability.
- Preserve intentional behavior unless the user explicitly approves a change. Explain the practical benefit of proposed changes before undertaking substantial refactoring.
- Avoid speculative optimization, unnecessary dependencies, abstractions, traits, modules, and expanded error diagnostics without a demonstrated need.
- Use the source code as the reference for implementation details. Keep this document focused on requirements, preferences, and constraints rather than implementation history.

## Downloading and deployment

- Remove nonmusic segments identified as `music_offtopic` by SponsorBlock, while preserving the music itself.
- Clean supplementary video-title text without removing meaningful version information such as remix names.
- Do not download or embed source video thumbnails.
- Preserve the dedicated yt-dlp output marker for identifying the downloaded file. Ordinary console output and progress messages are not reliable path sources on Windows.
- Keep external executables and configuration relocatable with the application. Do not hardcode installation paths or depend on the caller's working directory.
- External binaries are not committed to the repository.
- The final filename should contain the song title, without an artist prefix. Respect Windows filename restrictions, Unicode, case-only renames, and collision protection. Never overwrite an unrelated existing file.

## Metadata matching

Use MusicBrainz Picard Lookup first, Scan second, iTunes third, and the single fallback last. Do not query additional providers unnecessarily.

A nonempty MusicBrainz recording ID is an accepted match indicator for newly downloaded files. This assumption is specific to the download workflow; supporting retagging or detecting changes to existing IDs is outside scope.

### Release selection

- Prefer original standalone singles when available, otherwise appropriate official album or EP releases.
- The album field represents the release name. Identical song and album titles are valid for standalone singles; do not remove album metadata for this reason.
- Keep metadata and artwork consistent with the selected release. Do not combine unrelated releases to obtain preferred artwork.
- Preserve meaningful remix and version distinctions.

### Capitalization and normalization

Preserve original capitalization when the matched text is equivalent, including intentional artist stylization. Preserve matched punctuation when transferring capitalization between equivalent title words. Do not apply generic title casing.

Examples: `La Jumpa`, `Caramelo (Remix)`, `AEXCIT`.

Use Unicode NFC for comparisons where appropriate, including accented names. Canonically equivalent text should not be treated as different solely because of its Unicode representation.

Normalize only lowercase ` x ` artist separators, in both artist and album artist fields:

- `Artist A x Artist B` → `Artist A & Artist B`
- `Artist A x Artist B x Artist C` → `Artist A, Artist B & Artist C`

Preserve uppercase ` X `, existing commas, ampersands, and featured artist separators. Featured artists generally belong in the artist field rather than the title. Artist and album artist need not be identical, even for singles.

### Picard

Picard must run without displaying its graphical interface when launched by Echo. Preserve normal graphical behavior when it is opened manually.

Picard preferences are configured externally and may need to be reproduced on another machine. Prefer standalone singles, official releases, digital media, and appropriate release artwork. Do not introduce arbitrary sleeps between commands; processing times vary by recording.

### iTunes

Use the Peru storefront. Require equivalent normalized title and artist names and a duration difference of no more than three seconds. Apply the same artist separator rules during comparison.

Prefer singles, then earliest release date, then smallest duration difference. Preserve the first candidate when all criteria tie.

Remove storefront release suffixes such as ` - Single` and ` - EP` from album names. Preserve release dates, track numbers, and total track counts. Infer album artist from the primary artist when collection artist information is unavailable.

Search coverage is imperfect even for recordings known to exist in the catalog. This limitation is accepted because iTunes is a secondary provider. Alternative queries, storefronts, and larger result limits have not demonstrated meaningful improvements; do not expand search complexity without new evidence.

## Artwork

- Prefer official artwork from the selected release, ideally 1200 × 1200 pixels. Preserve aspect ratio and avoid upscaling or unnecessary recompression.
- Missing artwork is preferable to an unrelated image. Do not use video thumbnails or generate substitute covers.
- Retrieve and embed artwork only when permitted by applicable rights and provider terms.
- The iTunes CDN resolution URL transformation is undocumented; do not assume it will remain supported indefinitely.
- Missing artwork, retrieval failures, or invalid image data must not invalidate successful metadata matching. Preserve existing artwork if present. Local file read/write failures must propagate.

## Single fallback and failure handling

When no provider identifies a recording, complete only missing metadata: album from title, album artist from artist, track number 1, and total tracks 1. Preserve existing metadata and artwork. This is an organizational convention, not evidence of an official single release. Never invent recording IDs, labels, ISRCs, or other unverifiable metadata.

No match, iTunes network/API failures, and unavailable artwork are recoverable. Actual local file-processing failures, unexpected duration changes, and unsafe filename collisions are not. Keep useful error messages, but do not undertake broad diagnostic refactoring without a concrete need.

## Validation

After code changes, run:

```sh
cargo fmt
cargo check
cargo clippy
```

Perform relevant manual functional validation when modifying application behavior. Use authorized audio sources and verify that existing functionality remains intact
