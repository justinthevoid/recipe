//! Fixed positive powers used repeatedly on a bounded inverse chart.
//! Split the mantissa into 128 bins. Around each midpoint |x/m-1| <=
//! 1/256, so the sixth-order binomial expansion is accurate to roundoff.
use std::sync::LazyLock;
pub(crate) struct Power {
    exponent: f64,
    coefficients: [f64; 6],
    table: Vec<(f64, f64)>,
}
impl Power {
    pub(crate) fn new(exponent: f64) -> Self {
        let mut c = 1.;
        let coefficients = std::array::from_fn(|i| {
            c *= (exponent - i as f64) / (i + 1) as f64;
            c
        });
        let table = (0..11 * 128)
            .map(|i| {
                let m = f64::from_bits(((1014 * 128 + i) << 45) + (1 << 44));
                (1. / m, m.powf(exponent))
            })
            .collect();
        Self {
            exponent,
            coefficients,
            table,
        }
    }
    #[inline(always)]
    pub(crate) fn at(&self, x: f64) -> f64 {
        let i = ((x.to_bits() >> 45) as usize).wrapping_sub(1014 * 128);
        let Some(&(inv, y)) = self.table.get(i) else {
            return x.powf(self.exponent);
        };
        let t = x * inv - 1.;
        let [a, b, c, d, e, f] = self.coefficients;
        y * (1. + t * (a + t * (b + t * (c + t * (d + t * (e + t * f))))))
    }
}
pub(crate) static SRGB: LazyLock<Power> = LazyLock::new(|| Power::new(2.4));
pub(crate) static ROOT: LazyLock<Power> = LazyLock::new(|| Power::new(1. / 3.));

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accuracy() {
        for p in [2.4, 1. / 3., 1.007083773612976, 1. / 1.007083773612976] {
            let table = Power::new(p);
            for i in 0..=65536 {
                let x = i as f64 / 32768.;
                assert!((table.at(x) - x.powf(p)).abs() < 8e-15)
            }
        }
    }
}
