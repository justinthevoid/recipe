package reverse

import (
	"fmt"
	"math"
)

// V5 predicts a corrected target for every neutral chart row. Everything
// downstream of this emulator (including the menu search) is shared with v3.
type emulator struct {
	x       []rgb
	context [][22]float64
	nets    [5]network
}
type network struct {
	wb, primary, response, clr, para, p, move, grade, grading, vig []float64
	layers                                                         []mlp
}
type mlp struct {
	w, b, u, c, v []float64
	out           int
}

func (d *decoder) loadV5() (Predictor, error) {
	n := d.count()
	if n < 1 || n > 8192 || d.count() != 1 || d.count() != 18 || d.count() != 15 || d.count() != 8 || d.count() != 360 ||
		len(d.data) != 82182*4+n*(3*8+22*4+41*3*8+15*3*8) {
		return nil, fmt.Errorf("invalid reverse v5 dimensions or solver")
	}
	e := &emulator{x: make([]rgb, n), context: make([][22]float64, n)}
	m := &parameters{policy: 1, emulator: e, clarity: make([]rgb, 41*n), stops: make([][15]rgb, n)}
	read := func(size int) []float64 { v := make([]float64, size); d.read32(v); return v }
	for i := range e.nets {
		a := &e.nets[i]
		dims := [][4]int{{13, 20, 20, 3}, {27, 32, 32, 3}, {37, 48, 48, 5}, {34, 32, 32, 3}, {31, 40, 40, 4}, {24, 32, 32, 3}, {23, 32, 32, 3}, {46, 48, 48, 3}}
		if i < 3 {
			a.move = read(16)
		} else {
			a.wb, a.primary, a.response, a.clr, a.para, a.p = read(9), read(54), read(342), read(48), read(12), read(32)
			a.move, a.grade, a.grading = read(16), read(9), read(12)
			read(3) // shadow term overwritten before output in the reference
			a.vig = read(10)
			if i == 3 {
				dims = [][4]int{{13, 20, 20, 3}, {56, 40, 40, 5}, {53, 36, 36, 3}, {43, 40, 40, 3}}
			} else {
				dims = [][4]int{{31, 32, 24, 4}, {36, 32, 24, 3}, {25, 32, 24, 3}}
			}
		}
		for _, shape := range dims {
			j, h, k, o := shape[0], shape[1], shape[2], shape[3]
			a.layers = append(a.layers, mlp{read(j * h), read(h), read(h * k), read(k), read(k * o), o})
		}
	}
	for i := range e.x {
		d.read(e.x[i][:])
		for _, v := range e.x[i] {
			if v < 0 || v > 1 {
				d.bad = true
			}
		}
	}
	for i := range e.context {
		d.read32(e.context[i][:])
		for j, v := range e.context[i] {
			if math.Abs(v) > 100 || ((j < 3 || j == 9) && (v < 0 || v > 1)) {
				d.bad = true
			}
		}
	}
	for i := range m.clarity {
		d.read(m.clarity[i][:])
		for _, v := range m.clarity[i] {
			if math.Abs(v) > 1 {
				d.bad = true
			}
		}
	}
	for i := range m.stops {
		for j := range m.stops[i] {
			d.read(m.stops[i][j][:])
			for _, v := range m.stops[i][j] {
				if math.Abs(v) > 4 {
					d.bad = true
				}
			}
		}
	}
	if d.bad || len(d.data) != 0 {
		return nil, fmt.Errorf("invalid reverse model payload")
	}
	return m, nil
}

// White balance, primaries, basic tone, parametric tone and splits, polar
// grading, HSL, global controls, profile/process flags and four curve LUTs.
type emulatorInput [1102]float64

func (f *Features) emulatorInput() (emulatorInput, error) {
	var a emulatorInput
	r := f.input
	meta, err := r.EmulatorSettings()
	if err != nil {
		return a, err
	}
	if r.Kelvin > 0 {
		a[0] = 1
		a[1] = (1e6/float64(r.Kelvin) - 182) / 35
		a[2] = float64(r.AbsoluteTint) / 25
	}
	copy(a[3:], f.primary[0][:])
	copy(a[6:], f.primary[1][:])
	a[9] = r.Exposure
	copy(a[10:], f.tone[:])
	a[15], a[16], a[17] = f.detail[0], f.detail[2], f.detail[1]
	copy(a[18:], f.param[:])
	copy(a[22:], meta[:3])
	for i := range 3 {
		// The Global wheel moves every zone by the same amount.
		for k := range 3 {
			a[25+3*i+k] = f.grade[i][k] + f.grade[3][k]
		}
		a[27+3*i] /= .6
		copy(a[34+8*i:], f.hsl[i][:])
	}
	copy(a[58:], f.color[:])
	a[60], a[61] = f.balance, f.blend
	copy(a[62:], f.vignette[:])
	a[64], a[65], a[66] = meta[3], meta[4], unit(r.GrainAmount)
	copy(a[67:], f.profile[:])
	copy(a[71:], meta[5:8])
	if r.Monochrome {
		// The black-and-white mix lightens and darkens the same eight
		// colors, in place of the color luminance sliders.
		copy(a[50:], meta[8:])
	}
	for i, c := range f.curves {
		for j := range 257 {
			u := float64(j) / 256
			a[74+257*i+j] = c.at(u) - u
		}
	}
	for i, v := range a {
		a[i] = float64(float32(v))
	}
	return a, nil
}

func (m *parameters) emulate(a *emulatorInput, step int) ([]rgb, error) {
	if step < -20 || step > 20 {
		return nil, fmt.Errorf("invalid reverse v5 clarity step")
	}
	n := len(m.stops)
	y := make([]rgb, n)
	err := parallel(n, func(i int) error {
		b := m.emulator.context[i]
		count := 5
		if a[0] != 0 {
			count = 4
		}
		for j := range count {
			net := &m.emulator.nets[j]
			var row rgb
			if j < 3 {
				row = net.stages(a, b)
			} else {
				row = net.corrected(a, b, j == 3)
			}
			for k, v := range row {
				y[i][k] += v
			}
		}
		for k, v := range y[i] {
			v = v/float64(count) - m.clarity[(step+20)*n+i][k]
			if math.IsNaN(v) || math.IsInf(v, 0) {
				return fmt.Errorf("nonfinite reverse v5 prediction")
			}
			y[i][k] = clip(v)
		}
		return nil
	})
	return y, err
}

// A small dense layer stack with SiLU on both hidden layers. The last
// projection is linear with no bias. No allocations in the row loop.
func (l *mlp) run(x []float64) [5]float64 {
	var a, b [48]float64
	var out [5]float64
	dense := func(x, w, bias, dst []float64) {
		for i := range dst {
			sum := 0.
			if bias != nil {
				sum = bias[i]
			}
			for j, v := range w[:len(x)] {
				sum += x[j] * v
			}
			w = w[len(x):]
			if bias != nil {
				sum /= 1 + math.Exp(-sum)
			}
			dst[i] = sum
		}
	}
	dense(x, l.w, l.b, a[:len(l.b)])
	dense(a[:len(l.b)], l.u, l.c, b[:len(l.c)])
	dense(b[:len(l.c)], l.v, nil, out[:l.out])
	return out
}

type signals struct {
	data [56]float64
	n    int
}

func (x *signals) add(k float64, v ...float64) {
	for _, a := range v {
		x.data[x.n] = k * a
		x.n++
	}
}
func (x *signals) eval(l *mlp) [5]float64 { v := l.run(x.data[:x.n]); x.n = 0; return v }
func (x *signals) geo(b [22]float64, c rgb) {
	x.add(1, b[0]-.45, b[1]-.45, b[2]-.45)
	x.add(4, c[:]...)
	x.add(1, 4*math.Sqrt(dot(c, c)/3+1e-6), b[9])
}
func (x *signals) spatial(b [22]float64) {
	x.add(4, b[3:9]...)
	x.add(4, b[10], b[12], b[14])
	x.add(1, b[11], b[13], b[15])
	x.add(4, b[16:20]...)
}
func (x *signals) white(a *emulatorInput, b [22]float64) {
	x.add(1, a[0], a[1], a[2], 4*a[0]*b[20], 4*a[0]*b[21])
}
func (x *signals) primary(a *emulatorInput, c rgb) {
	for j := range 6 {
		x.add(12, c[j%3]*a[3+j])
	}
}
func (x *signals) splits(a *emulatorInput) { x.add(1, a[22]-.25, a[23]-.5, a[24]-.75) }
func (a *emulatorInput) lut(i int, x float64) float64 {
	q := clip(x) * 256
	// A malformed model can overflow the white balance transform. Keep
	// the index safe and propagate NaN to the finite-output check.
	j := max(0, min(255, int(q)))
	k := 74 + 257*i + j
	return a[k] + (q-float64(j))*(a[k+1]-a[k])
}
func mean3(x rgb) float64          { return (x[0] + x[1] + x[2]) / 3 }
func sub3(x, y rgb) rgb            { return rgb{x[0] - y[0], x[1] - y[1], x[2] - y[2]} }
func center3(x rgb, y float64) rgb { return rgb{x[0] - y, x[1] - y, x[2] - y} }
func opponent(x rgb) rgb           { return rgb{x[2] - x[1], x[0] - x[2], x[1] - x[0]} }
func wide(u rgb) rgb {
	for j, x := range u {
		if x < .04045 {
			u[j] = x / 12.92
		} else {
			u[j] = math.Pow((x+.055)/1.055, 2.4)
		}
	}
	return rgb{.529345*u[0] + .330072*u[1] + .140583*u[2], .098374*u[0] + .873462*u[1] + .028164*u[2], .016883*u[0] + .117672*u[1] + .865445*u[2]}
}
func (a *emulatorInput) zones(z, blend float64) rgb {
	z = clip(z)
	w := rgb{(1 - z) * (1 - z), 4 * z * (1 - z), z * z}
	var t rgb
	for i, v := range w {
		for j := range t {
			t[j] += a[25+3*i+j] * v * (1 + .5*blend*(2*v-1))
		}
	}
	return t
}

// Soft eight-band interpolation. Only the relative model needs the
// orange band weight, which modulates vibrance.
func (a *emulatorInput) sector(q rgb, move []float64, strength, angleScale, widthScale, eps float64) (rgb, float64) {
	x, y := 2*q[0]-q[1]-q[2], 1.7320508*(q[1]-q[2])
	if eps == .001 {
		y = 1.73205 * (q[1] - q[2])
	}
	length := math.Sqrt(x*x + y*y + eps)
	var weights [8]float64
	peak := math.Inf(-1)
	for j, d := range [8]float64{0, 30, 60, 120, 180, 240, 285, 325} {
		angle := d * math.Pi / 180
		scale := strength
		if move != nil {
			angle += angleScale * move[j]
			scale = math.Exp(strength + widthScale*move[j+8])
		}
		s, c := math.Sincos(angle)
		weights[j] = ((x*c+y*s)/length - 1) * scale
		peak = max(peak, weights[j])
	}
	sum := 0.
	var h rgb
	for j, w := range weights {
		v := math.Exp(w - peak)
		sum += v
		weights[j] = v
		for k := range h {
			h[k] += v * a[34+8*k+j]
		}
	}
	for k := range h {
		h[k] /= sum
	}
	return h, weights[1] / sum
}

func (s *signals) diff(k float64, x, y rgb) { d := sub3(x, y); s.add(k, d[:]...) }
func polar(v rgb, k float64) rgb {
	return rgb{v[0] + v[2], -.5*v[0] + k*v[1] + v[2], -.5*v[0] - k*v[1] + v[2]}
}
func luma(x rgb) float64 { return .288*x[0] + .712*x[1] }
func encodeWide(x rgb) rgb {
	for j, v := range x {
		x[j] = math.Pow(clip(v), 2.2)
	}
	v := rgb{2.0340786593719242*x[0] - .727332072732633*x[1] - .3067465866392912*x[2], -.22881258703238244*x[0] + 1.2317281169182948*x[1] - .002915529885912368*x[2], -.008569597449753233*x[0] - .1532857242113185*x[1] + 1.1618553216610716*x[2]}
	for j, t := range v {
		if t < .0031308 {
			v[j] = clip(12.92 * t)
		} else {
			v[j] = clip(1.055*math.Pow(t, 1/2.4) - .055)
		}
	}
	return v
}

// Three independently fitted networks share this sequence of stages.
func (n *network) stages(a *emulatorInput, b [22]float64) rgb {
	var s signals
	u := rgb(b[:3])
	y := mean3(u)
	c := center3(u, y)
	s.geo(b, c)
	s.white(a, b)
	wb := s.eval(&n.layers[0])
	s.geo(b, c)
	s.add(2, a[3:9]...)
	s.primary(a, c)
	s.add(1, a[64])
	s.add(1, a[67:73]...)
	cal := s.eval(&n.layers[1])
	s.geo(b, c)
	s.add(1, a[9:22]...)
	s.splits(a)
	s.white(a, b)
	s.add(1, a[62], a[63])
	s.add(1, a[67:73]...)
	ty := s.eval(&n.layers[2])
	s.geo(b, c)
	s.spatial(b)
	s.add(1, a[11], a[12])
	s.add(3, a[15:18]...)
	s.add(1, ty[:4]...)
	s.add(1, a[73])
	detail := s.eval(&n.layers[3])
	dy := 4*y*(1-y)*(.18*a[9]+.3*a[10]*(y-.5)+.14*(a[11]*y+a[12]*(1-y))) + .08*a[13]*y*y + .08*a[14]*(1-y)*(1-y) + .09*ty[0] + .046*detail[0]
	paper := wide(u)
	spacing := .045 + .15*b[8]
	var x, pred, mc, rc, mn, rn, slope, axis rgb
	for j := range 3 {
		offset := .055*cal[j] + .11*wb[j]*a[0]
		x[j] = u[j] + offset
		pred[j] = clip(x[j] + dy + (.31*ty[1]+.12*detail[1])*c[j])
		paper[j] = math.Sqrt(max(1e-6, paper[j]))
		axis[j] = clip(paper[j] + dy + .065*ty[2] + .09*ty[3]*c[j] + offset)
		mc[j] = a.lut(0, axis[j])
		rc[j] = a.lut(j+1, axis[j]+.62*mc[j])
		slope[j] = a.lut(j+1, axis[j]+spacing) - a.lut(j+1, axis[j]-spacing)
		mn[j] = a.lut(0, paper[j])
		rn[j] = a.lut(j+1, paper[j])
	}
	s.geo(b, c)
	s.add(9, mc[:]...)
	s.add(14, rc[:]...)
	s.add(9, mn[:]...)
	s.add(14, rn[:]...)
	s.add(12, slope[:]...)
	s.diff(5, axis, paper)
	s.add(1, a[71], a[72])
	s.add(1, ty[:3]...)
	point := s.eval(&n.layers[4])
	var mix rgb
	for j := range 3 {
		pred[j] += .85*mc[j] + mean3(rc) + .94*(rc[j]-mean3(rc)) + .06*point[j]
		mix[j] = pred[j]*.66 + x[j]*.34
	}
	h0, _ := a.sector(u, n.move, 2.6, .24, .65, .0003)
	h1, _ := a.sector(mix, n.move, 2.6, .24, .65, .0003)
	h2, _ := a.sector(paper, n.move, 2.6, .24, .65, .0003)
	s.geo(b, c)
	s.add(3, h0[:]...)
	s.add(3, h1[:]...)
	s.add(3, h2[:]...)
	s.add(4, a[58], a[59], a[17], a[15])
	s.diff(6, pred, u)
	dh := s.eval(&n.layers[5])
	chrom := center3(pred, mean3(pred))
	plane := opponent(chrom)
	var adjusted rgb
	for j := range 3 {
		delta := chrom[j]*(a[58]+.5*a[59]+.58*h1[1]) + .45*.577350269*plane[j]*h1[0] + .049*dh[j]
		adjusted[j] = (pred[j]+delta)*(1-a[65]) + a[65]*mean3(pred)
	}
	cast := a.zones(mean3(adjusted)+.32*a[60], a[61]-.5)
	tint := a.zones(y+.32*a[60], a[61]-.5)
	s.geo(b, c)
	s.add(10, cast[:]...)
	s.add(10, tint[:]...)
	s.add(5, a[25], a[28], a[31])
	s.add(1, a[60], a[61], a[71])
	s.diff(5, adjusted, u)
	dg := s.eval(&n.layers[6])
	s.geo(b, c)
	s.diff(7, x, u)
	s.diff(5, pred, u)
	s.diff(5, adjusted, u)
	s.add(12, rc[:]...)
	s.add(8, mc[:]...)
	s.add(9, slope[:]...)
	s.add(1, dh[:3]...)
	s.add(1, dg[:3]...)
	s.add(1, detail[:3]...)
	s.add(1, ty[:3]...)
	s.add(9, cast[:]...)
	s.add(3, h1[:]...)
	s.add(1, a[66], a[65])
	out := s.eval(&n.layers[7])
	grade := polar(cast, .866)
	for j := range 3 {
		adjusted[j] = clip(adjusted[j] + .18*grade[j] + .04*dg[j] + .047*out[j])
	}
	return adjusted
}

// The hybrid and legacy members each add their own learned correction
// to a common parametric transform. Only the hybrid sees as-shot gains.
func (n *network) corrected(a *emulatorInput, b [22]float64, hybrid bool) rgb {
	var s signals
	u := rgb(b[:3])
	y := mean3(u)
	c := center3(u, y)
	var offset rgb
	fixed := u
	if hybrid {
		s.white(a, b)
		s.geo(b, c)
		adapt := s.eval(&n.layers[0])
		for j := range 3 {
			offset[j] = .11 * a[0] * adapt[j]
			fixed[j] = clip(u[j] + offset[j])
		}
		s.geo(b, c)
		s.spatial(b)
		s.white(a, b)
		s.add(1, a[9:22]...)
		s.splits(a)
		s.add(1, a[62], a[63])
		s.add(1, a[67:71]...)
		s.add(6, a[11]*b[4], a[12]*b[5], a[15]*b[5], a[16]*b[6], a[17]*b[7])
	} else {
		s.diff(2, u, rgb{.45, .45, .45})
		s.add(5, b[3:9]...)
		s.add(1, b[9])
		s.add(1, a[:3]...)
		s.add(1, a[9:22]...)
		s.splits(a)
		s.add(1, a[62], a[63])
	}
	direct := n.relative(a, b, fixed)
	start := len(n.layers) - 3
	ts := s.eval(&n.layers[start])
	paper := wide(u)
	spacing := .025 + .2*b[8]
	var mc, cc, slope rgb
	for j := range 3 {
		tc := clip(math.Sqrt(max(1e-6, paper[j])) + .10*ts[0] + .10*ts[1]*c[j] + offset[j])
		mc[j] = a.lut(0, tc)
		cc[j] = a.lut(j+1, tc+.5*mc[j])
		slope[j] = a.lut(j+1, tc+spacing) - a.lut(j+1, tc-spacing)
	}
	var h0, h1, tint rgb
	if hybrid {
		h0, _ = a.sector(c, nil, 11, 0, 0, .0003)
		h1, _ = a.sector(direct, nil, 17, 0, 0, .0003)
		tint = a.zones(y+.05*ts[2]+.32*a[60], a[61]-.5)
		s.geo(b, c)
	} else {
		h0, _ = a.sector(c, nil, 11, 0, 0, .001)
		tint = a.zones(y+.3*a[60], 0)
		s.diff(2, u, rgb{.45, .45, .45})
		s.add(6, c[:]...)
	}
	s.add(15, cc[:]...)
	s.add(2, a[3:9]...)
	s.add(3, h0[:]...)
	if hybrid {
		s.add(3, h1[:]...)
	}
	s.add(10, tint[:]...)
	s.add(4, a[58], a[59])
	s.add(1, a[60], a[61], a[64])
	s.add(4, a[25:34]...)
	s.add(1, a[65])
	if hybrid {
		s.primary(a, c)
		s.add(1, a[67:73]...)
	}
	chroma := s.eval(&n.layers[start+1])
	gain := .055
	if hybrid {
		gain = .05
		s.geo(b, c)
		s.diff(6, direct, u)
		s.add(9, mc[:]...)
		s.add(12, cc[:]...)
		s.add(9, slope[:]...)
		s.add(1, chroma[:3]...)
		s.add(1, ts[:]...)
		s.add(2, h0[:]...)
		s.add(2, h1[:]...)
		s.add(10, tint[:]...)
		s.add(5, offset[:]...)
		s.add(1, a[15:18]...)
	} else {
		s.diff(1, u, rgb{.5, .5, .5})
		s.add(5, c[:]...)
		s.diff(6, direct, u)
		s.add(9, mc[:]...)
		s.add(12, cc[:]...)
		s.add(1, chroma[:3]...)
		s.add(1, ts[:4]...)
		s.add(1, h0[:]...)
	}
	late := s.eval(&n.layers[start+2])
	for j := range 3 {
		direct[j] = clip(direct[j] + gain*late[j] + .036*chroma[j] + .05*ts[2])
	}
	return direct
}

// Calibrated primaries, tone and spatial response, point curves, HSL,
// grading and vignette in a wide-gamut working space.
func (n *network) relative(a *emulatorInput, b [22]float64, u rgb) rgb {
	p := n.p
	linear := wide(u)
	var source, x rgb
	for j := range 3 {
		wb := 0.
		primary := 0.
		for k := range 3 {
			wb += a[k] * n.wb[3*k+j]
			for i := range 6 {
				primary += (linear[k] - mean3(linear)) * a[3+i] * n.primary[9*i+3*k+j]
			}
		}
		source[j] = math.Pow(max(1e-6, linear[j]), 1/2.2)
		x[j] = math.Pow(max(1e-6, linear[j]*math.Exp(.2*wb)+.28*primary), 1/2.2)
	}
	y := luma(x)
	c := center3(x, y)
	z := y - .5
	mid := 4 * y * (1 - y)
	spread := math.Sqrt(dot(c, c)/3 + 1e-5)
	hl := max(0., y-.65)
	sh := max(0., .3-y)
	basis := [19]float64{1, 2 * z, mid, 4 * z * mid, sh * 3, hl * 3, sh * sh * 10, hl * hl * 10, spread * 4, b[3] * 5, b[4] * 5, b[5] * 5, b[6] * 5, b[7] * 5, b[8] * 5, math.Abs(b[6]) * 4, b[7] * z * 8, math.Tanh(b[6] * 9), math.Tanh(b[4] * 15)}
	adjust := 0.
	for j := range 19 {
		for i := range 9 {
			v := a[9+i]
			adjust += basis[j] * v * (n.response[i*19+j] + math.Abs(v)*.6*n.response[(i+9)*19+j])
		}
	}
	delta := (.20*a[9]+.33*a[10]*z+.17*(a[11]*y+a[12]*(1-y)))*mid + .13*a[13]*y*y + .09*a[14]*(1-y)*(1-y) + .5*a[15]*b[5] + .056*adjust
	out := clip(y + delta)
	split := [5]float64{0, a[22], a[23], a[24], 1}
	for i := range 5 {
		split[i] += .12 * p[0] * (split[i] - .25*float64(i))
	}
	change := 0.
	for i := range 4 {
		center := (split[i+1]+split[i])*.5 + .04*n.para[3*i]
		width := (.114 + .38*(split[i+1]-split[i])) * math.Exp(.25*n.para[3*i+1])
		dist := (out - center) / max(.05, width)
		change += math.Exp(-dist*dist) * a[18+i] * (.115 + .07*n.para[3*i+2])
	}
	out = clip(out + change*4*out*(1-out))
	ampl := 0.
	shape := [4]float64{1, z * 2, mid, spread * 4}
	controls := [12]float64{a[9], a[10], a[11], a[12], a[13], a[14], a[15], a[16], a[17], a[0], a[1], a[2]}
	for j := range 4 {
		for k := range 12 {
			ampl += controls[k] * n.clr[4*k+j] * shape[j] * .21
		}
	}
	var master, channel rgb
	for j := range 3 {
		x[j] = out + c[j]*(1+ampl+.62*(out-y)/(y+.12))
		pos := x[j] + .045*p[1]*4*x[j]*(1-x[j]) + .15*p[2]*(out-y)
		master[j] = a.lut(0, pos)
		channel[j] = a.lut(j+1, pos+(.65+.45*p[5])*master[j])
	}
	m0 := luma(master)
	shift := center3(channel, mean3(channel))
	twist := opponent(shift)
	var hue rgb
	for j := range 3 {
		x[j] += (1+.15*p[3])*m0 + (.8+.32*p[4])*(master[j]-m0)
		x[j] += mean3(channel)*(1+.25*p[6]) + shift[j]*(1+.32*p[7]+.19*p[8]*z) + twist[j]*.577350269*.15*p[9] + .22*p[10]*(shift[j]-luma(shift))
		hue[j] = source[j] + (.32+.2*p[11])*(x[j]-source[j])
	}
	band, orange := a.sector(hue, n.move, 2.5, .14, .44, .0003)
	y = luma(x)
	c = center3(x, y)
	spread = math.Sqrt(dot(c, c)/3 + 1e-6)
	vib := min(1., max(.08, 1-3.5*spread)) * (.98 - .42*orange)
	boost := (1+.35*p[12])*a[58] + (.82+.4*p[13])*a[59]*vib + (.8+.4*p[14])*band[1] + .28*p[15]*math.Abs(band[1])*band[1] + .3*p[16]*a[17] + .25*p[17]*a[15]
	turn := opponent(c)
	for j := range 3 {
		x[j] = y + c[j]*(1+boost) + (turn[j]-luma(turn))*.577350269*band[0]*(.57+.4*p[18]) + band[2]*spread*(.96+.48*p[19]) + .2*p[20]*band[2]*c[j]
	}
	mono := mean3(x)
	for j := range 3 {
		x[j] += a[65] * (mono - x[j])
	}
	y = luma(x)
	v := clip(y - a[60]*(.22+.12*p[21]))
	zones := rgb{(1 - v) * (1 - v), 4 * v * (1 - v), v * v}
	env := 4 * y * (1 - y)
	var cast rgb
	for i := range 3 {
		scale := 1 + .6*(n.grading[4*i]+(y-.5)*n.grading[4*i+1]+(a[61]-.5)*n.grading[4*i+2]+env*n.grading[4*i+3])
		for j := range 3 {
			cast[j] += zones[i] * scale * a[25+3*i+j]
		}
	}
	grade := polar(cast, .8660254)
	r := b[9]
	vr := [5]float64{r, r * r, r * r * r, r * y, r * r * y}
	vig := .19*(a[62]+a[63])*r*r*y + a[66]*.015*p[23]*(.5-y)
	for i := range 5 {
		vig += vr[i] * (a[62]*n.vig[i] + a[63]*n.vig[i+5]) * .19
	}
	for j := range 3 {
		for i := range 3 {
			grade[j] += .38 * cast[i] * n.grade[3*i+j]
		}
		x[j] += grade[j]*(.13+.12*env+.035*p[22]) + vig
	}
	return encodeWide(x)
}
