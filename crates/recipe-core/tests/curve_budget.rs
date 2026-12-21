#![forbid(unsafe_code)]
use recipe_core::{UniversalRecipe, models::ToneCurvePoint as Point, xmp};

#[test]
fn preserves_authored_knots_and_caps_dense_curves() {
    let points: Vec<_> = (0..256)
        .map(|input| Point {
            input,
            output: 255 * (1 - input % 2),
        })
        .collect();
    for n in [7, 16, 17, 256] {
        let got = xmp::simplify(&points[..n]);
        assert_eq!(got.len(), n.min(16));
        assert_eq!(got[0], points[0]);
        assert_eq!(got.last(), Some(&points[n - 1]));
        assert!(got.windows(2).all(|pair| pair[0].input < pair[1].input));
        if n <= 16 {
            assert_eq!(got, points[..n]);
        }
    }
    let recipe = UniversalRecipe {
        point_curve: [
            (0, 12),
            (11, 10),
            (30, 30),
            (65, 65),
            (125, 125),
            (203, 203),
            (255, 255),
        ]
        .into_iter()
        .map(|(input, output)| Point { input, output })
        .collect(),
        ..Default::default()
    };
    assert_eq!(
        xmp::parse(&xmp::generate(&recipe).unwrap())
            .unwrap()
            .point_curve,
        recipe.point_curve
    );
}
