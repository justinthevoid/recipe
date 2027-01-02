# Changelog

All notable changes to Recipe will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Versioning Strategy

Recipe uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html): `vMAJOR.MINOR.PATCH`

- **MAJOR:** Breaking changes (format incompatibility, API changes, CLI flag changes)
  - Example: v1.0.0 → v2.0.0 (NP3 format structure changed, old files incompatible)
- **MINOR:** New features (backward compatible, new format support, new CLI commands)
  - Example: v1.0.0 → v1.1.0 (Added DNG format support, existing functionality unchanged)
- **PATCH:** Bug fixes (no new features, backward compatible)
  - Example: v1.1.0 → v1.1.1 (Fixed WASM conversion bug for specific XMP files)

### Pre-Release Versions

- **vX.Y.Z-beta.N:** Beta of the next version. GitHub marks it as a pre-release, so "Latest" stays on the last stable version.
- **v0.x.y:** Early experimental releases

### Release Process

Follow the [release checklist](CONTRIBUTING.md#releases). A tag requires a dated entry here and matching versions in both command line tools.

---

## [Unreleased]

## [3.0.0-beta.2] - Unreleased

### Changed
- Nikon to Lightroom now matches the whole look by default on the command line, as on the website. On 6 photos and 8 looks, the average color difference went from 2.4 to 0.85 (CIEDE2000). The colors are in a table, so Lightroom's sliders can't change them and the preset can't be converted back: keep the NP3. It also turns on lens corrections and noise reduction. Presets it can't read are converted the old way with a note, and `--engine classic` or any other conversion option always uses the old way.
- The command line tool is now the Rust version, the same converter the website runs. Commands, options and converted files are the same as in the Go version, matching a Lightroom look is faster and the download is smaller. The Go version stays in the repository as a test check.
- Each download is run on the system it is for before a release is published, and can be checked with `gh attestation verify`. See [docs/command-line.md](docs/command-line.md).
- `recipe diff` compares settings only. It used to print the raw bytes of the files too.
- The README and docs are rewritten for version 3.
- On the website, Nikon to Lightroom now matches the whole look, and the free Lightroom looks are rebuilt the same way. Their colors are in a table that can't be converted back, so keep the original NP3. The website also has a page of before and after [examples](https://recipe.shuttercoach.app/examples/).

### Fixed
- In parallel batches, `--fail-fast` now stops all workers from starting more files after an error. Files already in progress finish. `--continue-on-error=false` now does the same thing.
- Batch examples in the command line help quote the file pattern so the shell passes it to Recipe as one argument.
- A Lightroom preset whose colors are in a table made from an NP3 is now refused, with a request for the original NP3. It used to give an NP3 without the colors and no warning.
- Black-and-white Lightroom presets now come out black and white on the camera. They used to come out in color. The black-and-white mix is used too. A sepia or other tint is left out.
- A Lightroom file that Recipe made from an NP3 setting by setting now goes back to nearly the same settings. It used to be matched like any other preset, which changed the saturation and shadows. Presets on the Camera Flexible Color profile are converted setting by setting, without a recipe card. Some Color Blender brightness and Mid-Range Sharpening [still change](docs/known-conversion-limitations.md#going-there-and-back).
- `recipe batch` with `--output-dir` lost files when two folders had a preset with the same name, and reported both as converted. The first is now converted and the other is reported.
- `recipe batch` no longer runs out of memory with a very large `--parallel`.
- The Rust converter gives the same result or message as the Go version in several rare cases, such as presets with unusual characters in the name or a `>` in the camera profile (#23).

## [3.0.0-beta.1] - 2026-12-26

The first beta of the new converter. It is a beta because converted looks are close to the original, not the same, and only a few cameras have been tested.

### Added
- `inspect(data, format)` in Go, Rust and the browser build reports which fields a preset sets, which it leaves out, bad values and anything Recipe does not understand. See [docs/preset-inspection.md](docs/preset-inspection.md).

### Changed
- Lightroom to NP3 now matches the whole look instead of copying each slider, in both CLIs and on the website. It comes with a recipe card: white balance, exposure compensation and Active D-Lighting to set on the camera. It takes a few seconds per preset. Presets it can't handle are converted the old way with a note, and `--engine classic` always uses the old way. NP3 to Lightroom and the library API defaults are unchanged.
- `batch` accepts `--engine`.
- Lightroom to NP3 matches looks more closely. The model was retrained with 1,000 more Camera Raw renders. On 20 presets and 4 photos it never saw, the average color difference in NX Studio fell from 2.65 to 2.54 (CIEDE2000). See [docs/reverse-model.md](docs/reverse-model.md#v5-training-and-accuracy).
- Presets that use Lightroom's Global color wheel get the whole-look match too.
- Recipe cards and their NP3 files use the preset's own name, without a code at the end.
- The v5 engine predicts Flexible Color with new numbers, most of them fitted to NX Studio renders of a synthetic chart, and the earlier tables are removed. Most converted looks change slightly. Looks with strong Color Grading change visibly and land closer to NX Studio: with one zone at full strength, on 36 chart settings kept out of the fit, the average CIEDE2000 difference fell from 1.26 to 0.36. For our eight free looks on five cameras, Camera Raw differs from NX Studio by 1.06 on average, 1.09 before. The search for recipe cards from Lightroom presets uses the same numbers. In 102 NX Studio renders of 51 presets the model never saw, its average difference went from 3.00 to 2.95. `models/reverse-v3.bin` was fitted again.

### Fixed
- NP3 files whose records are followed only by zeros no longer get guessed values. A neutral preset reads as neutral instead of gaining contrast and saturation, and older 1072-byte Recipe files no longer gain an all-black tone curve. Guessing remains for files without tagged records.
- Saving an NP3 without edits always returns the same file, and an edit changes only the bytes of the edited settings. An edit with no known place in the file is refused instead of being dropped or written over other data. That includes a new tone curve and settings NP3 does not have, such as exposure.
- A new name of up to 19 plain characters is saved into an existing NP3 file. It used to be ignored in files without a tone curve.
- A color grading wheel with zero chroma keeps its hue and brightness when another part of it is edited. An edited wheel is saved with a standard hue, which the v5 engine needs.
- The Rust version, which the website uses, writes the same NP3 bytes as Go for incremental temperature and tint. Some hues and chromas were off by one step. Out-of-range grading values are limited the same way in both.
- An XMP with elements nested more than 256 levels deep is an error. It could crash the Rust version.
- NP3 description edits are kept when a file has missing or extra records or an older fixed-position comment, and never replace an unknown record. Names come from the name record in every file size, without control characters.
- XMP settings, curves and names count only inside RDF containers. Plain-text descriptions are read, the last name or description wins, and an XMP without an `rdf:Description` is an error in the Go version too.
- Control characters in a name can no longer make an XMP file unreadable.
- The Rust version reads whole numbers of any size that Go reads. The settings in `recipe-core` are now `i64`.
- XMP numbers must be decimal. The Go parser no longer accepts forms such as `0x1p0`.
- NP3 contrast and Quick Sharp records are no longer read as Lightroom film grain. NP3 files made by a few early Recipe builds stored grain in those records; it is no longer read back.
- NP3 files without a tone curve are read and saved by record tag, so an unknown record no longer shifts the settings after it. A control record of the wrong size is an error, as it already was in files with a curve.
- XMP settings can be elements as well as attributes, and can be spread over several `rdf:Description` blocks. The last value of a repeated setting wins, also for tone curves. Only names in the Camera Raw namespace count, whatever its prefix; settings without a prefix are ignored. Settings in a block of their own that another property refers to, such as a look, are not taken for the preset's. A value with notes beside it (`rdf:value`) is read.
- XMP names and descriptions in several languages use the `x-default` text.
- XMP numbers that are not finite are rejected. A midtone grading hue outside 0 to 360 is limited when an XMP is written, as it already was for NP3.

### Removed
- **Breaking**: Removed lrtemplate, DCP, costyle, and nksc format support. Recipe now focuses exclusively on NP3 ↔ XMP conversion.

## [2.1.0] - 2026-04-20
### Added
- `--densify-curves` for NP3 to XMP, in the CLI and on the website. It adds points to the tone curve so Lightroom's straight segments follow NX Studio's smooth curve.

### Fixed
- Tone curve points in NP3 files are read from the right place. Lightroom showed lifted, foggy shadows for NP3 files with a point curve.
- XMP files written with `--flatten-curves` no longer contain split points of 0/0/0, which lifted the tones in Lightroom.

## [2.0.1] - 2026-04-20
### Fixed
- **NP3 generator now produces files that Nikon Imaging Cloud accepts end-to-end.** Previously, XMP→NP3 conversions loaded but were rejected by Nikon's backend parser ("did not support recipe creation") and would not sync to the camera. Five distinct bugs were identified by bisecting against a working reference fixture and verified via Imaging Cloud's API:
  - Chunk `0x14` value byte was `0x01`, which Nikon decoded as signed8 `-127` and surfaced as Quick Sharp = -127, blocking the camera sync. Now written as `0x80` (= 0), matching the canonical layout.
  - Bytes `0x184-0x187` were zeroed when no tone curve was generated — real Nikon files always carry the `00 01 01 00` prefix here (the bytes double as tone-curve enable flags). `writeDescription` now emits them unconditionally.
  - Output was padded to 1072 bytes with ~600 trailing zero bytes in the extended tone-curve LUT region. Files without a tone curve are now truncated to 480 bytes, matching the single-description canonical size.
  - Preset names longer than 19 bytes filled the 20-byte slot without a null terminator, crashing Nikon Imaging Cloud's JS parser (`ReferenceError: s is not defined`) when it read the field as a C-string. Names are now capped at 19 bytes.
  - Nikon's backend parser rejects descriptions with an **odd** byte length (verified: lengths 1/3/5/9/13/15 fail; 2/4/6/8/10/14/16/20/54/80 all pass — every real fixture uses an even length). The generator now emits an `"Imported preset."` placeholder when the description is empty and pads any odd-length description with a trailing space.

## [0.1.0] - 2025-11-06
### Added
- Universal Recipe data model for format-agnostic parameter representation
- NP3 binary parser and generator (Nik Collection presets)
- XMP XML parser and generator (Adobe Lightroom presets)
- Parameter mapping rules for bidirectional conversion between formats
- Metadata field implementation (description, author, keywords)
- Web interface with drag-and-drop file upload
- File upload handling with 10MB size limit
- Format auto-detection for NP3, XMP
- Parameter preview display with expandable categories
- Target format selection with compatibility warnings
- WASM conversion execution (client-side, zero-latency)
- File download trigger for converted presets
- Error handling UI with user-friendly messages
- Privacy messaging (zero tracking, client-side processing)
- Responsive design (mobile, tablet, desktop)
- CLI interface with Cobra framework
- Convert command for single file conversion
- Batch processing for multiple files with progress tracking
- Format auto-detection in CLI
- Verbose logging with structured slog
- JSON output mode for programmatic use
- Parameter inspection tool with detailed analysis
- Binary structure visualization for format debugging
- Diff tool for comparing presets (2x faster than target)
- Automated test suite (89.5% coverage)
- Performance benchmarking (1,269x-30,303x faster than targets)
- Browser compatibility testing documentation
- Landing page with feature overview
- Format compatibility matrix (50+ parameters documented)
- FAQ documentation (7 comprehensive questions)
- Legal disclaimer
- Cloudflare Pages deployment automation
- GitHub Releases setup for CLI binary distribution

### Performance
- WASM conversion: <100ms average
- Batch processing: 37ms for 100 files
- Format detection: 1.60ms average

### Testing
- 95%+ conversion accuracy achieved
- Round-trip testing validates bidirectional conversion
- 89.5% test coverage

## [0.0.1] - 2025-11-06
### Added
- Initial pre-release for testing infrastructure
