//! XMP to NP3 recipe cards. See docs/reverse-model.md.
mod emulator;
#[cfg(test)]
mod emulator_tests;
mod features;
mod fit;
mod menu;
mod metric;
mod model;
mod pool;
mod wheel;
pub use fit::evaluate;
pub use pool::Conversion;

use crate::{
    UniversalRecipe,
    models::{ColorGrading, ColorGradingZone, ToneCurvePoint},
    np3,
};
use fit::Vector;
pub use model::{MAX_BYTES, Model};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{array::from_fn, f64::consts::PI};
type Rgb = [f64; 3];
pub(crate) const KNOTS: [i32; 10] = [0, 18, 38, 63, 92, 125, 161, 196, 228, 255];
pub const WARNING: &str =
    "Set the camera settings on the recipe card too. They are part of the look.";

#[derive(Debug, Serialize, PartialEq)]
pub struct Card {
    pub name: String,
    pub white_balance: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kelvin: Option<i32>,
    pub ev_thirds: i32,
    pub active_d_lighting: &'static str,
}

#[derive(Copy, Clone, PartialEq, Default, Debug)]
struct Menu {
    kelvin: i32,
    tint: i32,
    thirds: i32,
    adl: usize,
}

/// Fit the preset's own name into the 19 bytes an NP3 can store.
fn name(title: &str) -> String {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = title[..title.floor_char_boundary(19)].trim();
    if title.is_empty() { "Recipe" } else { title }.to_owned()
}

fn recipe(v: &Vector) -> UniversalRecipe {
    let zone = |i: usize, j: usize| ColorGradingZone {
        hue: v[i] as i64,
        chroma: v[i + 1] as i64,
        brightness: v[j] as i64,
    };
    let mut r = UniversalRecipe {
        saturation: v[5] as i64,
        xmp_canonical_color_grading: true,
        color_grading: Some(ColorGrading {
            shadows: zone(30, 37),
            highlights: zone(32, 39),
            midtone: zone(35, 38),
            balance: v[34] as i64,
            blending: v[40] as i64,
        }),
        ..Default::default()
    };
    for (i, c) in r.colors_mut().into_iter().enumerate() {
        c.hue = v[6 + i] as i64;
        c.saturation = v[14 + i] as i64;
        c.luminance = v[22 + i] as i64;
    }
    r
}

impl Model {
    async fn fit(&self, data: &[u8], pool: &pool::Pool) -> Result<(Vec<u8>, Card), String> {
        let f = features::Features::parse(data)?;
        let (x, y) = if let Some(e) = &self.emulator {
            let step = (20. + (f.input.clarity as f64 / 5.).round()) as usize;
            (
                e.x.clone(),
                e.targets(&f.emulator_input()?, step, &self.clarity)?,
            )
        } else {
            self.chart(&f)
        };
        let (v, menu) = self
            .inverse(&x, &y, f.origin(), f.z[1] > 0., f.gray(), pool)
            .await?;
        let mut out = recipe(&v);
        out.name = name(&f.input.name);
        out.description = f.input.description;
        out.sharpness = f.input.sharpness;
        out.clarity = f.input.clarity;
        out.point_curve = KNOTS
            .into_iter()
            .enumerate()
            .map(|(i, input)| ToneCurvePoint {
                input: input.into(),
                output: v[41 + i] as i64,
            })
            .collect();
        let card = Card {
            name: out.name.clone(),
            white_balance: if menu.kelvin == 0 {
                "As shot"
            } else {
                "Choose color temperature"
            },
            kelvin: (menu.kelvin != 0).then_some(menu.kelvin),
            ev_thirds: menu.thirds,
            active_d_lighting: match menu.adl {
                0 => "As shot",
                1 => "Off",
                2 => "Low",
                3 => "Normal",
                4 => "High",
                6 => "Extra high",
                _ => return Err("invalid Active D-Lighting".into()),
            },
        };
        Ok((np3::generate(&out)?, card))
    }
}

#[cfg(test)]
#[test]
fn names_fit_the_nineteen_stored_bytes() {
    for (title, want) in [
        ("  Late \t sun ", "Late sun"),
        (" ", "Recipe"),
        ("Eighteen letters  and more", "Eighteen letters an"),
        ("Eighteen letters a b", "Eighteen letters a"),
        // Three bytes for each character, so the seventh does not fit.
        ("秋風の夕焼けの長い名前", "秋風の夕焼け"),
    ] {
        assert_eq!(name(title), want);
    }
}
