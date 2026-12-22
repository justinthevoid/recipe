//! An NP3 file is "NCP", a zero byte and a run of records: a four-byte tag, a
//! four-byte length and the payload, all big-endian. A zero tag ends the run.
use super::{Field, Report, TOO_LARGE, Unknown, field_lines, hex, hex_text, limits, number};
use std::collections::{HashMap, HashSet, hash_map::Entry};
use std::fmt::Write;

const MIN_BYTES: usize = 300;
const MAX_BYTES: usize = 1 << 20;
const MAX_RECORDS: usize = 4096;
/// The format version, always the first record.
const FIRST_TAG: u32 = 0x100;
/// Value byte of a control the preset leaves alone.
const NOT_SET: u8 = 0xff;
/// Value byte of the tone sliders when a curve replaces them.
const CURVE_IN_USE: u8 = 0x01;

struct Known {
    group: &'static str,
    id: &'static str,
    tag: u32,
    size: usize,
    offset: usize,
    unit: usize,
    kind: &'static str,
    range: Option<(&'static str, &'static str)>,
}

fn known_fields() -> Vec<Known> {
    let int = |s: &str| s.parse().unwrap_or_default();
    field_lines(include_str!("np3_fields.txt"))
        .map(|w| Known {
            group: w[0],
            id: w[1],
            tag: hex_tag(w[2]),
            size: int(w[3]),
            offset: int(w[4]),
            unit: int(w[5]),
            kind: w[6],
            range: limits(&w, 7),
        })
        .collect()
}

/// The documented meaning of whole records that hold no setting, by tag and
/// payload.
fn known_records() -> HashMap<(u32, &'static str), &'static str> {
    field_lines(include_str!("np3_records.txt"))
        .map(|w| ((hex_tag(w[0]), w[1]), w[2]))
        .collect()
}

fn hex_tag(s: &str) -> u32 {
    u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap_or_default()
}

/// Read a big-endian word, or None past the end.
fn word(data: &[u8]) -> Option<u32> {
    data.first_chunk().map(|b| u32::from_be_bytes(*b))
}

pub fn inspect(data: &[u8]) -> Result<String, String> {
    if data.len() > MAX_BYTES {
        return Err(TOO_LARGE.into());
    }
    if data.len() < MIN_BYTES {
        return Err("file is too small".into());
    }
    if !data.starts_with(b"NCP") {
        return Err("not an NP3 file".into());
    }
    // Very old Recipe exports have no records. Their fields sit at fixed offsets
    // among zeros, so nothing in them says which ones were set.
    if word(&data[4..]) != Some(FIRST_TAG) {
        return Err("no tagged records".into());
    }
    let fields = known_fields();
    let known: HashSet<u32> = fields.iter().map(|f| f.tag).collect();

    let mut report = Report::default();
    let mut payloads: HashMap<u32, &[u8]> = HashMap::new();
    let mut duplicate = HashSet::new();
    let records_known = known_records();
    let mut not_settings = vec![];
    let mut listed = HashSet::new();
    let mut terminated = false;
    let mut records = 0;
    let mut rest = &data[4..];
    while !rest.is_empty() {
        let tag = match word(rest) {
            None | Some(0) => {
                terminated = rest.len() >= 4;
                // Older files pad the end with zeros.
                if rest.iter().any(|b| *b != 0) {
                    if !terminated {
                        return Err("truncated record".into());
                    }
                    let (raw, full_size) = hex(&rest[4..]);
                    report.add_unknown(Unknown {
                        name: "trailing".into(),
                        raw,
                        unset: false,
                        full_size,
                    });
                }
                break;
            }
            Some(tag) => tag,
        };
        let size = word(&rest[4..]).and_then(|n| usize::try_from(n).ok());
        let Some((payload, after)) = size.and_then(|n| rest[8..].split_at_checked(n)) else {
            return Err("truncated record".into());
        };
        records += 1;
        if records > MAX_RECORDS {
            return Err("too many records".into());
        }
        rest = after;
        if !known.contains(&tag) {
            let (raw, full_size) = hex(payload);
            if let Some(meaning) = records_known.get(&(tag, raw.as_str()))
                && listed.insert(tag)
            {
                not_settings.push(format!(
                    r#"{{"name":"0x{tag:08x}","raw":"{raw}","meaning":"{meaning}"}}"#
                ));
                continue;
            }
            report.add_unknown(Unknown {
                name: format!("0x{tag:08x}"),
                raw,
                unset: payload.len() == 2 && payload[0] == NOT_SET,
                full_size,
            });
        } else if let Entry::Vacant(slot) = payloads.entry(tag) {
            slot.insert(payload);
        } else {
            duplicate.insert(tag);
        }
    }
    for f in &fields {
        let Some(payload) = payloads.get(&f.tag) else {
            report.add_absent(f.id);
            continue;
        };
        let field = if duplicate.contains(&f.tag) {
            Field::malformed_hex("duplicate", payload)
        } else if f.size != 0 && payload.len() != f.size {
            Field::malformed_hex("wrong_size", payload)
        } else {
            f.read(payload)
        };
        report.add(f.group, f.id, &field);
    }
    let mut out = report.json("np3", &format!(r#","terminated":{terminated}"#));
    let _ = write!(out, r#","notSettings":[{}]}}"#, not_settings.join(","));
    Ok(out)
}

fn hundredths(n: i32) -> String {
    let sign = if n < 0 { "-" } else { "" };
    let n = n.abs();
    number(&format!("{sign}{}.{:02}", n / 100, n % 100)).unwrap_or_default()
}

impl Known {
    fn read(&self, p: &[u8]) -> Field {
        match self.kind {
            "text" => {
                let end = p.iter().position(|b| *b == 0).unwrap_or(p.len());
                return match std::str::from_utf8(&p[..end]) {
                    Ok(text) => Field::text(text),
                    Err(_) => Field::malformed_hex("not_text", p),
                };
            }
            "base" => {
                if p[0] != NOT_SET {
                    return Field::malformed_hex("unexpected_unit", p);
                }
                return Field::set(p[self.offset].to_string()).with_raw(&hex_text(p));
            }
            "points" | "bounds" | "gamma" | "samples" => {
                if !p.starts_with(b"I0") {
                    return Field::malformed_hex("unknown_curve", p);
                }
                return self.read_curve(p);
            }
            _ => {}
        }

        // Everything else is one value byte (two for a hue) with a unit byte.
        let divisor = if self.kind == "quarter" { 4 } else { 1 };
        let width = if self.kind == "hue" { 2 } else { 1 };
        let raw = &p[self.offset..self.offset + width];
        let shown = if self.size == 2 { p } else { raw };
        let mut field =
            if raw.iter().all(|b| *b == NOT_SET) || self.kind == "tone" && raw[0] == CURVE_IN_USE {
                Field {
                    state: "inactive",
                    ..Default::default()
                }
            } else if p[self.unit] != divisor {
                return Field::malformed_hex("unexpected_unit", &[raw, &[p[self.unit]]].concat());
            } else if self.kind == "hue" {
                let hue = u16::from_be_bytes([raw[0] & 0x0f, raw[1]]);
                Field::ranged(hue.to_string(), self.range)
            } else {
                let value = (i32::from(raw[0]) - 0x80) * 100 / i32::from(divisor);
                Field::ranged(hundredths(value), self.range)
            };
        field.raw = Some(hex_text(shown));
        field
    }

    fn read_curve(&self, p: &[u8]) -> Field {
        let at = self.offset;
        let values: Vec<String> = match self.kind {
            "bounds" => {
                let bounds = &p[at..at + 4];
                // The writer refuses such a curve too.
                if bounds[1] <= bounds[0] || bounds[3] <= bounds[2] {
                    return Field::malformed_hex("bad_bounds", bounds);
                }
                bounds.iter().map(u8::to_string).collect()
            }
            "gamma" => {
                let raw = &p[at..at + 2];
                if raw[1] > 99 {
                    return Field::malformed_hex("not_a_number", raw);
                }
                let value = hundredths(i32::from(raw[0]) * 100 + i32::from(raw[1]));
                let mut field = Field::ranged(value, self.range);
                field.raw = Some(hex_text(raw));
                return field;
            }
            "points" => {
                let count = usize::from(p[at]);
                let graph: Vec<_> = p[at + 1..64]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .take(count)
                    .collect();
                if !(2..=20).contains(&count) || graph.windows(2).any(|w| w[1][0] <= w[0][0]) {
                    return Field::malformed_hex("bad_points", &p[at..64]);
                }
                graph
                    .iter()
                    .map(|g| format!("[{},{}]", g[0], g[1]))
                    .collect()
            }
            // Presets in use exceed 32767, so no limit is assumed.
            _ => p[at..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_be_bytes(*b).to_string())
                .collect(),
        };
        Field::array(&values)
    }
}
