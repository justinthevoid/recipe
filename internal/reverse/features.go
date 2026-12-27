// Package reverse converts a Lightroom preset using a numerical model supplied
// by the caller. It contains no training presets.
package reverse

import (
	"fmt"
	"math"

	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/formats/xmp"
	"github.com/justinthevoid/recipe/internal/lut/v5"
	"github.com/justinthevoid/recipe/internal/models"
)

const (
	PresetWidth = 107
	ChartWidth  = 241
)

type rgb = [3]float64

// Features contains one preset vector Z and the terms shared by all
// reference rows G. The column contract is in docs/reverse-model.md.
type Features struct {
	Z              [PresetWidth]float64
	input          *xmp.PredictorInput
	transferred    *models.UniversalRecipe
	prior          *v5.Look
	curves         [4]curve
	profile        [4]float64
	wb             rgb
	tone           [5]float64
	param          [4]float64
	detail         [3]float64
	vignette       [2]float64
	color          [2]float64
	primary        [2]rgb
	hsl            [3][8]float64
	grade          [4]rgb
	balance, blend float64
}

// gray says whether the preset leaves no color, also when it does so with
// the eight color sliders. A tint from color grading doesn't count: the
// camera applies Saturation after it, so the choice is gray or full color.
func (f *Features) gray() bool {
	return f.input.IsGray() || f.hsl[1] == [8]float64{-1, -1, -1, -1, -1, -1, -1, -1}
}

func clip(x float64) float64 { return min(1, max(0, x)) }
func unit(i int) float64     { return float64(i) / 100 }

func Parse(data []byte) (*Features, error) {
	r, err := xmp.ParsePredictor(data)
	if err != nil {
		return nil, err
	}
	f := &Features{input: r}
	for i, p := range [][]models.ToneCurvePoint{r.PointCurve, r.PointCurveRed, r.PointCurveGreen, r.PointCurveBlue} {
		f.curves[i], err = newCurve(p)
		if err != nil {
			return nil, fmt.Errorf("curve %d: %w", i, err)
		}
	}
	// The last three regressors use the normal slider transfer before
	// replacing those controls with the model output. Never fit on a
	// pre-existing stored curve or synthesize a second copy of its tone.
	transferred, err := np3.SliderTransfer(*r.UniversalRecipe)
	if err != nil {
		return nil, err
	}
	f.prior, err = v5.Prepare(transferred, nil)
	f.transferred = transferred
	if err != nil {
		return nil, err
	}
	for i, p := range []string{"Embedded", "Default Color", "Adobe Standard", ""} {
		if r.CameraProfileName == p {
			f.profile[i] = 1
		}
	}
	if r.Kelvin > 0 {
		f.wb = rgb{1, float64(r.Kelvin-5500) / 1300, float64(r.AbsoluteTint) / 30}
	}
	f.tone = [5]float64{unit(r.Contrast), unit(r.Highlights), unit(r.Shadows), unit(r.Whites), unit(r.Blacks)}
	f.param = [4]float64{unit(r.ToneCurveShadows), unit(r.ToneCurveDarks), unit(r.ToneCurveLights), unit(r.ToneCurveHighlights)}
	f.detail = rgb{unit(r.Clarity), unit(r.Dehaze), unit(r.Texture)}
	f.vignette = [2]float64{unit(r.VignetteAmount), unit(r.LensVignette)}
	f.color = [2]float64{unit(r.Saturation), unit(r.Vibrance)}
	cp := r.CameraProfile
	f.primary = [2]rgb{{unit(cp.RedHue), unit(cp.GreenHue), unit(cp.BlueHue)}, {unit(cp.RedSaturation), unit(cp.GreenSaturation), unit(cp.BlueSaturation)}}
	for i, v := range []models.ColorAdjustment{r.Red, r.Orange, r.Yellow, r.Green, r.Aqua, r.Blue, r.Purple, r.Magenta} {
		f.hsl[0][i], f.hsl[1][i], f.hsl[2][i] = unit(v.Hue), unit(v.Saturation), unit(v.Luminance)
	}
	var grade models.ColorGrading
	if r.ColorGrading != nil {
		grade = *r.ColorGrading
	}
	f.balance, f.blend = unit(grade.Balance), unit(r.Blending)
	for i, v := range []models.ColorGradingZone{grade.Shadows, grade.Midtone, grade.Highlights, r.Global} {
		s, c := math.Sincos(float64(v.Hue) * math.Pi / 180)
		f.grade[i] = rgb{c * unit(v.Chroma), s * unit(v.Chroma), .6 * unit(v.Brightness)}
	}

	z := f.Z[:0]
	add := func(scale float64, v []float64) {
		for _, a := range v {
			z = append(z, scale*a)
		}
	}
	z = append(z, 2, 2.4*f.wb[0], f.wb[1], f.wb[2], 3*r.Exposure)
	add(1, f.profile[:])
	add(2, f.tone[:])
	add(1, f.param[:])
	add(1.4, f.detail[:])
	add(1, f.vignette[:])
	for _, c := range f.curves {
		for j := range 10 {
			u := .025 + .95*float64(j)/9
			z = append(z, (c.at(u)-u)*5)
		}
	}
	add(2, f.color[:])
	for _, v := range f.primary {
		add(1, v[:])
	}
	for _, v := range f.hsl {
		add(.48, v[:])
	}
	for _, v := range f.grade {
		add(2, v[:])
	}
	if len(z) != PresetWidth {
		return nil, fmt.Errorf("internal preset feature width %d", len(z))
	}
	return f, nil
}

// Row evaluates G on a single reference row (Nikon RGB, Adobe RGB,
// squared radius, five signed detail bands, local RMS contrast).
func (f *Features) Row(row [13]float64) [ChartWidth]float64 {
	x, a := rgb(row[:3]), rgb(row[3:6])
	r, d := row[6], row[7:]
	y := .299*a[0] + .587*a[1] + .114*a[2]
	chroma := rgb{a[0] - y, a[1] - y, a[2] - y}
	spread := max(a[0], a[1], a[2]) - min(a[0], a[1], a[2])
	z, light := y-.5, 4*y*(1-y)
	var out [ChartWidth]float64
	g := out[:0]
	add := func(scale float64, values ...float64) {
		for _, v := range values {
			g = append(g, scale*v)
		}
	}
	add(.06, 1, y, z*z)
	add(.1, chroma[:]...)
	for _, v := range f.profile {
		add(.03*v, light, z, spread)
	}
	for _, v := range f.wb {
		add(.06*v, y, light, z*light, spread)
	}
	ev := f.input.Exposure
	add(.20*ev, y, light, z*light, d[4])
	weights := [5]float64{z * light, y * y * (1 - y), y * (1 - y) * (1 - y), y * y, (1 - y) * (1 - y)}
	for i, v := range f.tone {
		add(.12*v, 3*weights[i], light, z, spread, d[3], d[1])
	}
	for i, v := range f.param {
		h := (y - (float64(i)+.5)/4) / .22
		add(.055*v, math.Exp(-h*h), light, z)
	}
	for _, v := range f.detail {
		add(.15*v, light, z, d[0]*4, d[2]*4, d[4]*4, d[5], spread)
	}
	for _, v := range f.vignette {
		add(.12*v, r*y, r*r*y, r*light)
	}

	t := f.tone
	yp := clip(y + .24*ev*light + .48*t[0]*z*light + .33*(t[1]*y+t[2]*(1-y))*light + .15*(t[3]*y*y+t[4]*(1-y)*(1-y)))
	master := f.curves[0]
	for i, l := range []float64{y, yp} {
		u := a
		if i == 1 {
			for j := range u {
				u[j] = clip(u[j] + (yp - y))
			}
		}
		delta := master.at(l) - l
		add(delta, 1, light)
		var mapped rgb
		for j, v := range u {
			mapped[j] = master.at(v)
			g = append(g, mapped[j]-v)
		}
		for _, src := range [2]rgb{u, mapped} {
			for j, v := range src {
				g = append(g, f.curves[j+1].at(v)-v)
			}
		}
	}
	for _, v := range f.color {
		add(v, chroma[:]...)
		add(v*spread, chroma[:]...)
		add(.1*v, spread)
	}
	for _, v := range f.primary {
		for _, w := range []float64{1, light} {
			for j, c := range chroma {
				g = append(g, c*v[j]*w)
			}
		}
		for j, c := range chroma {
			g = append(g, math.Abs(c)*v[j]*.4)
		}
	}
	hue := math.Atan2(math.Sqrt(3)*(a[1]-a[2]), 2*a[0]-a[1]-a[2])
	var sectors [8]float64
	var total float64
	for i, deg := range []float64{0, 30, 60, 120, 180, 240, 285, 325} {
		sectors[i] = math.Exp(6 * (math.Cos(hue-deg*math.Pi/180) - 1))
		total += sectors[i]
	}
	for _, v := range f.hsl {
		var local float64
		for i, w := range sectors {
			local += w * v[i]
		}
		local /= total
		add(local, chroma[:]...)
		add(.4*local, spread)
		add(.2, chroma[0]*v[0], chroma[1]*v[3], chroma[2]*v[5])
	}
	bias := clip(yp + .22*f.balance)
	for i, w := range []float64{(1 - bias) * (1 - bias), 4 * bias * (1 - bias), bias * bias, 1} {
		for _, v := range f.grade[i] {
			add(.09*v, w, light, w*light, f.blend*w, light*z)
		}
	}
	patch := v5.Place(x)
	q := f.prior.At(&patch)
	add(.35, q[0]-x[0], q[1]-x[1], q[2]-x[2])
	if len(g) != ChartWidth {
		panic("internal chart feature width")
	}
	return out
}
