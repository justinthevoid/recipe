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
 "notUnderstood":[{"name":"0x00000900","raw":"ff04","unset":true}],
 "notUnderstoodCount":1}
```

Every known field is either in `fields` or in `absent`, never both.

| `state` | Meaning |
|---|---|
| `set` | Present and readable. An explicit zero is `set` with `value` 0. |
| `out_of_range` | Readable but outside `range`. `value` is what the file says, not clamped. |
| `malformed` | Present but unusable. There is no `value`; `reason` says why. |
| `inactive` | NP3 only. The record is there but marks the control as unused: value byte `ff`, or `01` for the five tone sliders when a curve replaces them. |

| `reason` | Meaning |
|---|---|
| `not_a_number`, `not_an_integer`, `not_a_boolean`, `not_text` | The value has the wrong type. Exponents such as `1e4` are not XMP numbers. |
| `wrong_shape` | A list or structure where a plain value belongs, or the reverse. |
| `duplicate` | The file sets the field more than once. With two looks, this marks every look field that either one sets. |
| `reference` | The value is only a pointer (`rdf:nodeID`) to a description elsewhere in the file. |
| `bad_points`, `too_many_points` | Unusable curve points. The XMP limit is 256. |
| `bad_bounds` | An NP3 curve whose upper input or output bound is not above the lower one. |
| `wrong_size`, `unexpected_unit`, `unknown_curve` | An NP3 record that does not have the documented layout. |

Other keys:

- `raw` is the value as written: text for XMP, the XML for XMP lists and structures, hex for NP3. Text fields omit it because `value` already is the text. Readable curves omit it too.
- `value` keeps every digit of the file, but `range` is checked in double precision. A decimal that exceeds a limit by less than that, such as `5.0000000000000001`, is `set`.
- `cutFrom` appears when something was shortened and gives the original size in bytes. On `Tables` it is the original number of tables.
- `notUnderstood` holds at most 256 entries. `notUnderstoodCount` is always the full number.
- `unset` marks an unknown two-byte NP3 record whose value byte is `ff`, Nikon's "not set". Every NP3 file has several.
- `terminated` is false when an NP3 file ends without its closing zero tag. Some older files do. It can also mean that the file was cut between two records.

Consumers should ignore keys and fields they do not know. Adding a field, group or reason keeps `schema` at 1. Renaming or removing one, or changing a meaning, raises it.

## XMP fields

Fields use the Camera Raw property name. [xmp_fields.txt](../internal/presetinspect/xmp_fields.txt) lists every one with its group, type and limits. Groups to know:

- `exposure`, `whiteBalance` and `crop` can be offered separately. `Temperature` and `Tint` are absolute; `IncrementalTemperature` and `IncrementalTint` are the relative ones for non-RAW files. `HasCrop` says whether the crop is on.
- `local` covers masks and other local edits. `value` is the number of corrections.
- `look` covers embedded looks and tables. `Look` counts the look's properties, `Look.Name` and similar describe it, and `Look.Parameters` counts the settings inside it. Those inner settings are not listed as the preset's own. `Tables` and `Look.Tables` list the IDs of embedded table data, which is not decoded.
- `legacy` covers controls from older process versions.

Attributes, elements, `rdf:Description`, `rdf:parseType="Resource"`, `rdf:value` and the Seq, Bag and Alt containers are all read, across every `rdf:Description` in the file. Namespaces are matched by URI. Properties from other namespaces are ignored. A language alternative reports its `x-default` entry, else its first.

References are not followed. A description with an `rdf:nodeID`, or one whose `rdf:about` or `rdf:ID` a property refers to, belongs to that property and not to the preset. Its settings never count as the preset's own; it is listed in `notUnderstood` as `rdf:Description`.

The file must be UTF-8. Document types are refused. `x:xmpmeta` may be missing, but `rdf:RDF` is required. A file without Camera Raw properties is valid and reports everything as absent.

## NP3 fields

[np3_fields.txt](../internal/presetinspect/np3_fields.txt) maps each field to its record and byte. Values use the units in the [format specification](np3-format-specification.md). Fields are found by record tag, so unknown records never shift them. Unknown records are listed by tag, with their payload. Data after the closing tag is listed as `trailing`.

Some things the NP3 parser produces are left out. No record holds the values it estimates from surrounding bytes, or its old `hue` and `brightness`. Records `0x800` and `0x1400`, which it reads as grain, affect Quick Sharp in NX Studio, so they are listed in `notUnderstood`. Very old Recipe exports without tagged records return an error, since nothing in them says which fields were set.

## Limits

| | NP3 | XMP |
|---|---|---|
| File size | 300 bytes to 1 MiB | 16 MiB |
| Structure | 4,096 records | 100,000 elements, 64 levels, 4,096 attributes per element, 64 namespaces in scope, 256 bytes per namespace URI |

`raw` is cut at 256 bytes, text values at 1,024, names at 128 and table IDs at 64 entries. Over a structural limit, or for damaged XML and cut-off records, the call returns an error.

## Changing it

Edit the field tables in both `internal/presetinspect` and `crates/recipe-core/src/inspect`; a test keeps the copies equal. Then run:

```sh
go test ./internal/presetinspect -update
cargo test --manifest-path crates/Cargo.toml -p recipe-core --test inspect
node crates/parity/wasm.mjs
```

The first command rewrites the expected output, which the Rust test reads. It includes a digest over about a thousand damaged copies of each synthetic file.
