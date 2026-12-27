use super::{KNOTS, PI, Rgb, UniversalRecipe, Vector, from_fn, np3};
use crate::{
    lut::v5::{Look, Patch},
    models::ToneCurvePoint,
    xmp,
};

struct Curve {
    x: Vec<f64>,
    y: Vec<f64>,
    m: Vec<f64>,
}
/// A limited one-sided slope for the first or last knot.
fn endpoint(h0: f64, h1: f64, d0: f64, d1: f64) -> f64 {
    let v = ((2. * h0 + h1) * d0 - h0 * d1) / (h0 + h1);
    if v * d0 <= 0. {
        0.
    } else if d0 * d1 < 0. && v.abs() > 3. * d0.abs() {
        3. * d0
    } else {
        v
    }
}
impl Curve {
    fn new(p: &[ToneCurvePoint]) -> Result<Self, String> {
        let n = p.len();
        if n == 1 || n > 256 {
            return Err("expected 2..256 curve points".into());
        }
        let x: Vec<_> = p.iter().map(|v| v.input as f64 / 255.).collect();
        let y: Vec<_> = p.iter().map(|v| v.output as f64 / 255.).collect();
        let mut m = vec![0.; n];
        if n > 1 {
            let h: Vec<_> = x.windows(2).map(|w| w[1] - w[0]).collect();
            if h.iter().any(|&v| v <= 0.) {
                return Err("curve inputs must strictly increase".into());
            }
            let d: Vec<_> = y
                .windows(2)
                .zip(&h)
                .map(|(w, a)| (w[1] - w[0]) / a)
                .collect();
            if n == 2 {
                m.fill(d[0])
            } else {
                m[0] = endpoint(h[0], h[1], d[0], d[1]);
                m[n - 1] = endpoint(h[n - 2], h[n - 3], d[n - 2], d[n - 3]);
                for i in 1..n - 1 {
                    if d[i - 1] * d[i] > 0. {
                        let (a, b) = (2. * h[i] + h[i - 1], h[i] + 2. * h[i - 1]);
                        m[i] = (a + b) / (a / d[i - 1] + b / d[i])
                    }
                }
            }
        }
        Ok(Self { x, y, m })
    }
    fn at(&self, u: f64) -> f64 {
        if self.x.is_empty() {
            return u;
        }
        let j = self.x.partition_point(|&x| x < u);
        if j == 0 {
            return self.y[0];
        }
        if j == self.x.len() {
            return self.y[j - 1];
        }
        let i = j - 1;
        let h = self.x[j] - self.x[i];
        let b = (u - self.x[i]) / h;
        let a = 1. - b;
        (a * a * (1. + 2. * b) * self.y[i]
            + b * b * (1. + 2. * a) * self.y[j]
            + a * b * h * (a * self.m[i] - b * self.m[j]))
            .clamp(0., 1.)
    }
}

pub(super) struct Features {
    pub input: UniversalRecipe,
    pub z: [f64; 107],
    meta: Result<[f64; 16], String>,
    absolute_wb: [i64; 2],
    transferred: UniversalRecipe,
    prior: Box<Look>,
    curves: [Curve; 4],
    profile: [f64; 4],
    wb: Rgb,
    tone: [f64; 5],
    param: [f64; 4],
    detail: Rgb,
    vignette: [f64; 2],
    color: [f64; 2],
    primary: [Rgb; 2],
    hsl: [[f64; 8]; 3],
    grade: [Rgb; 4],
    balance: f64,
    blend: f64,
}
fn unit(v: i64) -> f64 {
    v as f64 / 100.
}
struct Columns<const N: usize> {
    row: [f64; N],
    n: usize,
}
impl<const N: usize> Columns<N> {
    fn new() -> Self {
        Self { row: [0.; N], n: 0 }
    }
    fn add<const L: usize>(&mut self, k: f64, v: [f64; L]) {
        for a in v {
            self.row[self.n] = a * k;
            self.n += 1
        }
    }
    fn finish(self) -> [f64; N] {
        assert_eq!(self.n, N);
        self.row
    }
}
impl Features {
    pub(super) fn emulator_input(&self) -> Result<super::emulator::Input, String> {
        let meta = self.meta.clone()?;
        let mut a = [0.; 1102];
        if self.wb[0] > 0. {
            a[0] = 1.;
            a[1] = (1e6 / self.absolute_wb[0] as f64 - 182.) / 35.;
            a[2] = self.absolute_wb[1] as f64 / 25.
        }
        a[3..6].copy_from_slice(&self.primary[0]);
        a[6..9].copy_from_slice(&self.primary[1]);
        a[9] = self.input.exposure;
        a[10..15].copy_from_slice(&self.tone);
        a[15..18].copy_from_slice(&[self.detail[0], self.detail[2], self.detail[1]]);
        a[18..22].copy_from_slice(&self.param);
        a[22..25].copy_from_slice(&meta[..3]);
        for i in 0..3 {
            // The Global wheel moves every zone by the same amount.
            for k in 0..3 {
                a[25 + 3 * i + k] = self.grade[i][k] + self.grade[3][k];
            }
            a[27 + 3 * i] /= 0.6;
            a[34 + 8 * i..42 + 8 * i].copy_from_slice(&self.hsl[i]);
        }
        a[58..60].copy_from_slice(&self.color);
        a[60] = self.balance;
        a[61] = self.blend;
        a[62..64].copy_from_slice(&self.vignette);
        a[64] = meta[3];
        a[65] = meta[4];
        a[66] = unit(self.input.grain_amount);
        a[67..71].copy_from_slice(&self.profile);
        a[71..74].copy_from_slice(&meta[5..8]);
        if self.input.monochrome {
            // The black-and-white mix lightens and darkens the same eight
            // colors, in place of the color luminance sliders.
            a[50..58].copy_from_slice(&meta[8..]);
        }
        for (i, c) in self.curves.iter().enumerate() {
            for j in 0..257 {
                let u = j as f64 / 256.;
                a[74 + 257 * i + j] = c.at(u) - u;
            }
        }
        Ok(a.map(|v| v as f32 as f64))
    }
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        let (r, extra) = xmp::predictor(data)?;
        let [k, tint, lens, blending, h, s, l] = extra.global;
        let curve = |i, p: &[_]| Curve::new(p).map_err(|e| format!("curve {i}: {e}"));
        let curves = [
            curve(0, &r.point_curve)?,
            curve(1, &r.point_curve_red)?,
            curve(2, &r.point_curve_green)?,
            curve(3, &r.point_curve_blue)?,
        ];
        let transferred = np3::slider_transfer(&r)?;
        let prior = Box::new(Look::new(&transferred, None)?);
        let profile = ["Embedded", "Default Color", "Adobe Standard", ""]
            .map(|v| (r.camera_profile_name == v) as u8 as f64);
        let wb = if k > 0 {
            [1., (k - 5500) as f64 / 1300., tint as f64 / 30.]
        } else {
            [0.; 3]
        };
        let tone = [r.contrast, r.highlights, r.shadows, r.whites, r.blacks].map(unit);
        let param = [
            r.tone_curve_shadows,
            r.tone_curve_darks,
            r.tone_curve_lights,
            r.tone_curve_highlights,
        ]
        .map(unit);
        let detail = [r.clarity, r.dehaze, r.texture].map(unit);
        let vignette = [r.vignette_amount, lens].map(unit);
        let color = [r.saturation, r.vibrance].map(unit);
        let cp = r.camera_profile;
        let primary = [
            [cp.red_hue, cp.green_hue, cp.blue_hue].map(unit),
            [cp.red_saturation, cp.green_saturation, cp.blue_saturation].map(unit),
        ];
        let colors = r.colors();
        let hsl = [
            colors.map(|v| unit(v.hue)),
            colors.map(|v| unit(v.saturation)),
            colors.map(|v| unit(v.luminance)),
        ];
        let g = r.color_grading.unwrap_or_default();
        let balance = unit(g.balance);
        let blend = unit(blending);
        let grade = [
            g.shadows,
            g.midtone,
            g.highlights,
            crate::models::ColorGradingZone {
                hue: h,
                chroma: s,
                brightness: l,
            },
        ]
        .map(|v| {
            let (s, c) = (v.hue as f64 * PI / 180.).sin_cos();
            [
                c * unit(v.chroma),
                s * unit(v.chroma),
                0.6 * unit(v.brightness),
            ]
        });
        let mut z = Columns::new();
        z.add(1., [2., 2.4 * wb[0], wb[1], wb[2], 3. * r.exposure]);
        z.add(1., profile);
        z.add(2., tone);
        z.add(1., param);
        z.add(1.4, detail);
        z.add(1., vignette);
        for c in &curves {
            for j in 0..10 {
                let u = 0.025 + 0.95 * j as f64 / 9.;
                z.add(5., [c.at(u) - u])
            }
        }
        z.add(2., color);
        for v in primary {
            z.add(1., v)
        }
        for v in hsl {
            z.add(0.48, v)
        }
        for v in grade {
            z.add(2., v)
        }
        Ok(Self {
            input: r,
            meta: extra.emulator,
            absolute_wb: [k, tint],
            z: z.finish(),
            transferred,
            prior,
            curves,
            profile,
            wb,
            tone,
            param,
            detail,
            vignette,
            color,
            primary,
            hsl,
            grade,
            balance,
            blend,
        })
    }

    /// Whether the preset leaves no color, also when it does so with the
    /// eight color sliders. A tint from color grading doesn't count: the
    /// camera applies Saturation after it, so the choice is gray or full color.
    pub fn gray(&self) -> bool {
        self.input.is_gray() || self.hsl[1] == [-1.; 8]
    }

    pub fn origin(&self) -> Vector {
        let r = &self.transferred;
        let mut v = [0.; 51];
        v[..6].copy_from_slice(
            &[
                r.highlights,
                r.shadows,
                r.contrast,
                r.whites,
                r.blacks,
                r.saturation,
            ]
            .map(|v| v as f64),
        );
        for (i, c) in r.colors().iter().enumerate() {
            v[6 + i] = c.hue as f64;
            v[14 + i] = c.saturation as f64;
            v[22 + i] = c.luminance as f64
        }
        let g = r.color_grading.unwrap_or_default();
        for (i, z) in [g.shadows, g.midtone, g.highlights].into_iter().enumerate() {
            let j = [30, 35, 32][i];
            v[j] = z.hue as f64;
            v[j + 1] = z.chroma as f64;
            v[37 + i] = z.brightness as f64;
        }
        v[34] = g.balance as f64;
        v[40] = g.blending as f64;
        v[41..].copy_from_slice(&KNOTS.map(f64::from));
        v
    }

    pub fn row(&self, row: [f64; 13]) -> [f64; 241] {
        let x = [row[0], row[1], row[2]];
        let a = [row[3], row[4], row[5]];
        let r = row[6];
        let d = &row[7..];
        let y = 0.299 * a[0] + 0.587 * a[1] + 0.114 * a[2];
        let chroma = a.map(|c| c - y);
        let spread = a[0].max(a[1]).max(a[2]) - a[0].min(a[1]).min(a[2]);
        let z = y - 0.5;
        let light = 4. * y * (1. - y);
        let mut g = Columns::new();
        g.add(0.06, [1., y, z * z]);
        g.add(0.1, chroma);
        for v in self.profile {
            g.add(0.03 * v, [light, z, spread])
        }
        for v in self.wb {
            g.add(0.06 * v, [y, light, z * light, spread])
        }
        let ev = self.input.exposure;
        g.add(0.20 * ev, [y, light, z * light, d[4]]);
        let weights = [
            z * light,
            y * y * (1. - y),
            y * (1. - y) * (1. - y),
            y * y,
            (1. - y) * (1. - y),
        ];
        for (v, w) in self.tone.into_iter().zip(weights) {
            g.add(0.12 * v, [3. * w, light, z, spread, d[3], d[1]])
        }
        for (i, v) in self.param.iter().enumerate() {
            let h = (y - (i as f64 + 0.5) / 4.) / 0.22;
            g.add(0.055 * v, [(-h * h).exp(), light, z])
        }
        for v in self.detail {
            g.add(
                0.15 * v,
                [light, z, d[0] * 4., d[2] * 4., d[4] * 4., d[5], spread],
            )
        }
        for v in self.vignette {
            g.add(0.12 * v, [r * y, r * r * y, r * light])
        }
        let t = self.tone;
        let yp = (y
            + 0.24 * ev * light
            + 0.48 * t[0] * z * light
            + 0.33 * (t[1] * y + t[2] * (1. - y)) * light
            + 0.15 * (t[3] * y * y + t[4] * (1. - y) * (1. - y)))
            .clamp(0., 1.);
        let master = &self.curves[0];
        for (l, u) in [(y, a), (yp, a.map(|v| (v + (yp - y)).clamp(0., 1.)))] {
            g.add(master.at(l) - l, [1., light]);
            let mapped = u.map(|v| master.at(v));
            g.add(1., from_fn::<_, 3, _>(|i| mapped[i] - u[i]));
            for src in [u, mapped] {
                g.add(
                    1.,
                    from_fn::<_, 3, _>(|i| self.curves[1 + i].at(src[i]) - src[i]),
                )
            }
        }
        for v in self.color {
            g.add(v, chroma);
            g.add(v * spread, chroma);
            g.add(0.1 * v, [spread])
        }
        for v in self.primary {
            for w in [1., light] {
                g.add(w, from_fn::<_, 3, _>(|i| chroma[i] * v[i]))
            }
            g.add(0.4, from_fn::<_, 3, _>(|i| chroma[i].abs() * v[i]))
        }
        let hue = (3f64.sqrt() * (a[1] - a[2])).atan2(2. * a[0] - a[1] - a[2]);
        let sectors = [0., 30., 60., 120., 180., 240., 285., 325.]
            .map(|deg| (6. * ((hue - deg * PI / 180.).cos() - 1.)).exp());
        let total: f64 = sectors.iter().sum();
        for v in self.hsl {
            let local = sectors.iter().zip(v).map(|(w, v)| w * v).sum::<f64>() / total;
            g.add(local, chroma);
            g.add(0.4 * local, [spread]);
            g.add(0.2, [chroma[0] * v[0], chroma[1] * v[3], chroma[2] * v[5]])
        }
        let bias = (yp + 0.22 * self.balance).clamp(0., 1.);
        for (zone, w) in self.grade.into_iter().zip([
            (1. - bias) * (1. - bias),
            4. * bias * (1. - bias),
            bias * bias,
            1.,
        ]) {
            for v in zone {
                g.add(0.09 * v, [w, light, w * light, self.blend * w, light * z])
            }
        }
        let q = self.prior.at(&Patch::new(x));
        g.add(0.35, from_fn::<_, 3, _>(|i| q[i] - x[i]));
        g.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ColorGrading, ColorGradingZone};

    fn packet(attrs: &str) -> Vec<u8> {
        format!(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:RDF><rdf:Description {attrs}/></rdf:RDF></x:xmpmeta>"#).into_bytes()
    }

    #[test]
    fn v5_monochrome() {
        for (attrs, want) in [
            (r#"crs:ConvertToGrayscale="True""#, 1.),
            (r#"crs:ConvertToGrayscale="1" crs:GrayMixerRed="0""#, 1.),
            (
                r#"crs:ConvertToGrayscale="False" crs:GrayMixerBlue="-12""#,
                0.,
            ),
            (r#"crs:GrayMixerBlue="-12""#, 1.),
            (r#"crs:GrayMixerBlue="0""#, 0.),
        ] {
            let f = Features::parse(&packet(attrs)).unwrap();
            assert_eq!(f.emulator_input().unwrap()[65], want, "{attrs}");
        }
    }

    #[test]
    fn v5_unsupported_settings() {
        for (attrs, want) in [
            (
                r#"crs:ColorGradeGlobalHue="80" crs:ColorGradeGlobalSat="0""#,
                None,
            ),
            (
                r#"crs:ConvertToGrayscale="unknown""#,
                Some("invalid ConvertToGrayscale"),
            ),
        ] {
            let f = Features::parse(&packet(attrs)).expect("v3 should still accept these settings");
            assert_eq!(f.emulator_input().err().as_deref(), want, "{attrs}");
        }
    }

    #[test]
    fn v5_global_grading() {
        let f = Features::parse(&packet(
            r#"crs:ColorGradeGlobalHue="90" crs:ColorGradeGlobalSat="20" crs:ColorGradeGlobalLum="-5"
            crs:SplitToningShadowHue="0" crs:SplitToningShadowSaturation="10" crs:ColorGradeMidtoneLum="15""#,
        ))
        .unwrap();
        let a = f.emulator_input().unwrap();
        let want = [0.1, 0.2, -0.05, 0., 0.2, 0.1, 0., 0.2, -0.05];
        for (got, want) in a[25..34].iter().zip(want) {
            assert!((got - want).abs() < 1e-7, "got {got}, want {want}");
        }
    }

    #[test]
    fn reject_grading_before_transfer_or_fixed_point_math() {
        for n in [101, 516222, i32::MAX as i64, i64::MAX, i64::MIN, -101] {
            let data = packet(&format!(
                r#"crs:ColorGradeShadowHue="10" crs:ColorGradeShadowSat="10" crs:ColorGradeShadowLum="{n}""#
            ));
            let msg = format!("shadows: color grading brightness must be -100 to 100, got {n}");
            let want = format!("build recipe: validation errors: [{msg}]");
            assert_eq!(xmp::predictor(&data).unwrap_err(), want);
            let r = UniversalRecipe {
                color_grading: Some(ColorGrading {
                    shadows: ColorGradingZone {
                        brightness: n,
                        ..Default::default()
                    },
                    ..Default::default()
                }),
                ..Default::default()
            };
            assert_eq!(np3::slider_transfer(&r).unwrap_err(), want);
            assert_eq!(Look::new(&r, None).err().unwrap(), msg);
        }
    }

    #[test]
    fn predictor_uses_global_camera_raw_elements() {
        let data = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
                xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:other="urn:other">
            <rdf:RDF><rdf:Description crs:Temperature="5500" other:Tint="100">
                <crs:Temperature>6150</crs:Temperature>
                <crs:VignetteAmount rdf:parseType="Resource"><rdf:value>15</rdf:value></crs:VignetteAmount>
                <crs:ColorGradeGlobalSat>20</crs:ColorGradeGlobalSat>
                <crs:Mask><rdf:Description crs:Temperature="4200" crs:VignetteAmount="70"/></crs:Mask>
            </rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let (_, extra) = xmp::predictor(data.as_bytes()).unwrap();
        assert_eq!(extra.global, [6150, 0, 15, 0, 0, 20, 0]);
        let invalid = data.replace(
            "</rdf:Description>",
            "<crs:ColorGradeShadowHue>361</crs:ColorGradeShadowHue>
             <crs:SplitToningShadowHue>10</crs:SplitToningShadowHue></rdf:Description>",
        );
        assert!(xmp::predictor(invalid.as_bytes()).is_err());
        let two = data.replace("</rdf:RDF>", "<rdf:Description/></rdf:RDF>");
        assert!(xmp::predictor(two.as_bytes()).is_err());
    }

    #[test]
    fn check_every_grading_wheel() {
        for zone in ["Highlight", "Midtone", "Shadow", "Global"] {
            for (key, value) in [
                ("Hue", -1),
                ("Hue", 361),
                ("Sat", -1),
                ("Sat", 101),
                ("Lum", -101),
                ("Lum", 101),
            ] {
                let attr = format!(r#"crs:ColorGrade{zone}{key}="{value}""#);
                assert!(xmp::predictor(&packet(&attr)).is_err(), "{attr}");
            }
        }
        assert!(
            Features::parse(&packet(
                r#"crs:ColorGradeShadowHue="361" crs:SplitToningShadowHue="10""#
            ))
            .is_err()
        );
        Features::parse(&packet(r#"crs:ColorGradeShadowHue="360" crs:ColorGradeShadowSat="100" crs:ColorGradeShadowLum="-100" crs:ColorGradeMidtoneLum="100""#)).unwrap();
    }

    #[test]
    fn curves_interpolate_without_overshoot() {
        let c = |points: &[(i64, i64)]| {
            let points: Vec<_> = (points.iter())
                .map(|&(input, output)| ToneCurvePoint { input, output })
                .collect();
            Curve::new(&points)
        };
        let bent = c(&[(20, 10), (100, 90), (180, 50)]).unwrap();
        // Unequal signed secants. The middle derivative is zero.
        for (x, y) in [
            (0., 10.),
            (60., 67.5),
            (100., 90.),
            (140., 82.5),
            (255., 50.),
        ] {
            assert!((255. * bent.at(x / 255.) - y).abs() < 1e-12, "{x}");
        }
        assert_eq!(c(&[]).unwrap().at(0.3), 0.3);
        assert!(c(&[(0, 0)]).is_err());
        assert!(c(&[(0, 0), (0, 1)]).is_err());
    }

    #[test]
    fn unusable_inputs_are_refused() {
        let curve = |channel: &str, points: &str| {
            let data = String::from_utf8(packet("")).unwrap();
            let node = format!(
                "<rdf:Description><crs:ToneCurvePV2012{channel}><rdf:Seq>{points}</rdf:Seq></crs:ToneCurvePV2012{channel}></rdf:Description>"
            );
            data.replace("<rdf:Description />", &node).into_bytes()
        };
        let same = "<rdf:li>0, 0</rdf:li><rdf:li>0, 1</rdf:li>";
        for (data, want) in [
            (
                curve("", same),
                "curve 0: curve inputs must strictly increase",
            ),
            (
                curve("Blue", same),
                "curve 3: curve inputs must strictly increase",
            ),
            (
                curve("Red", "<rdf:li>0, 0</rdf:li>"),
                "curve 1: expected 2..256 curve points",
            ),
        ] {
            assert_eq!(Features::parse(&data).err().unwrap(), want);
        }
        for attrs in [
            r#"crs:Exposure2012="NaN""#,
            r#"crs:ColorGradeGlobalLum="bad""#,
        ] {
            assert!(Features::parse(&packet(attrs)).is_err());
        }
        // An inherited white balance is not a fixed one.
        for attrs in [
            r#"crs:WhiteBalance="As Shot""#,
            r#"crs:WhiteBalance="Custom" crs:IncrementalTemperature="+5" crs:IncrementalTint="-1""#,
        ] {
            assert_eq!(Features::parse(&packet(attrs)).unwrap().z[1..4], [0.; 3]);
        }
    }

    #[test]
    fn preset_columns() {
        let attrs = r#"crs:Temperature="6150" crs:Tint="-15" crs:Exposure2012="+0.5" crs:CameraProfile="Adobe Standard"
            crs:Contrast2012="-40" crs:Blacks2012="+50" crs:ParametricLights="+8" crs:Dehaze="10" crs:PostCropVignetteAmount="-5" crs:VignetteAmount="15"
            crs:Vibrance="40" crs:Saturation="-30" crs:RedHue="12" crs:BlueSaturation="-20" crs:HueAdjustmentGreen="-30"
            crs:SaturationAdjustmentPurple="50" crs:LuminanceAdjustmentMagenta="-10"
            crs:SplitToningShadowHue="90" crs:SplitToningShadowSaturation="10" crs:ColorGradeMidtoneLum="10"
            crs:SplitToningHighlightHue="180" crs:SplitToningHighlightSaturation="35" crs:ColorGradeGlobalHue="270" crs:ColorGradeGlobalSat="50""#;
        let data = String::from_utf8(packet(attrs)).unwrap();
        let data = data.replace("/></rdf:RDF>", "><crs:ToneCurvePV2012Red><rdf:Seq><rdf:li>0, 255</rdf:li><rdf:li>255, 0</rdf:li></rdf:Seq></crs:ToneCurvePV2012Red></rdf:Description></rdf:RDF>");
        let f = Features::parse(data.as_bytes()).unwrap();
        let mut want = vec![0.; f.z.len()];
        for (i, v) in [
            (0, 2.),
            (1, 2.4),
            (2, 0.5),
            (3, -0.5),
            (4, 1.5),
            (7, 1.),
            (9, -0.8),
            (13, 1.),
            (16, 0.08),
            (19, 0.14),
            (21, -0.05),
            (22, 0.15),
            (63, -0.6),
            (64, 0.8),
            (65, 0.12),
            (70, -0.2),
            (74, -0.144),
            (85, 0.24),
            (94, -0.048),
            (96, 0.2),
            (100, 0.12),
            (101, -0.7),
            (105, -1.),
        ] {
            want[i] = v
        }
        // An inverted red curve.
        for i in 0..10 {
            want[33 + i] = 5. * (1. - 2. * (0.025 + 0.95 * i as f64 / 9.))
        }
        for (i, (got, want)) in f.z.iter().zip(want).enumerate() {
            assert!((got - want).abs() < 1e-12, "column {i}: {got} {want}");
        }
        let row = [
            0.1, 0.2, 0.3, 0.25, 0.25, 0.25, 0.5, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6,
        ];
        let g = f.row(row);
        for (i, want) in [
            (0, 0.06),
            (1, 0.015),
            (12, 0.0225),
            (18, 0.015),
            (30, 0.025),
            (33, 0.05),
            (38, -0.0192),
            (97, -0.00075),
            (100, 0.00225),
            (108, 0.5),
            (111, 0.5),
            (237, 0.),
        ] {
            assert!((g[i] - want).abs() < 1e-12, "column {i}: {} {want}", g[i]);
        }
        assert_ne!(g[238..], [0.; 3], "missing prior");
    }

    #[test]
    fn v5_monochrome_elements() {
        for (body, want) in [
            ("<crs:ConvertToGrayscale>true</crs:ConvertToGrayscale>", 1.),
            // Settings inside a mask belong to the mask.
            (
                r#"<crs:Mask><rdf:Description crs:ConvertToGrayscale="True" crs:ColorGradeGlobalSat="12"/></crs:Mask>"#,
                0.,
            ),
        ] {
            let data = String::from_utf8(packet("")).unwrap();
            let data = data.replace(
                "<rdf:Description />",
                &format!("<rdf:Description>{body}</rdf:Description>"),
            );
            assert!(data.contains(body));
            let f = Features::parse(data.as_bytes()).unwrap();
            assert_eq!(f.emulator_input().unwrap()[65], want, "{body}");
        }
    }
}
