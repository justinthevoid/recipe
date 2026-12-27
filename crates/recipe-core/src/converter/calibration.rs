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
    let plain = r.parametric() == [0; 4]
        && r.point_curve_red.is_empty()
        && r.point_curve_green.is_empty()
        && r.point_curve_blue.is_empty();
    if plain && r.point_curve.is_empty() && tone(r) > 0 {
        for c in r.colors_mut() {
            c.hue = scale(c.hue, 0.5)
        }
        if requested == "color-stage-balanced" {
            luma(r, 0.5)
        }
        return false;
    }
    let refine = plain
        && tone(r) == 0
        && r.point_curve.len() >= 2
        && r.point_curve.iter().any(|p| p.input != p.output);
    if !refine {
        notices.push(
            "XMP color-stage-soft selector did not match; current auto calibration retained".into(),
        )
    }
    refine
}

// Ported from internal/converter/converter_test.go and color_stage_test.go.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::*;

    fn hsl(hue: i64, saturation: i64, luminance: i64) -> ColorAdjustment {
        ColorAdjustment {
            hue,
            saturation,
            luminance,
        }
    }
    fn curve(points: &[(i64, i64)]) -> Vec<ToneCurvePoint> {
        points
            .iter()
            .map(|&(input, output)| ToneCurvePoint { input, output })
            .collect()
    }
    fn run(r: &mut UniversalRecipe, mode: &str) -> (bool, String) {
        let mut notices = Vec::new();
        let refine = apply(r, mode, &mut notices);
        (refine, notices.join("|"))
    }

    #[test]
    fn modes_scale_only_their_settings() {
        // Mode, exposure, contrast, red and blue luminance, blue hue, grading
        // hue, blending, then one point of the curve.
        for (mode, exposure, rest, point) in [
            ("basic-soft", 0., [20, -30, 25, -7, 10, 25], (128, 122)),
            ("tone-hsl-soft", 0., [20, -24, 20, -7, 10, 25], (128, 122)),
            ("tone-soft", 0., [20, -30, 25, -7, 10, 25], (128, 122)),
            ("hsl-luma-soft", 0., [25, -26, 21, -7, 10, 25], (128, 122)),
            ("hsl-luma-strong", 0., [25, -23, 19, -7, 10, 25], (128, 122)),
            ("pointcurve-soft", 0., [25, -30, 25, -7, 10, 25], (192, 201)),
            (
                "heavy-flexible-color",
                -0.24,
                [11, -27, 23, -17, 65, 100],
                (128, 122),
            ),
        ] {
            let mut r = UniversalRecipe {
                contrast: 25,
                highlights: -30,
                shadows: 40,
                whites: 10,
                blacks: -15,
                red: hsl(5, 12, -30),
                blue: hsl(-7, -10, 25),
                yellow: hsl(0, 95, -40),
                green: hsl(0, 85, 20),
                aqua: hsl(0, 75, -15),
                point_curve: curve(&[
                    (0, 0),
                    (16, 4),
                    (32, 12),
                    (48, 24),
                    (64, 46),
                    (80, 65),
                    (96, 83),
                    (112, 101),
                    (128, 122),
                    (160, 166),
                    (192, 210),
                    (224, 242),
                    (255, 255),
                ]),
                color_grading: Some(ColorGrading {
                    highlights: ColorGradingZone {
                        hue: 10,
                        chroma: 8,
                        brightness: -20,
                    },
                    blending: 25,
                    ..Default::default()
                }),
                ..Default::default()
            };
            assert_eq!(run(&mut r, mode), (false, String::new()), "{mode}");
            let cg = r.color_grading.unwrap();
            assert_eq!(r.exposure, exposure, "{mode}");
            assert_eq!(
                [
                    r.contrast,
                    r.red.luminance,
                    r.blue.luminance,
                    r.blue.hue,
                    cg.highlights.hue,
                    cg.blending
                ],
                rest,
                "{mode}"
            );
            assert_eq!(
                (r.red.hue, r.red.saturation, r.blue.saturation),
                (5, 12, -10)
            );
            assert_eq!(cg.midtone, ColorGradingZone::default());
            let at = r.point_curve.iter().find(|p| p.input == point.0).unwrap();
            assert_eq!(at.output, point.1, "{mode}");
        }
    }

    #[test]
    fn color_restore_needs_a_flat_saturated_look() {
        let mut r = UniversalRecipe {
            orange: hsl(0, 34, 0),
            yellow: hsl(-68, 35, 2),
            green: hsl(-94, 25, 0),
            blue: hsl(0, 9, 0),
            color_grading: Some(ColorGrading {
                blending: 50,
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(run(&mut r, "hsl-color-restore").1, "");
        assert_eq!((r.exposure, r.saturation), (-0.18, 12));
        assert_eq!(
            [r.orange, r.yellow, r.green].map(|c| c.saturation),
            [39, 40, 29]
        );

        let miss = UniversalRecipe {
            orange: hsl(0, 34, 40),
            ..Default::default()
        };
        let mut r = miss.clone();
        assert!(
            run(&mut r, "hsl-color-restore")
                .1
                .contains("selector did not match")
        );
        assert_eq!(r, miss);
    }

    #[test]
    fn color_stage_keeps_unsupported_curves() {
        let lifted = curve(&[(0, 8), (255, 255)]);
        let master = UniversalRecipe {
            point_curve: lifted.clone(),
            ..Default::default()
        };
        assert_eq!(
            run(&mut master.clone(), "color-stage-soft"),
            (true, String::new())
        );
        let miss = "XMP color-stage-soft selector did not match; current auto calibration retained";
        for r in [
            UniversalRecipe {
                point_curve: curve(&[(0, 0), (255, 255)]),
                ..Default::default()
            },
            UniversalRecipe {
                point_curve_red: lifted.clone(),
                ..master.clone()
            },
            UniversalRecipe {
                contrast: 20,
                ..master.clone()
            },
            UniversalRecipe {
                tone_curve_shadows: 10,
                ..master.clone()
            },
            UniversalRecipe::default(),
        ] {
            for mode in ["color-stage-soft", "color-stage-balanced"] {
                assert_eq!(run(&mut r.clone(), mode), (false, miss.into()));
            }
        }
    }

    // An old parser bug dropped the first native point.
    #[test]
    fn auto_sees_every_native_point() {
        for (points, count) in [
            (
                &[
                    (1, 8),
                    (40, 30),
                    (80, 76),
                    (120, 130),
                    (180, 187),
                    (255, 255),
                ][..],
                6,
            ),
            (
                &[
                    (0, 5),
                    (24, 14),
                    (48, 25),
                    (76, 60),
                    (98, 90),
                    (123, 130),
                    (154, 170),
                    (220, 236),
                    (255, 255),
                ],
                9,
            ),
        ] {
            let r = |points: &[(i64, i64)]| {
                let mut r = UniversalRecipe {
                    point_curve: curve(points),
                    red: hsl(0, 110, 0),
                    ..Default::default()
                };
                if count == 9 {
                    r.red = hsl(0, 80, 50);
                    r.color_grading = Some(ColorGrading {
                        shadows: ColorGradingZone {
                            hue: 200,
                            chroma: 10,
                            brightness: 0,
                        },
                        ..Default::default()
                    });
                }
                r
            };
            let same = |points: &[(i64, i64)], mode: &str| {
                let (mut auto, mut named) = (r(points), r(points));
                run(&mut auto, "auto");
                run(&mut named, mode);
                auto == named
            };
            assert_eq!(points.len(), count);
            assert!(same(points, "tone-hsl-soft"), "{count} points");
            assert!(same(&points[1..], "pointcurve-soft"), "{count} points");
        }
    }
}
