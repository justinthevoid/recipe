use super::xml::{self, Element, Name, is_blank, is_space};
use super::{
    Field, MAX_CURVE_POINTS, MAX_RAW_BYTES, MAX_TABLE_IDS, Report, Unknown, cut, field_lines,
    integer, limits, number, quote, short_name, within,
};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

const NS_META: &str = "adobe:ns:meta/";
const NS_RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const NS_CAMERA_RAW: &str = "http://ns.adobe.com/camera-raw-settings/1.0/";
const TABLE_PREFIX: &str = "Table_";
const LOOK_SETTINGS: &str = "Look.Parameters";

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
    let mut collector = Collector::new("", "crs:", &known, Found::new());
    for (shared, source, props) in &own {
        if !shared {
            collector.collect(props, &mut report);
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
    // The look has the preset's report, its settings one of their own.
    let mut look = Collector::new("Look.", "crs:Look/crs:", &known, collector.found);
    look.conflicting = look.is_duplicate("Look");
    for props in &collector.nested {
        look.collect(props, &mut report);
    }
    let mut settings = Collector::new("", "crs:Look/crs:Parameters/crs:", &known, Found::new());
    settings.conflicting = look.is_duplicate(LOOK_SETTINGS);
    let mut inner = Report::default();
    for props in &look.nested {
        settings.collect(props, &mut inner);
    }
    for f in &known {
        match look.found.get(f.id) {
            Some(field) => report.add(f.group, f.id, field),
            None => report.add_absent(f.id),
        }
        if let Some(field) = settings.found.get(f.id) {
            inner.add(f.group, f.id, field);
        }
    }
    let mut out = report.json("xmp", "");
    if !look.nested.is_empty() {
        let _ = write!(
            out,
            r#","lookParameters":{{"fields":{{{}}}{}}}"#,
            inner.fields,
            inner.unknown_json()
        );
    }
    out.push('}');
    Ok(out)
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

type Found = HashMap<&'static str, Field>;

/// Sorts Camera Raw properties into known fields and unknown ones. The look's
/// own properties use the same code with a `Look.` prefix, and the settings
/// inside the look use it with a report of their own.
struct Collector<'p, 'a> {
    prefix: &'static str,
    path: &'static str,
    known: &'p [Known],
    found: Found,
    /// One of several looks: nothing says which one applies.
    conflicting: bool,
    tables: Vec<String>,
    table_ids: HashSet<&'a str>,
    /// Contents of every Look, or Look.Parameters.
    nested: Vec<&'p [Property<'a>]>,
}

impl<'p, 'a> Collector<'p, 'a> {
    fn new(prefix: &'static str, path: &'static str, known: &'p [Known], found: Found) -> Self {
        Self {
            prefix,
            path,
            known,
            found,
            conflicting: false,
            tables: vec![],
            table_ids: HashSet::new(),
            nested: vec![],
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

    fn collect(&mut self, props: &'p [Property<'a>], report: &mut Report) {
        for p in props {
            if !p.name.in_space(NS_CAMERA_RAW) {
                continue;
            }
            if let Some(id) = table_id(p) {
                self.add_table(id, p.value.raw());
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
            if let ("Look" | LOOK_SETTINGS, Shape::Structure(props)) = (field.id, &p.value.shape) {
                self.nested.push(props);
            }
            if self.conflicting || self.found.contains_key(field.id) {
                self.duplicate(field.id, p.value.raw());
            } else {
                self.found.insert(field.id, interpret(field, &p.value));
            }
        }
    }

    fn is_duplicate(&self, id: &str) -> bool {
        self.found.get(id).is_some_and(|f| f.reason == "duplicate")
    }

    /// Mark a field that the file sets more than once.
    fn duplicate(&mut self, id: &'static str, raw: &str) {
        if !self.is_duplicate(id) {
            self.found.insert(id, Field::malformed("duplicate", raw));
        }
    }

    fn add_table(&mut self, id: &'a str, raw: &str) {
        let key = if self.prefix.is_empty() {
            "Tables"
        } else {
            "Look.Tables"
        };
        if self.conflicting || self.table_ids.contains(id) {
            self.duplicate(key, raw);
        }
        if self.is_duplicate(key) {
            return;
        }
        self.table_ids.insert(id);
        if self.tables.len() < MAX_TABLE_IDS {
            self.tables.push(quote(&short_name(id)));
            self.found.insert(key, Field::array(&self.tables));
        } else if let Some(all) = self.found.get_mut(key) {
            all.full_size = self.table_ids.len();
        }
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
    let inactive = || {
        Field {
            state: "inactive",
            ..Default::default()
        }
        .with_raw(v.raw())
    };
    match (f.kind, &v.shape) {
        (_, Shape::Malformed(reason)) => return malformed(reason),
        ("curve", _) => return curve(v),
        ("pointColors", Shape::List(items)) if no_point_colors(items) => return inactive(),
        ("lensBlur", Shape::Structure(props)) if switched_off(props) => return inactive(),
        ("list" | "pointColors", Shape::List(items)) => return count(items.len()),
        ("struct" | "lensBlur", Shape::Structure(props)) => {
            let own = props.iter().filter(|p| p.name.in_space(NS_CAMERA_RAW));
            return count(own.count());
        }
        ("list" | "pointColors" | "struct" | "lensBlur", _) => {
            return if v.is_blank() {
                count(0)
            } else {
                malformed("wrong_shape")
            };
        }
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
    let Some(text) = v.text() else {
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
        Some(_) if f.kind == "integer" && integer(text).is_none() => malformed("not_an_integer"),
        Some(n) => Field::ranged(n, f.range).with_raw(text),
    }
}

/// Whether a list holds nothing but swatches of -1, which is how Lightroom
/// writes "no point color".
fn no_point_colors(items: &[Value<'_>]) -> bool {
    let unused = |text: &str| text.split(',').all(|n| number(n).as_deref() == Some("-1"));
    !items.is_empty() && items.iter().all(|item| item.text().is_some_and(unused))
}

/// Whether a structure's Active property is false.
fn switched_off(props: &[Property<'_>]) -> bool {
    let is_false = |text: &str| text.trim_matches(is_space).eq_ignore_ascii_case("false");
    let mut active = props
        .iter()
        .filter(|p| p.name.is(NS_CAMERA_RAW, "Active"))
        .peekable();
    active.peek().is_some() && active.all(|p| p.value.text().is_some_and(is_false))
}

/// Pick the text of a language alternative that the converter uses: the default
/// language unless it is blank, else the last entry.
fn preferred<'v, 'a>(items: &'v [Value<'a>]) -> Option<&'v Value<'a>> {
    items
        .iter()
        .find(|item| item.lang.eq_ignore_ascii_case("x-default") && !item.is_blank())
        .or(items.last())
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
    let mut in_range = true;
    let mut last = f64::NEG_INFINITY;
    let mut points = Vec::with_capacity(items.len());
    for item in items {
        let pair = item
            .text()
            .and_then(|t| t.split_once(','))
            .and_then(|(x, y)| Some((integer(x)?, integer(y)?)));
        let Some((x, y)) = pair else {
            return malformed("bad_points");
        };
        // Input values must rise, as in an NP3 curve.
        let input = x.parse().unwrap_or_default();
        if input <= last {
            return malformed("bad_points");
        }
        last = input;
        in_range &= within(&x, "0", "255") && within(&y, "0", "255");
        points.push(format!("[{x},{y}]"));
    }
    if points.len() < 2 {
        return malformed("bad_points");
    }
    let mut field = Field::array(&points);
    if !in_range {
        field.state = "out_of_range";
        field.range = Some(("0", "255"));
    }
    field
}
