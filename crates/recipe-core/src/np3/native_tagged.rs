//! Strict tagged NCP0310 documents. Graphical points and the sampled bank
//! are independent and neither may be rewritten by a scalar edit.
use super::tagged_controls::refused;
use crate::models::{ToneCurvePoint, UniversalRecipe};
use std::collections::BTreeMap;

pub(super) const GAMMA: u32 = 2;
pub(super) const NAME: u32 = 0x200;
pub(super) const PREFIX: &[u8] = b"NCP\0\0\0\x01\0\0\0\0\x040310";
pub(super) const DESCRIPTION: u32 = 0x10100;
pub const GAMMA_KEY: &str = "np3_native_gamma257_be";

pub(super) struct Document<'a> {
    records: BTreeMap<u32, &'a [u8]>,
    order: Vec<u32>,
}
impl<'a> Document<'a> {
    pub(super) fn read(data: &'a [u8]) -> Result<Option<Self>, String> {
        if !data.starts_with(PREFIX) || data.len() < 606 {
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
        let projection = super::tagged_controls::project(|tag| self.records.get(&tag).copied())?;
        let mut r = super::parse::extract(&projection, false);
        let record = |tag| self.records.get(&tag).copied().unwrap_or_default();
        r.name = super::parse::name(record(NAME));
        r.description = super::parse::description(record(DESCRIPTION));
        let g = self.records[&GAMMA];
        r.point_curve = Self::points(g);
        r.format_specific_binary
            .insert(GAMMA_KEY.into(), g[64..].to_vec());
        Ok(r)
    }

    pub(super) fn generate(&self, r: &UniversalRecipe) -> Result<Vec<u8>, String> {
        let mut baseline = self.parameters()?;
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
                    let field = match tag {
                        0x600 => "sharpness".into(),
                        0x700 => "clarity".into(),
                        0x1600 => "mid-range sharpening".into(),
                        _ => format!("scalar tag {tag:#x}"),
                    };
                    return Err(format!("generate NP3: native {field} outside {min}..{max}"));
                }
                let original = self.records.get(&tag).ok_or_else(|| {
                    refused(&format!(
                        "scalar tag {tag:#x} has no supported two-byte representation"
                    ))
                })?;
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
        if let Some(samples) = r.format_specific_binary.get(GAMMA_KEY)
            && samples != &self.records[&GAMMA][64..]
        {
            return Err(refused("sampled gamma edits are unsupported"));
        }
        let edited = UniversalRecipe {
            name: baseline.name.clone(),
            description: baseline.description.clone(),
            format_specific_binary: baseline.format_specific_binary.clone(),
            ..r.clone()
        };
        if baseline != edited {
            return Err(refused(
                "curve, color or other unsupported changes cannot be saved safely",
            ));
        }
        if r.name != baseline.name {
            if r.name.len() > 19 {
                return Err("generate NP3: native text exceeds 19 bytes".into());
            }
            if !r.name.bytes().all(|b| (32..=126).contains(&b)) {
                return Err(
                    "generate NP3: native text edits currently require printable ASCII without NUL"
                        .into(),
                );
            }
            if self.records.get(&NAME).map(|b| b.len()) != Some(20) {
                return Err(refused("name field is not a 20-byte slot"));
            }
            let mut buf = r.name.as_bytes().to_vec();
            buf.resize(20, 0);
            patches.insert(NAME, buf);
        }
        if r.description != baseline.description {
            patches.insert(
                DESCRIPTION,
                super::generate::comment_payload(&r.description)?,
            );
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
