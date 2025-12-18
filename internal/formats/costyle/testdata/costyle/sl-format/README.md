# Capture One Style Library Format (.costyle)

## Discovery

These .costyle files use a different XML format than the Adobe XMP-style format currently supported by Recipe.

**Root Element:** `<SL>` (Style Library) instead of `<xmpmeta>`
**Format Version:** Engine="1100" (Capture One version identifier)

## Example Structure

```xml
<?xml version="1.0" encoding="utf-8"?>
<SL Engine="1100">
 <E K="ICCProfile" V="recipe-synthetic-01.icc"/>
 <E K="Name" V="Recipe synthetic 01"/>
 <E K="StyleSource" V="Styles"/>
 <E K="UUID" V="{D39B0155-A59D-5FCD-AAAE-586EBC1F4E88}"/>
 <E K="HighlightRecovery" V="11.0"/>
 <E K="Midtone" V="0;0;0;0.014"/>
</SL>
```

## Parameters

The SL format uses key-value pairs (`<E K="..." V="..."/>`) for adjustments:
- **ICCProfile**: References external .icc color profile
- **Name**: Preset display name
- **StyleSource**: Source category (e.g., "Styles")
- **UUID**: Unique identifier for the preset
- **HighlightRecovery**: Highlight tone adjustment
- **Midtone**: Midtone curve adjustment (semicolon-separated values)

## Status

**NOT SUPPORTED** in current Recipe implementation (Story 8-4).

The current .costyle parser (`internal/formats/costyle/parse.go`) only supports Adobe XMP-style .costyle files with `<xmpmeta>` root element. Supporting the SL format would require:

1. Separate parser for `<SL>` XML structure
2. Mapping SL parameters to UniversalRecipe (different parameter model)
3. Understanding SL parameter ranges and semantics
4. Generating SL-format .costyle files from UniversalRecipe

## Future Work

**Epic 8 Scope:** XMP-style .costyle format only
**Future Epic:** Add support for SL-format .costyle files

This would be a new feature addition, not part of the round-trip testing story.

## Source

These 78 synthetic styles exercise the SL container. Their ICC filenames are placeholders.

## Recommendations

For Story 8-4 (Round-Trip Testing):
- Use the existing synthetic XMP-style samples (sample1-portrait, sample2-minimal, sample3-landscape)
- Document SL format as unsupported in known-conversion-limitations.md
- Create issue for future SL format support

For users with SL-format .costyle files:
- These files cannot be converted by Recipe at this time
- Recipe only supports XMP-style .costyle exports from Capture One
- To use Recipe: Export presets from Capture One as XMP-style .costyle (if available)
