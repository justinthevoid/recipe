package reverse

import "math"

func square(x float64) float64 { return x * x }
func norm2(x rgb) float64      { return square(x[0]) + square(x[1]) + square(x[2]) }

// Encoded sRGB to CIELAB, D65 reference white.
func lab(x rgb) rgb {
	for i, v := range x {
		if v <= .04045 {
			x[i] = v / 12.92
		} else {
			x[i] = math.Pow((v+.055)/1.055, 2.4)
		}
	}
	f := func(v float64) float64 {
		if v > 216./24389 {
			return math.Cbrt(v)
		}
		return (24389./27*v + 16) / 116
	}
	r, g, b := x[0], x[1], x[2]
	X := f((.4124564*r + .3575761*g + .1804375*b) / .95047)
	Y := f(.2126729*r + .7151522*g + .072175*b)
	Z := f((.0193339*r + .119192*g + .9503041*b) / 1.08883)
	return rgb{116*Y - 16, 500 * (X - Y), 200 * (Y - Z)}
}

// The squared length is CIEDE2000 squared (all three factors equal to
// one). Rotate the two chromatic components back to Cartesian axes for
// stable derivatives on the gray axis.
func residual(a, b rgb) rgb {
	const deg = math.Pi / 180
	ratio := func(c float64) float64 {
		c2 := c * c
		p := c2 * c2 * c2 * c
		return math.Sqrt(p / (p + 6103515625))
	}
	g := 1.5 - .5*ratio((math.Hypot(a[1], a[2])+math.Hypot(b[1], b[2]))/2)
	polar := func(c rgb) (float64, float64) {
		h := math.Atan2(c[2], c[1]*g)
		if h < 0 {
			h += 2 * math.Pi
		}
		return math.Hypot(c[1]*g, c[2]), h
	}
	c1, h1 := polar(a)
	c2, h2 := polar(b)
	dh, h := h2-h1, (h1+h2)/2
	if c1*c2 == 0 {
		dh, h = 0, h1+h2
	} else if math.Abs(dh) > math.Pi {
		dh -= math.Copysign(2*math.Pi, dh)
		if h < math.Pi {
			h += math.Pi
		} else {
			h -= math.Pi
		}
	}
	c := (c1 + c2) / 2
	t := 1 - .17*math.Cos(h-30*deg) + .24*math.Cos(2*h) + .32*math.Cos(3*h+6*deg) - .2*math.Cos(4*h-63*deg)
	cross := -ratio(c) * math.Sin(60*deg*math.Exp(-square((h-275*deg)/(25*deg))))
	l := square((a[0]+b[0])/2 - 50)
	dl := (b[0] - a[0]) / (1 + .015*l/math.Sqrt(20+l))
	dc := (c2 - c1) / (1 + .045*c)
	dt := 2 * math.Sqrt(c1*c2) * math.Sin(dh/2) / (1 + .015*c*t)
	dc, dt = dc+cross*dt, dt*math.Sqrt(1-cross*cross)
	s, k := math.Sincos(h)
	return rgb{dl, dc*k - dt*s, dc*s + dt*k}
}
