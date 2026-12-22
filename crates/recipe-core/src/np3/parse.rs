use super::{native_tagged::PREFIX, offsets::*, tagged_controls::TaggedControls};
use crate::models::{
    ColorAdjustment, ColorGrading, ColorGradingZone, ToneCurvePoint, UniversalRecipe,
};

fn percentage(n: i32) -> i32 {
    if (-100..=100).contains(&n) { n } else { 0 }
}

/// Decode a Nikon preset, retaining the input bytes for later in-place field updates.
/// Like the Go parser, accept legacy lengths and nonmatching checksums.
pub fn parse(data: &[u8]) -> Result<UniversalRecipe, String> {
    if data.len() > 1 << 20 {
        return Err("parse NP3: np3: file exceeds 1MB capacity limit".into());
    }
    if data.len() < 300 {
        return Err("parse NP3: np3: file too small or truncated".into());
    }
    if !data.starts_with(b"NCP") {
        return Err("parse NP3: np3: invalid magic bytes or corrupted header".into());
    }
    let mut r = match super::native_tagged::Document::read(data)? {
        Some(doc) => doc.parameters()?,
        None => match TaggedControls::read(data) {
            Some(tagged) => tagged.parameters(data)?,
            None => {
                let mut r = extract(data, true);
                r.name = fixed_name(data);
                r.description = data
                    .get(DESCRIPTION_LENGTH..)
                    .and_then(sized_comment)
                    .map(description)
                    .unwrap_or_default();
                if !compact(data) {
                    extract_tone_curve(data, &mut r);
                }
                r
            }
        },
    };
    r.format_specific_binary
        .insert("np3_raw".into(), data.to_vec());
    Ok(r)
}

/// UTF-8 up to a NUL, without invalid bytes and the control characters that XML
/// cannot hold.
fn text(bytes: &[u8], keep: &[char]) -> String {
    bytes
        .split(|&b| b == 0)
        .next()
        .unwrap_or_default()
        .utf8_chunks()
        .flat_map(|chunk| chunk.valid().chars())
        .filter(|c| !c.is_control() || keep.contains(c))
        .collect()
}
pub(super) fn name(record: &[u8]) -> String {
    text(record, &[])
}
pub(super) fn description(record: &[u8]) -> String {
    text(record, &['\t', '\n', '\r'])
}

/// Read the printable ASCII name of a file without a name record.
pub(super) fn fixed_name(data: &[u8]) -> String {
    // Files with the length header keep the name in its own 20-byte slot.
    // Reading past it picked up stray parameter bytes, such as a trailing space.
    let raw = if data[20..24] == [0, 0, 0, 0x14] {
        &data[24..44]
    } else {
        &data[20..60]
    };
    // Go falls back to the full field if the very first byte is NUL.
    let end = raw
        .iter()
        .position(|&b| b == 0)
        .filter(|&n| n != 0)
        .unwrap_or(raw.len());
    raw[..end]
        .iter()
        .copied()
        .filter(|b| (32..=126).contains(b))
        .map(char::from)
        .collect()
}

/// Decode controls at their standard positions, but no text or curve. Estimate
/// them only for a layout without tagged records.
pub(super) fn extract(data: &[u8], estimate: bool) -> UniversalRecipe {
    let compact = compact(data);
    let signed = |i: usize| i32::from(data.get(i).copied().unwrap_or(128)) - 128;
    let pct = |i| percentage(signed(i));
    let scaled = |i| f64::from(signed(i)) / 4.;
    let zone = |i: usize| {
        if data.len() <= i + 3 {
            return ColorGradingZone::default();
        }
        let hue = i32::from(u16::from_be_bytes([data[i] & 15, data[i + 1]]));
        ColorGradingZone {
            hue: if hue <= 360 { hue } else { 0 },
            chroma: pct(i + 2),
            brightness: pct(i + 3),
        }
    };
    let mut r = UniversalRecipe {
        source_format: "np3".into(),
        camera_profile_name: "Camera Flexible Color".into(),
        sharpness_radius: 1.,
        tone_curve_shadow_split: 25,
        tone_curve_midtone_split: 50,
        tone_curve_highlight_split: 75,
        grain_amount: if data[GRAIN_AMOUNT] == 255 {
            0
        } else {
            ((scaled(GRAIN_AMOUNT) * 3.15) as i32).clamp(0, 100)
        },
        grain_size: match signed(GRAIN_SIZE) {
            1 => 75,
            2 => 25,
            _ => 0,
        },
        highlights: pct(HIGHLIGHTS),
        shadows: pct(SHADOWS),
        whites: pct(WHITE_LEVEL),
        blacks: pct(BLACK_LEVEL),
        color_grading: Some(ColorGrading {
            shadows: zone(SHADOWS_HUE),
            midtone: zone(MIDTONE_HUE),
            highlights: zone(HIGHLIGHTS_HUE),
            blending: pct(BLENDING).max(0),
            balance: pct(BALANCE),
        }),
        ..Default::default()
    };
    let mut sharp = scaled(SHARPENING);
    let clarity = scaled(CLARITY);
    let mid = scaled(MID_RANGE_SHARPENING);
    let mut contrast = signed(CONTRAST);
    let mut saturation = signed(SATURATION);
    if estimate && !compact && sharp == 0. && clarity == 0. && contrast == 0 {
        // estimateParameters uses three overlapping heuristic windows.
        let pairs = data[150..data.len().min(500)]
            .as_chunks::<2>()
            .0
            .iter()
            .filter(|p| **p != [0, 0])
            .count();
        contrast = pairs as i32 / 20 - 2;
        if saturation == 0 {
            let colors = data[100..data.len().min(301)]
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|p| p.iter().any(|&v| v > 10))
                .count();
            saturation = ((colors as i32 / 15 - 1) * 33).clamp(-100, 100);
        }
        let mut count = 0;
        let mut sum = 0;
        for &b in &data[66..=70] {
            if b != 0 && b != 128 {
                sum += i32::from(b) - if b > 128 { 256 } else { 128 };
                count += 1;
            }
        }
        if count > 0 {
            sharp = (f64::from(sum / count) * 9. / 128.).clamp(-3., 9.)
        }
    }
    if !(-3.0..=9.0).contains(&sharp) {
        sharp = 0.;
    }
    r.sharpness = ((sharp + 3.) * 12.5) as i32;
    if clarity.abs() <= 5. {
        r.clarity = (clarity * 20.) as i32
    }
    if mid.abs() <= 5. {
        r.mid_range_sharpening = mid
    }
    r.contrast = percentage(contrast);
    r.saturation = percentage(saturation);
    for (n, c) in r.colors_mut().into_iter().enumerate() {
        let i = RED_HUE + 3 * n;
        if data.len() > i + 2 {
            *c = ColorAdjustment {
                hue: pct(i),
                saturation: pct(i + 1),
                luminance: pct(i + 2),
            };
        }
    }
    r
}

pub(super) fn compact(data: &[u8]) -> bool {
    if data.len() < DESCRIPTION_LENGTH || !data.starts_with(PREFIX) {
        return false;
    }
    match u32::from_be_bytes(data[388..392].try_into().unwrap()) {
        0 => data.len() == 392,
        super::native_tagged::DESCRIPTION if data.len() >= 396 => {
            let n = u32::from_be_bytes(data[392..396].try_into().unwrap()) as usize;
            n <= 770
                && data
                    .get(396 + n..)
                    .is_some_and(|tail| tail.iter().all(|&b| b == 0))
        }
        _ => false,
    }
}

/// A comment with its length in front.
pub(super) fn sized_comment(data: &[u8]) -> Option<&[u8]> {
    let (len, text) = data.split_first_chunk::<4>()?;
    let len = u32::from_be_bytes(*len) as usize;
    text.get(..len).filter(|_| (1..=770).contains(&len))
}

pub(super) fn extract_tone_curve(data: &[u8], r: &mut UniversalRecipe) {
    let marker =
        (DESCRIPTION_LENGTH..(data.len() - 3).min(0x500)).find(|&i| &data[i..i + 3] == b"BI0");
    let start = marker.map_or(POINTS, |i| i + 12);
    let count = marker
        .and_then(|i| data.get(i + 9))
        .copied()
        .filter(|c| (1..=127).contains(c))
        .or_else(|| data.get(POINT_COUNT).copied())
        .unwrap_or(0);
    if (1..=127).contains(&count)
        && let Some(points) = data.get(start..start + usize::from(count) * 2)
    {
        r.point_curve = points
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| ToneCurvePoint {
                input: p[0].into(),
                output: p[1].into(),
            })
            .collect();
        while let [.., prev, last] = r.point_curve.as_slice() {
            if r.point_curve.len() <= 2 || last.output != 0 || prev.output <= 200 {
                break;
            }
            r.point_curve.pop();
        }
        if r.point_curve.len() >= 2 && r.point_curve.windows(2).all(|w| w[0].input < w[1].input) {
            return;
        }
        r.point_curve.clear();
    }
    let bank = |i: usize| data.get(i..i + 514);
    let Some(bytes) = marker
        .and_then(|i| bank(i + 0x41))
        .or_else(|| bank(TONE_CURVE_RAW))
    else {
        return;
    };
    let lut: Vec<i32> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| u16::from_be_bytes(*p).into())
        .collect();
    let max = lut.iter().copied().max().unwrap_or_default();
    let min = lut.iter().copied().min().unwrap_or_default();
    // Go normalizes sampled points from the first entry, parametric zones from the minimum.
    r.point_curve = (0..256)
        .step_by(16)
        .chain([255])
        .map(|i| ToneCurvePoint {
            input: i as i32,
            output: (lut[i] - lut[0]).max(0) * 255 / (max - lut[0]).max(1),
        })
        .collect();
    let zone = |start: usize| {
        let deviation: f64 = (start..start + 64)
            .map(|i| f64::from(lut[i] - min) / f64::from((max - min).max(1)) * 255. - i as f64)
            .sum();
        (deviation / 64. / 128. * 100.).clamp(-100., 100.) as i32
    };
    r.tone_curve_shadows = zone(0);
    r.tone_curve_darks = zone(64);
    r.tone_curve_lights = zone(128);
    r.tone_curve_highlights = zone(192);
}
