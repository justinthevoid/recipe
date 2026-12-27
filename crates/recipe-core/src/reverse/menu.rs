use super::{KNOTS, Menu, Model, Rgb, fit::*, metric::*};
use crate::lut::v5::Patch;
const ALLOW_TINT: bool = false;
impl Menu {
    /// Ranks finished fits: the mean, a share of the worst colors and a
    /// small price for each camera setting. It sorts the distances.
    fn score(self, ds: &mut [f64]) -> f64 {
        let sum: f64 = ds.iter().sum();
        ds.sort_unstable_by(f64::total_cmp);
        let pos = 0.95 * (ds.len() - 1) as f64;
        let i = pos as usize;
        let p95 = ds[i] + (pos - i as f64) * (ds[(i + 1).min(ds.len() - 1)] - ds[i]);
        let mut score = sum / ds.len() as f64 + 0.18 * p95 + 0.01 * self.thirds.abs() as f64;
        if self.kelvin != 0 {
            score += 0.015
        }
        if self.adl != 0 {
            score += 0.01
        }
        score
    }
    fn weights(self) -> [f64; 15] {
        let mut w = [0.; 15];
        if self.kelvin != 0 {
            let nodes = [4200., 5000., 5600., 6200., 7000.];
            let k = self.kelvin as f64;
            let j = nodes.partition_point(|&v| v < k).clamp(1, 4);
            let t = (1. / k - 1. / nodes[j - 1]) / (1. / nodes[j] - 1. / nodes[j - 1]);
            w[j] = 1. - t;
            w[j + 1] = t;
            if self.tint != 0 {
                let i = if self.tint < 0 { 7 } else { 6 };
                w[i] = self.tint.abs() as f64 / 3.;
                w[3] -= w[i]
            }
        }
        w[if self.thirds < 0 { 8 } else { 9 }] = self.thirds.abs() as f64 / 2.;
        if self.adl > 0 {
            w[9 + self.adl.min(5)] = 1.
        }
        w
    }
}
#[derive(Clone, Copy)]
struct Proposal {
    menu: Menu,
    seed: Vector,
    score: f64,
}
fn best(p: &[Proposal]) -> Proposal {
    p[1..]
        .iter()
        .copied()
        .fold(p[0], |a, b| if b.score < a.score { b } else { a })
}

impl Model {
    pub(super) fn adjust(
        &self,
        x: &[Rgb],
        menu: Menu,
        ix: impl Iterator<Item = usize>,
    ) -> Vec<Rgb> {
        let weights = menu.weights();
        ix.map(|k| {
            let mut shift = [0.; 3];
            for (j, &v) in weights.iter().enumerate() {
                if v != 0. {
                    for (c, d) in self.stops[k][j].iter().enumerate() {
                        shift[c] += v * d
                    }
                }
            }
            std::array::from_fn(|c| ((x[k][c] + 0.05) * shift[c].exp() - 0.05).clamp(0., 1.))
        })
        .collect()
    }

    // Share the 360-patch Jacobian and factorization among menu candidates.
    fn proposals(
        &self,
        f: &mut Fit,
        x: &Points,
        seed: Vector,
        eligible: bool,
    ) -> Result<[Proposal; 5], String> {
        let total = x.colors.len();
        let n = total.min(360);
        let ix: Vec<_> = (0..n).map(|i| i * (total - 1) / (n - 1).max(1)).collect();
        let q = cartesian(seed);
        let (axes, inv) = axes(STORED, q, 4., true);
        let mut res = Vec::with_capacity(axes.len());
        for v in axes {
            let tr = f.transform(&v, false)?;
            res.push(
                ix.iter()
                    .map(|&k| residual(lab(tr.at(&x.patches[k])), f.target[k]))
                    .collect::<Vec<_>>(),
            );
        }
        let mut gram = [[0.; 51]; 51];
        let mut jac = vec![[[0.; 3]; 51]; n];
        for (k, &r) in res[0].iter().enumerate() {
            let weight = (norm(r) + 1.).powf(-0.4);
            for i in STORED {
                for c in 0..3 {
                    jac[k][i][c] = (res[i - 4][k][c] - res[i + 42][k][c]) * inv[i]
                }
                for j in 5..=i {
                    gram[i][j] += weight * dot(jac[k][i], jac[k][j])
                }
            }
            for i in STORED {
                for c in &mut jac[k][i] {
                    *c *= weight
                }
            }
        }
        for i in STORED {
            gram[i][i] = 1.17 * gram[i][i] + 12. / sq(SCALE[i])
        }
        factor(STORED, &mut gram)?;
        let base = f.transform(&seed, false)?;
        let mut rank = |menu: Menu| -> Result<Proposal, String> {
            let shifted = Points::new(self.adjust(&x.colors, menu, ix.iter().copied())).patches;
            let mut b = [0.; 51];
            for (k, p) in shifted.iter().enumerate() {
                let r = residual(lab(base.at(p)), f.target[ix[k]]);
                for i in STORED {
                    b[i] += dot(jac[k][i], r)
                }
            }
            let step = solve(STORED, &gram, b);
            let mut v = q;
            let mut reg = 0.;
            for i in STORED {
                v[i] += step[i];
                reg += sq(step[i] / SCALE[i])
            }
            let seed = discrete(v, true);
            let trial = f.transform(&seed, false)?;
            let (mut sum, mut squares) = (0., 0.);
            for (k, p) in shifted.iter().enumerate() {
                let d = norm(residual(lab(trial.at(p)), f.target[ix[k]]));
                sum += (d + 0.09).sqrt();
                squares += d
            }
            let mut score = raw_loss(sum, squares, n)
                + 0.006 * reg
                + 0.004 * menu.tint.abs() as f64
                + 0.008 * menu.thirds.abs() as f64;
            if menu.kelvin != 0 {
                score += 0.012
            }
            if menu.adl != 0 {
                score += 0.010
            }
            Ok(Proposal { menu, seed, score })
        };
        let default = Menu::default();
        let base = rank(default)?;
        let mut wb = vec![base];
        let mut ev = vec![base];
        let mut adl = vec![base];
        for kelvin in [4200, 4600, 5000, 5300, 5600, 5900, 6200, 6600, 7000] {
            for tint in -3..=3 {
                // Preserve the vetoed comparison set, but never return a hidden tint.
                if eligible && !ALLOW_TINT && tint != 0 {
                    continue;
                }
                wb.push(rank(Menu {
                    kelvin,
                    tint,
                    ..default
                })?)
            }
        }
        let stops = [0, -1, 1, -2, 2];
        let levels = [0, 1, 2, 3, 4, 6];
        for &thirds in &stops[1..] {
            ev.push(rank(Menu { thirds, ..default })?)
        }
        for &a in &levels[1..] {
            adl.push(rank(Menu { adl: a, ..default })?)
        }
        let mut joint = Vec::new();
        for setting in [default, best(&wb[1..]).menu] {
            for thirds in stops {
                for adl in levels {
                    joint.push(rank(Menu {
                        thirds,
                        adl,
                        ..setting
                    })?)
                }
            }
        }
        Ok([base, best(&ev), best(&adl), best(&joint), best(&wb)])
    }

    pub(super) async fn inverse(
        &self,
        x: &[Rgb],
        y: &[Rgb],
        mut initial: Vector,
        absolute: bool,
        gray: bool,
        pool: &super::pool::Pool,
    ) -> Result<(Vector, Menu), String> {
        if gray {
            initial[5] = -100.
        }
        let prior = cartesian(initial);
        let mut f = Fit::new(prior, y);
        if gray {
            // The networks leave color in black and white. Match the light only.
            for t in &mut f.target {
                *t = [t[0], 0., 0.]
            }
        }
        let x = &Points::new(x.to_vec());
        let mut v = f
            .optimize(x, SLIDERS, discrete(prior, false), 18, pool)
            .await?;
        let mut neutral = [0.; 51];
        neutral[..5].copy_from_slice(&v[..5]);
        let ramp = f.transform(&neutral, true)?;
        for (i, k) in KNOTS.iter().enumerate() {
            let p = ramp.at(&Patch::new([*k as f64 / 255.; 3]));
            v[41 + i] = (p[0] + p[1] + p[2]) * 85.
        }
        let seed = f
            .optimize(x, STORED, discrete(cartesian(v), true), 15, pool)
            .await?;
        let eligible = self.policy & (if absolute { 1 } else { 2 }) != 0;
        let mut seen = Vec::new();
        let mut result = None;
        let mut lowest = f64::INFINITY;
        for Proposal { menu, seed, .. } in self.proposals(&mut f, x, seed, eligible)? {
            if seen.contains(&menu) || (menu.kelvin != 0 && !eligible) {
                continue;
            }
            seen.push(menu);
            let adjusted;
            let shifted = if menu == Menu::default() {
                x
            } else {
                adjusted = Points::new(self.adjust(&x.colors, menu, 0..x.colors.len()));
                &adjusted
            };
            let v = f.optimize(shifted, STORED, seed, 8, pool).await?;
            let tr = f.transform(&v, false)?;
            let mut ds: Vec<_> = shifted
                .patches
                .iter()
                .zip(&f.target)
                .map(|(p, &t)| norm(residual(lab(tr.at(p)), t)).sqrt())
                .collect();
            let score = menu.score(&mut ds);
            if score < lowest {
                lowest = score;
                result = Some((v, menu))
            }
        }
        let (mut v, menu) = result.ok_or("no finite camera fit")?;
        if gray {
            v[5] = -100.
        }
        Ok((v, menu))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn final_score() {
        // The mean is 2 and the 95th percentile lies between 3 and 4, at 3.8.
        let plain = Menu::default();
        for (menu, extra) in [
            (plain, 0.),
            (
                Menu {
                    thirds: -2,
                    ..plain
                },
                0.02,
            ),
            (
                Menu {
                    kelvin: 5600,
                    ..plain
                },
                0.015,
            ),
            (Menu { adl: 1, ..plain }, 0.01),
        ] {
            let got = menu.score(&mut [4., 0., 3., 1., 2.]);
            assert!((got - (2. + 0.18 * 3.8 + extra)).abs() < 1e-12, "{got}");
        }
    }

    #[test]
    fn camera_field_order() {
        // Each signed EV response is measured at two thirds of a stop.
        // Code 6 occupies the last row because code 5 is not a choice.
        let menu = |kelvin, tint, thirds, adl| Menu {
            kelvin,
            tint,
            thirds,
            adl,
        };
        for (menu, set) in [
            (menu(0, 0, 0, 0), &[][..]),
            (menu(4200, 0, -1, 1), &[(1, 1.), (8, 0.5), (10, 1.)]),
            (menu(7000, 0, 2, 6), &[(5, 1.), (9, 1.), (14, 1.)]),
            (menu(5600, -3, 0, 2), &[(7, 1.), (11, 1.)]),
            (menu(5600, 3, 0, 4), &[(6, 1.), (13, 1.)]),
        ] {
            let mut want = [0.; 15];
            for &(i, v) in set {
                want[i] = v
            }
            assert_eq!(menu.weights(), want, "{menu:?}");
        }
        // White balance is interpolated in reciprocal kelvin.
        let w = menu(5300, 0, 0, 0).weights();
        assert!((w[2] + w[3] - 1.).abs() < 1e-14);
        assert!((w[2] / 5000. + w[3] / 5600. - 1. / 5300.).abs() < 1e-16);
    }

    #[test]
    fn camera_response() {
        let mut model = Model::load(include_bytes!(
            "../../../../internal/reverse/testdata/mini.bin"
        ))
        .unwrap();
        model.stops = vec![[[0.; 3]; 15]; 2];
        // One positive third selects half the measured log shift.
        model.stops[1][9] = [4_f64.ln(), 0.25_f64.ln(), 4_f64.ln()];
        let x = [[0.1, 0.2, 0.3], [0.4, 0., 0.7]];
        let menu = Menu {
            thirds: 1,
            ..Default::default()
        };
        let got = model.adjust(&x, menu, [1, 0].into_iter());
        for (got, want) in got.into_iter().zip([[0.85, 0., 1.], x[0]]) {
            for (a, b) in got.into_iter().zip(want) {
                assert!((a - b).abs() < 1e-14, "{got:?}");
            }
        }
    }
}
