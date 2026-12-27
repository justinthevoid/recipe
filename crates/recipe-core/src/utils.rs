fn reserved(s: &str) -> bool {
    let stem = s
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_uppercase();
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || matches!(
        stem.as_bytes(),
        [b'C', b'O', b'M', b'1'..=b'9'] | [b'L', b'P', b'T', b'1'..=b'9']
    )
}
pub fn sanitize_preset_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '-') {
            out.push(c)
        } else if !out.ends_with('_') {
            out.push('_')
        }
    }
    let s = out.trim_matches('_').trim_end_matches('.');
    if s.is_empty() || reserved(name) || reserved(s) {
        "unnamed".into()
    } else {
        s.into()
    }
}

/// Return the platform-specific install target without creating directories.
pub fn lightroom_profiles_dir(name: &str) -> Result<std::path::PathBuf, String> {
    let root = match std::env::consts::OS {
        "windows" => std::env::var_os("APPDATA")
            .filter(|p| !p.is_empty())
            .map(std::path::PathBuf::from),
        "macos" => std::env::home_dir().map(|home| home.join("Library/Application Support")),
        _ => return Err("unsupported Lightroom install platform".into()),
    }
    .ok_or("missing application data directory")?;
    Ok(root
        .join("Adobe/CameraRaw/CameraProfiles/Recipe")
        .join(sanitize_preset_name(name)))
}

/// Format and private-use characters, which Go's strconv.IsPrint refuses too.
const UNPRINTABLE: [std::ops::RangeInclusive<char>; 22] = [
    '\u{ad}'..='\u{ad}',
    '\u{600}'..='\u{605}',
    '\u{61c}'..='\u{61c}',
    '\u{6dd}'..='\u{6dd}',
    '\u{70f}'..='\u{70f}',
    '\u{890}'..='\u{891}',
    '\u{8e2}'..='\u{8e2}',
    '\u{180e}'..='\u{180e}',
    '\u{200b}'..='\u{200f}',
    '\u{202a}'..='\u{202e}',
    '\u{2060}'..='\u{206f}',
    '\u{e000}'..='\u{f8ff}',
    '\u{feff}'..='\u{feff}',
    '\u{fff9}'..='\u{fffb}',
    '\u{110bd}'..='\u{110bd}',
    '\u{110cd}'..='\u{110cd}',
    '\u{13430}'..='\u{1343f}',
    '\u{1bca0}'..='\u{1bca3}',
    '\u{1d173}'..='\u{1d17a}',
    '\u{e0001}'..='\u{e0001}',
    '\u{e0020}'..='\u{e007f}',
    '\u{f0000}'..='\u{10ffff}',
];

/// Quote text like Go's `%q`. Rust's `{:?}` also escapes combining marks, and
/// writes other escapes differently. Only unassigned characters are not escaped.
pub(crate) fn go_quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        let escaped = c.is_control()
            || c.is_whitespace() && c != ' '
            || UNPRINTABLE.iter().any(|range| range.contains(&c));
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\x07' => out.push_str("\\a"),
            '\x08' => out.push_str("\\b"),
            '\x0b' => out.push_str("\\v"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ if !escaped => out.push(c),
            '\0'..='\x7f' => out.push_str(&format!("\\x{:02x}", c as u32)),
            '\u{80}'..='\u{ffff}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            _ => out.push_str(&format!("\\U{:08x}", c as u32)),
        }
    }
    out.push('"');
    out
}
