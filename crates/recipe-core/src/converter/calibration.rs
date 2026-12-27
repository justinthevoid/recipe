use super::UniversalRecipe;
use crate::xmp;
fn tone(r: &UniversalRecipe) -> i64 {
    [r.contrast, r.highlights, r.shadows, r.whites, r.blacks]
        .into_iter()
        .map(i64::abs)
        .sum()
}
fn scale(n: i64, k: f64) -> i64 {
    ((n as f64) * k).round().clamp(-100., 100.) as i64
}
fn basic(r: &mut UniversalRecipe, k: f64) {
    for n in [
        &mut r.contrast,
        &mut r.highlights,
        &mut r.shadows,
        &mut r.whites,
        &mut r.blacks,
    ] {
        *n = scale(*n, k)
    }
}
fn luma(r: &mut UniversalRecipe, k: f64) {
    for c in r.colors_mut() {
        c.luminance = scale(c.luminance, k)
    }
}
fn points(r: &mut UniversalRecipe, k: f64, simplify: bool) {
    for curve in [
        &mut r.point_curve,
        &mut r.point_curve_red,
        &mut r.point_curve_green,
        &mut r.point_curve_blue,
    ] {
        if simplify {
            *curve = xmp::simplify(curve)
        }
        for p in curve {
            p.output = (p.input as f64 + (p.output - p.input) as f64 * k)
                .round()
                .clamp(0., 255.) as i64
        }
    }
}

// Return whether the master curve needs explicit zero saturation refinement.
pub(super) fn apply(r: &mut UniversalRecipe, requested: &str, notices: &mut Vec<String>) -> bool {
    let t = tone(r);
    let lum: i64 = r.colors().iter().map(|c| c.luminance.abs()).sum();
    let sat: i64 = r.colors().iter().map(|c| c.saturation.abs()).sum();
    let cg = r.color_grading.unwrap_or_default();
    let zones = [cg.highlights, cg.midtone, cg.shadows];
    let active = zones.iter().any(|z| *z != Default::default());
    let dev = r
        .point_curve
        .iter()
        .map(|p| (p.input - p.output).abs())
        .max()
        .unwrap_or_default();
    let heavy = active && t >= 100 && lum >= 80 && (250..=340).contains(&sat);
    let high = active
        && t == 0
        && r.point_curve.len() == 8
        && (20..=35).contains(&dev)
        && (40..=70).contains(&lum)
        && (60..=100).contains(&sat)
        && zones.iter().all(|z| z.brightness == 0);
    let compact = !active
        && t == 0
        && r.point_curve.len() == 5
        && (8..=14).contains(&dev)
        && lum <= 10
        && (100..=120).contains(&sat);
    let stage = matches!(requested, "color-stage-soft" | "color-stage-balanced");
    let mode = if stage || requested.is_empty() || requested == "auto" {
        if heavy {
            "basic-soft"
        } else if high || compact {
            "pointcurve-soft"
        } else {
            "tone-hsl-soft"
        }
    } else {
        requested
    };
    match mode {
        "basic-soft" | "tone-soft" => basic(r, 0.8),
        "tone-hsl-soft" => {
            basic(r, 0.8);
            luma(r, 0.8)
        }
        "hsl-luma-soft" => luma(r, 0.85),
        "hsl-luma-strong" => luma(r, 0.75),
        "pointcurve-soft" => {
            if high {
                points(r, 0.85, false)
            } else if compact {
                basic(r, 0.8);
                luma(r, 0.8)
            }
            points(r, 0.5, true)
        }
        "hsl-color-restore" if !active && t == 0 && lum <= 15 && (90..=150).contains(&sat) => {
            r.exposure = (r.exposure - 0.18).clamp(-5., 5.);
            r.saturation = (r.saturation + 12).min(100);
            for c in r.colors_mut() {
                c.saturation = scale(c.saturation, 1.15)
            }
        }
        "heavy-flexible-color" if heavy => {
            r.exposure = (r.exposure - 0.24).clamp(-5., 5.);
            basic(r, 0.45);
            luma(r, 0.9);
            for c in [&mut r.green, &mut r.aqua, &mut r.blue] {
                c.hue = (c.hue - 10).max(-100)
            }
            if let Some(cg) = &mut r.color_grading {
                cg.blending = 100;
                for z in [&mut cg.highlights, &mut cg.midtone, &mut cg.shadows] {
                    if *z != Default::default() {
                        z.hue = (z.hue + 55).rem_euclid(360)
                    }
                }
            }
        }
        "hsl-color-restore" | "heavy-flexible-color" => notices.push(format!(
            "XMP visual calibration skipped: {mode} selector did not match recipe traits"
        )),
        _ => notices.push(format!(
            "XMP visual calibration skipped: unknown mode {mode:?}"
        )),
    }
    if !stage {
        return false;
    }
    let usable = r.parametric() == [0; 4]
        && r.point_curve_red.is_empty()
        && r.point_curve_green.is_empty()
        && r.point_curve_blue.is_empty();
    let sliders = usable && r.point_curve.is_empty() && tone(r) > 0;
    if sliders {
        for c in r.colors_mut() {
            c.hue = scale(c.hue, 0.5)
        }
        if requested == "color-stage-balanced" {
            luma(r, 0.5)
        }
    }
    let master = usable
        && tone(r) == 0
        && r.point_curve.len() >= 2
        && r.point_curve.iter().any(|p| p.input != p.output);
    if !sliders && !master {
        notices.push(
            "XMP color-stage-soft selector did not match; current auto calibration retained".into(),
        );
    }
    master
}
