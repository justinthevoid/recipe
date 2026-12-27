//! Shared preset fields, following internal/models/recipe.go.
use serde::{Deserialize, Serialize};

fn is_zero<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct ColorAdjustment {
    pub hue: i64,
    pub saturation: i64,
    pub luminance: i64,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct ToneCurvePoint {
    pub input: i64,
    pub output: i64,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct ColorGradingZone {
    #[serde(skip_serializing_if = "is_zero")]
    pub hue: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub chroma: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub brightness: i64,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct ColorGrading {
    pub highlights: ColorGradingZone,
    pub midtone: ColorGradingZone,
    pub shadows: ColorGradingZone,
    #[serde(skip_serializing_if = "is_zero")]
    pub blending: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub balance: i64,
}

impl ColorGrading {
    // The predictors use unsigned saturation. Legacy Nikon chroma is signed.
    pub(crate) fn validate_for_lut(&self) -> Result<(), String> {
        for (name, z) in [
            ("highlights", self.highlights),
            ("midtone", self.midtone),
            ("shadows", self.shadows),
        ] {
            if !(0..=360).contains(&z.hue) {
                return Err(format!(
                    "{name}: color grading hue must be 0-360, got {}",
                    z.hue
                ));
            }
            if !(0..=100).contains(&z.chroma) {
                return Err(format!(
                    "{name}: color grading saturation must be 0-100, got {}",
                    z.chroma
                ));
            }
            if !(-100..=100).contains(&z.brightness) {
                return Err(format!(
                    "{name}: color grading brightness must be -100 to 100, got {}",
                    z.brightness
                ));
            }
        }
        if !(0..=100).contains(&self.blending) {
            return Err(format!(
                "color grading blending must be 0-100, got {}",
                self.blending
            ));
        }
        if !(-100..=100).contains(&self.balance) {
            return Err(format!(
                "color grading balance must be -100 to 100, got {}",
                self.balance
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct CameraProfile {
    #[serde(skip_serializing_if = "is_zero")]
    pub red_hue: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub red_saturation: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub green_hue: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub green_saturation: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub blue_hue: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub blue_saturation: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct UniversalRecipe {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source_format: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub exposure: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub contrast: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub highlights: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub shadows: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub whites: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub blacks: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub texture: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub clarity: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub dehaze: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub vibrance: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub saturation: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub monochrome: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub sharpness: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub sharpness_radius: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub sharpness_detail: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub sharpness_masking: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub mid_range_sharpening: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<i64>,
    #[serde(skip_serializing_if = "is_zero")]
    pub tint: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub incremental_temperature: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub incremental_tint: i64,
    pub red: ColorAdjustment,
    pub orange: ColorAdjustment,
    pub yellow: ColorAdjustment,
    pub green: ColorAdjustment,
    pub aqua: ColorAdjustment,
    pub blue: ColorAdjustment,
    pub purple: ColorAdjustment,
    pub magenta: ColorAdjustment,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_grading: Option<ColorGrading>,
    #[serde(skip_serializing_if = "is_zero")]
    pub xmp_canonical_color_grading: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub tone_curve_shadows: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub tone_curve_darks: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub tone_curve_lights: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub tone_curve_highlights: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub tone_curve_shadow_split: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub tone_curve_midtone_split: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub tone_curve_highlight_split: i64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub point_curve: Vec<ToneCurvePoint>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub point_curve_red: Vec<ToneCurvePoint>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub point_curve_green: Vec<ToneCurvePoint>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub point_curve_blue: Vec<ToneCurvePoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xmp_point_curve_refine_saturation: Option<i64>,
    #[serde(skip_serializing_if = "is_zero")]
    pub split_shadow_hue: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub split_shadow_saturation: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub split_highlight_hue: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub split_highlight_saturation: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub split_balance: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub camera_profile_name: String,
    pub camera_profile: CameraProfile,
    #[serde(skip_serializing_if = "is_zero")]
    pub grain_amount: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub grain_size: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub grain_roughness: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub vignette_amount: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub vignette_midpoint: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub vignette_roundness: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub vignette_feather: i64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub np3_color_data: Vec<serde_json::Map<String, serde_json::Value>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub np3_raw_params: Vec<serde_json::Map<String, serde_json::Value>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub np3_tone_curve_raw: Vec<serde_json::Map<String, serde_json::Value>>,
    #[serde(skip_serializing_if = "is_zero")]
    pub metadata: serde_json::Map<String, serde_json::Value>,
    #[serde(skip)]
    pub format_specific_binary: std::collections::BTreeMap<String, Vec<u8>>,
    #[serde(skip)]
    pub skip_curve_simplification: bool,
}

pub(crate) const COLORS: [&str; 8] = [
    "Red", "Orange", "Yellow", "Green", "Aqua", "Blue", "Purple", "Magenta",
];

impl UniversalRecipe {
    /// Whether every color comes out gray. Vibrance can't bring color back
    /// at Saturation -100.
    pub fn is_gray(&self) -> bool {
        self.monochrome || self.saturation <= -100
    }

    // Split Toning can supply the grading wheels during NP3 transfer.
    // Reject invalid values before the writer scales or merges them.
    pub(crate) fn validate_grading_for_lut(&self) -> Result<(), String> {
        if let Some(g) = self.color_grading {
            g.validate_for_lut()?;
        }
        ColorGrading {
            highlights: ColorGradingZone {
                hue: self.split_highlight_hue,
                chroma: self.split_highlight_saturation,
                ..Default::default()
            },
            shadows: ColorGradingZone {
                hue: self.split_shadow_hue,
                chroma: self.split_shadow_saturation,
                ..Default::default()
            },
            balance: self.split_balance,
            ..Default::default()
        }
        .validate_for_lut()
    }

    pub(crate) fn colors(&self) -> [ColorAdjustment; 8] {
        [
            self.red,
            self.orange,
            self.yellow,
            self.green,
            self.aqua,
            self.blue,
            self.purple,
            self.magenta,
        ]
    }
    pub(crate) fn colors_mut(&mut self) -> [&mut ColorAdjustment; 8] {
        [
            &mut self.red,
            &mut self.orange,
            &mut self.yellow,
            &mut self.green,
            &mut self.aqua,
            &mut self.blue,
            &mut self.purple,
            &mut self.magenta,
        ]
    }
    pub(crate) fn parametric(&self) -> [i64; 4] {
        [
            self.tone_curve_shadows,
            self.tone_curve_darks,
            self.tone_curve_lights,
            self.tone_curve_highlights,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grading_limits() {
        let zone = |hue, chroma, brightness| ColorGradingZone {
            hue,
            chroma,
            brightness,
        };
        let check = |z| {
            let g = ColorGrading {
                midtone: z,
                ..Default::default()
            };
            g.validate_for_lut()
        };
        for z in [zone(0, 0, -100), zone(360, 100, 100)] {
            assert_eq!(check(z), Ok(()));
        }
        for (z, want) in [
            (zone(-1, 0, 0), "hue must be 0-360, got -1"),
            (zone(361, 0, 0), "hue must be 0-360, got 361"),
            (zone(0, -1, 0), "saturation must be 0-100, got -1"),
            (zone(0, 101, 0), "saturation must be 0-100, got 101"),
            (zone(0, 0, -101), "brightness must be -100 to 100, got -101"),
            (zone(0, 0, 101), "brightness must be -100 to 100, got 101"),
        ] {
            assert_eq!(check(z), Err(format!("midtone: color grading {want}")));
        }
        for (blending, balance, want) in [
            (100, -100, None),
            (-1, 0, Some("blending must be 0-100, got -1")),
            (101, 0, Some("blending must be 0-100, got 101")),
            (0, -101, Some("balance must be -100 to 100, got -101")),
            (0, 101, Some("balance must be -100 to 100, got 101")),
        ] {
            let g = ColorGrading {
                blending,
                balance,
                ..Default::default()
            };
            let want = want.map(|w| format!("color grading {w}"));
            assert_eq!(g.validate_for_lut().err(), want);
        }
        // Split Toning has the same limits.
        let r = UniversalRecipe {
            split_shadow_saturation: 101,
            ..Default::default()
        };
        assert_eq!(
            r.validate_grading_for_lut().unwrap_err(),
            "shadows: color grading saturation must be 0-100, got 101"
        );
    }
}
