use super::xml::{self, Element, Name, is_blank, is_space};
use super::{
    Field, MAX_CURVE_POINTS, MAX_NAME_BYTES, MAX_RAW_BYTES, MAX_TABLE_IDS, Report, Unknown, cut,
    field_lines, limits, number, quote, within,
};
use std::collections::HashMap;

const NS_META: &str = "adobe:ns:meta/";
const NS_RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const NS_CAMERA_RAW: &str = "http://ns.adobe.com/camera-raw-settings/1.0/";
const TABLE_PREFIX: &str = "Table_";

struct Known {
    group: &'static str,
    id: &'static str,
    kind: &'static str,
    range: Option<(&'static str, &'static str)>,
}

fn known_fields() -> Vec<Known> {
    field_lines(include_str!("xmp_fields.txt"))
        .map(|w| Known {
            group: w[0],
            id: w[1],
            kind: w[2],
            range: limits(&w, 3),
        })
        .collect()
}

enum Shape<'a> {
    Simple(String),
    List(Vec<Value<'a>>),
    Structure(Vec<Property<'a>>),
    Unsupported,
}

/// An XMP property value, whichever RDF spelling the file used.
struct Value<'a> {
    shape: Shape<'a>,
    source: &'a str,
    /// Set on language alternatives.
    lang: String,
}

struct Property<'a> {
    name: Name<'a>,
    value: Value<'a>,
}

impl<'a> Value<'a> {
    fn simple(text: String, lang: String) -> Self {
        Self {
            shape: Shape::Simple(text),
            source: "",
            lang,
        }
    }
    /// The text, or the XML of anything else.
    fn raw(&self) -> &str {
        match &self.shape {
            Shape::Simple(text) => text,
            _ => self.source,
        }
    }
    fn text(&self) -> Option<&str> {
        match &self.shape {
            Shape::Simple(text) => Some(text),
            _ => None,
        }
    }
    /// An empty element stands for an empty list or structure.
    fn is_blank(&self) -> bool {
        self.text().is_some_and(is_blank)
    }
    /// A structure, or the plain value that an rdf:value property qualifies.
    fn from_properties(mut props: Vec<Property<'a>>, source: &'a str, lang: String) -> Self {
        if let Some(at) = props.iter().position(|p| p.name.is(NS_RDF, "value")) {
            let value = props.swap_remove(at).value;
            return Self { lang, ..value };
        }
        Self {
            shape: Shape::Structure(props),
            source,
            lang,
        }
    }
}

pub fn inspect(data: &[u8]) -> Result<String, String> {
    let root = xml::parse(data)?;
    let mut rdf = &root;
    if root.name.is(NS_META, "xmpmeta") {
        rdf = root
            .children
            .iter()
            .find(|c| c.name.is(NS_RDF, "RDF"))
            .unwrap_or(rdf);
    }
    if !rdf.name.is(NS_RDF, "RDF") {
        return Err("no rdf:RDF element".into());
    }
    let known = known_fields();
    let mut report = Report::default();
    let mut found = HashMap::new();
    let mut collector = Collector::new("", "crs:");
    for child in &rdf.children {
        if child.name.is(NS_RDF, "Description") {
            collector.collect(properties(child), &known, &mut found, &mut report);
        }
    }
    for f in &known {
        match found.get(f.id) {
            Some(field) => report.add(f.group, f.id, field),
            None => report.add_absent(f.id),
        }
    }
    Ok(report.json("xmp", ""))
}

/// List a node's attribute and element properties in file order.
fn properties<'a>(node: &Element<'a>) -> Vec<Property<'a>> {
    let attrs = node
        .attrs
        .iter()
        .filter(|(name, _)| is_property(name))
        .map(|(name, value)| Property {
            name: name.clone(),
            value: Value::simple(value.clone(), String::new()),
        });
    let children = node.children.iter().map(|child| Property {
        name: child.name.clone(),
        value: read_value(child),
    });
    attrs.chain(children).collect()
}

fn is_property(name: &Name<'_>) -> bool {
    !name.in_space("") && !name.is_xml() && (!name.in_space(NS_RDF) || name.local == "value")
}

/// Read a property element in any of the forms XMP allows.
fn read_value<'a>(node: &Element<'a>) -> Value<'a> {
    let attr = |matches: &dyn Fn(&Name<'a>) -> bool| {
        node.attrs
            .iter()
            .find(|(name, _)| matches(name))
            .map(|(_, value)| value.clone())
    };
    let lang = attr(&|n| n.is_xml_lang()).unwrap_or_default();
    let parse_type = attr(&|n| n.is(NS_RDF, "parseType")).unwrap_or_default();
    let resource = attr(&|n| n.is(NS_RDF, "resource"));
    let has_text = !is_blank(&node.text);
    let inline = node.attrs.iter().any(|(name, _)| is_property(name));
    let has_children = !node.children.is_empty();
    let with = |shape, lang| Value {
        shape,
        source: node.source,
        lang,
    };

    if !matches!(parse_type.as_str(), "" | "Resource") || has_text && (inline || has_children) {
        return with(Shape::Unsupported, lang);
    }
    if parse_type == "Resource" || inline && !has_children {
        if has_text {
            return with(Shape::Unsupported, lang);
        }
        return Value::from_properties(properties(node), node.source, lang);
    }
    if inline {
        return with(Shape::Unsupported, lang);
    }
    let inner = match node.children.as_slice() {
        [] => {
            let text = resource.filter(|_| !has_text);
            return Value::simple(text.unwrap_or_else(|| node.text.clone()), lang);
        }
        [inner] if inner.name.in_space(NS_RDF) && is_blank(&inner.text) => inner,
        _ => return with(Shape::Unsupported, lang),
    };
    match inner.name.local {
        "Description" => Value::from_properties(properties(inner), node.source, lang),
        "Seq" | "Bag" | "Alt" if inner.children.iter().all(|i| i.name.is(NS_RDF, "li")) => with(
            Shape::List(inner.children.iter().map(read_value).collect()),
            lang,
        ),
        _ => with(Shape::Unsupported, lang),
    }
}

/// Sorts Camera Raw properties into known fields and unknown ones. The look's
/// own properties use the same code with a `Look.` prefix.
struct Collector {
    prefix: &'static str,
    path: &'static str,
    tables: Vec<String>,
    table_count: usize,
}

type Found = HashMap<&'static str, Field>;

impl Collector {
    fn new(prefix: &'static str, path: &'static str) -> Self {
        Self {
            prefix,
            path,
            tables: vec![],
            table_count: 0,
        }
    }

    fn collect(
        &mut self,
        props: Vec<Property<'_>>,
        known: &[Known],
        found: &mut Found,
        report: &mut Report,
    ) {
        for p in props {
            if !p.name.in_space(NS_CAMERA_RAW) {
                continue;
            }
            if let Some(id) = table_id(&p) {
                self.add_table(id, found);
                continue;
            }
            // A dot is legal in an XML name, so a property cannot pass for a
            // look field by being called "Look.Name".
            let field = known.iter().find(|f| {
                f.kind != "tables"
                    && !p.name.local.contains('.')
                    && f.id.strip_prefix(self.prefix) == Some(p.name.local)
            });
            let Some(field) = field else {
                let (raw, full_size) = cut(p.value.raw(), MAX_RAW_BYTES);
                report.add_unknown(Unknown {
                    name: format!("{}{}", self.path, p.name.local),
                    raw: raw.into(),
                    unset: false,
                    full_size,
                });
                continue;
            };
            if let Some(first) = found.get_mut(field.id) {
                if first.reason != "duplicate" {
                    *first = Field::malformed("duplicate", p.value.raw());
                }
                continue;
            }
            found.insert(field.id, interpret(field, &p.value));
            let Shape::Structure(props) = p.value.shape else {
                continue;
            };
            match field.id {
                "Look" => {
                    Collector::new("Look.", "crs:Look/crs:").collect(props, known, found, report)
                }
                "Look.Parameters" => {
                    for inner in props.iter().filter(|p| p.name.in_space(NS_CAMERA_RAW)) {
                        if let Some(id) = table_id(inner) {
                            self.add_table(id, found);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn add_table(&mut self, id: &str, found: &mut Found) {
        let key = if self.prefix.is_empty() {
            "Tables"
        } else {
            "Look.Tables"
        };
        self.table_count += 1;
        if self.table_count > MAX_TABLE_IDS {
            if let Some(all) = found.get_mut(key) {
                all.full_size = self.table_count;
            }
            return;
        }
        self.tables.push(quote(cut(id, MAX_NAME_BYTES).0));
        found.insert(key, Field::array(&self.tables));
    }
}

fn table_id<'a>(p: &Property<'a>) -> Option<&'a str> {
    p.value.text()?;
    p.name.local.strip_prefix(TABLE_PREFIX)
}

fn interpret(f: &Known, v: &Value<'_>) -> Field {
    let malformed = |reason| Field::malformed(reason, v.raw());
    let count = |n: usize| Field::set(n.to_string()).with_raw(v.raw());
    match (f.kind, &v.shape) {
        ("curve", _) => return curve(v),
        ("list", Shape::List(items)) => return count(items.len()),
        ("struct", Shape::Structure(props)) => return count(props.len()),
        ("list" | "struct", _) if v.is_blank() => return count(0),
        ("text", Shape::List(items)) => {
            return match preferred(items) {
                None => Field::text(""),
                Some(item) => match item.text() {
                    Some(text) => Field::text(text),
                    None => malformed("wrong_shape"),
                },
            };
        }
        _ => {}
    }
    let Some(text) = v.text().filter(|_| !matches!(f.kind, "list" | "struct")) else {
        return malformed("wrong_shape");
    };
    match f.kind {
        "text" => return Field::text(text),
        "bool" => {
            return match text.trim_matches(is_space).to_ascii_lowercase().as_str() {
                word @ ("true" | "false") => Field::set(word).with_raw(text),
                _ => malformed("not_a_boolean"),
            };
        }
        _ => {}
    }
    match number(text) {
        None => malformed("not_a_number"),
        Some(n) if f.kind == "integer" && n.contains('.') => malformed("not_an_integer"),
        Some(n) => Field::ranged(n, f.range).with_raw(text),
    }
}

/// Pick the default language of a language alternative, else the first entry.
fn preferred<'v, 'a>(items: &'v [Value<'a>]) -> Option<&'v Value<'a>> {
    items
        .iter()
        .find(|item| item.lang == "x-default")
        .or(items.first())
}

/// Read "input, output" pairs. Points are reported as written, without sorting
/// or dropping any.
fn curve(v: &Value<'_>) -> Field {
    let malformed = |reason| Field::malformed(reason, v.raw());
    let items = match &v.shape {
        Shape::List(items) => items.as_slice(),
        _ if v.is_blank() => &[],
        _ => return malformed("wrong_shape"),
    };
    if items.len() > MAX_CURVE_POINTS {
        return malformed("too_many_points");
    }
    let whole = |s: &str| number(s).filter(|n| !n.contains('.'));
    let mut in_range = true;
    let mut points = Vec::with_capacity(items.len());
    for item in items {
        let pair = item
            .text()
            .and_then(|t| t.split_once(','))
            .and_then(|(x, y)| Some((whole(x)?, whole(y)?)));
        let Some((x, y)) = pair else {
            return malformed("bad_points");
        };
        in_range &= within(&x, "0", "255") && within(&y, "0", "255");
        points.push(format!("[{x},{y}]"));
    }
    let mut field = Field::array(&points);
    if !in_range {
        field.state = "out_of_range";
        field.range = Some(("0", "255"));
    }
    field
}
