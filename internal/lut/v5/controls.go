package v5

import (
	"fmt"
	"math"

	"github.com/justinthevoid/recipe/internal/models"
)

// Effective responses in angular order. Each blender pair is negative,
// positive. Tone is indexed by sample, highlight/shadow and sign.
type controlData struct {
	Blender              [16][32][4]int
	Projection, Coupling [32][2]float64
	GradeSteps           [3][360]int
	Taper                [65]float64
	Tone                 [257][2][2]int
	Contrast             [257]float64
}

func (d *controlData) init() {
	for k := range d.GradeSteps {
		for i := 1; i < 360; i++ {
			d.GradeSteps[k][i] += d.GradeSteps[k][i-1]
		}
	}
}

type settings struct {
	active                            bool
	bank, blur, blur2                 [32]vec
	grade, gradient                   [65]vec
	master, natural, alt, bend, slope curve
	contrastShape                     *curve
	contrast, sat                     float64
}

// Integer operations round ties away from zero. Plain division elsewhere
// deliberately truncates toward zero, including on the dark-end polynomial.
func rounded(n, d int) int {
	if n < 0 {
		return (n - d/2) / d
	}
	return (n + d/2) / d
}
func abs(n int) int { return max(n, -n) }
func signIndex(n int) int {
	if n < 0 {
		return 0
	}
	return 1
}

func (c *calibration) prepare(r *models.UniversalRecipe, samples *[257]uint16) (*settings, error) {
	s := &settings{contrastShape: &c.contrast}
	if samples != nil {
		pts, err := project(samples)
		if err != nil {
			return nil, err
		}
		s.storedCurve(pts)
	} else {
		s.contrast = float64(r.Contrast) / 100
		s.active = s.contrast != 0
		if r.Highlights != 0 || r.Shadows != 0 || r.Whites != 0 || r.Blacks != 0 {
			s.masterCurve(&c.controls, r)
			s.active = true
		}
	}
	// Piecewise q10 response anchored to the measured gains at ±40.
	if r.Saturation > 0 {
		s.sat = float64(rounded(1536*r.Saturation, 100)) * (1.46 - 1) / 614
	} else {
		s.sat = float64(rounded(1024*r.Saturation, 100)) * (1 - .616) / 410
	}
	s.active = s.active || s.sat != 0
	s.blender(&c.controls, [8]models.ColorAdjustment{r.Red, r.Orange, r.Yellow, r.Green, r.Aqua, r.Blue, r.Purple, r.Magenta})
	if g := r.ColorGrading; g != nil {
		for _, z := range []models.ColorGradingZone{g.Shadows, g.Midtone, g.Highlights} {
			if z.Hue < 0 || z.Hue > 360 || z.Chroma < 0 || z.Chroma > 100 {
				return nil, fmt.Errorf("v5 requires grading hue 0..360 and saturation 0..100")
			}
		}
		s.grading(&c.controls, g)
	}
	return s, nil
}

func (s *settings) blender(d *controlData, colors [8]models.ColorAdjustment) {
	for i := range s.bank {
		var h, sat int
		var lum [2]int
		for j, c := range colors {
			row := func(v, k int) int { return rounded(abs(v)*d.Blender[2*j+signIndex(v)][i][k], 100) }
			h += row(c.Hue, 0)
			ds := row(c.Saturation, 1)
			sat += ds
			for k := range lum {
				lum[k] += row(c.Luminance, k+2)
				if c.Saturation > 0 {
					lum[k] += int(math.Round(float64(ds) * d.Coupling[i][k]))
				}
			}
		}
		p := d.Projection[i]
		s.bank[i] = vec{float64(h) * (math.Pi / 4096), float64(sat) / 1024, p[0]*float64(lum[0]) + p[1]*float64(lum[1])}
		s.active = s.active || s.bank[i] != (vec{})
	}
	for i, b := range s.bank {
		for k, v := range b {
			s.blur[i][k] = .5*(s.bank[(i+31)%32][k]+s.bank[(i+1)%32][k]) - v
			s.blur2[i][k] = .5*(s.bank[(i+30)%32][k]+s.bank[(i+2)%32][k]) - v
		}
	}
}

func (s *settings) grading(d *controlData, g *models.ColorGrading) {
	var seed [3][4]int
	for j, z := range [3]models.ColorGradingZone{g.Shadows, g.Midtone, g.Highlights} {
		seed[j][0] = rounded(z.Brightness*4160, 100)
		for k := range 3 {
			seed[j][k+1] = rounded(d.GradeSteps[k][min(z.Hue, 359)]*z.Chroma, 100)
		}
	}
	width := 168 + rounded(288*g.Blending, 100)
	ramp := func(v int) int { return (512*min(max(v, 0), width)/width + 1) / 2 }
	neutral := true
	for i := range s.grade {
		t := 16*i - rounded(-384*g.Balance, 100)
		weights := [3]int{256 - ramp(t-220), min(ramp(t-352+width), 256-ramp(t-528)), ramp(t - 672 + width)}
		var acc [4]int
		for j, w := range weights {
			for k, a := range seed[j] {
				acc[k] += rounded(a*w, 256)
			}
		}
		for k := range 3 {
			y := 64*i + rounded(int(int16(acc[0])), 16) + int(math.Round(d.Taper[i]*float64(int16(acc[k+1]))))
			y = min(max(y, 0), 4095)
			neutral = neutral && y == min(i*64, 4095)
			s.grade[i][k] = float64(y-i*64) / 4096
		}
	}
	// Only a fully neutral bank has an exact white endpoint.
	if neutral {
		s.grade = [65]vec{}
		return
	}
	s.active = true
	for i := range s.grade {
		lo, hi := max(i-1, 0), min(i+1, 64)
		for k := range 3 {
			s.gradient[i][k] = (s.grade[hi][k] - s.grade[lo][k]) * 64 / float64(hi-lo)
		}
	}
}

func (s *settings) masterCurve(d *controlData, r *models.UniversalRecipe) {
	h, sh := rounded(r.Highlights*120, 100), rounded(r.Shadows*120, 100)
	white := rounded(r.Whites*[2]int{640, 1536}[signIndex(r.Whites)], 100)
	black := rounded(r.Blacks*[2]int{1536, 512}[signIndex(r.Blacks)], 100)
	k := rounded(4096+white-black, 4)
	t := 64 * black
	q := rounded(k, 32) - rounded(t+32*k, 1024)
	v := k - 64*q
	l := rounded(262144-t-216*k, 1600) - rounded(k, 40)
	m := k - 432*l
	n := 262144 - 65536*l - 256*m
	var row [257]float64
	for i, p := range d.Tone {
		delta := rounded(abs(h)*p[0][signIndex(h)]+abs(sh)*p[1][signIndex(sh)], 120)
		value := (t + k*i) / 64
		if black > 0 && i <= 31 {
			value = (q*i + v) * i / 64
		}
		if white < 0 && i >= 217 {
			value = ((l*i+m)*i + n) / 64
		}
		row[i] = float64(min(max(value+delta, 0), 4095)) / 4096
	}
	for i := range s.master {
		j := min(i/4, 255)
		s.master[i] = lerp(row[j], row[j+1], float64(i-4*j)/4) - float64(i)/intervals
	}
}
