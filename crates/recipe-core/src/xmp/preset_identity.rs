use super::{CRS, META, RDF, generate::escape};
use roxmltree::Document;

pub struct PresetIdentity<'a> {
    pub name: &'a str,
    pub group: &'a str,
    pub uuid: &'a str,
}
pub fn with_preset_identity(source: &[u8], id: PresetIdentity<'_>) -> Result<Vec<u8>, String> {
    if source.len() > 1 << 20
        || [id.name, id.group]
            .iter()
            .any(|s| s.len() > 200 || s.trim().is_empty() || s.chars().any(char::is_control))
        || id.uuid.len() != 32
        || !id
            .uuid
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_lowercase())
    {
        return Err("invalid preset identity".into());
    }
    let text = std::str::from_utf8(source).map_err(|e| e.to_string())?;
    let doc = Document::parse(text).map_err(|e| e.to_string())?;
    let root = doc.root_element();
    let graph = root.first_element_child().ok_or("missing graph")?;
    let desc = graph.first_element_child().ok_or("missing description")?;
    if !root.has_tag_name((META, "xmpmeta"))
        || !graph.has_tag_name((RDF, "RDF"))
        || graph.next_sibling_element().is_some()
        || !desc.has_tag_name((RDF, "Description"))
        || desc.next_sibling_element().is_some()
        || doc
            .descendants()
            .filter(|n| n.has_tag_name((RDF, "Description")))
            .count()
            != 1
        || desc.children().any(|n| {
            n.tag_name().namespace() == Some(CRS)
                && matches!(n.tag_name().name(), "Name" | "UUID" | "Group")
        })
        || desc.has_attribute((CRS, "UUID"))
        || desc.has_attribute((CRS, "Group"))
    {
        return Err("ambiguous or existing identity".into());
    }
    let range = desc.range();
    let opening = range.start + super::tag_end(&text[range.clone()]).ok_or("invalid opening")?;
    if !text[range.start..opening].contains(&format!("xmlns:crs=\"{CRS}\""))
        || desc.lookup_namespace_uri(Some("crs")) != Some(CRS)
        || !text[range.clone()].ends_with("</rdf:Description>")
    {
        return Err("unsupported generated envelope".into());
    }
    let close = range.end - "</rdf:Description>".len();
    let (start, end, prefix) = if let Some(a) = desc.attribute_node((CRS, "Name")) {
        let span = a.range();
        if !text[span.clone()].starts_with("crs:Name=\"") {
            return Err("unexpected name syntax".into());
        }
        (span.start, span.end, "")
    } else {
        (opening, opening, " ")
    };
    let mut out = format!(
        "{}{prefix}crs:UUID=\"{}\"{}",
        &text[..start],
        id.uuid,
        &text[end..close]
    );
    for (key, v) in [("Name", id.name), ("Group", id.group)] {
        out.push_str(&format!("\n      <crs:{key}><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></crs:{key}>",escape(v)))
    }
    out.push_str("\n    ");
    out.push_str(&text[close..]);
    Ok(out.into_bytes())
}
