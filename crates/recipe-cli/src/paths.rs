//! Go's path handling. Scripts read the paths that the CLI prints, and
//! patterns must select the same files on every system.
use std::path::{Component, Path, PathBuf, is_separator};

/// Go's filepath.Clean: resolve `.` and `..` by name and use the system separator.
pub fn clean(path: &Path) -> String {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Prefix(p) => out.push(p.as_os_str().to_string_lossy().replace('/', "\\")),
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir) => {}
                _ => out.push(".."),
            },
            _ => out.push(part),
        }
    }
    if out.as_os_str().is_empty() {
        return ".".into();
    }
    out.to_string_lossy().into_owned()
}

pub fn join(dir: &str, name: &str) -> String {
    clean(&Path::new(dir).join(name))
}

/// Replace the extension. The name `.xmp` is all extension, as in Go.
pub fn with_format(path: &str, format: &str) -> String {
    let base = match path.rfind('.') {
        Some(i) if !path[i..].contains(is_separator) => &path[..i],
        _ => path,
    };
    format!("{base}.{format}")
}

enum Token {
    Star,
    Any,
    Char(char),
    Set(bool, Vec<(char, char)>),
}

/// Parse one pattern, or return None when its syntax is wrong.
fn parse(pattern: &str) -> Option<Vec<Token>> {
    // Windows uses the backslash as a separator, so it can't escape there.
    let escaped = |c, chars: &mut std::str::Chars| match c {
        '\\' if !cfg!(windows) => chars.next(),
        c => Some(c),
    };
    let mut tokens = vec![];
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        tokens.push(match c {
            '*' => Token::Star,
            '?' => Token::Any,
            '[' => {
                let negated = chars.as_str().starts_with('^');
                if negated {
                    chars.next();
                }
                let mut ranges = vec![];
                loop {
                    let c = chars.next()?;
                    if c == ']' && !ranges.is_empty() {
                        break;
                    }
                    let mut bound = |c| match c {
                        '-' | ']' => None,
                        c => escaped(c, &mut chars),
                    };
                    let low = bound(c)?;
                    let high = if chars.as_str().starts_with('-') {
                        chars.next();
                        let c = chars.next()?;
                        if matches!(c, '-' | ']') {
                            return None;
                        }
                        escaped(c, &mut chars)?
                    } else {
                        low
                    };
                    ranges.push((low, high));
                }
                Token::Set(negated, ranges)
            }
            c => Token::Char(escaped(c, &mut chars)?),
        })
    }
    Some(tokens)
}

fn matches(tokens: &[Token], name: &str) -> bool {
    let name: Vec<char> = name.chars().collect();
    let (mut t, mut n) = (0, 0);
    let mut star = None;
    while n < name.len() {
        let one = match tokens.get(t) {
            Some(Token::Star) => {
                star = Some((t, n));
                t += 1;
                continue;
            }
            Some(Token::Any) => true,
            Some(Token::Char(c)) => *c == name[n],
            Some(Token::Set(negated, ranges)) => {
                ranges.iter().any(|&(a, b)| (a..=b).contains(&name[n])) != *negated
            }
            None => false,
        };
        if one {
            t += 1;
            n += 1;
        } else if let Some((at, from)) = star {
            // Let the last star take one more character.
            star = Some((at, from + 1));
            t = at + 1;
            n = from + 1;
        } else {
            return false;
        }
    }
    tokens[t..].iter().all(|t| matches!(t, Token::Star))
}

fn has_meta(path: &str) -> bool {
    path.contains(['*', '?', '[']) || (!cfg!(windows) && path.contains('\\'))
}

/// Go's filepath.Glob. Two stars match like one, names are case-sensitive on
/// every system, and unreadable folders are skipped. Err means a bad pattern.
pub fn glob(pattern: &str) -> Result<Vec<String>, ()> {
    if parse(pattern).is_none() {
        return Err(());
    }
    if !has_meta(pattern) {
        let found = std::fs::symlink_metadata(pattern).is_ok();
        return Ok(found.then(|| pattern.to_owned()).into_iter().collect());
    }
    // Take components off the end until the rest is a plain folder.
    let mut names = vec![];
    let mut rest = pattern;
    let mut found = loop {
        if parse(rest).is_none() {
            return Err(());
        }
        let volume = match Path::new(rest).components().next() {
            Some(Component::Prefix(p)) => p.as_os_str().len(),
            _ => 0,
        };
        let split = rest[volume..]
            .rfind(is_separator)
            .map_or(volume, |i| volume + i + 1);
        let (dir, name) = rest.split_at(split);
        names.push(name);
        // The current folder, a root, or the current folder of a drive.
        if dir.is_empty() {
            break vec![".".to_owned()];
        } else if dir.len() == volume + 1 {
            break vec![dir.to_owned()];
        } else if dir.len() == volume {
            break vec![format!("{dir}.")];
        }
        let dir = &dir[..dir.len() - 1];
        if !has_meta(&dir[volume..]) {
            break vec![dir.to_owned()];
        }
        rest = dir;
    };
    for name in names.into_iter().rev() {
        let tokens = parse(name);
        let mut next = vec![];
        for dir in found {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut entries: Vec<_> = entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            entries.sort();
            for entry in entries {
                if matches(tokens.as_ref().ok_or(())?, &entry) {
                    next.push(join(&dir, &entry));
                }
            }
        }
        found = next;
    }
    Ok(found)
}

#[test]
fn output_names() {
    for (input, format, want) in [
        ("portrait.xmp", "np3", "portrait.np3"),
        ("portrait.np3", "xmp", "portrait.xmp"),
        ("file.with.dots.xmp", "np3", "file.with.dots.np3"),
        (
            r"C:\Windows\path\file.xmp",
            "np3",
            r"C:\Windows\path\file.np3",
        ),
        ("a.b/file", "np3", "a.b/file.np3"),
        (".xmp", "np3", ".np3"),
        ("./café.XMP", "np3", "./café.np3"),
    ] {
        assert_eq!(with_format(input, format), want);
    }
}

#[test]
fn joined_paths_are_clean() {
    for (dir, want) in [
        ("./out/", "out/a"),
        ("out/../two", "two/a"),
        (".", "a"),
        ("../x", "../x/a"),
        ("/..", "/a"),
        ("x//./y", "x/y/a"),
    ] {
        assert_eq!(
            join(dir, "a"),
            want.replace('/', std::path::MAIN_SEPARATOR_STR)
        );
    }
    #[cfg(windows)]
    for (dir, want) in [
        ("C:", "C:a"),
        ("C:.", "C:a"),
        ("C:/x/..", r"C:\a"),
        ("//server/share/x", r"\\server\share\x\a"),
    ] {
        assert_eq!(join(dir, "a"), want);
    }
}

// Cases from Go's path/filepath match tests, for names without a separator.
#[test]
fn patterns_match_like_go() {
    for (pattern, name, want) in [
        ("abc", "abc", true),
        ("*c", "abc", true),
        ("a*", "a", true),
        ("a*b*c*d*e*", "axbxcxdxe", true),
        ("a*b?c*x", "abxbbxdbxebxczzx", true),
        ("a*b?c*x", "abxbbxdbxebxczzy", false),
        ("ab[b-d]", "abc", true),
        ("ab[^b-d]", "abc", false),
        ("ab[^e-g]", "abc", true),
        ("a?b", "a☺b", true),
        ("a[^a]b", "a☺b", true),
        ("a???b", "a☺b", false),
        ("[a-ζ]*", "α", true),
        ("*[a-ζ]", "A", false),
        ("*x", "xxx", true),
        ("*.xmp", "A.XMP", false),
        ("[!a]", "!", true),
        ("", "", true),
        ("", "a", false),
    ] {
        assert_eq!(
            matches(&parse(pattern).unwrap(), name),
            want,
            "{pattern} {name}"
        );
    }
    for bad in [
        "[]a]", "[-]", "[x-]", "[-x]", "[", "[^", "[^bc", "a[", "a[]", "[a-b-c]",
    ] {
        assert!(parse(bad).is_none(), "{bad}");
    }
    #[cfg(not(windows))]
    {
        assert!(matches(&parse(r"a\*b").unwrap(), "a*b"));
        assert!(parse(r"a\").is_none() && parse(r"[\").is_none());
    }
}
