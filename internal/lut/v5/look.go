package v5

import (
	"errors"
	"math"

	"github.com/justinthevoid/recipe/internal/models"
)

// Look is a set of prepared Flexible Color settings.
type Look struct {
	active, turned, graded, saturated, toned bool

	knots    [3][hues]float64 // turn, strength and light round the inner hues
	grade    grading
	strength [17]float64 // what Saturation adds to strength, by strength
	light    float64     // and to a color's own light
	contrast float64
	tone     Tone
}

// Tone is the display brightness made of 257 even levels.
type Tone [257]float64

// The zones are highlights, midtones, shadows, as in the fitted numbers.
type grading struct {
	light        vec
	adds         [3]vec
	width, moved float64
}

func (z *grading) used() bool { return z.light != vec{} || z.adds != [3]vec{} }

// Prepare reads the settings. Stored samples replace the tone sliders.
func Prepare(r *models.UniversalRecipe, samples *[257]uint16) (*Look, error) {
	l := new(Look)
	if samples != nil {
		tone, err := StoredTone(samples)
		if err != nil {
			return nil, err
		}
		l.tone, l.toned, l.active = *tone, true, true
	} else {
		l.contrast = float64(r.Contrast) / 100
		l.sliders(r)
	}
	return l, l.colors(r)
}

// PrepareColor combines color settings with a stored tone made before.
func PrepareColor(r *models.UniversalRecipe, tone *Tone) (*Look, error) {
	l := &Look{active: true, toned: true, tone: *tone}
	return l, l.colors(r)
}

// StoredTone reads the 257 values that a camera uses for a custom curve.
func StoredTone(samples *[257]uint16) (*Tone, error) {
	t := new(Tone)
	nonzero := false
	for i, w := range samples {
		if w > 32768 {
			return nil, errors.New("v5 stored curve exceeds 32768")
		}
		nonzero = nonzero || w != 0
		t[i] = min(float64(w)/32767, 1)
	}
	if !nonzero {
		return nil, errors.New("v5 stored curve is empty")
	}
	return t, nil
}

func (l *Look) sliders(r *models.UniversalRecipe) {
	n := &fitted().Tone
	for i := range l.tone {
		l.tone[i] = float64(i) / 256
	}
	for _, s := range []struct {
		value int
		adds  *[2][65]float64
	}{{r.Highlights, &n.Highlights}, {r.Shadows, &n.Shadows}, {r.Whites, &n.Whites}, {r.Blacks, &n.Blacks}} {
		if s.value == 0 {
			continue
		}
		l.toned = true
		much, side := amount(s.value)
		for i := range l.tone {
			l.tone[i] += much * read(s.adds[side][:], float64(i)/4)
		}
	}
	for i, v := range l.tone {
		l.tone[i] = clip(v)
	}
}

func amount(v int) (float64, int) {
	if v < 0 {
		return float64(-v) / 100, 0
	}
	return float64(v) / 100, 1
}

func (l *Look) colors(r *models.UniversalRecipe) error {
	if err := r.ColorGrading.ValidateForLUT(); err != nil {
		return err
	}
	n := fitted()
	for c, a := range [8]models.ColorAdjustment{r.Red, r.Orange, r.Yellow, r.Green, r.Aqua, r.Blue, r.Purple, r.Magenta} {
		for k, value := range [3]int{a.Hue, a.Saturation, a.Luminance} {
			if value == 0 {
				continue
			}
			l.turned = true
			much, side := amount(value)
			for j, curve := range &n.Blender[(c*3+k)*2+side] {
				for i, v := range curve {
					l.knots[j][i] += much / 1000 * v
				}
			}
		}
	}
	if g := r.ColorGrading; g != nil {
		for z, zone := range [3]models.ColorGradingZone{g.Highlights, g.Midtone, g.Shadows} {
			l.grade.light[z] = float64(zone.Brightness) / 100
			if zone.Chroma == 0 {
				continue
			}
			for k := range 3 {
				l.grade.adds[z][k] = float64(zone.Chroma) / 100 * around(n.Grades.Hues[k][:], float64(zone.Hue)/180*math.Pi)
			}
		}
		if l.grade.used() {
			l.graded = true
			l.grade.width = n.Grades.Width[0] + n.Grades.Width[1]*(float64(g.Blending)/100-.5)
			l.grade.moved = n.Grades.Balance * float64(g.Balance) / 100
		}
	}
	if s := r.Saturation; s != 0 {
		l.saturated = true
		at := float64(s+100) / 20
		i := max(0, min(int(at), 9))
		for k := range l.strength {
			l.strength[k] = lerp(n.Saturation.Strengths[i][k], n.Saturation.Strengths[i+1][k], at-float64(i))
		}
		_, side := amount(s)
		part, p := float64(s)/100, n.Saturation.Light[side]
		l.light = part*p[0] + part*part*p[1]
	}
	l.active = l.active || l.turned || l.graded || l.saturated || l.toned || l.contrast != 0
	return nil
}

// at is what grading adds to one inner channel at a level.
func (z *grading) at(k int, level float64) float64 {
	n := &fitted().Grades
	level = clip(level)
	x := level + z.moved
	part := func(v float64) float64 { return clip(v/z.width + 1) }
	shares := vec{part(x - n.Edges[3]), min(part(x-n.Edges[1]), part(n.Edges[2]-x)), part(n.Edges[0] - x)}
	var light, color float64
	for i, s := range shares {
		side := 1
		if z.light[i] < 0 {
			side = 0
		}
		light += s * z.light[i] * read(n.Light[side][:], level*16)
		color += s * z.adds[i][k]
	}
	return light + read(n.Strong[:], level*16)*color
}

// Patch is one neutral display color with everything about it that no
// setting changes. The changes of color grading and the Color Blender are
// worked out at the four corners around its inner color and mixed.
type Patch struct {
	light, own, cb, cr        float64
	restLight, restCb, restCr float64
	restOwn                   float64
	corners                   [4]corner
}

type corner struct {
	weight, light float64
	channels      vec
	hue           hue
}

// hue is an inner color difference as the neutral rendering shows it, and
// its place among the knots of the Color Blender.
type hue struct {
	knot                        int
	weights                     [4]float64
	cos, sin, more, strong, own float64
}

func newHue(u, v float64) hue {
	n := &fitted().Base
	angle, strong := math.Atan2(v, u), math.Sqrt(u*u+v*v)
	i, w := spline(turns, angle)
	out := angle + mixed(n.Turn[:], i, &w)
	h := hue{strong: strong, more: strong * math.Exp(mixed(n.Gain[:], i, &w)), own: strong * mixed(n.Light[:], i, &w)}
	h.sin, h.cos = math.Sincos(out)
	h.knot, h.weights = spline(hues, angle)
	return h
}

// innerHue is the hue that the neutral rendering shows as angle. It turns
// hues little, so repeating this soon stands still.
func innerHue(angle float64) float64 {
	n := &fitted().Base
	from := angle
	for range 40 {
		i, w := spline(turns, from)
		next := angle - mixed(n.Turn[:], i, &w)
		if next == from {
			break
		}
		from = next
	}
	return from
}

const levels = 48 // corners of the look's table for each 1 of brightness

// Place finds the inner color behind a neutral display color.
func Place(x [3]float64) Patch {
	n := fitted()
	y := vec(x).luma()
	cb, cr := (x[2]-y)/1.772, (x[0]-y)/1.402
	angle := innerHue(math.Atan2(cr, cb))
	k, w := spline(turns, angle)
	strong := find(n.Inner.Strong[:], math.Sqrt(cb*cb+cr*cr)) / 24 * n.Inner.Strongest * math.Exp(-mixed(n.Base.Gain[:], k, &w))
	light := find(n.Inner.Light[:], y)/32*n.Inner.Lightest - strong*mixed(n.Base.Light[:], k, &w)
	sin, cos := math.Sincos(angle)
	u, v := strong*cos, strong*sin

	var p Patch
	plain := newHue(u, v)
	p.light, p.own, p.cb, p.cr = light, plain.own, plain.more*plain.cos, plain.more*plain.sin
	a, b, c, d := n.Squares[0], n.Squares[1], n.Squares[2], n.Squares[3]
	area := a*d - b*c
	at := vec{light * levels, a*u + b*v, c*u + d*v}
	var low, part vec
	for i, z := range at {
		low[i] = math.Floor(z)
		part[i] = z - low[i]
	}
	// From corner to corner along the sides of the cube, first the one
	// that the color is furthest on.
	order := [3]int{0, 1, 2}
	for i := 1; i < 3; i++ {
		for j := i; j > 0 && part[order[j]] > part[order[j-1]]; j-- {
			order[j], order[j-1] = order[j-1], order[j]
		}
	}
	p.restLight, p.restOwn, p.restCb, p.restCr = light+p.own, p.own, p.cb, p.cr
	before := 1.
	for i := range p.corners {
		q := &p.corners[i]
		after := 0.
		if i < 3 {
			after = part[order[i]]
		}
		q.weight = before - after
		before = after
		q.light = low[0] / levels
		u, v := (d*low[1]-b*low[2])/area, (a*low[2]-c*low[1])/area
		q.hue = newHue(u, v)
		gray := q.light - n.Lean[0]*u - n.Lean[1]*v
		q.channels = vec{gray + 1.402*v, gray - (.299*1.402*v+.114*1.772*u)/.587, gray + 1.772*u}
		p.restLight -= q.weight * (q.light + q.hue.own)
		p.restOwn -= q.weight * q.hue.own
		p.restCb -= q.weight * (q.hue.more * q.hue.cos)
		p.restCr -= q.weight * (q.hue.more * q.hue.sin)
		if i < 3 {
			low[order[i]]++
		}
	}
	return p
}

// graded is a corner after color grading.
type graded struct {
	light float64
	hue   hue
}

func (l *Look) corner(c *corner) graded {
	n := fitted()
	x := c.channels
	for k, v := range x {
		x[k] = v + l.grade.at(k, v)
	}
	y := x.luma()
	u, v := (x[2]-y)/1.772, (x[0]-y)/1.402
	return graded{y + n.Lean[0]*u + n.Lean[1]*v, newHue(u, v)}
}

// blended is a color before Saturation: its light, its own light, which
// Saturation scales, and its two color differences.
type blended struct{ light, own, cb, cr float64 }

func (b *blended) add(l *Look, weight, light float64, h *hue) {
	more, own, cos, sin := h.more, h.own, h.cos, h.sin
	if l.turned {
		s, c := math.Sincos(mixed(l.knots[0][:], h.knot, &h.weights))
		more *= max(0, 1+mixed(l.knots[1][:], h.knot, &h.weights))
		own += h.strong * mixed(l.knots[2][:], h.knot, &h.weights)
		cos, sin = cos*c-sin*s, sin*c+cos*s
	}
	b.light += weight * light
	b.own += weight * own
	b.cb += weight * (more * cos)
	b.cr += weight * (more * sin)
}

func (l *Look) blend(p *Patch) blended {
	if l.graded {
		b := blended{p.restLight, 0, p.restCb, p.restCr}
		for i := range p.corners {
			g := l.corner(&p.corners[i])
			b.add(l, p.corners[i].weight, g.light, &g.hue)
		}
		return b
	}
	b := blended{p.light, p.own, p.cb, p.cr}
	if l.turned {
		b.own, b.cb, b.cr = p.restOwn, p.restCb, p.restCr
		for i := range p.corners {
			b.add(l, p.corners[i].weight, 0, &p.corners[i].hue)
		}
	}
	return b
}

func (l *Look) finish(b blended) vec {
	n := fitted()
	strong := max(math.Sqrt(b.cb*b.cb+b.cr*b.cr), 1e-9)
	much := read(n.Inner.Strong[:], strong/n.Inner.Strongest*24) / strong
	if l.saturated {
		much *= 1 + read(l.strength[:], min(strong, n.Saturation.Strongest)/n.Saturation.Strongest*16)
	}
	much = max(0, much)
	light := clip(read(n.Inner.Light[:], (b.light+(1+l.light)*b.own)/n.Inner.Lightest*32))
	cb, cr := max(-.5, min(.5, b.cb*much)), max(-.5, min(.5, b.cr*much))
	out := vec{light + 1.402*cr, 0, light + 1.772*cb}
	out[1] = (light - .299*out[0] - .114*out[2]) / .587
	var add float64
	if l.contrast != 0 {
		c, s := out.clipped(), n.Contrast.Shares
		seen := s[0]*c[0] + s[1]*c[1] + s[2]*c[2] + s[3]*max(c[0], c[1], c[2])
		add = l.contrast * read(n.Contrast.Adds[:], clip(seen)*32)
	}
	if l.toned {
		y := clip(out.luma() + add)
		add += read(l.tone[:], y*256) - y
	}
	for k := range out {
		out[k] = clip(out[k] + add)
	}
	return out
}

// At is the display color that the look makes of a patch.
func (l *Look) At(p *Patch) [3]float64 { return l.finish(l.blend(p)) }

// spline finds the four knots of a periodic cubic B-spline around an angle.
func spline(n int, angle float64) (int, [4]float64) {
	at := angle / (2 * math.Pi) * float64(n)
	if at < 0 {
		at += float64(n)
	}
	i := int(at)
	f := at - float64(i)
	e := 1 - f
	return i % n, [4]float64{e * e * e / 6, (3*f*f*f - 6*f*f + 4) / 6, (3*e*e*e - 6*e*e + 4) / 6, f * f * f / 6}
}

func mixed(knots []float64, i int, w *[4]float64) float64 {
	n := len(knots)
	if i > 0 && i < n-2 {
		k := knots[i-1 : i+3]
		return k[0]*w[0] + k[1]*w[1] + k[2]*w[2] + k[3]*w[3]
	}
	return knots[(i+n-1)%n]*w[0] + knots[i%n]*w[1] + knots[(i+1)%n]*w[2] + knots[(i+2)%n]*w[3]
}

func around(knots []float64, angle float64) float64 {
	i, w := spline(len(knots), angle)
	return mixed(knots, i, &w)
}

// read goes on straight past the ends of a table.
func read(table []float64, at float64) float64 {
	i := max(0, min(len(table)-2, int(math.Floor(at))))
	return table[i] + (table[i+1]-table[i])*(at-float64(i))
}

// find is the place in a rising table that has this value.
func find(table []float64, value float64) float64 {
	low, high := 0, len(table)-1
	for high-low > 1 {
		if middle := (low + high) / 2; table[middle] <= value {
			low = middle
		} else {
			high = middle
		}
	}
	return float64(low) + (value-table[low])/(table[high]-table[low])
}

func clip(x float64) float64       { return min(max(x, 0), 1) }
func lerp(a, b, t float64) float64 { return a + (b-a)*t }
func (a vec) clipped() vec         { return vec{clip(a[0]), clip(a[1]), clip(a[2])} }
func (a vec) luma() float64        { return a[0]*.299 + a[1]*.587 + a[2]*.114 }
