//! Native NP3 curves in the XMP output: exact points, ignored bytes, densify
//! and flatten. Ported from internal/converter: native_*_test.go, densify_test.go.
#![forbid(unsafe_code)]
#[path = "support/native.rs"]
mod native;

use native::{curved, gamma, point};
use recipe_core::{
    ConvertOptions,
    Format::{Np3, Xmp},
    convert, convert_with_options as with, convert_with_options_report as report, np3, xmp,
};

fn reference() -> ConvertOptions<'static> {
    ConvertOptions {
        disable_xmp_visual_calibration: true,
        preserve_native_curve_points: true,
        ..Default::default()
    }
}

#[test]
fn reference_export_keeps_every_point() {
    let mut extended = 0;
    for (name, data) in curved() {
        let want = np3::parse(&data).unwrap().point_curve;
        let native = np3::inspect_native_curve(&data).unwrap().unwrap();
        let neutral =
            native.input == [0, 255] && native.output == [0, 255] && native.scalar == [1, 0];
        extended += !neutral as usize;
        let (packet, notes) = report(&data, Np3, Xmp, reference()).unwrap();
        let unmapped = if neutral {
            "Nikon's separate 257-sample gamma remains unmapped"
        } else {
            "Nikon's native curve range/scalar controls and separate 257-sample gamma remain unmapped"
        };
        assert_eq!(
            notes,
            format!(
                "Source-curve reference only: original points preserved; {unmapped}; rendered parity is unverified."
            )
        );
        assert_eq!(xmp::parse(&packet).unwrap().point_curve, want, "{name}");
        let plain = ConvertOptions {
            preserve_native_curve_points: false,
            ..reference()
        };
        let packet = with(&data, Np3, Xmp, plain).unwrap();
        assert_eq!(xmp::parse(&packet).unwrap().point_curve, want, "{name}");
    }
    assert_eq!(extended, 4);
}

#[test]
fn reference_export_stops_at_adobes_sixteen_points() {
    let (_, source) = &curved()[0];
    let with_points = |n: usize| {
        let mut data = source.clone();
        let g = gamma(&data);
        data[g + 8] = n as u8;
        for i in 0..n {
            data[g + 9 + 2 * i..][..2].fill((i * 255 / (n - 1)) as u8)
        }
        np3::inspect_native_curve(&data).unwrap().unwrap();
        data
    };
    let packet = with(&with_points(16), Np3, Xmp, reference()).unwrap();
    assert_eq!(xmp::parse(&packet).unwrap().point_curve.len(), 16);
    let e = with(&with_points(17), Np3, Xmp, reference()).unwrap_err();
    assert!(
        e.starts_with("validate np3: source-curve reference export requires a tagged"),
        "{e}"
    );
}

#[test]
fn saved_gamma_ranges_and_scalars_do_not_reach_xmp() {
    let modes: [fn() -> ConvertOptions<'static>; 3] = [
        || ConvertOptions {
            xmp_visual_calibration_mode: "auto",
            ..Default::default()
        },
        || ConvertOptions {
            xmp_visual_calibration_mode: "color-stage-balanced",
            ..Default::default()
        },
        reference,
    ];
    for (name, data) in curved() {
        let g = gamma(&data);
        for options in modes {
            let want = report(&data, Np3, Xmp, options()).unwrap().0;
            // Range and scalar bytes, then samples 0, 128 and 256 of the gamma.
            for at in (2..=7).chain([65, 65 + 256, 65 + 512]) {
                let mut changed = data.clone();
                changed[g + at] ^= 1;
                np3::inspect_native_curve(&changed).unwrap().unwrap();
                assert!(
                    with(&changed, Np3, Xmp, options()).unwrap() == want,
                    "{name} {at}"
                );
            }
        }
    }
    // Tag 0x400, in the two layouts where it is known to be zero.
    for i in [0, 4] {
        let data = curved().swap_remove(i).1;
        let mut changed = data.clone();
        assert_eq!(changed[54..64], [0, 0, 4, 0, 0, 0, 0, 2, 0, 0]);
        changed[62] = 2;
        assert!(convert(&data, Np3, Xmp).unwrap() == convert(&changed, Np3, Xmp).unwrap());
    }
}

#[test]
fn authored_points_reach_xmp() {
    for (i, index, raise) in [(0, 2, 30), (4, 3, 20)] {
        let data = curved().swap_remove(i).1;
        let mut changed = data.clone();
        let at = gamma(&data) + 10 + 2 * index;
        changed[at] += raise;
        for name in ["auto", "color-stage-balanced"] {
            let points = |data: &[u8]| {
                let options = ConvertOptions {
                    xmp_visual_calibration_mode: name,
                    ..Default::default()
                };
                xmp::parse(&with(data, Np3, Xmp, options).unwrap())
                    .unwrap()
                    .point_curve
            };
            let mut want = points(&data);
            want[index].output += raise as i64;
            assert_eq!(points(&changed), want);
        }
    }
}

#[test]
fn densify_writes_sixteen_points_and_flatten_wins() {
    let data = include_bytes!("../../../internal/formats/np3/testdata/densify-curves-input.np3");
    let authored = np3::parse(data).unwrap().point_curve;
    let run = |flatten_curves, densify_curves| {
        let options = ConvertOptions {
            flatten_curves,
            densify_curves,
            ..Default::default()
        };
        String::from_utf8(with(data, Np3, Xmp, options).unwrap()).unwrap()
    };
    let points = |text: &str| xmp::parse(text.as_bytes()).unwrap().point_curve;
    assert_eq!(points(&run(false, false)).len(), authored.len());
    let dense = points(&run(false, true));
    assert_eq!(dense.len(), 16);
    assert!(dense.iter().zip(0..).all(|(p, i)| p.input == i * 17));
    assert_eq!((dense[0], dense[15]), (point(0, 0), point(255, 255)));
    for both in [false, true] {
        let text = run(true, both);
        assert!(!text.contains("ToneCurvePV2012"));
        // Lightroom shows a parametric curve with all splits at 0 as fog.
        let r = xmp::parse(text.as_bytes()).unwrap();
        assert_eq!(
            [
                r.tone_curve_shadow_split,
                r.tone_curve_midtone_split,
                r.tone_curve_highlight_split
            ],
            [25, 50, 75]
        );
    }
}
