//! Wheel quantization follows Go math/sincos.go, sin.go, atan.go and
//! atan2.go (Copyright 2009 The Go Authors, see GO-LICENSE). Only the
//! bounded wheel domain is needed. Equal-radius perturbations often land
//! exactly half way between integer degrees, so a single ulp affects a step.
use std::f64::consts::PI;
pub(super) fn sin_cos(x: f64) -> (f64, f64) {
    if x == 0. {
        return (x, 1.);
    }
    let j = (x * (4. / PI)) as usize;
    let even = j + (j & 1);
    let y = even as f64;
    let z = ((x - y * f64::from_bits(0x3fe921fb40000000)) - y * f64::from_bits(0x3e64442d00000000))
        - y * f64::from_bits(0x3ce8469898cc5170);
    let w = z * z;
    let poly = |coefficients: [u64; 6]| {
        coefficients
            .into_iter()
            .map(f64::from_bits)
            .reduce(|a, b| a * w + b)
            .unwrap()
    };
    let s = z + z
        * w
        * poly([
            0x3de5d8fd1fd19ccd,
            0xbe5ae5e5a9291f5d,
            0x3ec71de3567d48a1,
            0xbf2a01a019bfdf03,
            0x3f8111111110f7d0,
            0xbfc5555555555548,
        ]);
    let c = 1. - 0.5 * w
        + w * w
            * poly([
                0xbda8fa49a0861a9b,
                0x3e21ee9d7b4e3f05,
                0xbe927e4f7eac4bc6,
                0x3efa01a019c844f5,
                0xbf56c16c16c14f91,
                0x3fa555555555554b,
            ]);
    match even & 7 {
        0 => (s, c),
        2 => (c, -s),
        4 => (-s, -c),
        _ => (-c, s),
    }
}
pub(super) fn atan2(y: f64, x: f64) -> f64 {
    if x == 0. || y == 0. {
        return y.atan2(x);
    }
    let atan = |x: f64| {
        let z = x * x;
        let p = (((-0.8750608600031904 * z - 16.157537187333652) * z - 75.00855792314705) * z
            - 122.88666844901361)
            * z
            - 64.85021904942025;
        let q = ((((z + 24.858464901423062) * z + 165.02700983169885) * z + 432.88106049129027)
            * z
            + 485.3903996359137)
            * z
            + 194.5506571482614;
        x * (z * p / q) + x
    };
    let u = (y / x).abs();
    const TAIL: f64 = 6.123233995736766e-17;
    let a = if u <= 0.66 {
        atan(u)
    } else if u > 2.414213562373095 {
        PI / 2. - atan(1. / u) + TAIL
    } else {
        PI / 4. + atan((u - 1.) / (u + 1.)) + 0.5 * TAIL
    };
    let q = a.copysign(y / x);
    if x >= 0. {
        q
    } else if q <= 0. {
        q + PI
    } else {
        q - PI
    }
}
