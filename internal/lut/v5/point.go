package v5

import "math"

// profile identifies the two neighboring brightness knots of a fitted row.
type profile struct {
	i int
	t float64
}

func atBrightness(x float64) profile {
	z := clip(x) * 8
	i := min(int(z), 7)
	return profile{i, z - float64(i)}
}
func (b profile) three(v *[9]vec) vec { return mix(v[b.i], v[b.i+1], b.t) }
func (b profile) pair(v *[9][2]float64) (float64, float64) {
	a, c := v[b.i], v[b.i+1]
	return lerp(a[0], c[0], b.t), lerp(a[1], c[1], b.t)
}

type gradeInput struct {
	u, z vec
	mask uint64
}

func (p *fit) gradeInput(x vec, b profile) gradeInput {
	// Work in fitted grading primaries and invert the quadratic lookup
	// coordinate after applying the three independent grading curves.
	a := p.Grade
	scale, power, quad, offset := a[6], a[7], a[8], a[9]
	var input vec
	for k, v := range x {
		input[k] = math.Pow(v+.055, power)
	}
	u := p.primaries.apply(input)
	shift := b.three(&p.Ordinate)
	var in gradeInput
	for k, y := range u {
		v := math.Pow(max(1e-8, y), 1/power) - .055
		in.u[k] = v
		z := clip(scale*v+quad*v*(1-v)+offset+shift[k]) * 64
		in.z[k] = z
		in.mask |= 1 << min(int(z), 63)
	}
	return in
}

func (p *fit) grade(x vec, s *settings, b profile) (vec, vec) {
	return p.applyGrade(x, s, b, p.gradeInput(x, b))
}

func (p *fit) applyGrade(x vec, s *settings, b profile, in gradeInput) (vec, vec) {
	scale, power, quad := p.Grade[6], p.Grade[7], p.Grade[8]
	u := in.u
	var delta, gradient vec
	for k, z := range in.z {
		i := min(int(z), 63)
		t := z - float64(i)
		delta[k] = lerp(s.grade[i][k], s.grade[i+1][k], t)
		gradient[k] = lerp(s.gradient[i][k], s.gradient[i+1][k], t)
	}
	push := b.three(&p.Push)
	for k, v := range u {
		d := delta[k]*(1+push[k]) + delta[0]*p.Cross[0][k] + delta[1]*p.Cross[1][k] + delta[2]*p.Cross[2][k]
		slope := scale + quad*(1-2*v)
		corrected := v + 2*d/(slope+math.Sqrt(max(.01, slope*slope-4*quad*d)))
		u[k] = math.Pow(max(0, corrected+.055), power)
	}
	g := p.inverse.apply(u)
	for k, v := range g {
		g[k] = clip(math.Pow(max(v, 1e-8), 1/power) - .055)
	}
	// Separate luma and chroma before the local brightness correction.
	e := p.Extra
	diff := g.sub(x)
	l, center := diff.luma(), x.luma()-.5
	for k := range g {
		g[k] = clip(g[k] + l*(e[0]+e[1]*center) + (diff[k]-l)*(e[2]+e[3]*s.sat+e[4]*center+e[5]*math.Abs(l)))
	}
	if p.current {
		diff = g.sub(x)
		l = diff.luma()
		level := b.three(&p.Level)
		for k := range g {
			row := mix(p.Mix[b.i][k], p.Mix[b.i+1][k], b.t)
			dc := diff[k] - l
			g[k] = clip(g[k] + row.dot(diff) + dc*(level[0]*l+level[1]*dc+level[2]*s.sat))
		}
	}
	return g, gradient
}

type sector struct {
	i, j int
	t    float64
}

func ring(z float64) sector {
	n := math.Floor(z)
	return sector{int(n) & 31, (int(n) + 1) & 31, z - n}
}
func (a sector) sample(row *[32]vec) vec { return mix(row[a.i], row[a.j], a.t) }

// The 16-row coefficients repeat on pairs of adjacent knots before interpolation.
func (a sector) half(row *[16]vec) vec { return mix(row[a.i/2], row[a.j/2], a.t) }

type response struct {
	sector                 int
	y, cb, cr, chroma, low float64
	dc, dh, dg, dl, dy     float64
	blur, blur2, blended   vec
}

func (p *fit) blend(x, g vec, s *settings, b profile) response {
	y := g.luma()
	cb := (g[2] - y) / 1.772
	cr := (g[0] - y) / 1.402
	c := math.Sqrt(cb*cb + cr*cr + 1e-15)
	hue := math.Atan2(cr, cb+1e-12)
	pos := math.Mod(28-hue*(16/math.Pi), 32)
	a := ring(pos)
	v, w := p.Spread[a.i], p.Spread[a.j]
	pos += lerp(p.Sector[a.i], p.Sector[a.j], a.t)
	pos += lerp(v[0], w[0], a.t)*c*8 + lerp(v[1], w[1], a.t)*(y-.5)
	a = ring(pos)
	low := 1 / (1 + sq(c/.032))
	band := a.sample(&s.bank)
	near, far := a.sample(&s.blur), a.sample(&s.blur2)
	base, relief := a.sample(&p.Response), a.sample(&p.Relief)
	blur := p.Blur
	for k := range band {
		band[k] += (p.Softness[0] + p.Softness[1]*low) * near[k]
		band[k] += (blur[0] + blur[1]*low + blur[2]*sq(low)) * far[k]
		band[k] += (blur[3]*sq(low) + blur[4]*c) * near[k]
		band[k] *= base[k] + low*relief[k]
	}
	dh, dg, dl := band[0], band[1], band[2]
	sat := s.sat
	f := p.Sat
	positive, negative := max(0, sat), min(0, sat)
	dc := positive*(f[3]+f[5]*(1-low)+f[6]*positive) + negative*(f[4]+f[7]*(1-low))
	co := a.half(&p.Coupling)
	dc *= 1 + co[0]
	dy := sat * (f[0]*c + f[1]*cb + f[2]*cr + co[1]*c)
	e := p.Extra
	mid := y - .5
	dc *= 1 + e[6]*c + e[7]*mid + e[8]*sq(low) + e[9]*sq(mid)
	dy += c * sat * (e[10]*mid + e[11]*c + e[12]*low + e[13]*sat)

	d := p.Density
	diff := g.sub(x)
	deltaY := diff.luma()
	deltaC := math.Sqrt(max(1e-12, sq(diff[0]-deltaY)+sq(diff[1]-deltaY)+sq(diff[2]-deltaY)))
	if !p.current {
		// The reference fit reused the positive saturation coefficient as
		// the profile coordinate, retaining the original brightness interval.
		b.t = f[3] - float64(b.i)
	}
	gain, light := b.pair(&p.Transfer)
	dc *= 1 + gain + d[0]*deltaC + d[1]*deltaY + d[2]*low*sat + d[3]*c*sat
	dy += c * sat * (light + d[4]*deltaC + d[5]*deltaY)
	dh *= 1 + d[6]*mid
	dl *= 1 + d[7]*mid
	if p.current {
		var gain, axes [6]float64
		for k := range gain {
			gain[k] = lerp(p.Profile[b.i][k], p.Profile[b.i+1][k], b.t)
			axes[k] = lerp(p.Axes[a.i/2][k], p.Axes[a.j/2][k], a.t)
		}
		dh *= 1 + gain[0] + gain[3]*low
		dg *= 1 + gain[1] + gain[3]*low
		dl *= 1 + gain[2] + gain[3]*low
		dc *= 1 + gain[4]*dc + gain[5]*low
		shade := a.half(&p.Shade)
		// The fitted network sampled both blur features after the original
		// interpolation weight had been rebound to the third shade term.
		// Keep the hue interval but use that weight for these features only.
		residualSector := sector{a.i, a.j, shade[2]}
		near, far = residualSector.sample(&s.blur), residualSector.sample(&s.blur2)
		dh, dg, dl = dh*(1+shade[0]*mid)+axes[0]*dg+axes[1]*dl,
			dg*(1+shade[1]*mid)+axes[2]*dh+axes[3]*dl,
			dl*(1+shade[2]*mid)+axes[4]*dh+axes[5]*dg
		r := p.Roll
		toe := clip(1 - min(g[0], g[1], g[2])/.18)
		head := clip((max(g[0], g[1], g[2]) - .78) / .22)
		dc *= 1 + r[0]*toe + r[1]*head + r[2]*toe*dc + r[3]*head*dc
		dg *= 1 + r[4]*c + r[5]*dc + r[6]*dg + r[7]*math.Abs(dh)
		dh *= 1 + r[8]*c
		dl *= 1 + r[9]*c
	}
	q := p.Interaction
	theta := hue + dh*(1+q[0]*dg+q[1]*dc) + co[2]*sat
	rad := c * max(0, (1+dc)*(1+dg)+q[2]*dg*dc+q[3]*sq(dh))
	lum := y + dy + c*(dl*(1+(1+q[4])*dc)+q[5]*dg*dc+q[6]*dh+q[7]*dg)
	sin, cos := math.Sincos(theta)
	return response{a.i, y, cb, cr, c, low, dc, dh, dg, dl, dy, near, far, rgb(lum, rad*cos, rad*sin)}
}

func (p *fit) point(x vec, s *settings) vec {
	b := atBrightness(x.luma())
	g, grad := p.grade(x, s, b)
	return p.finish(x, g, grad, s, p.blend(x, g, s, b))
}

func (p *fit) finish(x, g, grad vec, s *settings, r response) vec {
	c := r.chroma
	t := p.Tone
	color := mix(r.blended, r.blended.clipped(), t[3])
	l := color.luma()
	var perChannel vec
	for k, v := range color {
		perChannel[k] = s.contrastShape.at(l + t[0]*(v-l))
	}
	peak := s.contrastShape.at(max(color[0], color[1], color[2]))
	lc := l + s.contrast*(t[2]*lerp(perChannel.luma(), peak, t[1])+t[5]*c)
	m := lc + s.master.at(lc)
	change := s.natural.at(m) + t[4]*s.alt.at(m)
	sh := p.Shoulder
	bend := s.bend.at(m)
	change += bend*(sh[0]+sh[1]*c+sh[2]*sq(l-.5)) + change*(sh[3]+sh[4]*(l-.5))
	change += (m - l) * (sh[5] + sh[6]*(l-.5))
	var out vec
	for k, v := range color {
		v += (v - l) * (sh[7]*change + sh[8]*(m-l) + sh[9]*c*s.contrast)
		y := v + (m - l + change + t[6]*c*change + t[7]*c*(m-l))
		if p.current {
			a, b := atBrightness(x[k]).pair(&p.Boundary)
			y += a*(m-l+change) + b*(v-x[k])
		}
		// Smooth both gamut boundaries without clipping before the residual.
		q := p.Knee
		y += (max(.13-x[k], 0)*q[0]+max(x[k]-.85, 0)*q[1])*(y-x[k]) + q[2]*(clip(y)-y)
		y += q[3] * c * (change + m - l)
		width := math.Abs(y-x[k])*q[4] + c*math.Abs(s.sat)*q[5]
		y = .5 * (y + math.Sqrt(y*y+width*width+1e-14))
		out[k] = 1 - .5*((1-y)+math.Sqrt(sq(1-y)+width*width+1e-14))
	}
	if p.current {
		residual := p.residual(x, g, grad, out, r, change, m-l, bend, s.slope.at(m))
		for k := range out {
			out[k] += residual[k]
		}
	}
	return out.clipped()
}
