// Package v5 builds the forward Flexible Color Look in encoded sRGB.
// It predicts a point transform. Spatial detail is handled by the XMP layer.
package v5

import (
	"embed"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"math"
	"runtime"
	"sync"

	"github.com/justinthevoid/recipe/internal/models"
)

const (
	size      = 32
	intervals = 1024
)

type vec [3]float64
type matrix [3]vec
type curve [intervals + 1]float64

// The two fits share the same controls. The older fit has no local
// interactions or residual network and contributes a quarter of the output.
type fit struct {
	Sector           [32]float64
	Softness         [2]float64
	Response, Relief [32]vec
	Grade            [10]float64
	Sat              [8]float64
	Coupling         [16]vec
	Interaction      [8]float64
	Ordinate, Push   [9]vec
	Cross            matrix
	Density          [8]float64
	Transfer         [9][2]float64
	Knee             [6]float64
	Blur             [5]float64
	Spread           [32][2]float64
	Extra            [14]float64
	Shoulder         [10]float64
	Tone             [8]float64

	Mix          [9]matrix      `json:"grade_mix"`
	Level        [9]vec         `json:"grade_level"`
	Profile      [9][6]float64  `json:"profile_gain"`
	Axes         [16][6]float64 `json:"local_axes"`
	Shade        [16]vec
	Roll         [10]float64
	Boundary     [9][2]float64
	Net0         [40][48]float64
	Net1         [48][48]float64
	Net2         [48]vec
	Bias0, Bias1 [48]float64

	current            bool
	primaries, inverse matrix
}

type calibration struct {
	current, reference fit
	controls           controlData
	contrast           curve
	base               [size * size * size]vec
}

//go:embed current.json reference.json controls.json base.f64
var data embed.FS

// Decode only on first opt-in. The resampled base and all model weights are
// immutable across calls. Each conversion gets its own slider and curve state.
var load = sync.OnceValues(func() (*calibration, error) {
	c := new(calibration)
	for file, dst := range map[string]any{"current.json": &c.current, "reference.json": &c.reference, "controls.json": &c.controls} {
		raw, err := data.ReadFile(file)
		if err != nil {
			return nil, err
		}
		if err = json.Unmarshal(raw, dst); err != nil {
			return nil, fmt.Errorf("v5 %s: %w", file, err)
		}
	}
	c.current.current = true
	for _, p := range []*fit{&c.current, &c.reference} {
		a := p.Grade
		p.primaries = matrix{{1 - a[0] - a[1], a[0], a[1]}, {a[2], 1 - a[2] - a[3], a[3]}, {a[4], a[5], 1 - a[4] - a[5]}}
		p.inverse = p.primaries.inverse()
	}
	c.controls.init()
	for i := range c.contrast {
		x := float64(i) / intervals
		j := min(i/4, 255)
		d := lerp(c.controls.Contrast[j], c.controls.Contrast[j+1], float64(i-j*4)/4)
		c.contrast[i] = clip(x+d) - x
	}
	raw, err := data.ReadFile("base.f64")
	if err != nil {
		return nil, err
	}
	if len(raw) != 17*17*17*3*8 {
		return nil, fmt.Errorf("invalid v5 base size")
	}
	var grid [17 * 17 * 17]vec
	for i := range grid {
		for j := range grid[i] {
			grid[i][j] = math.Float64frombits(binary.LittleEndian.Uint64(raw))
			raw = raw[8:]
		}
	}
	for i := range c.base {
		// Both grids use blue as the fastest varying coordinate.
		r, g, b := i/(size*size), i/size%size, i%size
		c.base[i] = resample(&grid, r, g, b)
	}
	return c, nil
})

func resample(grid *[17 * 17 * 17]vec, r, g, b int) vec {
	var base int
	var weight [3][2]float64
	for i, x := range [3]int{r, g, b} {
		pos := float64(x) / float64(size-1) * 16
		j := min(int(pos), 15)
		f := pos - float64(j)
		weight[i] = [2]float64{1 - f, f}
		base = base*17 + j
	}
	var sum vec
	for dr, wr := range weight[0] {
		for dg, wg := range weight[1] {
			for db, wb := range weight[2] {
				node := grid[base+dr*17*17+dg*17+db]
				for k := range sum {
					sum[k] += node[k] * (wr * wg * wb)
				}
			}
		}
	}
	// The fitted base can extend outside the cube. Clip after interpolation.
	return sum.clipped()
}

// ReferenceTransform prepares the older point fit alone for the reverse
// predictor's slider-transfer features. Inputs are already encoded Nikon
// chart colors, so neither the forward base table nor a Look is applied.
func ReferenceTransform(r *models.UniversalRecipe) (func([3]float64) [3]float64, error) {
	return ReferenceWithCurve(r, nil)
}

// ReferenceCurve caches the tone response shared by color-only trials.
type ReferenceCurve struct {
	natural, alt, bend curve
}

// PrepareReferenceCurve uses authored knots for the smooth search, or
// projects an actual saved bank when re-ranking quantized candidates.
func PrepareReferenceCurve(pts []models.ToneCurvePoint, bank *[257]uint16) (*ReferenceCurve, error) {
	if bank != nil {
		var err error
		pts, err = project(bank)
		if err != nil {
			return nil, err
		}
	}
	if len(pts) < 2 || len(pts) > 10 {
		return nil, fmt.Errorf("invalid reference curve length")
	}
	for i, p := range pts {
		if p.Input < 0 || p.Input > 255 || p.Output < 0 || p.Output > 255 || (i > 0 && p.Input <= pts[i-1].Input) {
			return nil, fmt.Errorf("invalid reference curve point")
		}
	}
	var s settings
	s.storedCurve(pts)
	return &ReferenceCurve{s.natural, s.alt, s.bend}, nil
}

func ReferenceWithCurve(r *models.UniversalRecipe, tone *ReferenceCurve) (func([3]float64) [3]float64, error) {
	ref, err := PrepareReference(r, tone)
	if err != nil {
		return nil, err
	}
	return ref.Point, nil
}

// Reference is the prepared older point model used by the inverse.
type Reference struct {
	p    *fit
	s    *settings
	tone *ReferenceCurve
}

func PrepareReference(r *models.UniversalRecipe, tone *ReferenceCurve) (*Reference, error) {
	c, err := load()
	if err != nil {
		return nil, err
	}
	s, err := c.prepare(r, nil)
	if err != nil {
		return nil, err
	}
	if tone != nil {
		s.natural, s.alt, s.bend = tone.natural, tone.alt, tone.bend
	}
	return &Reference{&c.reference, s, tone}, nil
}

// Table returns a 32³ RGBTable in R-outer, B-inner order. The caller
// supplies samples only when a stored tone curve was positively identified.
func Table(r *models.UniversalRecipe, samples *[257]uint16) ([][3]uint16, error) {
	if r == nil {
		return nil, fmt.Errorf("v5 requires a recipe")
	}
	c, err := load()
	if err != nil {
		return nil, err
	}
	s, err := c.prepare(r, samples)
	if err != nil {
		return nil, err
	}
	out := make([][3]uint16, len(c.base))
	// Split independent red planes across a small, bounded set of workers.
	const limit = 4
	workers := min(limit, runtime.GOMAXPROCS(0))
	if !s.active || workers == 1 {
		if err := c.fill(out, s, 0); err != nil {
			return nil, err
		}
		return out, nil
	}
	var wg sync.WaitGroup
	var failures [limit]error
	for id := range workers {
		wg.Go(func() {
			first, last := id*size/workers*size*size, (id+1)*size/workers*size*size
			failures[id] = c.fill(out[first:last], s, first)
		})
	}
	wg.Wait()
	for _, err := range failures {
		if err != nil {
			return nil, err
		}
	}
	return out, nil
}

func (c *calibration) fill(out [][3]uint16, s *settings, first int) error {
	for i := range out {
		x := c.base[first+i]
		y := x
		if s.active {
			a, b := c.current.point(x, s), c.reference.point(x, s)
			for k := range y {
				y[k] = .75*a[k] + .25*b[k]
			}
		}
		for k, v := range y {
			if !(v >= 0 && v <= 1) {
				return fmt.Errorf("v5 node %d outside SDR range", first+i)
			}
			// The reference rounds the product to single precision before adding 0.5.
			out[i][k] = uint16(float64(float32(float32(v)*65535)) + .5)
		}
	}
	return nil
}

func clip(x float64) float64       { return min(max(x, 0), 1) }
func lerp(a, b, t float64) float64 { return a + (b-a)*t }
func sq(x float64) float64         { return x * x }
func (a vec) clipped() vec         { return vec{clip(a[0]), clip(a[1]), clip(a[2])} }
func (a vec) luma() float64        { return a[0]*.299 + a[1]*.587 + a[2]*.114 }
func (a vec) sub(b vec) vec        { return vec{a[0] - b[0], a[1] - b[1], a[2] - b[2]} }
func (a vec) dot(b vec) float64    { return a[0]*b[0] + a[1]*b[1] + a[2]*b[2] }
func (a vec) cross(b vec) vec {
	return vec{a[1]*b[2] - a[2]*b[1], a[2]*b[0] - a[0]*b[2], a[0]*b[1] - a[1]*b[0]}
}
func (a matrix) inverse() matrix {
	x, y, z := a[0], a[1], a[2]
	adj := matrix{y.cross(z), z.cross(x), x.cross(y)}
	det := x.dot(adj[0])
	var out matrix
	for i := range out {
		for j := range out[i] {
			out[i][j] = adj[j][i] / det
		}
	}
	return out
}
func (a matrix) apply(x vec) vec { return vec{a[0].dot(x), a[1].dot(x), a[2].dot(x)} }
func mix(a, b vec, t float64) vec {
	return vec{lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)}
}
func rgb(y, cb, cr float64) vec {
	return vec{y + 1.402*cr, y - (.114*1.772/.587)*cb - (.299*1.402/.587)*cr, y + 1.772*cb}
}
func (a *curve) at(z float64) float64 {
	f := clip(z) * intervals
	i := min(int(f), intervals-1)
	return lerp(a[i], a[i+1], f-float64(i))
}
