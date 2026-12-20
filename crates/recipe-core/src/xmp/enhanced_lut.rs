use super::{CRS, META, RDF, generate::escape};
use crate::{UniversalRecipe, lut, models::ColorGrading};
use sha2::{Digest, Sha256};

pub(super) struct Table {
    pub(super) uuid: String,
    pub(super) attributes: String,
}
impl Table {
    fn new(r: &UniversalRecipe, base: &str, temperature: &str) -> Result<Self, String> {
        let (id, encoded) = lut::compress_and_encode(&lut::generate_3d_lut(r))?;
        let payload = format!("{:?}|{base:?}|{id:?}|{temperature:?}", r.name);
        let uuid = format!("{:X}", Sha256::digest(payload))[..32].to_owned();
        let attributes = format!(
            r#" crs:RGBTable="{id}" crs:Table_{id}="{}" crs:CameraModelRestriction="""#,
            escape(&encoded)
        );
        Ok(Self { uuid, attributes })
    }
}
fn profile(r: &UniversalRecipe) -> &str {
    if r.camera_profile_name.is_empty() {
        "Camera Flexible Color"
    } else {
        &r.camera_profile_name
    }
}
pub fn generate_with_lut(r: &UniversalRecipe) -> Result<Vec<u8>, String> {
    super::validate(r)?;
    let temp = r.temperature.map(|v| v.to_string()).unwrap_or_default();
    let table = Table::new(r, profile(r), &temp)?;
    let mut clean = r.clone();
    clean.xmp_point_curve_refine_saturation = None;
    clean.exposure = 0.;
    clean.contrast = 0;
    clean.highlights = 0;
    clean.shadows = 0;
    clean.whites = 0;
    clean.blacks = 0;
    clean.saturation = 0;
    for c in clean.colors_mut() {
        *c = Default::default()
    }
    clean.color_grading = r.color_grading.map(|cg| ColorGrading {
        blending: cg.blending,
        ..Default::default()
    });
    super::generate::render(&clean, Default::default(), Some(&table))
}

pub fn generate_profile_with_lut(
    r: &UniversalRecipe,
    base: &str,
    offset: i32,
) -> Result<Vec<u8>, String> {
    super::validate(r)?;
    let temp = if offset == 0 {
        r.temperature.map(|n| n.to_string()).unwrap_or_default()
    } else {
        let n = r.temperature.unwrap_or(5500).saturating_add(offset);
        if !(2000..=50000).contains(&n) {
            return Err("profile temperature outside 2000..50000".into());
        }
        n.to_string()
    };
    let base = if base.is_empty() { profile(r) } else { base };
    let table = Table::new(r, base, &temp)?;
    let name = if r.name.is_empty() {
        String::new()
    } else {
        format!(r#" crs:Name="{}""#, escape(&r.name))
    };
    let temp = if temp.is_empty() {
        String::new()
    } else {
        format!(r#" crs:Temperature="{temp}""#)
    };
    Ok(format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<x:xmpmeta xmlns:x="{META}" x:xmptk="Adobe XMP Core 7.0-c000 1.000000, 0000/00/00-00:00:00">
  <rdf:RDF xmlns:rdf="{RDF}">
    <rdf:Description rdf:about="" xmlns:crs="{CRS}" crs:PresetType="Look" crs:UUID="{}" crs:SupportsAmount="True" crs:SupportsColor="True" crs:SupportsMonochrome="False" crs:SupportsHighDynamicRange="False" crs:SupportsNormalDynamicRange="True" crs:SupportsSceneReferred="True" crs:SupportsOutputReferred="False" crs:RequiresRGBTables="False" crs:Copyright="Converted from Nikon NP3"{name} crs:Version="10.3" crs:ProcessVersion="15.4" crs:HasSettings="True" crs:ConvertToGrayscale="False" crs:CameraProfile="{}"{temp}{}></rdf:Description>
  </rdf:RDF>
</x:xmpmeta>
"#,table.uuid,escape(base),table.attributes).into_bytes())
}
