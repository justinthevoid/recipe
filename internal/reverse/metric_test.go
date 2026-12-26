package reverse

import (
	"math"
	"testing"
)

func TestMetric(t *testing.T) {
	for _, p := range []struct {
		a, b rgb
		d    float64
	}{
		{rgb{50, 2.6772, -79.7751}, rgb{50, 0, -82.7485}, 2.0425},
		{rgb{50, 0, 0}, rgb{50, -1, 2}, 2.3669},
		{rgb{50, 2.49, -.001}, rgb{50, -2.49, .0009}, 7.1792},
	} {
		if d := math.Sqrt(norm2(residual(p.a, p.b))); math.Abs(d-p.d) > .00005 {
			t.Fatalf("DE00 = %v, want %v", d, p.d)
		}
	}
}
