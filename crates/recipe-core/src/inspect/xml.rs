//! A small XML reader. Go's encoding/xml and the Rust XML crates disagree about
//! undeclared prefixes, duplicate attributes, whitespace and entities, so
//! neither can be the reference for byte-identical output on damaged files.
//! Document types are refused, which also rules out entity expansion.
use std::{collections::HashSet, rc::Rc};

const MAX_XMP_BYTES: usize = 16 << 20;
const MAX_DEPTH: usize = 256;
const MAX_ELEMENTS: usize = 100_000;
const MAX_ATTRIBUTES: usize = 4096; // per element
const MAX_NAMESPACES: usize = 64; // in scope at once
const BUILT_IN: usize = 2; // namespaces every file starts with
const MAX_NAMESPACE_BYTES: usize = 256;
const NS_XML: &str = "http://www.w3.org/XML/1998/namespace";
const NS_XMLNS: &str = "http://www.w3.org/2000/xmlns/";

pub fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}
pub fn is_blank(s: &str) -> bool {
    s.chars().all(is_space)
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Name<'a> {
    /// Shared by every name that uses the declaration.
    space: Rc<str>,
    pub local: &'a str,
}
impl Name<'_> {
    pub fn is(&self, space: &str, local: &str) -> bool {
        self.in_space(space) && self.local == local
    }
    pub fn in_space(&self, space: &str) -> bool {
        *self.space == *space
    }
    pub fn is_xml(&self) -> bool {
        self.in_space(NS_XML)
    }
    pub fn is_xml_lang(&self) -> bool {
        self.is(NS_XML, "lang")
    }
}

pub struct Element<'a> {
    pub name: Name<'a>,
    pub attrs: Vec<(Name<'a>, String)>,
    pub children: Vec<Element<'a>>,
    /// Direct character data, joined.
    pub text: String,
    /// The element exactly as written.
    pub source: &'a str,
}

struct Open<'a> {
    node: Element<'a>,
    /// Name as written, to match the end tag.
    raw: &'a str,
    start: usize,
    /// Bindings in scope outside this element.
    scope: usize,
}

struct Reader<'a> {
    src: &'a str,
    pos: usize,
    elements: usize,
    /// Prefix and URI. The first two are built in.
    scope: Vec<(&'a str, Rc<str>)>,
    stack: Vec<Open<'a>>,
    root: Option<Element<'a>>,
}

pub fn parse(data: &[u8]) -> Result<Element<'_>, String> {
    if data.len() > MAX_XMP_BYTES {
        return Err(super::TOO_LARGE.into());
    }
    let src = std::str::from_utf8(data).map_err(|_| "file is not valid UTF-8")?;
    let mut reader = Reader {
        src,
        pos: 0,
        elements: 0,
        scope: vec![("", "".into()), ("xml", NS_XML.into())],
        stack: vec![],
        root: None,
    };
    let illegal = |c: char| (c < ' ' && !is_space(c)) || matches!(c, '\u{FFFE}' | '\u{FFFF}');
    if let Some(at) = src.find(illegal) {
        reader.pos = at;
        return Err(reader.fail("illegal character"));
    }
    if src.starts_with('\u{FEFF}') {
        reader.pos = '\u{FEFF}'.len_utf8();
    }
    reader.document()
}

impl<'a> Reader<'a> {
    fn fail(&self, message: &str) -> String {
        format!("invalid XML at byte {}: {message}", self.pos)
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn document(mut self) -> Result<Element<'a>, String> {
        while self.pos < self.src.len() {
            let rest = self.rest();
            if rest.starts_with("<?") {
                let body = self.until("<?", "?>", "unterminated processing instruction")?;
                check_encoding(body)?;
            } else if rest.starts_with("<!--") {
                self.until("<!--", "-->", "unterminated comment")?;
            } else if rest.starts_with("<![CDATA[") {
                if self.stack.is_empty() {
                    return Err(self.fail("text outside the root element"));
                }
                let body = self.until("<![CDATA[", "]]>", "unterminated CDATA section")?;
                self.add_text(&newlines(body));
            } else if rest.starts_with("<!") {
                return Err(self.fail("document type declarations are not supported"));
            } else if rest.starts_with("</") {
                let Some(raw) = self.stack.last().map(|top| top.raw) else {
                    return Err(self.fail("unexpected end tag"));
                };
                self.pos += 2;
                if self.name()? != raw {
                    return Err(self.fail("mismatched end tag"));
                }
                self.space();
                if !self.take(">") {
                    return Err(self.fail("malformed end tag"));
                }
                self.close_top();
            } else if rest.starts_with('<') {
                if self.stack.is_empty() && self.root.is_some() {
                    return Err(self.fail("more than one root element"));
                }
                if self.stack.len() >= MAX_DEPTH {
                    return Err(self.fail("elements are nested too deeply"));
                }
                let (open, empty) = self.start_tag()?;
                self.stack.push(open);
                if empty {
                    self.close_top();
                }
            } else {
                let end = rest.find('<').unwrap_or(rest.len());
                if self.stack.is_empty() {
                    if !is_blank(&rest[..end]) {
                        return Err(self.fail("text outside the root element"));
                    }
                } else {
                    if rest[..end].contains("]]>") {
                        return Err(self.fail("illegal ]]>"));
                    }
                    let text = self.decode(&newlines(&rest[..end]))?;
                    self.add_text(&text);
                }
                self.pos += end;
            }
        }
        if !self.stack.is_empty() {
            return Err(self.fail("unexpected end of file"));
        }
        match self.root.take() {
            Some(root) => Ok(root),
            None => Err(self.fail("no root element")),
        }
    }

    fn add_text(&mut self, text: &str) {
        if let Some(top) = self.stack.last_mut() {
            top.node.text.push_str(text);
        }
    }

    /// Finish the innermost element at the current position.
    fn close_top(&mut self) {
        let Some(mut top) = self.stack.pop() else {
            return;
        };
        top.node.source = &self.src[top.start..self.pos];
        self.scope.truncate(top.scope);
        match self.stack.last_mut() {
            Some(parent) => parent.node.children.push(top.node),
            None => self.root = Some(top.node),
        }
    }

    fn until(&mut self, open: &str, end: &str, message: &str) -> Result<&'a str, String> {
        let body = &self.rest()[open.len()..];
        let at = body.find(end).ok_or_else(|| self.fail(message))?;
        self.pos += open.len() + at + end.len();
        Ok(&body[..at])
    }

    fn space(&mut self) -> bool {
        let rest = self.rest();
        let skipped = rest.len() - rest.trim_start_matches(is_space).len();
        self.pos += skipped;
        skipped > 0
    }

    fn take(&mut self, s: &str) -> bool {
        let found = self.rest().starts_with(s);
        if found {
            self.pos += s.len();
        }
        found
    }

    /// Read a tag or attribute name. All non-ASCII characters are accepted.
    fn name(&mut self) -> Result<&'a str, String> {
        let rest = self.rest();
        let letter = |c: char| c.is_ascii_alphabetic() || c == '_' || !c.is_ascii();
        let part = |c: char| letter(c) || c.is_ascii_digit() || matches!(c, '-' | '.' | ':');
        let end = rest.find(|c| !part(c)).unwrap_or(rest.len());
        let name = &rest[..end];
        if !name.starts_with(letter) || name.matches(':').count() > 1 || name.ends_with(':') {
            return Err(self.fail("invalid name"));
        }
        self.pos += end;
        Ok(name)
    }

    fn start_tag(&mut self) -> Result<(Open<'a>, bool), String> {
        let (start, scope) = (self.pos, self.scope.len());
        self.elements += 1;
        if self.elements > MAX_ELEMENTS {
            return Err(self.fail("too many elements"));
        }
        self.pos += 1;
        let raw = self.name()?;
        let mut raw_attrs = vec![];
        let empty = loop {
            let spaced = self.space();
            if self.take(">") {
                break false;
            }
            if self.take("/>") {
                break true;
            }
            if self.pos == self.src.len() {
                return Err(self.fail("unexpected end of file"));
            }
            if !spaced {
                return Err(self.fail("malformed start tag"));
            }
            let name = self.name()?;
            self.space();
            if !self.take("=") {
                return Err(self.fail("attribute has no value"));
            }
            self.space();
            let value = self.attr_value()?;
            let declared = match name.strip_prefix("xmlns") {
                Some("") => Some(""),
                Some(rest) => rest.strip_prefix(':'),
                None => None,
            };
            if let Some(prefix) = declared {
                if value.len() > MAX_NAMESPACE_BYTES {
                    return Err(self.fail("namespace is too long"));
                }
                if !valid_binding(prefix, &value) {
                    return Err(self.fail("invalid namespace declaration"));
                }
                if self.scope.len() >= MAX_NAMESPACES + BUILT_IN {
                    return Err(self.fail("too many namespace declarations"));
                }
                if self.scope[scope..].iter().any(|(p, _)| *p == prefix) {
                    return Err(self.fail("duplicate attribute"));
                }
                self.scope.push((prefix, value.into()));
                continue;
            }
            if raw_attrs.len() >= MAX_ATTRIBUTES {
                return Err(self.fail("too many attributes"));
            }
            raw_attrs.push((name, value));
        };
        let name = self.resolve(raw, true)?;
        let mut seen = HashSet::with_capacity(raw_attrs.len());
        let mut attrs = Vec::with_capacity(raw_attrs.len());
        for (raw, value) in raw_attrs {
            let name = self.resolve(raw, false)?;
            if !seen.insert(name.clone()) {
                return Err(self.fail("duplicate attribute"));
            }
            attrs.push((name, value));
        }
        let node = Element {
            name,
            attrs,
            children: vec![],
            text: String::new(),
            source: "",
        };
        Ok((
            Open {
                node,
                raw,
                start,
                scope,
            },
            empty,
        ))
    }

    /// Replace a prefix by its namespace URI.
    fn resolve(&self, raw: &'a str, is_element: bool) -> Result<Name<'a>, String> {
        let (prefix, local) = match raw.split_once(':') {
            Some(parts) => parts,
            None => ("", raw),
        };
        // A plain attribute has no namespace, like the first built-in entry.
        let found = if prefix.is_empty() && !is_element {
            self.scope.first()
        } else {
            self.scope.iter().rev().find(|(p, _)| *p == prefix)
        };
        let Some((_, uri)) = found else {
            return Err(self.fail("undeclared namespace prefix"));
        };
        Ok(Name {
            space: Rc::clone(uri),
            local,
        })
    }

    fn attr_value(&mut self) -> Result<String, String> {
        let rest = self.rest();
        let Some(quote) = rest.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            return Err(self.fail("attribute value is not quoted"));
        };
        let Some(end) = rest[1..].find(quote) else {
            return Err(self.fail("unterminated attribute value"));
        };
        let raw = &rest[1..1 + end];
        if raw.contains('<') {
            return Err(self.fail("attribute value contains <"));
        }
        // Literal breaks become spaces. Escaped ones survive.
        let value = self.decode(&newlines(raw).replace(['\t', '\n'], " "))?;
        self.pos += end + 2;
        Ok(value)
    }

    /// Replace the five predefined entities and character references.
    fn decode(&self, s: &str) -> Result<String, String> {
        let mut parts = s.split('&');
        let mut out = String::from(parts.next().unwrap_or_default());
        for part in parts {
            // A later "&" would end up inside the name, which is invalid too.
            let c = part
                .split_once(';')
                .and_then(|(name, text)| Some((entity(name)?, text)));
            let Some((c, text)) = c else {
                return Err(self.fail("invalid entity"));
            };
            out.push(c);
            out.push_str(text);
        }
        Ok(out)
    }
}

/// Apply the XML rules for the reserved prefixes and their URIs.
fn valid_binding(prefix: &str, uri: &str) -> bool {
    if prefix == "xml" {
        return uri == NS_XML;
    }
    prefix != "xmlns" && uri != NS_XML && uri != NS_XMLNS && (prefix.is_empty() || !uri.is_empty())
}

/// Accept an XML declaration only for UTF-8.
fn check_encoding(body: &str) -> Result<(), String> {
    let (target, rest) = body.split_once(is_space).unwrap_or((body, ""));
    let Some((_, value)) = rest.split_once("encoding").filter(|_| target == "xml") else {
        return Ok(());
    };
    let value = value.trim_matches(|c| is_space(c) || c == '=');
    let value = match value.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        Some(quote) => value[1..].split(quote).next().unwrap_or_default(),
        None => value,
    };
    if value.eq_ignore_ascii_case("utf-8") {
        Ok(())
    } else {
        Err("only UTF-8 files are supported".into())
    }
}

fn newlines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        _ => {
            let digits = name.strip_prefix('#')?;
            let (digits, base) = match digits.strip_prefix('x') {
                Some(hex) => (hex, 16),
                None => (digits, 10),
            };
            // from_str_radix would accept a sign.
            if digits.is_empty() || !digits.chars().all(|c| c.is_digit(base)) {
                return None;
            }
            let c = char::from_u32(u32::from_str_radix(digits, base).ok()?)?;
            if (c < ' ' && !is_space(c)) || matches!(c, '\u{FFFE}' | '\u{FFFF}') {
                return None;
            }
            c
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // A copy per name let a small file use a thousand times its size.
    #[test]
    fn names_share_their_namespace() {
        let root = parse(br#"<a xmlns:p="uri"><p:b p:c="1"/><p:d/></a>"#).unwrap();
        let first = &root.children[0];
        for name in [&first.attrs[0].0, &root.children[1].name] {
            assert!(Rc::ptr_eq(&first.name.space, &name.space));
        }
    }
}
