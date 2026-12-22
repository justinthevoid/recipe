# Preset inspection

`inspect(data, format)` reports what an NP3 or XMP preset really sets. The converter's own model turns a missing field into zero and drops what it does not know. Inspection keeps those apart, so an editor can fill its controls and list the rest. It never changes the input and plays no part in conversion.

| Where | Call |
|---|---|
| Go (reference) | `presetinspect.Inspect(data, format) ([]byte, error)` |
| Rust | `recipe_core::inspect::inspect(data, format) -> Result<String, String>` |
| Browser | `await inspect(bytes, format)`, which resolves to a JSON string |

`format` is `"np3"` or `"xmp"`. All three return the same bytes for the same input.

## Result

```json
{"schema":1,"format":"xmp",
 "fields":{
  "Exposure2012":{"group":"exposure","state":"set","value":0.5,"raw":"+0.50"},
  "Contrast2012":{"group":"tone","state":"set","value":0,"raw":"0"},
  "Tint":{"group":"whiteBalance","state":"out_of_range","value":400,"range":[-150,150],"raw":"400"},
  "Vibrance":{"group":"presence","state":"malformed","reason":"not_a_number","raw":"lots"}},
 "absent":["Temperature","HasCrop"],
 "notUnderstood":[{"name":"crs:FutureSlider","raw":"+9"}],
 "notUnderstoodCount":1}
```

(Shortened. A real result lists every absent field.)

```json
{"schema":1,"format":"np3","terminated":true,
 "fields":{
  "name":{"group":"meta","state":"set","value":"Soft light"},
  "sharpening":{"group":"sharpening","state":"set","value":1.5,"raw":"8604"},
  "contrast":{"group":"tone","state":"inactive","raw":"0101"},
  "curvePoints":{"group":"curve","state":"set","value":[[0,0],[128,145],[255,255]]}},
 "absent":["comment"],
 "notUnderstood":[{"name":"0x00001400","raw":"8201"}],
 "notUnderstoodCount":1,
 "notSettings":[{"name":"0x00000300","raw":"0020","meaning":"format"}]}
```

Every known field is either in the top-level `fields` or in `absent`, never both.

| `state` | Meaning |
|---|---|
| `set` | Present and readable. An explicit zero is `set` with `value` 0. |
| `out_of_range` | Readable but outside `range`. `value` is what the file says, not clamped. |
| `malformed` | Present but unusable. There is no `value`; `reason` says why. |
| `inactive` | Present but switched off, so it does nothing. In NP3 files: value byte `ff`, or `01` for the five tone sliders when a curve replaces them. In XMP files: `PointColors` whose swatches are all `-1`, and `LensBlur` with `Active="false"`. |

| `reason` | Meaning |
|---|---|
| `not_a_number`, `not_an_integer`, `not_a_boolean`, `not_text` | The value has the wrong type. As in the converter, an exponent such as `1e-1` is fine for a decimal setting but not for a whole-number setting or a curve point. Numbers longer than 32 digits when written out are `not_a_number`. |
| `wrong_shape` | A list or structure where a plain value belongs, or the reverse. |
| `duplicate` | The file sets the field more than once. With two looks, this marks every look field and every look setting that any of them has. For `Tables`, the same table ID appears twice. |
| `reference` | The value is only a pointer (`rdf:nodeID`) to a description elsewhere in the file. |
| `bad_points`, `too_many_points` | Unusable curve points: a pair that is not two whole numbers, fewer than two points, or input values that do not rise. The XMP limit is 256 points. |
| `bad_bounds` | An NP3 curve whose upper input or output bound is not above the lower one. |
| `wrong_size`, `unexpected_unit`, `unknown_curve` | An NP3 record that does not have the documented layout. Presets from Recipe's first tagged writers report `unexpected_unit` for every control, because their records hold the values of other controls. |

Other keys:

- `raw` is the value as written: text for XMP, the XML for XMP lists and structures, hex for NP3. Only readable text, readable curves and curve bounds, and readable `Tables` leave it out, because `value` already holds everything. `curveGamma` keeps it, and every `malformed` or `inactive` field has it.
- `value` keeps every digit of the file, but `range` is checked in double precision. A decimal that exceeds a limit by less than that, such as `5.0000000000000001`, is `set`.
- `cutFrom` appears when something was shortened and gives the original size in bytes. On `Tables` and `Look.Tables` it is the original number of tables. Names and table IDs over 128 bytes end in `...` instead.
- `notUnderstood` holds at most 256 entries. `notUnderstoodCount` is always the full number.
- `notSettings` (NP3 only) lists records that hold no setting, so an editor need not warn about them. `meaning` is `format` for the format identifier, `reserved`, `default` for a control left at "not set", or `neutral` for one written at its zero point. A record gets here only when tag and payload both match [np3_records.txt](../internal/presetinspect/np3_records.txt). Any other payload, or a second record with the same tag, goes to `notUnderstood`.
- `unset` marks any other unknown two-byte NP3 record whose value byte is `ff`, Nikon's "not set".
- `lookParameters` (XMP only) lists the settings inside an embedded look. See below.
- `terminated` is false when an NP3 file ends without its closing zero tag. Some older files do. It can also mean that the file was cut between two records.

Consumers should ignore keys and fields they do not know. Adding a field, group or reason keeps `schema` at 1. Renaming or removing one, or changing a meaning, raises it.

## XMP fields

Fields use the Camera Raw property name. [xmp_fields.txt](../internal/presetinspect/xmp_fields.txt) lists every one with its group, type and limits. Groups to know:

- `exposure`, `whiteBalance` and `crop` can be offered separately. `Temperature` and `Tint` are absolute; `IncrementalTemperature` and `IncrementalTint` are the relative ones for non-RAW files. `HasCrop` says whether the crop is on.
- `local` covers masks and other local edits. `value` is the number of corrections.
- `look` covers embedded looks and tables. `Look` counts the look's properties, `Look.Name` and similar describe it, and `Look.Parameters` counts the settings inside it. `Tables` and `Look.Tables` list the IDs of embedded table data, which is not decoded.
- `pointColor` holds the point color swatches. `hdr` holds HDR editing and the settings for its SDR version.
- `legacy` covers controls from older process versions.

Counts of structures include Camera Raw properties only, not those of other namespaces.

### Settings inside a look

An embedded look can turn a photo black and white, apply a table or bend the curve. When the file has a readable `Look.Parameters`, the result says what is in it:

```json
"lookParameters":{
 "fields":{
  "ConvertToGrayscale":{"group":"monochrome","state":"set","value":true,"raw":"True"},
  "LookTable":{"group":"look","state":"set","value":"AB12"}},
 "notUnderstood":[{"name":"crs:Look/crs:Parameters/crs:Odd","raw":"1"}],
 "notUnderstoodCount":1}
```

It uses the same field names, groups and states as the preset's own `fields`, and its own list of up to 256 unknown properties. It has no `absent` list. These settings are never mixed with the preset's own, and `Look.Amount` scales them. A look inside a look is counted but not opened.

### Where names and limits come from

Adobe publishes no full list of current Camera Raw properties. Newer names were checked against [ExifTool's `crs` table](https://github.com/exiftool/exiftool/blob/master/lib/Image/ExifTool/XMP.pm) or, where it lacks them, public software that writes these files, mainly [LrGeniusAI](https://github.com/LrGenius/LrGeniusAI). A name that none of them has is reported in `notUnderstood`; `crs:Recovery` is one (the property is `HighlightRecovery`). The per-color `HueRed`, `SaturationRed` and `LuminanceRed` families have no public source and are listed because the converter reads them.

- `Exposure`, `Contrast` and `Shadows` use the limits in Adobe's XMP Specification Part 2. It gives 0 to 150 for `Brightness`; Lightroom's later -150 to 150, as [ExifMeta](https://github.com/DaveBurns/ExifMeta) has it, is used here. The other old controls also follow ExifMeta.
- `Look.Amount` is 0 to 2, following LrGeniusAI.
- `RGBTableAmount` has no published limits. `PerspectiveX` and `PerspectiveY` have none here because automatic corrections can exceed 100. Those fields are never `out_of_range`.

### Reading the file

Attributes, elements, `rdf:Description`, `rdf:parseType="Resource"`, `rdf:value` and the Seq, Bag and Alt containers are all read, across every `rdf:Description` in the file. Namespaces are matched by URI. Properties from other namespaces are ignored. A language alternative reports the entry the converter uses: `x-default` in any letter case unless it is blank, else the last. Only `xml:lang` on the entry itself counts.

References are not followed. A description whose `rdf:nodeID`, `rdf:about` or `rdf:ID` a property refers to belongs to that property and not to the preset. Its settings never count as the preset's own; it is listed in `notUnderstood` as `rdf:Description`.

The file must be UTF-8. Document types are refused. `x:xmpmeta` may be missing, but `rdf:RDF` is required. A file without Camera Raw properties is valid and reports everything as absent.

## NP3 fields

[np3_fields.txt](../internal/presetinspect/np3_fields.txt) maps each field to its record and byte. Values use the units in the [format specification](np3-format-specification.md). Fields are found by record tag, so unknown records never shift them. Other records are listed by tag, with their payload. Data after the closing tag is listed as `trailing`.

`basePictureControl` is the number in record `0x500`. Its `ff` first byte is part of the record, not a "not set" mark. No name is given: the converter's code notes 1 as Standard and 40 as Flexible Color, but the Flexible Color samples in this repository hold 1 as well.

Color grading follows the format, which is also what the converter reads and writes: hue 0 to 360, and chroma -100 to 100. An editor whose controls stop at hue 359 or start at chroma 0 has to convert, clamp or refuse the rest itself. Hue 360 is the same as 0.

Some things the NP3 parser produces are left out. No record holds the values it estimates from surrounding bytes, or its old `hue` and `brightness`. Records `0x800` (contrast in older Picture Controls) and `0x1400` (Quick Sharp) are not decoded, so any value but the default or neutral one is listed in `notUnderstood`. Very old Recipe exports without tagged records return an error, since nothing in them says which fields were set. So do files whose records an early Recipe build overwrote while editing, although the converter still reads both.

## Limits

| | NP3 | XMP |
|---|---|---|
| File size | 300 bytes to 1 MiB | 16 MiB |
| Structure | 4,096 records | 100,000 elements, 256 levels, 4,096 attributes per element, 64 namespaces in scope, 256 bytes per namespace URI |

`raw` is cut at 256 bytes, text values at 1,024, names at 128 and table IDs at 64 entries. Over a structural limit, or for damaged XML and cut-off records, the call returns an error.

## Changing it

Edit the field and record tables in both `internal/presetinspect` and `crates/recipe-core/src/inspect`; a test keeps the copies equal. Then run:

```sh
go test ./internal/presetinspect -update
cargo test --manifest-path crates/Cargo.toml -p recipe-core --test inspect
node crates/parity/wasm.mjs
```

The first command rewrites the expected output, which the Rust test reads. It includes a digest over about a thousand damaged copies of each synthetic file.
