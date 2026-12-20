//! Bounded positive powers for the cube axes, following Go math/pow.go
//! and the amd64 log and FMA exponential evaluation order. One ulp can
//! select a different blender at the inclusive 45-degree hue boundary.
// Copyright 2009, 2010, 2011 The Go Authors. See GO-LICENSE.
// Logarithm constants and algorithm
// Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
// Developed at SunPro, a Sun Microsystems, Inc. business.
// Permission to use, copy, modify, and distribute this
// software is freely granted, provided that this notice
// is preserved.
fn log(x: f64) -> f64 {
    let bits = x.to_bits();
    let mut k = ((bits >> 52) as i32 - 1022) as f64;
    let mut f = f64::from_bits((bits & ((1 << 52) - 1)) | (1022 << 52));
    if f < std::f64::consts::FRAC_1_SQRT_2 {
        f *= 2.;
        k -= 1.
    }
    f -= 1.;
    let s = f / (2. + f);
    let z = s * s;
    let w = z * z;
    let [a, b, c, d, e, g, h] = [
        0x3fe5555555555593,
        0x3fd999999997fa04,
        0x3fd2492494229359,
        0x3fcc71c51d8e78af,
        0x3fc7466496cb03de,
        0x3fc39a09d078c69f,
        0x3fc2f112df3e5244,
    ]
    .map(f64::from_bits);
    let r = z * (a + w * (c + w * (e + w * h))) + w * (b + w * (d + w * g));
    let half = 0.5 * f * f;
    k * f64::from_bits(0x3fe62e42fee00000)
        - ((half - (s * (half + r) + k * f64::from_bits(0x3dea39ef35793c76))) - f)
}
// Go uses the portable math/exp.go polynomial on wasm. The amd64
// implementation below relies on FMA and rounds some hue weights differently.
// Copyright (C) 2004 by Sun Microsystems, Inc. All rights reserved.
// Permission to use, copy, modify, and distribute this
// software is freely granted, provided that this notice
// is preserved.
#[cfg(target_arch = "wasm32")]
pub(super) fn exp(x: f64) -> f64 {
    let k = (x * std::f64::consts::LOG2_E).round();
    let hi = x - k * f64::from_bits(0x3fe62e42fee00000);
    let lo = k * f64::from_bits(0x3dea39ef35793c76);
    let [a, b, c, d, e] = [
        0x3fc5555555555555,
        0xbf66c16c16bebd93,
        0x3f11566aaf25de2c,
        0xbebbbd41c5d26bf1,
        0x3e66376972bea4d0,
    ]
    .map(f64::from_bits);
    let r = hi - lo;
    let t = r * r;
    let p = r - t * (a + t * (b + t * (c + t * (d + t * e))));
    (1. - ((lo - r * p / (2. - p)) - hi)) * 2f64.powi(k as i32)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn exp(x: f64) -> f64 {
    let k = (x * std::f64::consts::LOG2_E).round_ties_even();
    let u = (-k).mul_add(0.693147180559663, x);
    let t = (-k).mul_add(2.8235290563031577e-13, u) / 16.;
    let mut p = 1f64 / 40320.;
    for d in [5040., 720., 120., 24., 6., 2., 1.] {
        p = p.mul_add(t, 1. / d)
    }
    let mut a = t * p;
    for _ in 0..3 {
        a *= 2. + a
    }
    a.mul_add(2. + a, 1.) * 2f64.powi(k as i32)
}
pub(super) fn pow(x: f64, y: f64) -> f64 {
    if x == 0. || x == 1. {
        return x;
    }
    if y == 0.5 {
        return x.sqrt();
    }
    if y == -0.5 {
        return 1. / x.sqrt();
    }
    let n = y.abs().trunc() + if y.abs().fract() > 0.5 { 1. } else { 0. };
    let a = exp((y.abs() - n) * log(x)) * x.powi(n as i32);
    if y < 0. { 1. / a } else { a }
}

// Go math/sin.go, derived from Cephes.
// Copyright 1984, 1987, 1989, 1992, 2000 by Stephen L. Moshier.
// Only the first quadrant is needed for the blender's hue weights.
pub(super) fn cos_quadrant(x: f64) -> f64 {
    let (z, coefficients) = if x * std::f64::consts::FRAC_2_PI >= 0.5 {
        let z = ((x - 2. * f64::from_bits(0x3fe921fb40000000))
            - 2. * f64::from_bits(0x3e64442d00000000))
            - 2. * f64::from_bits(0x3ce8469898cc5170);
        (
            z,
            [
                0x3de5d8fd1fd19ccd,
                0xbe5ae5e5a9291f5d,
                0x3ec71de3567d48a1,
                0xbf2a01a019bfdf03,
                0x3f8111111110f7d0,
                0xbfc5555555555548,
            ],
        )
    } else {
        (
            x,
            [
                0xbda8fa49a0861a9b,
                0x3e21ee9d7b4e3f05,
                0xbe927e4f7eac4bc6,
                0x3efa01a019c844f5,
                0xbf56c16c16c14f91,
                0x3fa555555555554b,
            ],
        )
    };
    let zz = z * z;
    let p = coefficients
        .into_iter()
        .fold(0., |a, c| a * zz + f64::from_bits(c));
    if z < 0. {
        -(z + z * zz * p)
    } else {
        1. - 0.5 * zz + zz * zz * p
    }
}
