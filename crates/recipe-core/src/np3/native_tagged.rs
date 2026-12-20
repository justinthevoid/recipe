//! Strict tagged NCP0310 documents. Graphical points and the sampled bank
//! are independent and neither may be rewritten by a scalar edit.
use super::offsets::*;
use crate::models::{ToneCurvePoint, UniversalRecipe};
use std::collections::BTreeMap;

const GAMMA: u32 = 2;
const NAME: u32 = 0x200;
const DESCRIPTION: u32 = 0x10100;
pub const GAMMA_KEY: &str = "np3_native_gamma257_be";

pub(super) struct Document<'a> {
    records: BTreeMap<u32, &'a [u8]>,
    order: Vec<u32>,
}
impl<'a> Document<'a> {
    pub(super) fn read(data: &'a [u8]) -> Result<Option<Self>, String> {
        if !data.starts_with(b"NCP\0\0\0\x01\0\0\0\0\x040310") || data.len() < 606 {
            return Ok(None);
        }
        let fail = |reason: &str| format!("parse NP3: native NCP0310: {reason}");
        if data.len() > 1 << 20 {
            return Err(fail("file exceeds size limit"));
        }
        let mut records = BTreeMap::new();
        let mut order = vec![];
        let mut rest = &data[4..];
        let mut footer = false;
        while !rest.is_empty() {
            if !records.contains_key(&GAMMA) && rest.iter().all(|&b| b == 0) {
                return Ok(None);
            }
            if rest.starts_with(&[0; 4]) {
                if rest.len() != 4 {
                    return Err(fail("trailing bytes after footer"));
                }
                footer = true;
                break;
            }
            if rest.len() < 8 || records.len() >= 4096 {
                return Err(fail("truncated or excessive tag headers"));
            }
            let word = |i| u32::from_be_bytes([rest[i], rest[i + 1], rest[i + 2], rest[i + 3]]);
            let tag = word(0);
            let len = word(4) as usize;
            if records.contains_key(&tag) {
                return Err(fail("duplicate tag"));
            }
            if len > rest.len() - 8 {
                return Err(fail("tag length exceeds remaining bytes"));
            }
            order.push(tag);
            records.insert(tag, &rest[8..8 + len]);
            rest = &rest[8 + len..];
        }
        let Some(&gamma) = records.get(&GAMMA) else {
            return Ok(None);
        };
        if !footer {
            return Err(fail("missing zero footer"));
        }
        if gamma.len() != 578 || !gamma.starts_with(b"I0") {
            return Err(fail("unsupported native gamma record"));
        }
        if !(2..=20).contains(&gamma[8]) {
            return Err(fail("graphical point count outside 2..20"));
        }
        if Self::points(gamma)
            .windows(2)
            .any(|p| p[0].input >= p[1].input)
        {
            return Err(fail("graphical X coordinates must increase strictly"));
        }
        Ok(Some(Self { records, order }))
    }
    fn points(g: &[u8]) -> Vec<ToneCurvePoint> {
        (0..usize::from(g[8]))
            .map(|i| ToneCurvePoint {
                input: g[9 + i * 2].into(),
                output: g[10 + i * 2].into(),
            })
            .collect()
    }
    pub(super) fn parameters(&self) -> Result<UniversalRecipe, String> {
        let mut projection = [128; 388];
        for (tag, start, len) in [
            (0x600, SHARPENING, 2),
            (0x700, CLARITY, 2),
            (0x800, GRAIN_AMOUNT, 2),
            (0x1400, GRAIN_SIZE, 2),
            (0x1600, MID_RANGE_SHARPENING, 2),
            (0x1900, CONTRAST, 2),
            (0x1a00, HIGHLIGHTS, 2),
            (0x1b00, SHADOWS, 2),
            (0x1c00, WHITE_LEVEL, 2),
            (0x1d00, BLACK_LEVEL, 2),
            (0x1e00, SATURATION, 2),
            (0x1f00, RED_HUE, 28),
            (0x2000, SHADOWS_HUE, 20),
        ] {
            if let Some(value) = self.records.get(&tag) {
                if value.len() != len {
                    return Err(format!(
                        "parse NP3: native tag 0x{tag:x} has an unsupported value extent"
                    ));
                }
                projection[start..start + len].copy_from_slice(value);
            }
        }
        let mut r = super::parse::extract(&projection, false);
        if !self.records.contains_key(&0x2000) {
            r.color_grading = Some(Default::default())
        }
        let text = |tag| {
            self.records
                .get(&tag)
                .map(|b| {
                    String::from_utf8_lossy(b.split(|&v| v == 0).next().unwrap_or_default())
                        .into_owned()
                })
                .unwrap_or_default()
        };
        r.name = text(NAME);
        r.description = text(DESCRIPTION);
        let g = self.records[&GAMMA];
        r.point_curve = Self::points(g);
        r.format_specific_binary
            .insert(GAMMA_KEY.into(), g[64..].to_vec());
        Ok(r)
    }

    pub(super) fn generate(&self, r: &UniversalRecipe) -> Result<Vec<u8>, String> {
        let mut baseline = self.parameters()?;
        if let Some(samples) = r.format_specific_binary.get(GAMMA_KEY)
            && samples != &self.records[&GAMMA][64..]
        {
            return Err("unsupported native NP3 edit: sampled gamma".into());
        }
        let mut patches = BTreeMap::new();
        for (tag, old, new, min, max, encoded) in [
            (
                0x1900,
                baseline.contrast as f64,
                r.contrast as f64,
                -100.,
                100.,
                super::generate::signed(r.contrast),
            ),
            (
                0x1a00,
                baseline.highlights as f64,
                r.highlights as f64,
                -100.,
                100.,
                super::generate::signed(r.highlights),
            ),
            (
                0x1b00,
                baseline.shadows as f64,
                r.shadows as f64,
                -100.,
                100.,
                super::generate::signed(r.shadows),
            ),
            (
                0x1c00,
                baseline.whites as f64,
                r.whites as f64,
                -100.,
                100.,
                super::generate::signed(r.whites),
            ),
            (
                0x1d00,
                baseline.blacks as f64,
                r.blacks as f64,
                -100.,
                100.,
                super::generate::signed(r.blacks),
            ),
            (
                0x1e00,
                baseline.saturation as f64,
                r.saturation as f64,
                -100.,
                100.,
                super::generate::signed(r.saturation),
            ),
            (
                0x600,
                baseline.sharpness as f64,
                r.sharpness as f64,
                0.,
                150.,
                super::generate::scaled(r.sharpness as f64 / 12.5 - 3.),
            ),
            (
                0x700,
                baseline.clarity as f64,
                r.clarity as f64,
                -100.,
                100.,
                super::generate::scaled(r.clarity as f64 / 20.),
            ),
            (
                0x1600,
                baseline.mid_range_sharpening,
                r.mid_range_sharpening,
                -5.,
                5.,
                super::generate::scaled(r.mid_range_sharpening),
            ),
        ] {
            if old != new {
                if !(min..=max).contains(&new) {
                    return Err("native scalar out of range".into());
                }
                let original = self
                    .records
                    .get(&tag)
                    .ok_or("unsupported native NP3 edit: missing tag")?;
                patches.insert(tag, vec![encoded, original[1]]);
            }
        }
        baseline.contrast = r.contrast;
        baseline.highlights = r.highlights;
        baseline.shadows = r.shadows;
        baseline.whites = r.whites;
        baseline.blacks = r.blacks;
        baseline.saturation = r.saturation;
        baseline.sharpness = r.sharpness;
        baseline.clarity = r.clarity;
        baseline.mid_range_sharpening = r.mid_range_sharpening;
        baseline.skip_curve_simplification = r.skip_curve_simplification;
        for (tag, text, old, limit) in [
            (NAME, &r.name, &baseline.name, 19),
            (DESCRIPTION, &r.description, &baseline.description, 254),
        ] {
            if text != old {
                if text.len() > limit || !text.bytes().all(|b| (32..=126).contains(&b)) {
                    return Err("invalid native text edit".into());
                }
                if tag == NAME && self.records.get(&NAME).map(|b| b.len()) != Some(20) {
                    return Err("missing native name slot".into());
                }
                let mut buf = text.as_bytes().to_vec();
                buf.resize(
                    if tag == NAME {
                        20
                    } else {
                        (text.len() + 1).next_multiple_of(2)
                    },
                    0,
                );
                patches.insert(tag, buf);
            }
        }
        baseline.name.clone_from(&r.name);
        baseline.description.clone_from(&r.description);
        baseline
            .format_specific_binary
            .clone_from(&r.format_specific_binary);
        if baseline != *r {
            return Err("unsupported native NP3 edit: curve, color or other changes".into());
        }
        let mut order = self.order.clone();
        if patches.contains_key(&DESCRIPTION) && !self.records.contains_key(&DESCRIPTION) {
            let at = order
                .iter()
                .position(|&t| t == GAMMA)
                .ok_or("missing gamma")?;
            order.insert(at, DESCRIPTION);
        }
        let mut out = b"NCP\0".to_vec();
        for tag in order {
            let payload = patches
                .get(&tag)
                .map_or_else(|| self.records[&tag], Vec::as_slice);
            out.extend(tag.to_be_bytes());
            out.extend((payload.len() as u32).to_be_bytes());
            out.extend(payload);
        }
        out.extend([0; 4]);
        Document::read(&out)?.ok_or("invalid native output")?;
        Ok(out)
    }
}
pub struct NativeCurveCarrier {
    pub input: [u8; 2],
    pub output: [u8; 2],
    pub scalar: [u8; 2],
    pub point_count: u8,
    pub samples: [u16; 257],
}
impl NativeCurveCarrier {
    pub fn requested_settings(&self) -> [f64; 5] {
        let norm = |v: u8| f64::from(v) * (1. / 255.);
        [
            norm(self.input[0]),
            norm(self.input[1]),
            norm(self.output[0]),
            norm(self.output[1]),
            self.scalar[0] as f64 + self.scalar[1] as f64 * 0.01,
        ]
    }
}
pub fn inspect_native_curve(data: &[u8]) -> Result<Option<NativeCurveCarrier>, String> {
    Ok(Document::read(data)?.map(|doc| {
        let g = doc.records[&GAMMA];
        NativeCurveCarrier {
            input: [g[2], g[3]],
            output: [g[4], g[5]],
            scalar: [g[6], g[7]],
            point_count: g[8],
            samples: std::array::from_fn(|i| u16::from_be_bytes([g[64 + 2 * i], g[65 + 2 * i]])),
        }
    }))
}
