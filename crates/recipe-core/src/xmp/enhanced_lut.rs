use super::{CRS, META, RDF, generate::escape};
use crate::{UniversalRecipe, lut, models::ColorGrading};
use sha2::{Digest, Sha256};

pub(super) struct Table {
    pub(super) uuid: String,
    pub(super) attributes: String,
    pub(super) look: Option<String>,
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
        Ok(Self {
            uuid,
            attributes,
            look: None,
        })
    }
}
/// Render a fixed-strength nested Look. Keep wheel positions for editing,
/// but zero all baked corrections so Adobe cannot apply them twice.
pub(crate) fn generate_v5(
    r: &UniversalRecipe,
    sharpening: f64,
    nodes: &[[u16; 3]],
) -> Result<Vec<u8>, String> {
    super::validate(r)?;
    let (id, encoded) = lut::fixed_look(nodes)?;
    // Camera Raw consumes literal Base85. An apostrophe in this double-
    // quoted attribute must stay a single byte. Keep escaping all names.
    if encoded.contains(['"', '<', '&', '\r', '\n', '\t']) {
        return Err("v5 table contains unsafe XML attribute bytes".into());
    }
    let name = format!("Recipe {}", r.name);
    let uuid = format!(
        "{:X}",
        Sha256::digest(format!("{name}|{id}|000000000000f03f"))
    );
    let texture = r.mid_range_sharpening
        * if r.mid_range_sharpening > 0. {
            7.5
        } else {
            5.3
        };
    let attributes = format!(
        r#" crs:Table_{id}="{}" crs:WhiteBalance="As Shot" crs:Texture="{}" crs:LensProfileSetup="LensDefaults" crs:LuminanceSmoothing="30" crs:ColorNoiseReduction="25""#,
        encoded,
        texture.round_ties_even() as i32
    );
    let look = format!(
        r#"
      <crs:Look>
        <rdf:Description crs:Name="{}" crs:Amount="1.000000" crs:UUID="{}" crs:SupportsAmount="false" crs:SupportsMonochrome="false" crs:SupportsOutputReferred="false">
          <crs:Group>
            <rdf:Alt>
              <rdf:li xml:lang="x-default">Recipe LUT</rdf:li>
            </rdf:Alt>
          </crs:Group>
          <crs:Parameters>
            <rdf:Description crs:Version="18.7" crs:ProcessVersion="15.4" crs:ConvertToGrayscale="False" crs:CameraProfile="Camera Flexible Color" crs:RGBTable="{id}" crs:RGBTableAmount="1"></rdf:Description>
          </crs:Parameters>
        </rdf:Description>
      </crs:Look>"#,
        escape(&name),
        &uuid[..32]
    );
    let table = Table {
        uuid: String::new(),
        attributes,
        look: Some(look),
    };
    let mut clean = UniversalRecipe {
        name: r.name.clone(),
        grain_amount: r.grain_amount,
        grain_size: r.grain_size,
        grain_roughness: r.grain_roughness,
        tone_curve_shadow_split: r.tone_curve_shadow_split,
        tone_curve_midtone_split: r.tone_curve_midtone_split,
        tone_curve_highlight_split: r.tone_curve_highlight_split,
        clarity: (f64::from(r.clarity) / 20. * if r.clarity < 0 { 6. } else { 9.5 })
            .round_ties_even() as i32,
        sharpness: (5.8 * sharpening).max(0.).round_ties_even() as i32,
        ..Default::default()
    };
    if let Some(mut cg) = r.color_grading {
        clean.split_balance = cg.balance;
        clean.split_shadow_hue = cg.shadows.hue;
        clean.split_highlight_hue = cg.highlights.hue;
        for z in [&mut cg.shadows, &mut cg.midtone, &mut cg.highlights] {
            z.chroma = 0;
            z.brightness = 0;
        }
        clean.color_grading = Some(cg);
    }
    let opts = super::GenerateOptions {
        auto_lateral_ca: Some(true),
        lens_profile_enable: Some(true),
        ..Default::default()
    };
    super::generate::render(&clean, opts, Some(&table))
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
