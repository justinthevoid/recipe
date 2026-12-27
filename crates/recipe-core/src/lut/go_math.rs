//! Go's math functions, where one ulp can change a saved byte.
//! Bounded positive powers for the cube axes follow Go math/pow.go
//! and the amd64 log and FMA exponential evaluation order. One ulp can
//! select a different blender at the inclusive 45-degree hue boundary.
// Copyright 2009, 2010, 2011, 2018 The Go Authors. See GO-LICENSE.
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

// Go math/{sin,trig_reduce,atan,atan2}.go, derived from Cephes. The standard
// library uses the platform's functions, which round some results differently.
// Copyright 1984, 1987, 1989, 1992, 2000 by Stephen L. Moshier.
fn polynomial(x: f64, coefficients: &[u64]) -> f64 {
    let (first, rest) = coefficients.split_first().unwrap();
    rest.iter().fold(f64::from_bits(*first), |sum, c| {
        sum * x + f64::from_bits(*c)
    })
}

/// The octant, made even, and the angle from it, for a finite x >= 0.
fn octant(x: f64) -> (u64, f64) {
    if x >= (1 << 29) as f64 {
        return large_octant(x);
    }
    let j = (x * f64::from_bits(0x3ff45f306dc9c883)) as u64;
    let j = j + j % 2;
    let y = j as f64;
    let z = ((x - y * f64::from_bits(0x3fe921fb40000000)) - y * f64::from_bits(0x3e64442d00000000))
        - y * f64::from_bits(0x3ce8469898cc5170);
    (j % 8, z)
}

/// Payne-Hanek reduction. The digits of 4/pi suffice for any i64 in degrees.
fn large_octant(x: f64) -> (u64, f64) {
    const FOUR_OVER_PI: [u64; 6] = [
        1,
        0x45f306dc9c882a53,
        0xf84eafa3ea69bb81,
        0xb6c52b3278872083,
        0xfca2c757bd778ac3,
        0x6e48dc74849ba5c0,
    ];
    let bits = x.to_bits();
    let position = (bits >> 52) as usize + 61 - 1075;
    let mantissa = u128::from(bits & ((1 << 52) - 1) | 1 << 52);
    let digit = |i: usize| {
        let at = |i: usize| u128::from(FOUR_OVER_PI.get(i).copied().unwrap_or(0));
        let i = position / 64 + i;
        u128::from((((at(i) << 64 | at(i + 1)) << (position % 64)) >> 64) as u64)
    };
    let product = ((digit(0) * mantissa) << 64)
        .wrapping_add(digit(1) * mantissa)
        .wrapping_add((digit(2) * mantissa) >> 64);
    let j = (product >> 125) as u64;
    let high = (product >> 61) as u64;
    let zeros = high.leading_zeros();
    // Go fills the lowest bits from the unshifted product.
    let fraction = u128::from(high) << 64 | u128::from(product as u64);
    let mantissa = (fraction << zeros << 1 >> 76) as u64;
    let z = f64::from_bits((1022 - u64::from(zeros)) << 52 | mantissa);
    let (j, z) = if j % 2 == 1 {
        ((j + 1) % 8, z - 1.)
    } else {
        (j, z)
    };
    (j, z * std::f64::consts::FRAC_PI_4)
}

fn sine(z: f64) -> f64 {
    let zz = z * z;
    let p = polynomial(
        zz,
        &[
            0x3de5d8fd1fd19ccd,
            0xbe5ae5e5a9291f5d,
            0x3ec71de3567d48a1,
            0xbf2a01a019bfdf03,
            0x3f8111111110f7d0,
            0xbfc5555555555548,
        ],
    );
    z + z * zz * p
}

fn cosine(z: f64) -> f64 {
    let zz = z * z;
    let p = polynomial(
        zz,
        &[
            0xbda8fa49a0861a9b,
            0x3e21ee9d7b4e3f05,
            0xbe927e4f7eac4bc6,
            0x3efa01a019c844f5,
            0xbf56c16c16c14f91,
            0x3fa555555555554b,
        ],
    );
    1. - 0.5 * zz + zz * zz * p
}

pub(crate) fn sin(x: f64) -> f64 {
    if x == 0. {
        return x;
    }
    let (j, z) = octant(x.abs());
    let y = if j % 4 == 2 { cosine(z) } else { sine(z) };
    if (x < 0.) != (j > 3) { -y } else { y }
}

pub(crate) fn cos(x: f64) -> f64 {
    let (j, z) = octant(x.abs());
    let y = if j % 4 == 2 { sine(z) } else { cosine(z) };
    if j == 2 || j == 4 { -y } else { y }
}

fn atan(x: f64) -> f64 {
    if x == 0. {
        return x; // Keep the sign of zero.
    }
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
    let series = |x: f64| {
        let z = x * x;
        let p = polynomial(
            z,
            &[
                0xbfec007fa1f72594,
                0xc03028545b6b807a,
                0xc052c08c36880273,
                0xc05eb8bf2d05ba25,
                0xc0503669fd28ec8e,
            ],
        );
        let q = polynomial(
            z,
            &[
                0x3ff0000000000000,
                0x4038dbc45b14603c,
                0x4064a0dd43b8fa25,
                0x407b0e18d2e2be3b,
                0x407e563f13b049ea,
                0x4068519efbbd62ec,
            ],
        );
        x * (z * p / q) + x
    };
    let a = x.abs();
    let y = if a <= 0.66 {
        series(a)
    } else if a > f64::from_bits(0x4003504f333f9de6) {
        FRAC_PI_2 - series(1. / a) + f64::from_bits(0x3c91a62633145c07)
    } else {
        FRAC_PI_4 + series((a - 1.) / (a + 1.)) + f64::from_bits(0x3c81a62633145c07)
    };
    if x < 0. { -y } else { y }
}

/// For finite arguments.
pub(crate) fn atan2(y: f64, x: f64) -> f64 {
    use std::f64::consts::{FRAC_PI_2, PI};
    if y == 0. {
        return if x.is_sign_positive() { 0_f64 } else { PI }.copysign(y);
    }
    if x == 0. {
        return FRAC_PI_2.copysign(y);
    }
    let q = atan(y / x);
    match (x < 0., q <= 0.) {
        (false, _) => q,
        (true, true) => q + PI,
        (true, false) => q - PI,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Results of Go's math package.
    #[test]
    fn trigonometry_matches_go() {
        for (a, b, sine, cosine, angle) in [
            (
                0.3,
                1.,
                0x3fd2e9cd95baba33,
                0x3fe14a280fb5068c,
                0x3fd2a73a661eaf06,
            ),
            (
                3.,
                -2.,
                0x3fc210386db6d55b,
                0xbfdaa22657537205,
                0x400145385fa3af71,
            ),
            (
                -3.1,
                -0.2,
                0xbfa54a0f8298102e,
                0x3fef5cb49577627a,
                0xbffa29dfc4494126,
            ),
            (
                1e10,
                1e17,
                0xbfdf334c7896a4e4,
                0xbfec567c5278afcc,
                0x3e7ad7f29abcaf2f,
            ),
            (
                100.,
                -0.001,
                0xbfe03425b78c4db8,
                0x3feffffef390876c,
                0x3ff92205d09ef188,
            ),
        ] {
            let got = [sin(a), cos(b), atan2(a, b)].map(f64::to_bits);
            assert_eq!(got, [sine, cosine, angle], "{a} {b}");
        }
    }

    /// A quotient that rounds to zero keeps its sign.
    #[test]
    fn atan2_of_tiny_values_matches_go() {
        for (y, x, angle) in [
            (-5e-324, 3., 0x8000000000000000),
            (5e-324, 3., 0),
            (-5e-324, -3., 0x400921fb54442d18),
            (5e-324, -3., 0x400921fb54442d18),
        ] {
            assert_eq!(atan2(y, x).to_bits(), angle, "{y} {x}");
        }
    }
}
