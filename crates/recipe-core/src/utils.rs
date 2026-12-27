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
