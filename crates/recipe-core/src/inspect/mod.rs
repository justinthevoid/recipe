//! Reports what a preset file really sets.
//!
//! The parsers fill a [`crate::UniversalRecipe`], where a missing field and an
//! explicit zero look the same and unknown data is dropped. [`inspect`] keeps
//! those apart. It is read-only and shares no code with the conversion path.
//! `internal/presetinspect` is the Go reference and must return the same bytes
//! for every input. `docs/preset-inspection.md` describes the JSON.
mod np3;
mod xml;
mod xmp;

use std::fmt::Write;

const SCHEMA_VERSION: u32 = 1;
const MAX_RAW_BYTES: usize = 256;
const MAX_TEXT_BYTES: usize = 1024;
const MAX_NAME_BYTES: usize = 128;
const MAX_NUMBER_BYTES: usize = 32;
const MAX_LISTED: usize = 256;
const MAX_CURVE_POINTS: usize = 256;
const MAX_TABLE_IDS: usize = 64;
const TOO_LARGE: &str = "file is too large";

/// Report the contents of one preset as JSON. Format is `np3` or `xmp`.
///
/// An error means the file as a whole cannot be read. A bad value in a
/// readable file is reported on its own field.
pub fn inspect(data: &[u8], format: &str) -> Result<String, String> {
    match format {
        "np3" => np3::inspect(data),
        "xmp" => xmp::inspect(data),
        _ => {
            return Err(format!("unknown format: {format} (expected np3 or xmp)"));
        }
    }
    .map_err(|e| format!("inspect {format}: {e}"))
}

/// Split one of the embedded field tables into words.
fn field_lines(table: &'static str) -> impl Iterator<Item = Vec<&'static str>> {
    table
        .lines()
        .map(|line| line.split_ascii_whitespace().collect::<Vec<_>>())
        .filter(|words| !words.is_empty() && words[0] != "#")
}

/// Optional limits from the end of a table line.
fn limits(words: &[&'static str], at: usize) -> Option<(&'static str, &'static str)> {
    Some((words.get(at)?, words.get(at + 1)?))
}

/// One field's report. Value and limits are ready-made JSON.
#[derive(Default)]
struct Field {
    /// `set`, `out_of_range`, `inactive` or `malformed`.
    state: &'static str,
    /// Only when malformed.
    reason: &'static str,
    value: String,
    range: Option<(&'static str, &'static str)>,
    raw: Option<String>,
    /// Original size when value or raw was cut, else 0.
    full_size: usize,
}

impl Field {
    fn set(value: impl Into<String>) -> Self {
        Self {
            state: "set",
            value: value.into(),
            ..Default::default()
        }
    }
    fn array(values: &[String]) -> Self {
        Self::set(format!("[{}]", values.join(",")))
    }
    fn text(s: &str) -> Self {
        let (text, full_size) = cut(s, MAX_TEXT_BYTES);
        Self {
            full_size,
            ..Self::set(quote(text))
        }
    }
    /// Mark a number that lies outside its limits. The value is unchanged.
    fn ranged(value: String, range: Option<(&'static str, &'static str)>) -> Self {
        let mut field = Self::set(value);
        if let Some((min, max)) = range
            && !within(&field.value, min, max)
        {
            field.state = "out_of_range";
            field.range = range;
        }
        field
    }
    fn malformed(reason: &'static str, raw: &str) -> Self {
        Self {
            state: "malformed",
            reason,
            ..Default::default()
        }
        .with_raw(raw)
    }
    fn malformed_hex(reason: &'static str, data: &[u8]) -> Self {
        let (raw, full_size) = hex(data);
        Self {
            state: "malformed",
            reason,
            raw: Some(raw),
            full_size,
            ..Default::default()
        }
    }
    fn with_raw(mut self, raw: &str) -> Self {
        let (raw, full_size) = cut(raw, MAX_RAW_BYTES);
        self.raw = Some(raw.into());
        self.full_size = full_size;
        self
    }
}

fn hex_text(data: &[u8]) -> String {
    data.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

fn hex(data: &[u8]) -> (String, usize) {
    const LIMIT: usize = MAX_RAW_BYTES / 2;
    if data.len() > LIMIT {
        (hex_text(&data[..LIMIT]), data.len())
    } else {
        (hex_text(data), 0)
    }
}

fn within(value: &str, min: &str, max: &str) -> bool {
    let parse = |s: &str| s.parse::<f64>().unwrap_or_default();
    (parse(min)..=parse(max)).contains(&parse(value))
}

/// Shorten to at most `limit` bytes on a character boundary. The second result
/// is the original size, or 0 when nothing was removed.
fn cut(s: &str, limit: usize) -> (&str, usize) {
    if s.len() <= limit {
        return (s, 0);
    }
    let mut end = limit;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    (&s[..end], s.len())
}

/// Cut a property name or table ID and show that it was.
fn short_name(s: &str) -> String {
    match cut(s, MAX_NAME_BYTES) {
        (s, 0) => s.into(),
        (s, _) => format!("{s}..."),
    }
}

/// Rewrite a decimal such as `+0.50` or `5e-1` as the JSON number `0.5`. It
/// works on text, so no precision is lost and every platform agrees.
fn number(s: &str) -> Option<String> {
    let s = s.trim_matches(xml::is_space);
    if s.len() > MAX_NUMBER_BYTES {
        return None;
    }
    let negative = s.starts_with('-');
    let s = s.strip_prefix(['-', '+']).unwrap_or(s);
    let (s, exponent) = match s.split_once(['e', 'E']) {
        Some((s, exponent)) => (s, Some(exponent)),
        None => (s, None),
    };
    let (whole, fraction) = s.split_once('.').unwrap_or((s, ""));
    let mut digits = whole.bytes().chain(fraction.bytes()).peekable();
    if digits.peek().is_none() || !digits.all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (whole, fraction) = match exponent {
        Some(exponent) => shift(whole, fraction, exponent)?,
        None => (whole.into(), fraction.into()),
    };
    let whole = whole.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    let mut out = String::from(if whole.is_empty() { "0" } else { whole });
    if !fraction.is_empty() {
        out.push('.');
        out.push_str(fraction);
    }
    if negative && out != "0" {
        out.insert(0, '-');
    }
    Some(out)
}

/// Move the decimal point as an exponent says. The number must still fit the
/// size limit when written out.
fn shift(whole: &str, fraction: &str, exponent: &str) -> Option<(String, String)> {
    let left = exponent.starts_with('-');
    let places = exponent.strip_prefix(['-', '+']).unwrap_or(exponent);
    if places.is_empty() || !places.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if whole.bytes().chain(fraction.bytes()).all(|b| b == b'0') {
        return Some(Default::default());
    }
    let n = places.parse().ok().filter(|n| *n <= MAX_NUMBER_BYTES)?;
    let zeros = "0".repeat(n);
    let (whole, fraction) = if left {
        let mut whole = zeros + whole;
        let moved = whole.split_off(whole.len() - n);
        (whole, moved + fraction)
    } else {
        let mut moved = fraction.to_owned() + &zeros;
        let fraction = moved.split_off(n);
        (whole.to_owned() + &moved, fraction)
    };
    let size = whole.trim_start_matches('0').len() + fraction.trim_end_matches('0').len();
    (size <= MAX_NUMBER_BYTES).then_some((whole, fraction))
}

/// `number` for settings that hold whole numbers. As in the converter, they
/// take no exponent.
fn integer(s: &str) -> Option<String> {
    number(s).filter(|n| !n.contains('.') && !s.contains(['e', 'E']))
}

struct Unknown {
    name: String,
    raw: String,
    unset: bool,
    full_size: usize,
}

/// Collects fields in table order, then writes the JSON by hand. Both
/// languages would otherwise need matching encoder settings.
#[derive(Default)]
struct Report {
    fields: String,
    absent: String,
    unknown: Vec<Unknown>,
    unknown_count: usize,
}

impl Report {
    fn add_unknown(&mut self, mut item: Unknown) {
        self.unknown_count += 1;
        if self.unknown.len() < MAX_LISTED {
            item.name = short_name(&item.name);
            self.unknown.push(item);
        }
    }

    fn add_absent(&mut self, id: &str) {
        if !self.absent.is_empty() {
            self.absent.push(',');
        }
        self.absent.push_str(&quote(id));
    }

    fn add(&mut self, group: &str, id: &str, field: &Field) {
        let out = &mut self.fields;
        if !out.is_empty() {
            out.push(',');
        }
        let state = field.state;
        let _ = write!(
            out,
            r#"{}:{{"group":"{group}","state":"{state}""#,
            quote(id)
        );
        if !field.reason.is_empty() {
            let _ = write!(out, r#","reason":"{}""#, field.reason);
        }
        if !field.value.is_empty() {
            let _ = write!(out, r#","value":{}"#, field.value);
        }
        if let Some((min, max)) = field.range {
            let _ = write!(out, r#","range":[{min},{max}]"#);
        }
        if let Some(raw) = &field.raw {
            let _ = write!(out, r#","raw":{}"#, quote(raw));
        }
        write_size(out, field.full_size);
        out.push('}');
    }

    /// Write the report without its closing brace, so a format can add keys.
    fn json(&self, format: &str, extra: &str) -> String {
        format!(
            r#"{{"schema":{SCHEMA_VERSION},"format":"{format}"{extra},"fields":{{{}}},"absent":[{}]{}"#,
            self.fields,
            self.absent,
            self.unknown_json()
        )
    }

    fn unknown_json(&self) -> String {
        let mut out = String::from(r#","notUnderstood":["#);
        for (i, item) in self.unknown.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(
                out,
                r#"{{"name":{},"raw":{}"#,
                quote(&item.name),
                quote(&item.raw)
            );
            if item.unset {
                out.push_str(r#","unset":true"#);
            }
            write_size(&mut out, item.full_size);
            out.push('}');
        }
        let _ = write!(out, r#"],"notUnderstoodCount":{}"#, self.unknown_count);
        out
    }
}

fn write_size(out: &mut String, size: usize) {
    if size > 0 {
        let _ = write!(out, r#","cutFrom":{size}"#);
    }
}

/// Write a JSON string, escaping only what JSON requires.
fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\0'..='\x1f' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}
