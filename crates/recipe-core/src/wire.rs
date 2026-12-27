//! encoding/json compatibility for the CLI and JavaScript boundaries.
use serde::Serialize;

/// Go writes an exponent only below 1e-6 and from 1e21, always with a sign.
fn go_exponent(out: &mut String) {
    let start = out
        .rfind(|c: char| !c.is_ascii_digit() && !matches!(c, '-' | '+' | '.' | 'e'))
        .map_or(0, |i| i + 1);
    let number = &out[start..];
    if !number.contains('e') {
        return;
    }
    // The last letter of true and false is no number.
    let Ok(v) = number.parse::<f64>() else { return };
    let text = if (1e-6..1e21).contains(&v.abs()) {
        v.to_string()
    } else {
        let text = format!("{v:e}");
        if text.contains("e-") {
            text
        } else {
            text.replace('e', "e+")
        }
    };
    out.replace_range(start.., &text)
}

/// Keep struct order, escape HTML and write floats as Go does.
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
        if !quoted && matches!(c, ',' | '\n' | '}' | ']') {
            if out.ends_with(".0") {
                out.truncate(out.len() - 2)
            }
            go_exponent(&mut out)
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

#[cfg(test)]
mod tests {
    #[test]
    fn floats_match_go() {
        for (v, want) in [
            (0., "0"),
            (-2., "-2"),
            (0.35, "0.35"),
            (1e-6, "0.000001"),
            (-0.0000099, "-0.0000099"),
            (9.9e-7, "9.9e-7"),
            (1.5e-10, "1.5e-10"),
            (1e16, "10000000000000000"),
            (1.5e20, "150000000000000000000"),
            (1e21, "1e+21"),
            (-2.5e300, "-2.5e+300"),
        ] {
            assert_eq!(super::json(&[v], false).unwrap(), format!("[{want}]"));
        }
        let value = serde_json::json!({"a": [true, false, null, 1e16], "b": "1e16", "c": 1e-7});
        assert_eq!(
            super::json(&value, false).unwrap(),
            r#"{"a":[true,false,null,10000000000000000],"b":"1e16","c":1e-7}"#
        );
    }
}
