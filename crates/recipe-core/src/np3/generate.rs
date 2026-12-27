use super::native_tagged::{DESCRIPTION, GAMMA};
use super::offsets::*;
use crate::lut::go_math::{atan2, cos, sin};
use crate::models::{
    ColorAdjustment, ColorGrading, ColorGradingZone, ToneCurvePoint, UniversalRecipe,
};
use std::f64::consts::PI;

pub(super) fn signed(n: i64) -> u8 {
    (n.clamp(-128, 127) + 128) as u8
}
pub(super) fn scaled(n: f64) -> u8 {
    signed((n * 4.).round() as i64)
}
fn percent(n: i64) -> i64 {
    n.clamp(-100, 100)
}

fn apply_camera_calibration(r: &UniversalRecipe) -> [ColorAdjustment; 8] {
    let mut colors = r.colors();
    let cp = r.camera_profile;
    for (primary, neighbor, hue, sat) in [
        (0, 1, cp.red_hue, cp.red_saturation),
        (3, 2, cp.green_hue, cp.green_saturation),
        (5, 4, cp.blue_hue, cp.blue_saturation),
    ] {
        for (index, divisor) in [(primary, 2), (neighbor, 4)] {
            let c = &mut colors[index];
            if hue != 0 {
                c.hue = percent(c.hue.saturating_add(hue / divisor))
            }
            if sat != 0 {
                c.saturation = percent(c.saturation.saturating_add(sat / divisor))
            }
        }
    }
    colors
}

fn color_grading(r: &UniversalRecipe) -> ColorGrading {
    let mut cg = r.color_grading.unwrap_or_default();
    // An edit of a stored preset must read back as it is.
    let keep_all = r.xmp_canonical_color_grading
        || (r.format_specific_binary.get("np3_raw")).is_some_and(|raw| !raw.is_empty());
    for z in [&mut cg.shadows, &mut cg.midtone, &mut cg.highlights] {
        if !keep_all && z.chroma == 0 {
            *z = ColorGradingZone::default()
        }
    }
    for (zone, hue, sat) in [
        (
            &mut cg.shadows,
            r.split_shadow_hue,
            r.split_shadow_saturation,
        ),
        (
            &mut cg.highlights,
            r.split_highlight_hue,
            r.split_highlight_saturation,
        ),
    ] {
        if !r.xmp_canonical_color_grading && zone.chroma == 0 && sat > 0 {
            zone.hue = hue;
            zone.chroma = ((sat as f64) * 0.32) as i64
        }
    }
    if cg.balance == 0 {
        cg.balance = r.split_balance
    }
    if !r.xmp_canonical_color_grading
        && (r.split_shadow_saturation > 0 || r.split_highlight_saturation > 0)
        && cg.blending < 10
    {
        cg.blending = 50
    }
    apply_white_balance(&mut cg, r.incremental_temperature, r.incremental_tint);
    cg
}

fn apply_white_balance(cg: &mut ColorGrading, temp: i64, tint: i64) {
    if temp == 0 && tint == 0 {
        return;
    }
    let vector = |hue: i64, chroma: f64| {
        let rad = (hue as f64) * PI / 180.;
        (chroma * cos(rad), chroma * sin(rad))
    };
    for z in [&mut cg.highlights, &mut cg.midtone, &mut cg.shadows] {
        let (mut x, mut y) = vector(z.hue, z.chroma as f64);
        for (value, warm, cool) in [(temp, 40, 220), (tint, 300, 120)] {
            if value != 0 {
                let (dx, dy) = vector(
                    if value > 0 { warm } else { cool },
                    (value as f64).abs() * 0.5,
                );
                x += dx;
                y += dy;
            }
        }
        let mut hue = atan2(y, x) * 180. / PI;
        if hue < 0. {
            hue += 360.
        }
        z.hue = hue as i64;
        z.chroma = ((x * x + y * y).sqrt() as i64).min(100);
    }
    cg.blending = cg.blending.max(50);
}

// Only a new preset receives the 0310 header and TLV defaults. Round-trips
// start with the original buffer so unmodeled bytes survive.
fn write_chunks(data: &mut [u8], name: &str) {
    data[..3].copy_from_slice(b"NCP");
    data[6] = 1;
    data[11] = 4;
    data[12..16].copy_from_slice(b"0310");
    data[18] = 2;
    data[23] = 20;
    let name = &name.as_bytes()[..name.floor_char_boundary(19)];
    data[24..24 + name.len()].copy_from_slice(name);
    for id in 3u8..=0x1e {
        let i = 46 + 10 * usize::from(id - 3);
        data[i] = id;
        data[i + 5] = 2;
        let value = match id {
            3 => [0, 32],
            4 => [0, 0],
            5 => [255, 1],
            0x0c | 0x0d => [255, 0],
            0x0f..=0x13 => [255, 1],
            0x14 => [128, 1],
            0x15 => [255, 10],
            0x19..=0x1e => [128, 1],
            _ => [255, 4],
        };
        data[i + 6..i + 8].copy_from_slice(&value);
    }
    data[326] = 0x1f;
    data[331] = 28;
    data[356..359].fill(1);
    data[362] = 0x20;
    data[367] = 20;
    data[380..383].fill(1);
    data[385] = 1;
    data[387] = 1;
}

pub(super) fn comment_payload(text: &str) -> Result<Vec<u8>, String> {
    if text.contains('\0') {
        return Err("generate NP3: NP3 description must be valid UTF-8 without NUL".into());
    }
    let mut units = 0;
    let text: String = text
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= 256
        })
        .collect();
    let mut payload = text.into_bytes();
    payload.resize((payload.len() + 1).next_multiple_of(2), 0);
    Ok(payload)
}

pub(super) fn append_record(data: &mut Vec<u8>, tag: u32, payload: &[u8]) {
    data.extend(tag.to_be_bytes());
    data.extend((payload.len() as u32).to_be_bytes());
    data.extend(payload);
}

/// Black and white needs Saturation -100, the camera's only way to gray.
fn saturation(r: &UniversalRecipe) -> i64 {
    if r.is_gray() {
        -100
    } else {
        percent(r.saturation) + r.vibrance / 2
    }
}

pub(crate) fn slider_transfer(r: &UniversalRecipe) -> Result<UniversalRecipe, String> {
    r.validate_grading_for_lut()
        .map_err(|e| format!("build recipe: validation errors: [{e}]"))?;
    let mut out = UniversalRecipe {
        contrast: percent(percent(r.contrast) + r.dehaze / 2),
        highlights: percent(r.highlights),
        shadows: percent(r.shadows),
        whites: percent(r.whites),
        blacks: percent(percent(r.blacks) - r.dehaze / 4),
        saturation: percent(saturation(r)),
        color_grading: Some(color_grading(r)),
        ..Default::default()
    };
    for (dst, v) in out
        .colors_mut()
        .into_iter()
        .zip(apply_camera_calibration(r))
    {
        *dst = v
    }
    Ok(out)
}

/// Encode a new 0310 preset or update fields in a copy of the original NP3.
pub fn generate(r: &UniversalRecipe) -> Result<Vec<u8>, String> {
    if r.xmp_canonical_color_grading {
        crate::xmp::check_split(r).map_err(|e| format!("generate NP3: {e}"))?;
    }
    let raw = r
        .format_specific_binary
        .get("np3_raw")
        .filter(|b| !b.is_empty());
    if let Some(raw) = raw {
        if !(300..=1048576).contains(&raw.len()) || !raw.starts_with(b"NCP") {
            return Err("invalid raw NP3".into());
        }
        return match super::native_tagged::Document::read(raw)? {
            Some(doc) => doc.generate(r),
            None => super::tagged_controls::edit(raw, r),
        };
    }
    let mut data = vec![0; DESCRIPTION_LENGTH - 4];
    write_chunks(&mut data, &r.name);
    write_controls(&mut data, r);
    append_records(
        data,
        &r.description,
        &super::curve::master_points(&r.point_curve),
    )
}

/// Write every setting at its standard position.
pub(super) fn write_controls(data: &mut [u8], r: &UniversalRecipe) {
    data[SHARPENING] = scaled(((r.sharpness as f64) / 12.5 - 3.).clamp(-3., 9.));
    data[CLARITY] = scaled(((r.clarity as f64) / 20.).clamp(-5., 5.));
    data[MID_RANGE_SHARPENING] = scaled(r.mid_range_sharpening.clamp(-5., 5.));
    let levels = [
        percent(r.contrast) + r.dehaze / 2,
        r.highlights,
        r.shadows,
        r.whites,
        percent(r.blacks) - r.dehaze / 4,
        saturation(r),
    ];
    for (offset, n) in LEVELS.into_iter().zip(levels) {
        if let Some(b) = data.get_mut(offset) {
            *b = signed(percent(n))
        }
    }
    for (i, c) in apply_camera_calibration(r).into_iter().enumerate() {
        let start = RED_HUE + i * 3;
        if let Some(bytes) = data.get_mut(start..start + 3) {
            bytes.copy_from_slice(&[signed(c.hue), signed(c.saturation), signed(c.luminance)])
        }
    }
    let cg = color_grading(r);
    for (start, z) in ZONES
        .into_iter()
        .zip([cg.shadows, cg.midtone, cg.highlights])
    {
        if let Some(bytes) = data.get_mut(start..start + 4) {
            let [hi, lo] = (z.hue.clamp(0, 360) as u16).to_be_bytes();
            bytes.copy_from_slice(&[hi | 128, lo, signed(z.chroma), signed(z.brightness)]);
        }
    }
    if let Some(b) = data.get_mut(BLENDING) {
        *b = signed(cg.blending)
    }
    if let Some(b) = data.get_mut(BALANCE) {
        *b = signed(cg.balance)
    }
}

/// Append the comment, the curve and the footer.
pub(super) fn append_records(
    mut data: Vec<u8>,
    description: &str,
    points: &[ToneCurvePoint],
) -> Result<Vec<u8>, String> {
    let placeholder = description.is_empty() && points.is_empty();
    let text = if placeholder {
        "Imported preset."
    } else {
        description
    };
    if !text.is_empty() {
        append_record(&mut data, DESCRIPTION, &comment_payload(text)?);
    }
    if !points.is_empty() {
        for offset in &LEVELS[..5] {
            data[*offset] = 1;
        }
        append_record(&mut data, GAMMA, &super::curve::record(points)?);
    }
    data.extend([0; 4]);
    if placeholder {
        data.resize(480, 0);
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encoders_limit_extreme_values() {
        for (n, want) in [
            (i64::MIN, 0),
            (-129, 0),
            (-128, 0),
            (-1, 127),
            (0, 128),
            (127, 255),
            (128, 255),
            (i64::MAX, 255),
        ] {
            assert_eq!(signed(n), want, "{n}");
        }
        for (n, want) in [
            (-1e300, 0),
            (-32., 0),
            (-3., 0x74),
            (-0.25, 0x7f),
            (0., 0x80),
            (2.5, 0x8a),
            (9., 0xa4),
            (31.75, 255),
            (1e300, 255),
        ] {
            assert_eq!(scaled(n), want, "{n}");
        }
    }
}
