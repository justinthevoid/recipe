package reverse

import (
	"fmt"
	"math"
	"sort"

	"github.com/justinthevoid/recipe/internal/models"
)

// The feature curves are PCHIP with one-sided end slopes and constant
// extension. NP3's saved bank uses a different (natural cubic) interpolant.
type curve struct{ x, y, m []float64 }

func newCurve(pts []models.ToneCurvePoint) (curve, error) {
	n := len(pts)
	if n == 0 {
		return curve{}, nil
	}
	if n < 2 || n > 256 {
		return curve{}, fmt.Errorf("expected 2..256 curve points")
	}
	c := curve{make([]float64, n), make([]float64, n), make([]float64, n)}
	h, d := make([]float64, n-1), make([]float64, n-1)
	for i, p := range pts {
		c.x[i], c.y[i] = float64(p.Input)/255, float64(p.Output)/255
		if i > 0 {
			h[i-1] = c.x[i] - c.x[i-1]
			if h[i-1] <= 0 {
				return curve{}, fmt.Errorf("curve inputs must strictly increase")
			}
			d[i-1] = (c.y[i] - c.y[i-1]) / h[i-1]
		}
	}
	if n == 2 {
		c.m[0], c.m[1] = d[0], d[0]
		return c, nil
	}
	end := func(i, j int) float64 {
		s := ((2*h[i]+h[j])*d[i] - h[i]*d[j]) / (h[i] + h[j])
		if s*d[i] <= 0 {
			return 0
		}
		if d[i]*d[j] < 0 && math.Abs(s) > 3*math.Abs(d[i]) {
			return 3 * d[i]
		}
		return s
	}
	c.m[0], c.m[n-1] = end(0, 1), end(n-2, n-3)
	for i := 1; i < n-1; i++ {
		if d[i-1]*d[i] > 0 {
			a, b := 2*h[i]+h[i-1], h[i]+2*h[i-1]
			c.m[i] = (a + b) / (a/d[i-1] + b/d[i])
		}
	}
	return c, nil
}

func (c curve) at(u float64) float64 {
	if len(c.x) == 0 {
		return u
	}
	j := sort.SearchFloat64s(c.x, u)
	if j == 0 {
		return c.y[0]
	}
	if j == len(c.x) {
		return c.y[j-1]
	}
	i := j - 1
	h := c.x[j] - c.x[i]
	b := (u - c.x[i]) / h
	a := 1 - b
	return clip(a*a*(1+2*b)*c.y[i] + b*b*(1+2*a)*c.y[j] + a*b*h*(a*c.m[i]-b*c.m[j]))
}
