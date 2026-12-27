# The NP3 file format

NP3 is Nikon's file format for Picture Controls. Nikon doesn't document it. This page describes what Recipe reads and writes, worked out from preset files and checked with NX Studio.

A file is a short header, then a list of tagged records, then a closing zero tag. In a Flexible Color preset without a comment or curve, every control sits at a fixed position, which the tables below give. Recipe reads other files by record tag.

## File Structure Overview

```
Offset  Size  Description
------  ----  -----------
0-2     3     Magic bytes: "NCP" (0x4E 0x43 0x50)
3-6     4     Version: 0x00 0x00 0x00 0x01 (v1.0.0.0, little-endian)
7-19    13    Reserved/Unknown: 0x00 0x00 0x00 0x00 0x04 "0310" 0x00 0x00 0x02 0x00
20-23   4     Name header: 0x00 0x00 0x00 0x14
24-43   20    Preset name (at most 19 bytes, then a zero byte)
44-45   2     Padding: 0x00 0x00
46+     ?     Records, described below
```

The most common sizes are 392 bytes (older Picture Controls), 480 bytes (Flexible Color without a curve) and 978 bytes or more (with a tone curve). Comments add to the size.

---

## Records

### Standard Chunks (10 bytes each)
```
Chunk Format:
Offset  Size  Description
------  ----  -----------
0       1     Chunk ID (0x03 to 0x1E)
1-3     3     Padding (0x00 0x00 0x00)
4-5     2     Length (big-endian, typically 0x00 0x02)
6       1     Parameter value (encoded with Signed8 or Scaled4)
7       1     Type indicator (0x01 for Signed8, 0x04 for Scaled4)
8-9     2     Padding (0x00 0x00)
```

**Chunk Sequence** (starting at offset 46):
- Chunks 0x03-0x05: Format identifiers/constants
- Chunk 0x06 (offset 82): Sharpening (value + type 0x04)
- Chunk 0x07 (offset 92): Clarity (value + type 0x04)
- Chunks 0x08-0x18: Various parameters
- Chunk 0x19 (offset 272): Contrast (value + type 0x01)
- Chunk 0x1A (offset 282): Highlights (value + type 0x01)
- Chunk 0x1B (offset 292): Shadows (value + type 0x01)
- Chunk 0x1C (offset 302): White Level (value + type 0x01)
- Chunk 0x1D (offset 312): Black Level (value + type 0x01)
- Chunk 0x1E (offset 322): Saturation (value + type 0x01)

### Extended Chunk 0x1F (34 bytes total)
```
Offset  Size  Description
------  ----  -----------
0x146   1     Chunk ID (0x1F)
0x147-0x149   3     Padding
0x14A-0x14B   2     Length (0x00 0x1C = 28 bytes)
0x14C-0x163   24    Color Blender data (8 colors × 3 values)
0x164-0x166   3     Type indicators (0x01 0x01 0x01)
0x167   1     Padding (0x00)
```

**Color Blender Structure** (24 bytes at 0x14C-0x163):
- Red: Hue, Chroma, Brightness (3 bytes)
- Orange: Hue, Chroma, Brightness (3 bytes)
- Yellow: Hue, Chroma, Brightness (3 bytes)
- Green: Hue, Chroma, Brightness (3 bytes)
- Cyan: Hue, Chroma, Brightness (3 bytes)
- Blue: Hue, Chroma, Brightness (3 bytes)
- Purple: Hue, Chroma, Brightness (3 bytes)
- Magenta: Hue, Chroma, Brightness (3 bytes)

### Padding + Extended Chunk 0x20 (28 bytes total)
```
Offset  Size  Description
------  ----  -----------
0x168-0x169   2     Padding before chunk 0x20 (0x00 0x00)
0x16A   1     Chunk ID (0x20)
0x16B-0x16D   3     Padding
0x16E-0x16F   2     Length (0x00 0x14 = 20 bytes)
0x170-0x17B   12    Color Grading zone data (3 zones × 4 bytes)
0x17C-0x17E   3     Type indicators for zones (0x01 0x01 0x01)
0x17F   1     Padding (0x00)
0x180   1     Blending value
0x181   1     Type indicator for Blending (0x01)
0x182   1     Balance value
0x183   1     Type indicator for Balance (0x01)
0x184-0x187   4     First optional tag or zero footer
```

**Color Grading Zone Structure** (12 bytes at 0x170-0x17B, shadows first):
- Shadows: Hue (2 bytes, 12-bit with 0x80 bias), Chroma, Brightness (4 bytes total)
- Midtone: Hue (2 bytes, 12-bit with 0x80 bias), Chroma, Brightness (4 bytes total)
- Highlights: Hue (2 bytes, 12-bit with 0x80 bias), Chroma, Brightness (4 bytes total)

**Hue** in color grading takes two bytes, with 0x80 added to the first:
- **Encode**: `high_byte = 0x80 + (hue >> 8)`, `low_byte = hue & 0xFF`
- **Decode**: `hue = ((high_byte & 0x0F) << 8) | low_byte`

NX Studio shows -21474 for a setting whose type indicator is missing or wrong.

---

## Where each setting is

The first positions were found by [ssssota/nikon-flexible-color-picture-control](https://github.com/ssssota/nikon-flexible-color-picture-control). Recipe has since corrected some of them.

### Encoding Patterns

Three encoding patterns are used throughout the file:

1. **Signed8**: `byte - 0x80` → Range: -100 to +100 (integer)
2. **Scaled4**: `(byte - 0x80) / 4.0` → Range: varies (fractional)
3. **Hue12**: `((byte[0] & 0x0F) << 8) | byte[1]` → Range: 0-360° (12-bit)

### Header and Metadata

| Parameter | Offset | Size | Formula | Range |
|-----------|--------|------|---------|-------|
| **Name** | 24 (0x18) | 20 bytes | Text ending in a zero byte | 1 to 19 bytes |

### Basic Adjustments (Offsets 82-92)

| Parameter | Offset | Formula | Range | Notes |
|-----------|--------|---------|-------|-------|
| **Sharpening** | 82 (0x52) | `(byte - 0x80) / 4.0` | -3.0 to +9.0 | Scaled4 encoding |
| **Clarity** | 92 (0x5C) | `(byte - 0x80) / 4.0` | -5.0 to +5.0 | Scaled4 encoding |

### Advanced Adjustments (Offsets 242-322)

| Parameter | Offset | Formula | Range | Notes |
|-----------|--------|---------|-------|-------|
| **Mid-Range Sharpening** | 242 (0xF2) | `(byte - 0x80) / 4.0` | -5.0 to +5.0 | NP3-specific parameter |
| **Contrast** | 272 (0x110) | `byte - 0x80` | -100 to +100 | Signed8 encoding |
| **Highlights** | 282 (0x11A) | `byte - 0x80` | -100 to +100 | Signed8 encoding |
| **Shadows** | 292 (0x124) | `byte - 0x80` | -100 to +100 | Signed8 encoding |
| **White Level** | 302 (0x12E) | `byte - 0x80` | -100 to +100 | Signed8 encoding |
| **Black Level** | 312 (0x138) | `byte - 0x80` | -100 to +100 | Signed8 encoding |
| **Saturation** | 322 (0x142) | `byte - 0x80` | -100 to +100 | Signed8 encoding |

### Color Blender (Offsets 332-355)

Sequential 24-byte block: 8 colors × 3 values (Hue, Chroma, Brightness)

| Color | Hue Offset | Chroma Offset | Brightness Offset | Formula |
|-------|------------|---------------|-------------------|---------|
| **Red** | 332 (0x14C) | 333 (0x14D) | 334 (0x14E) | `byte - 0x80` |
| **Orange** | 335 (0x14F) | 336 (0x150) | 337 (0x151) | `byte - 0x80` |
| **Yellow** | 338 (0x152) | 339 (0x153) | 340 (0x154) | `byte - 0x80` |
| **Green** | 341 (0x155) | 342 (0x156) | 343 (0x157) | `byte - 0x80` |
| **Cyan** | 344 (0x158) | 345 (0x159) | 346 (0x15A) | `byte - 0x80` |
| **Blue** | 347 (0x15B) | 348 (0x15C) | 349 (0x15D) | `byte - 0x80` |
| **Purple** | 350 (0x15E) | 351 (0x15F) | 352 (0x160) | `byte - 0x80` |
| **Magenta** | 353 (0x161) | 354 (0x162) | 355 (0x163) | `byte - 0x80` |

All Color Blender values: -100 to +100 range (Signed8 encoding)

### Color Grading (Offsets 368-386)

Flexible Color Picture Control - NP3-specific feature with 3 tonal zones.

| Zone | Hue Offset | Chroma Offset | Brightness Offset |
|------|------------|---------------|-------------------|
| **Shadows** | 368 (0x170) | 370 (0x172) | 371 (0x173) |
| **Midtone** | 372 (0x174) | 374 (0x176) | 375 (0x177) |
| **Highlights** | 376 (0x178) | 378 (0x17A) | 379 (0x17B) |

The zones are stored shadows first. Some third-party tools, including ssssota/nikon-flexible-color-picture-control, put highlights at 0x170; that is reversed. Keep Recipe's order. Verified 2026-12-20 with NX Studio's own renderer: strong blue in the 0x170 block shifts only the darkest fifth of the image, and the same setting in the 0x178 block shifts only the brightest fifth.

**Encoding**:
- **Hue**: 2 bytes (12-bit) → `((byte[0] & 0x0F) << 8) | byte[1]` → 0-360°
- **Chroma**: 1 byte → `byte - 0x80` → -100 to +100
- **Brightness**: 1 byte → `byte - 0x80` → -100 to +100

**Global Parameters**:

| Parameter | Offset | Formula | Range | Notes |
|-----------|--------|---------|-------|-------|
| **Blending** | 384 (0x180) | `byte - 0x80` | 0 to 100 | Transition smoothness |
| **Balance** | 386 (0x182) | `byte - 0x80` | -100 to +100 | Highlight/shadow shift |

### Tagged NCP0310 comments and tone curves

The first optional tag starts at 0x184 after the fixed controls. Each record has a four-byte big-endian tag, a four-byte big-endian payload length and the payload. A four-byte zero tag ends the document.

- Comment tag **0x00010100** precedes the curve when present. The length includes the UTF-8 text, its NUL terminator and any zero byte needed for even length. Nikon limits the text to 256 UTF-16 code units. A comment shifts the curve by eight bytes plus the payload length.
- Curve tag **0x00000002** carries a 578-byte payload. Without a comment, the tag ends at 0x187 and the payload starts at 0x18C. The apparent B in BI0 is the last byte of the length 0x0242.
- In a new curve preset the five tone controls at 0x110, 0x11A, 0x124, 0x12E and 0x138 contain 0x01. They decode as inactive. Saturation at 0x142 remains independent.

| Payload offset | Field | Fresh preset |
|---|---|---|
| 0–1 | Signature | ASCII I0 |
| 2–5 | Input and output bounds | 0, 255, 0, 255 |
| 6–7 | Scalar in whole units and hundredths | 1, 0 |
| 8 | Graph point count | 2–20 |
| 9–63 | Byte pairs followed by zero padding | Strictly increasing inputs |
| 64–577 | 257 big-endian unsigned words | 0–32767 |

Recipe derives both representations from the same graph. It fits a natural cubic spline, applies the scalar correction over the authored knot span and rounds after scaling to the output bounds. Existing tagged files keep their original bank on save. Matching the stored representation does not establish visual equivalence between Lightroom and Nikon.
