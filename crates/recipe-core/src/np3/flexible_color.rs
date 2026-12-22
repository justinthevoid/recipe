use super::offsets::*;

pub(crate) struct FlexibleColor {
    pub sharpening: f64,
    pub samples: Option<[u16; 257]>,
}

// The ordinary parser accepts legacy layouts and sanitizes bad sliders.
// The model is calibrated only for these exact NCP0310 control records.
pub(crate) fn inspect_flexible_color(data: &[u8]) -> Result<FlexibleColor, String> {
    let prefix = b"NCP\0\0\0\x01\0\0\0\0\x040310";
    if data.len() < DESCRIPTION_LENGTH || !data.starts_with(prefix) {
        return Err("v5 requires a Flexible Color NCP0310 preset".into());
    }
    let mut pos = prefix.len();
    for tag in 2u32..=0x20 {
        let size: u32 = match tag {
            2 | 0x20 => 20,
            0x1f => 28,
            _ => 2,
        };
        if data[pos..pos + 4] != (tag << 8).to_be_bytes()
            || data[pos + 4..pos + 8] != size.to_be_bytes()
        {
            return Err(format!(
                "v5 requires standard NCP0310 controls at tag {:#x}",
                tag << 8
            ));
        }
        if tag == 3 && data[pos + 8..pos + 10] != [0, 0x20] {
            return Err("v5 requires the Flexible Color base".into());
        }
        pos += 8 + size as usize;
    }
    let samples = super::inspect_native_curve(data)?.map(|c| c.samples);
    if samples.is_some() {
        if LEVELS[..5].iter().any(|&i| data[i..i + 2] != [1, 1]) {
            return Err("v5 stored curve requires inactive tone sliders".into());
        }
    } else if !super::parse::compact(data) {
        return Err("v5 requires a compact or stored-curve NCP0310 preset".into());
    }
    let signed = |i: usize| i64::from(data[i]) - 128;
    let scaled = |i| ((signed(i)) as f64) / 4.;
    for i in [SHARPENING, CLARITY, MID_RANGE_SHARPENING] {
        let range = if i == SHARPENING {
            -3.0..=9.0
        } else {
            -5.0..=5.0
        };
        if data[i + 1] != 4 || !range.contains(&scaled(i)) {
            return Err(format!("v5 unsupported detail control at {i:#x}"));
        }
    }
    let valid = |i: usize, lo| data[i] == 255 || (lo..=100).contains(&signed(i));
    for i in LEVELS {
        let unset = i != SATURATION && data[i] == 1;
        if data[i + 1] != 1 || (!unset && !valid(i, -100)) {
            return Err(format!("v5 unsupported slider at {i:#x}"));
        }
    }
    for i in RED_HUE..RED_HUE + 24 {
        if !valid(i, -100) {
            return Err(format!("v5 unsupported Color Blender value at {i:#x}"));
        }
    }
    for i in ZONES {
        let h = u16::from_be_bytes([data[i], data[i + 1]]);
        if (h != 0xffff && !(0x8000..=0x8000 + 360).contains(&h))
            || !valid(i + 2, 0)
            || !valid(i + 3, -100)
        {
            return Err(format!("v5 unsupported grading zone at {i:#x}"));
        }
    }
    if !valid(BLENDING, 0) || !valid(BALANCE, -100) {
        return Err("v5 unsupported grading blend or balance".into());
    }
    Ok(FlexibleColor {
        sharpening: scaled(SHARPENING),
        samples,
    })
}
