package reverse

import (
	"fmt"
	"math"
	"sort"

	"github.com/justinthevoid/recipe/internal/lut/v5"
)

// Exposure is interpolated from measured ±2/3 EV responses. The five
// fixed white points are linear in reciprocal Kelvin.
func (q Settings) weights() [15]float64 {
	var w [15]float64
	if q.Kelvin != 0 {
		nodes := [5]float64{4200, 5000, 5600, 6200, 7000}
		k := float64(q.Kelvin)
		j := min(4, sort.SearchFloat64s(nodes[:], k))
		j = max(1, j)
		t := (1/k - 1/nodes[j-1]) / (1/nodes[j] - 1/nodes[j-1])
		w[j], w[j+1] = 1-t, t
		if q.Tint != 0 {
			idx := 6
			if q.Tint < 0 {
				idx = 7
			}
			w[idx] = math.Abs(float64(q.Tint)) / 3
			w[3] -= w[idx]
		}
	}
	if q.Thirds < 0 {
		w[8] = float64(-q.Thirds) / 2
	} else {
		w[9] = float64(q.Thirds) / 2
	}
	if q.ADL > 0 {
		w[9+min(5, q.ADL)] = 1
	}
	return w
}

func (m *parameters) adjust(x []rgb, q Settings, indices []int) []rgb {
	w := q.weights()
	out := make([]rgb, len(indices))
	for i, k := range indices {
		var shift rgb
		for j, v := range w {
			if v != 0 {
				for c, d := range m.stops[k][j] {
					shift[c] += v * d
				}
			}
		}
		for c, a := range x[k] {
			out[i][c] = clip((a+.05)*math.Exp(shift[c]) - .05)
		}
	}
	return out
}

type proposal struct {
	Settings
	seed  vector
	score float64
}

// Search menu proposals on at most 360 evenly spaced patches. Reuse a
// single regularized Jacobian at the curve fit across all menu choices.
func (f *fit) project(x []rgb, patches []v5.Patch, m *parameters, seed vector) (func([]Settings) ([]proposal, error), error) {
	n := min(len(x), 360)
	ix := make([]int, n)
	for i := range ix {
		ix[i] = i * (len(x) - 1) / max(1, n-1)
	}
	q := seed.cartesian()
	axes, inv := stored.axes(q, 4, true)
	res := make([][]rgb, len(axes))
	err := parallel(len(axes), func(i int) error {
		look, err := f.prepare(axes[i], stored)
		if err != nil {
			return err
		}
		res[i] = make([]rgb, n)
		for j, k := range ix {
			res[i][j] = residual(lab(look.At(&patches[k])), f.target[k])
		}
		return nil
	})
	if err != nil {
		return nil, err
	}
	var gram matrix
	jac := make([][51]rgb, n)
	for k, r := range res[0] {
		weight := math.Pow(norm2(r)+1, -.4)
		for i := 5; i < 51; i++ {
			for c := range 3 {
				jac[k][i][c] = (res[1+i-5][k][c] - res[47+i-5][k][c]) * inv[i]
			}
			for j := 5; j <= i; j++ {
				gram[i][j] += weight * dot(jac[k][i], jac[k][j])
			}
		}
		for i := 5; i < 51; i++ {
			for c := range 3 {
				jac[k][i][c] *= weight
			}
		}
	}
	for i := 5; i < 51; i++ {
		gram[i][i] = 1.17*gram[i][i] + 12/square(scale[i])
	}
	if err := stored.factor(&gram); err != nil {
		return nil, err
	}
	base, err := f.prepare(seed, stored)
	if err != nil {
		return nil, err
	}
	return func(menu []Settings) ([]proposal, error) {
		ranked := make([]proposal, len(menu))
		err := parallel(len(menu), func(j int) error {
			setting := menu[j]
			shifted := place(m.adjust(x, setting, ix))
			var b vector
			for k := range shifted {
				r := residual(lab(base.At(&shifted[k])), f.target[ix[k]])
				for i := 5; i < 51; i++ {
					b[i] += dot(jac[k][i], r)
				}
			}
			move := stored.move(&gram, b)
			candidate := q
			reg := 0.
			for i := 5; i < 51; i++ {
				candidate[i] += move[i]
				reg += square(move[i] / scale[i])
			}
			candidate = candidate.discrete(true)
			look, err := f.prepare(candidate, stored)
			if err != nil {
				return err
			}
			var sum, squares float64
			for k := range shifted {
				d := norm2(residual(lab(look.At(&shifted[k])), f.target[ix[k]]))
				sum += math.Sqrt(d + .09)
				squares += d
			}
			cost := rawLoss(sum, squares, n) + .006*reg + .004*math.Abs(float64(setting.Tint)) + .008*math.Abs(float64(setting.Thirds))
			if setting.Kelvin != 0 {
				cost += .012
			}
			if setting.ADL != 0 {
				cost += .010
			}
			ranked[j] = proposal{setting, candidate, cost}
			return nil
		})
		return ranked, err
	}, nil
}

// score ranks finished fits: the mean, a share of the worst colors and a
// small price for each camera setting. It sorts the distances.
func (q Settings) score(distances []float64) float64 {
	n, sum := len(distances), 0.
	for _, d := range distances {
		sum += d
	}
	sort.Float64s(distances)
	pos := .95 * float64(n-1)
	i := int(pos)
	p95 := distances[i] + (pos-float64(i))*(distances[min(i+1, n-1)]-distances[i])
	score := sum/float64(n) + .18*p95 + .01*math.Abs(float64(q.Thirds))
	if q.Kelvin != 0 {
		score += .015
	}
	if q.ADL != 0 {
		score += .01
	}
	return score
}

func (f *fit) choose(x []rgb, patches []v5.Patch, m *parameters, seed vector, absolute bool) (Prediction, error) {
	rank, err := f.project(x, patches, m, seed)
	if err != nil {
		return Prediction{}, err
	}
	eligible := m.policy&2 != 0
	if absolute {
		eligible = m.policy&1 != 0
	}
	// The frozen training policy also ranks WB proposals in strata
	// where it later vetoes every fixed WB. Retain those comparisons,
	// but never fit a deliverable card to an unreported tint.
	wb := []Settings{{}}
	for _, k := range []int{4200, 4600, 5000, 5300, 5600, 5900, 6200, 6600, 7000} {
		for tint := -3; tint <= 3; tint++ {
			if eligible && !enableTint && tint != 0 {
				continue
			}
			wb = append(wb, Settings{Kelvin: k, Tint: tint})
		}
	}
	ev := [5]int{0, -1, 1, -2, 2}
	adl := [6]int{0, 1, 2, 3, 4, 6}
	single := wb
	for _, e := range ev[1:] {
		single = append(single, Settings{Thirds: e})
	}
	for _, a := range adl[1:] {
		single = append(single, Settings{ADL: a})
	}
	choices, err := rank(single)
	if err != nil {
		return Prediction{}, err
	}
	best := func(first proposal, rest []proposal) proposal {
		for _, r := range rest {
			if r.score < first.score {
				first = r
			}
		}
		return first
	}
	fixed := best(choices[1], choices[2:len(wb)])
	var menu []Settings
	for _, setting := range []Settings{{}, fixed.Settings} {
		for _, e := range ev {
			for _, a := range adl {
				setting.Thirds, setting.ADL = e, a
				menu = append(menu, setting)
			}
		}
	}
	joint, err := rank(menu)
	if err != nil {
		return Prediction{}, err
	}
	base := choices[0]
	proposals := []proposal{base, best(base, choices[len(wb):len(wb)+4]), best(base, choices[len(wb)+4:]), best(joint[0], joint[1:]), best(base, choices[1:len(wb)])}
	var answer Prediction
	lowest := math.Inf(1)
	seen := map[Settings]bool{}
	ix := make([]int, len(x))
	for i := range ix {
		ix[i] = i
	}
	for _, option := range proposals {
		setting := option.Settings
		if seen[setting] || (setting.Kelvin != 0 && !eligible) {
			continue
		}
		seen[setting] = true
		shifted := patches
		if setting != (Settings{}) {
			shifted = place(m.adjust(x, setting, ix))
		}
		v, err := f.optimize(shifted, stored, option.seed, 8)
		if err != nil {
			return Prediction{}, err
		}
		look, err := f.prepare(v, stored)
		if err != nil {
			return Prediction{}, err
		}
		distances := make([]float64, len(x))
		for i := range shifted {
			distances[i] = math.Sqrt(norm2(residual(lab(look.At(&shifted[i])), f.target[i])))
		}
		if score := setting.score(distances); score < lowest {
			lowest, answer = score, v.prediction()
			answer.Settings = setting
		}
	}
	if math.IsInf(lowest, 1) {
		return Prediction{}, fmt.Errorf("no finite camera fit")
	}
	return answer, nil
}

func (m *parameters) inverse(x, y []rgb, initial vector, absolute, gray bool) (Prediction, error) {
	if gray {
		initial[5] = -100
	}
	f, patches := newFit(initial.cartesian(), y), place(x)
	if gray {
		// The networks leave color in black and white. Match the light only.
		for i, t := range f.target {
			f.target[i] = rgb{t[0]}
		}
	}
	v, err := f.optimize(patches, sliders, f.prior.discrete(false), 18)
	if err != nil {
		return Prediction{}, err
	}
	var neutral vector
	copy(neutral[:5], v[:5])
	ramp, err := f.prepare(neutral, sliders)
	if err != nil {
		return Prediction{}, err
	}
	for i, k := range knots {
		t := float64(k) / 255
		gray := v5.Place(rgb{t, t, t})
		p := ramp.At(&gray)
		v[41+i] = (p[0] + p[1] + p[2]) * 85
	}
	seed, err := f.optimize(patches, stored, v.cartesian().discrete(true), 15)
	if err != nil {
		return Prediction{}, err
	}
	answer, err := f.choose(x, patches, m, seed, absolute)
	if gray {
		answer.Controls[0] = -100
	}
	return answer, err
}
