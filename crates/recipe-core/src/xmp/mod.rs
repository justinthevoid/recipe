mod generate;
mod parse;
use crate::UniversalRecipe;
pub use generate::generate;
pub use parse::parse;
const META: &str = "adobe:ns:meta/";
const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const CRS: &str = "http://ns.adobe.com/camera-raw-settings/1.0/";

fn validate(r: &UniversalRecipe) -> Result<(), String> {
    if !(-5.0..=5.0).contains(&r.exposure)
        || !(0..=150).contains(&r.sharpness)
        || !(-150..=150).contains(&r.tint)
        || r.temperature.is_some_and(|k| !(2000..=50000).contains(&k))
        || [
            r.contrast,
            r.highlights,
            r.shadows,
            r.whites,
            r.blacks,
            r.saturation,
            r.vibrance,
            r.clarity,
            r.split_balance,
        ]
        .into_iter()
        .any(|n| !(-100..=100).contains(&n))
        || [r.split_shadow_hue, r.split_highlight_hue]
            .into_iter()
            .any(|n| !(0..=360).contains(&n))
        || [
            r.grain_amount,
            r.grain_size,
            r.grain_roughness,
            r.split_highlight_saturation,
            r.split_shadow_saturation,
        ]
        .into_iter()
        .any(|n| !(0..=100).contains(&n))
        || r.colors()
            .into_iter()
            .flat_map(|c| [c.hue, c.saturation, c.luminance])
            .any(|n| !(-100..=100).contains(&n))
    {
        return Err("XMP adjustment out of range".into());
    }
    Ok(())
}
