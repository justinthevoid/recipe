package reverse

import (
	"fmt"
	"math"
	"runtime"
	"sync"

	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/lut/v5"
	"github.com/justinthevoid/recipe/internal/models"
)

// The first fit uses indices 0..40 (five tone sliders plus color). The
// curve fit uses 5..50 (the same color controls plus ten ordinates).
type vector [51]float64
type matrix [51]vector
type span struct{ lo, hi int }

var sliders = span{0, 41}
var stored = span{5, 51}
var scale = vector{50, 50, 50, 42, 42, 38,
	45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45, 45,
	20, 20, 20, 20, 65, 20, 20, 65, 65, 65, 55, 42, 42, 42, 42, 42, 42, 42, 42, 42, 42}

func origin(r *models.UniversalRecipe) vector {
	v := vector{float64(r.Highlights), float64(r.Shadows), float64(r.Contrast), float64(r.Whites), float64(r.Blacks), float64(r.Saturation)}
	for i, c := range []models.ColorAdjustment{r.Red, r.Orange, r.Yellow, r.Green, r.Aqua, r.Blue, r.Purple, r.Magenta} {
		v[6+i], v[14+i], v[22+i] = float64(c.Hue), float64(c.Saturation), float64(c.Luminance)
	}
	if g := r.ColorGrading; g != nil {
		for i, z := range []models.ColorGradingZone{g.Shadows, g.Midtone, g.Highlights} {
			j := []int{30, 35, 32}[i]
			v[j], v[j+1], v[37+i] = float64(z.Hue), float64(z.Chroma), float64(z.Brightness)
		}
		v[34], v[40] = float64(g.Balance), float64(g.Blending)
	}
	for i, x := range knots {
		v[41+i] = float64(x)
	}
	return v
}

// Optimize the wheels as Cartesian coordinates, quantizing to camera
// hue and chroma before every trial.
func (v vector) cartesian() vector {
	for _, i := range []int{30, 35, 32} {
		s, c := math.Sincos(v[i] * math.Pi / 180)
		v[i], v[i+1] = v[i+1]*c, v[i+1]*s
	}
	return v
}

func (q vector) discrete(monotone bool) vector {
	for _, i := range []int{30, 35, 32} {
		angle := math.RoundToEven(math.Atan2(q[i+1], q[i]) * 180 / math.Pi)
		q[i], q[i+1] = math.Mod(angle+360, 360), math.Hypot(q[i], q[i+1])
	}
	for i, a := range q {
		lo, hi := -100., 100.
		switch i {
		case 30, 35, 32:
			lo, hi = 0, 359
		case 31, 36, 33, 40:
			lo = 0
		default:
			if i >= 41 {
				lo, hi = 0, 255
				if monotone && i > 41 {
					lo = q[i-1]
				}
			}
		}
		q[i] = min(hi, max(lo, math.RoundToEven(a)))
	}
	return q
}

func (v vector) prediction() Prediction {
	var p Prediction
	for i := range p.Controls {
		p.Controls[i] = int(v[5+i])
	}
	return p
}

type fit struct {
	prior     vector
	target    []rgb
	mu        sync.Mutex
	patches   []v5.ReferencePatch
	distances []float64
	labs      []rgb
	curves    map[[11]byte]func() (*v5.ReferenceCurve, error)
}

// Cache only within a conversion. Most trials change color while using
// the very same tone response. Re-ranking uses the projected saved bank.
func (f *fit) tone(pts []models.ToneCurvePoint, exact bool) (*v5.ReferenceCurve, error) {
	var key [11]byte
	if exact {
		key[0] = 1
	}
	for i, p := range pts {
		key[i+1] = byte(p.Output)
	}
	f.mu.Lock()
	get := f.curves[key]
	if get == nil {
		get = sync.OnceValues(func() (*v5.ReferenceCurve, error) {
			if !exact {
				return v5.PrepareReferenceCurve(pts, nil)
			}
			record := make([]byte, 578)
			copy(record, []byte{'I', '0', 0, 255, 0, 255, 1, 0, 10})
			for i, p := range pts {
				record[9+2*i], record[10+2*i] = byte(p.Input), byte(p.Output)
			}
			bank, err := np3.GammaBankFromPoints(record)
			if err != nil {
				return nil, err
			}
			return v5.PrepareReferenceCurve(nil, &bank)
		})
		f.curves[key] = get
	}
	f.mu.Unlock()
	return get()
}

func (f *fit) transform(v vector, s span, exact bool) (func(rgb) rgb, error) {
	ref, err := f.prepare(v, s, exact)
	if err != nil {
		return nil, err
	}
	return ref.Point, nil
}

func (f *fit) prepare(v vector, s span, exact bool) (*v5.Reference, error) {
	r := v.prediction().renderRecipe(&models.UniversalRecipe{}, "")
	if s == sliders {
		r.Highlights, r.Shadows, r.Contrast, r.Whites, r.Blacks = int(v[0]), int(v[1]), int(v[2]), int(v[3]), int(v[4])
		return v5.PrepareReference(r, nil)
	}
	tone, err := f.tone(r.PointCurve, exact)
	if err != nil {
		return nil, err
	}
	return v5.PrepareReference(r, tone)
}

func parallel(n int, job func(int) error) error {
	workers := min(n, 8, runtime.GOMAXPROCS(0))
	var wg sync.WaitGroup
	errs := make([]error, workers)
	for i := range workers {
		wg.Go(func() {
			for j := i; j < n; j += workers {
				if err := job(j); err != nil {
					errs[i] = err
					return
				}
			}
		})
	}
	wg.Wait()
	for _, err := range errs {
		if err != nil {
			return err
		}
	}
	return nil
}

type trial struct {
	lab  []rgb
	loss float64
}

func rawLoss(sum, squares float64, n int) float64 {
	return sum/float64(n) + .18*math.Sqrt(squares/float64(n)+.09)
}

func (f *fit) evaluate(x []rgb, s span, candidates []vector, exact, keepLab bool) ([]trial, error) {
	results := make([]trial, len(candidates))
	var center *v5.Reference
	if keepLab {
		// The normal equations need all axis labs until the line search.
		// Reuse this buffer on subsequent rounds, never across conversions.
		n := len(x) * len(candidates)
		if cap(f.labs) < n {
			f.labs = make([]rgb, n)
		}
		if len(f.patches) != len(x) {
			f.patches = make([]v5.ReferencePatch, len(x))
			f.distances = make([]float64, len(x))
		}
		var err error
		center, err = f.prepare(candidates[0], s, exact)
		if err != nil {
			return nil, err
		}
		for k, p := range x {
			f.labs[k] = lab(center.Center(p, &f.patches[k]))
			f.distances[k] = norm2(residual(f.labs[k], f.target[k]))
		}
	}
	err := parallel(len(candidates), func(j int) error {
		v := candidates[j]
		ref, err := f.prepare(v, s, exact)
		if err != nil {
			return err
		}
		var sum, squares float64
		if keepLab {
			dst := f.labs[j*len(x) : (j+1)*len(x)]
			results[j].lab = dst
			change := ref.RelativeTo(center)
			for i, p := range x {
				d := f.distances[i]
				if j != 0 {
					if y, changed := change.Changed(p, &f.patches[i]); changed {
						dst[i] = lab(y)
						d = norm2(residual(dst[i], f.target[i]))
					} else {
						dst[i] = f.labs[i]
					}
				}
				sum += math.Sqrt(d + .09)
				squares += d
			}
		} else {
			for i, p := range x {
				d := norm2(residual(lab(ref.Point(p)), f.target[i]))
				sum += math.Sqrt(d + .09)
				squares += d
			}
		}
		q := v.cartesian()
		loss := rawLoss(sum, squares, len(x))
		for i := s.lo; i < s.hi; i++ {
			loss += regularizer(i) * square(q[i]-f.prior[i])
			if i >= 42 && i < 50 {
				loss += .012 * square(bend(q, i))
			}
			if i >= 42 && v[i] < v[i-1] {
				loss = math.Inf(1)
			}
		}
		if math.IsNaN(loss) {
			return fmt.Errorf("nonfinite inverse loss")
		}
		results[j].loss = loss
		return nil
	})
	return results, err
}

func regularizer(i int) float64 {
	r := .014 / square(scale[i])
	if i >= 41 {
		r *= .3
	}
	return r
}

func bend(v vector, i int) float64 {
	j := i - 41
	return (v[i+1]-v[i])/float64(knots[j+1]-knots[j]) - (v[i]-v[i-1])/float64(knots[j]-knots[j-1])
}

// Cholesky factorization for the small, damped normal equations.
// The lower triangle is sufficient for both the slider and curve fits.
func (s span) factor(h *matrix) error {
	for i := s.lo; i < s.hi; i++ {
		for j := s.lo; j <= i; j++ {
			v := h[i][j]
			for k := s.lo; k < j; k++ {
				v -= h[i][k] * h[j][k]
			}
			if i == j {
				if !(v > 0) {
					return fmt.Errorf("singular inverse fit")
				}
				h[i][j] = math.Sqrt(v)
			} else {
				h[i][j] = v / h[j][j]
			}
		}
	}
	return nil
}

func (s span) move(h *matrix, b vector) vector {
	for i := s.lo; i < s.hi; i++ {
		for j := s.lo; j < i; j++ {
			b[i] -= h[i][j] * b[j]
		}
		b[i] /= h[i][i]
	}
	bound := 1.
	for i := s.hi - 1; i >= s.lo; i-- {
		for j := i + 1; j < s.hi; j++ {
			b[i] -= h[j][i] * b[j]
		}
		b[i] /= h[i][i]
		bound = max(bound, math.Abs(b[i]/scale[i]))
	}
	for i := s.lo; i < s.hi; i++ {
		// The limiting axis is exactly one scale length. Dividing through
		// again can move half-integer line trials by one ulp.
		if bound > 1 && math.Abs(b[i]/scale[i]) == bound {
			b[i] = math.Copysign(scale[i], -b[i])
		} else {
			b[i] /= -bound
		}
	}
	return b
}

// Paired integer perturbations include the current setting at index zero.
func (s span) axes(q vector, step float64, menu bool) ([]vector, vector) {
	n := s.hi - s.lo
	vv := make([]vector, 1+2*n)
	vv[0] = q.discrete(false)
	var inv vector
	for i := s.lo; i < s.hi; i++ {
		radius := 1.
		switch i {
		case 30, 31, 32, 33, 35, 36:
			radius = .48
		case 34, 40:
			radius = 1.5
		default:
			if i >= 41 {
				radius = .56
			}
		}
		if menu {
			radius = 1
			if i >= 41 {
				radius = .5
			}
		}
		delta := max(1, math.RoundToEven(step*radius))
		plus, minus := q, q
		plus[i] += delta
		minus[i] -= delta
		j := 1 + i - s.lo
		vv[j], vv[j+n] = plus.discrete(false), minus.discrete(false)
		width := vv[j].cartesian()[i] - vv[j+n].cartesian()[i]
		if width > .25 {
			inv[i] = 1 / width
		}
	}
	return vv, inv
}

func (f *fit) direction(s span, q vector, z []trial, inv vector, damp float64) (vector, error) {
	n := s.hi - s.lo
	var h matrix
	var b vector
	mean := 0.
	for i, t := range f.target {
		mean += norm2(residual(z[0].lab[i], t))
	}
	count := float64(len(f.target))
	mean /= count
	for k, t := range f.target {
		base := z[0].lab[k]
		r := residual(base, t)
		w := (1/math.Sqrt(norm2(r)+.09) + .18/math.Sqrt(mean+.09)) / count
		var metric [3]rgb
		for a := range 3 {
			plus, minus := base, base
			plus[a] += .08
			minus[a] -= .08
			p, m := residual(plus, t), residual(minus, t)
			for c := range 3 {
				metric[a][c] = (p[c] - m[c]) / .16
			}
		}
		var jac [51]rgb
		for i := s.lo; i < s.hi; i++ {
			idx := 1 + i - s.lo
			for a := range 3 {
				d := (z[idx].lab[k][a] - z[idx+n].lab[k][a]) * inv[i]
				for c := range 3 {
					jac[i][c] += d * metric[a][c]
				}
			}
			b[i] += w * dot(jac[i], r)
			for j := s.lo; j <= i; j++ {
				h[i][j] += w * dot(jac[i], jac[j])
			}
		}
	}
	if s == stored {
		for i := 42; i < 50; i++ {
			j := i - 41
			a, c := 1/float64(knots[j]-knots[j-1]), 1/float64(knots[j+1]-knots[j])
			w := rgb{a, -a - c, c}
			for u, v := range w {
				b[i+u-1] += .024 * v * bend(q, i)
				for k := 0; k <= u; k++ {
					h[i+u-1][i+k-1] += .024 * v * w[k]
				}
			}
		}
	}
	for i := s.lo; i < s.hi; i++ {
		d := h[i][i]
		h[i][i] += 2 * regularizer(i)
		if s == stored {
			d = h[i][i]
		}
		h[i][i] += damp * (d + .06/square(scale[i]))
		b[i] += 2 * regularizer(i) * (q[i] - f.prior[i])
	}
	if err := s.factor(&h); err != nil {
		return vector{}, err
	}
	return s.move(&h, b), nil
}

func dot(a, b rgb) float64 { return a[0]*b[0] + a[1]*b[1] + a[2]*b[2] }

// The reference takes the first minimum, with lines before axes. Identical
// controls have the same objective. Keep the line's score and damping if
// the axis reduction differs by roundoff.
func chooseStep(current vector, best float64, lines []vector, scores []trial, axes []vector, axisScores []trial) (vector, float64, bool) {
	pick, loss, wide := current, best, false
	for j, v := range scores {
		if v.loss < loss {
			pick, loss, wide = lines[j], v.loss, j <= 2
		}
	}
	for j, v := range axisScores {
		if v.loss < loss && axes[j] != pick {
			pick, loss, wide = axes[j], v.loss, false
		}
	}
	return pick, loss, wide
}

func (f *fit) optimize(x []rgb, s span, start vector, rounds int) (vector, error) {
	current := start
	first, err := f.evaluate(x, s, []vector{current}, false, false)
	if err != nil {
		return vector{}, err
	}
	best, damp := first[0].loss, .12
	history := []vector{current}
	refine := rounds == 8
	var previous vector
	var lastStep float64
	var z []trial
	var vv []vector
	var inv vector
	for it := range rounds {
		step := 1.
		if refine {
			if it < 3 {
				step = 5
			} else if it < 6 {
				step = 3
			}
		} else {
			if it < 3 {
				step = 8
			} else if it < 7 {
				step = 4
			} else if it < 11 {
				step = 2
			}
		}
		q := current.cartesian()
		// A rejected line changes the damping, but not the axis samples.
		if current != previous || step != lastStep {
			previous, lastStep = current, step
			vv, inv = s.axes(q, step, false)
			z, err = f.evaluate(x, s, vv, false, true)
			if err != nil {
				return vector{}, err
			}
		}
		direction, err := f.direction(s, q, z, inv, damp)
		if err != nil {
			return vector{}, err
		}
		var lines [6]vector
		for j, k := range []float64{1.25, 1, .72, .45, .24, .12} {
			cand := q
			for i := s.lo; i < s.hi; i++ {
				cand[i] += k * direction[i]
			}
			lines[j] = cand.discrete(true)
		}
		scores, err := f.evaluate(x, s, lines[:], false, false)
		if err != nil {
			return vector{}, err
		}
		pick, loss, wide := chooseStep(current, best, lines[:], scores, vv[1:], z[1:])
		win := loss < best-1e-7
		if win {
			current, best = pick, loss
		}
		if win && wide {
			damp = max(.002, damp*.55)
		} else {
			damp = min(4, damp*1.85)
		}
		if it == rounds-1 || (refine && (it == 2 || it == 5)) || (!refine && (it == 4 || it == 8 || it == 11)) {
			history = append(history, current)
		}
	}
	if s == sliders {
		return current, nil
	}
	if !refine {
		smooth, down, up := current, current, current
		for i := 41; i <= 50; i++ {
			if i > 41 && i < 50 {
				smooth[i] = math.RoundToEven(.6*current[i] + .2*(current[i-1]+current[i+1]))
			}
			down[i], up[i] = max(0, current[i]-1), min(255, current[i]+1)
		}
		history = append(history, smooth, down, up)
	}
	pick := func(candidates []vector) (vector, error) {
		scores, err := f.evaluate(x, stored, candidates, true, false)
		if err != nil {
			return vector{}, err
		}
		best := 0
		for i, v := range scores {
			if v.loss < scores[best].loss {
				best = i
			}
		}
		return candidates[best], nil
	}
	current, err = pick(history)
	if err != nil {
		return vector{}, err
	}
	local, _ := (span{41, 51}).axes(current.cartesian(), 1, false)
	for i := range local {
		for j := 42; j < 51; j++ {
			local[i][j] = max(local[i][j], local[i][j-1])
		}
	}
	return pick(local)
}
