//! encoding/json compatibility for the CLI and JavaScript boundaries.
use serde::Serialize;

/// Keep struct order, escape HTML and omit redundant decimal zeros on Go floats.
pub fn json<T: Serialize>(v: &T, pretty: bool) -> Result<String, String> {
    let raw = if pretty {
        serde_json::to_string_pretty(v)
    } else {
        serde_json::to_string(v)
    }
    .map_err(|e| e.to_string())?;
    let mut out = String::with_capacity(raw.len());
    let mut quoted = false;
    let mut escaped = false;
    for c in raw.chars() {
        if !quoted && matches!(c, ',' | '\n' | '}' | ']') && out.ends_with(".0") {
            out.truncate(out.len() - 2)
        }
        match c {
            '"' if !escaped => {
                quoted = !quoted;
                out.push(c)
            }
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            _ => out.push(c),
        }
        escaped = c == '\\' && !escaped;
    }
    Ok(out)
}
