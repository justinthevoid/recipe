use super::xml::{self, Element, Name, is_blank, is_space};
use super::{
    Field, MAX_CURVE_POINTS, MAX_NAME_BYTES, MAX_RAW_BYTES, MAX_TABLE_IDS, Report, Unknown, cut,
    field_lines, limits, number, quote, within,
};
use std::collections::{HashMap, HashSet};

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
    /// Malformed for a reason other than its shape.
    Malformed(&'static str),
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
    fn properties(&self) -> &[Property<'a>] {
        match &self.shape {
            Shape::Structure(props) => props,
            _ => &[],
        }
    }
    /// An empty element stands for an empty list or structure.
    fn is_blank(&self) -> bool {
        self.text().is_some_and(is_blank)
    }
    /// A structure, or the plain value that an rdf:value property qualifies.
    fn from_properties(props: Vec<Property<'a>>, source: &'a str, lang: String) -> Self {
        let (mut values, others): (Vec<_>, Vec<_>) =
            props.into_iter().partition(|p| p.name.is(NS_RDF, "value"));
        let shape = match (values.pop(), values.is_empty()) {
            (None, _) => Shape::Structure(others),
            (Some(Property { mut value, .. }), true) => {
                if value.lang.is_empty() {
                    value.lang = lang;
                }
                return value;
            }
            (Some(_), false) => Shape::Malformed("duplicate"),
        };
        Self {
            shape,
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
    let described = references(rdf);
    let mut own = vec![];
    for child in &rdf.children {
        if !child.name.is(NS_RDF, "Description") {
            continue;
        }
        own.push((
            is_shared(child, &described),
            child.source,
            properties(child),
        ));
    }
    let mut collector = Collector::new("", "crs:", &known);
    for (shared, source, props) in &own {
        if !shared {
            collector.collect(props, &mut found, &mut report);
        } else if props.iter().any(|p| p.name.in_space(NS_CAMERA_RAW)) {
            let (raw, full_size) = cut(source, MAX_RAW_BYTES);
            report.add_unknown(Unknown {
                name: "rdf:Description".into(),
                raw: raw.into(),
                unset: false,
                full_size,
            });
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

/// List the resources that properties point at or describe.
fn references(rdf: &Element<'_>) -> HashSet<String> {
    fn walk(node: &Element<'_>, found: &mut HashSet<String>) {
        for (name, value) in &node.attrs {
            if name.is(NS_RDF, "resource") || name.is(NS_RDF, "about") {
                found.insert(value.clone());
            } else if name.is(NS_RDF, "ID") {
                found.insert(format!("#{value}"));
            }
        }
        for child in &node.children {
            walk(child, found);
        }
    }
    let mut found = HashSet::new();
    for child in rdf.children.iter().flat_map(|d| &d.children) {
        walk(child, &mut found);
    }
    found
}

/// Whether a top-level description holds the value of some property, not the
/// preset's own settings. An empty rdf:about is the file.
fn is_shared(node: &Element<'_>, described: &HashSet<String>) -> bool {
    node.attrs.iter().any(|(name, value)| {
        name.is(NS_RDF, "nodeID")
            || name.is(NS_RDF, "about") && !value.is_empty() && described.contains(value)
            || name.is(NS_RDF, "ID") && described.contains(&format!("#{value}"))
    })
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

    if attr(&|n| n.is(NS_RDF, "nodeID")).is_some() {
        return with(Shape::Malformed("reference"), lang);
    }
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
        "Description" => {
            let own = inner.attrs.iter().find(|(name, _)| name.is_xml_lang());
            let lang = own.map_or(lang, |(_, value)| value.clone());
            Value::from_properties(properties(inner), node.source, lang)
        }
        "Seq" | "Bag" | "Alt" if inner.children.iter().all(|i| i.name.is(NS_RDF, "li")) => with(
            Shape::List(inner.children.iter().map(read_value).collect()),
            lang,
        ),
        _ => with(Shape::Unsupported, lang),
    }
}

/// Sorts Camera Raw properties into known fields and unknown ones. The look's
/// own properties use the same code with a `Look.` prefix.
struct Collector<'p, 'a> {
    prefix: &'static str,
    path: &'static str,
    known: &'p [Known],
    tables: Vec<String>,
    table_count: usize,
    /// Contents of the first Look and Look.Parameters, in case of a second.
    look: &'p [Property<'a>],
    parameters: &'p [Property<'a>],
}

type Found = HashMap<&'static str, Field>;

impl<'p, 'a> Collector<'p, 'a> {
    fn new(prefix: &'static str, path: &'static str, known: &'p [Known]) -> Self {
        Self {
            prefix,
            path,
            known,
            tables: vec![],
            table_count: 0,
            look: &[],
            parameters: &[],
        }
    }

    /// Find a property in the table. A dot is legal in an XML name, so a
    /// property cannot pass for a look field by being called "Look.Name".
    fn lookup(&self, local: &str) -> Option<&'p Known> {
        self.known.iter().find(|f| {
            f.kind != "tables"
                && !local.contains('.')
                && f.id.strip_prefix(self.prefix) == Some(local)
        })
    }

    fn collect(&mut self, props: &'p [Property<'a>], found: &mut Found, report: &mut Report) {
        for p in props {
            if !p.name.in_space(NS_CAMERA_RAW) {
                continue;
            }
            if let Some(id) = table_id(p) {
                self.add_table(id, found);
                continue;
            }
            let Some(field) = self.lookup(p.name.local) else {
                let (raw, full_size) = cut(p.value.raw(), MAX_RAW_BYTES);
                report.add_unknown(Unknown {
                    name: format!("{}{}", self.path, p.name.local),
                    raw: raw.into(),
                    unset: false,
                    full_size,
                });
                continue;
            };
            let props = p.value.properties();
            let mut look = Collector::new("Look.", "crs:Look/crs:", self.known);
            if found.contains_key(field.id) {
                duplicate(field.id, p.value.raw(), found);
                match field.id {
                    "Look" => {
                        // Only for what it does not understand.
                        look.collect(props, &mut Found::new(), report);
                        look.conflict(props, found);
                        look.conflict(self.look, found);
                    }
                    "Look.Parameters" => {
                        self.conflicting_tables(props, found);
                        self.conflicting_tables(self.parameters, found);
                    }
                    _ => {}
                }
                continue;
            }
            found.insert(field.id, interpret(field, &p.value));
            match field.id {
                "Look" => {
                    self.look = props;
                    look.collect(props, found, report);
                }
                "Look.Parameters" => {
                    self.parameters = props;
                    for id in props.iter().filter_map(table_id) {
                        self.add_table(id, found);
                    }
                }
                _ => {}
            }
        }
    }

    /// Mark everything one of several looks sets, since nothing says which
    /// look applies.
    fn conflict(&self, props: &[Property<'_>], found: &mut Found) {
        self.conflicting_tables(props, found);
        for p in props.iter().filter(|p| p.name.in_space(NS_CAMERA_RAW)) {
            let Some(field) = self.lookup(p.name.local) else {
                continue;
            };
            duplicate(field.id, p.value.raw(), found);
            if field.id == "Look.Parameters" {
                self.conflicting_tables(p.value.properties(), found);
            }
        }
    }

    fn conflicting_tables(&self, props: &[Property<'_>], found: &mut Found) {
        for p in props.iter().filter(|p| table_id(p).is_some()) {
            duplicate(self.tables_key(), p.value.raw(), found);
        }
    }

    fn tables_key(&self) -> &'static str {
        if self.prefix.is_empty() {
            "Tables"
        } else {
            "Look.Tables"
        }
    }

    fn add_table(&mut self, id: &str, found: &mut Found) {
        let key = self.tables_key();
        if found.get(key).is_some_and(|f| f.reason == "duplicate") {
            return;
        }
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

/// Mark a field that the file sets more than once.
fn duplicate(id: &'static str, raw: &str, found: &mut Found) {
    let field = found.entry(id).or_default();
    if field.reason != "duplicate" {
        *field = Field::malformed("duplicate", raw);
    }
}

/// The ID of an embedded table.
fn table_id<'a>(p: &Property<'a>) -> Option<&'a str> {
    p.value.text().filter(|_| p.name.in_space(NS_CAMERA_RAW))?;
    p.name.local.strip_prefix(TABLE_PREFIX)
}

fn interpret(f: &Known, v: &Value<'_>) -> Field {
    let malformed = |reason| Field::malformed(reason, v.raw());
    let count = |n: usize| Field::set(n.to_string()).with_raw(v.raw());
    match (f.kind, &v.shape) {
        (_, Shape::Malformed(reason)) => return malformed(reason),
        ("curve", _) => return curve(v),
        ("list", Shape::List(items)) => return count(items.len()),
        ("struct", Shape::Structure(props)) => return count(props.len()),
        ("list" | "struct", _) if v.is_blank() => return count(0),
        ("text", Shape::List(items)) => {
            return match preferred(items) {
                None => Field::text(""),
                Some(item) => match item.text() {
                    Some(text) => Field::text(text),
                    None => malformed(match item.shape {
                        Shape::Malformed(reason) => reason,
                        _ => "wrong_shape",
                    }),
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
