package converter_test

import (
	"math"
	"testing"
)

type triple [3]float64

// Encoded sRGB -> CIELAB with D65 white, no chromatic adaptation.
func labD65(rgb triple) triple {
	for i, v := range rgb {
		if v <= .04045 {
			rgb[i] = v / 12.92
		} else {
			rgb[i] = math.Pow((v+.055)/1.055, 2.4)
		}
	}
	r, g, b := rgb[0], rgb[1], rgb[2]
	f := func(v float64) float64 {
		if v > 216./24389 {
			return math.Cbrt(v)
		}
		return (24389./27*v + 16) / 116
	}
	x := f((.4124564*r + .3575761*g + .1804375*b) / .95047)
	y := f(.2126729*r + .7151522*g + .072175*b)
	z := f((.0193339*r + .119192*g + .9503041*b) / 1.08883)
	return triple{116*y - 16, 500 * (x - y), 200 * (y - z)}
}

// CIEDE2000 with kL = kC = kH = 1. Angles are in radians.
func deltaE00(a, b triple) float64 {
	const deg = math.Pi / 180
	sq := func(x float64) float64 { return x * x }
	ratio := func(c float64) float64 {
		p := math.Pow(c, 7)
		return math.Sqrt(p / (p + 6103515625)) // 25^7
	}
	meanC := (math.Hypot(a[1], a[2]) + math.Hypot(b[1], b[2])) / 2
	g := .5 * (1 - ratio(meanC))
	polar := func(v triple) (float64, float64) {
		x := v[1] * (1 + g)
		h := math.Atan2(v[2], x)
		if h < 0 {
			h += 2 * math.Pi
		}
		return math.Hypot(x, v[2]), h
	}
	c1, h1 := polar(a)
	c2, h2 := polar(b)
	c := (c1 + c2) / 2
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
	t := 1 - .17*math.Cos(h-30*deg) + .24*math.Cos(2*h) + .32*math.Cos(3*h+6*deg) - .20*math.Cos(4*h-63*deg)
	rotation := -2 * ratio(c) * math.Sin(60*deg*math.Exp(-sq((h-275*deg)/(25*deg))))
	l := sq((a[0]+b[0])/2 - 50)
	dl := (b[0] - a[0]) / (1 + .015*l/math.Sqrt(20+l))
	dc := (c2 - c1) / (1 + .045*c)
	dH := 2 * math.Sqrt(c1*c2) * math.Sin(dh/2) / (1 + .015*c*t)
	return math.Sqrt(dl*dl + dc*dc + dH*dH + rotation*dc*dH)
}

func TestV5ColorMetric(t *testing.T) {
	// Sharma, Wu and Dalal supplementary test pairs, including an achromatic sample.
	for _, tc := range []struct {
		a, b triple
		want float64
	}{
		{triple{50, 2.6772, -79.7751}, triple{50, 0, -82.7485}, 2.0425},
		{triple{50, 3.1571, -77.2803}, triple{50, 0, -82.7485}, 2.8615},
		{triple{50, 0, 0}, triple{50, -1, 2}, 2.3669},
		{triple{50, 2.49, -.001}, triple{50, -2.49, .0009}, 7.1792},
	} {
		if d := deltaE00(tc.a, tc.b); math.Abs(d-tc.want) > .00005 {
			t.Errorf("got %.6f, want %.4f", d, tc.want)
		}
	}
	if d := deltaE00(labD65(triple{1, 1, 1}), triple{100, 0, 0}); d > .0001 {
		t.Fatal("sRGB white", d)
	}
}

type cube [32 * 32 * 32]triple

// Evaluate a separate 65³ test grid, including both boundaries and points
// between the reference knots. No generator interpolation code is shared.
func (c *cube) sample(r, g, b int) triple {
	var out triple
	var start int
	var f [3][2]float64
	for k, v := range [3]int{r, g, b} {
		q := float64(v) * 31 / 64
		i := min(int(q), 30)
		start = start*32 + i
		f[k] = [2]float64{1 - (q - float64(i)), q - float64(i)}
	}
	for dr, wr := range f[0] {
		for dg, wg := range f[1] {
			for db, wb := range f[2] {
				node := c[start+1024*dr+32*dg+db]
				for k := range out {
					out[k] += node[k] * wr * wg * wb
				}
			}
		}
	}
	return out
}
