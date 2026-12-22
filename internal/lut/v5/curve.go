package v5

import (
	"errors"
	"math"

	"github.com/justinthevoid/recipe/internal/models"
)

// project reconstructs the reference CLI's eight-point curve from the
// stored bank, including its range and scalar effects. The graphical points
// alone are not the input to the calibrated model.
func project(samples *[257]uint16) ([]models.ToneCurvePoint, error) {
	var q [257]float64
	nonzero := false
	for i, w := range samples {
		if w > 32768 {
			return nil, errors.New("v5 stored curve exceeds 32768")
		}
		nonzero = nonzero || w != 0
		q[i] = float64(min((int(w)+4)/8, 4095))
	}
	if !nonzero {
		return nil, errors.New("v5 stored curve is empty")
	}

	// Resample the q12 piecewise-linear target onto the integer XMP grid.
	// Fix each candidate ordinate at its nearest representable byte.
	var target, value [256]float64
	var y [256]int
	for i := range target {
		n := int(q[i])*(255-i) + int(q[i+1])*i
		target[i] = float64(n) / 255
		y[i] = (2*n + 4095) / 8190
		value[i] = float64(y[i]) * (4095.0 / 255)
	}
	// On every candidate segment the maximum absolute error occurs at a
	// segment endpoint or one of the original 257 breakpoints.
	cost := new([256][256]float64)
	for b := 1; b < 256; b++ {
		for a := 0; a < b; a++ {
			slope := (value[b] - value[a]) / float64(b-a)
			loss := max(math.Abs(value[a]-target[a]), math.Abs(value[b]-target[b]))
			for i := (a*256 + 254) / 255; i <= b*256/255; i++ {
				loss = max(loss, math.Abs(value[a]+slope*(float64(i*255)/256-float64(a))-q[i]))
			}
			cost[b][a] = loss
		}
	}
	// Minimize worst segment error. Strict comparisons select fewer points,
	// then the earliest predecessor on ties.
	var prev [9][256]int
	var dp, next [256]float64
	for i := 1; i < 256; i++ {
		dp[i] = math.Inf(1)
	}
	count, best := 0, math.Inf(1)
	for k := 2; k <= 8; k++ {
		for b := range next {
			next[b] = math.Inf(1)
			for a := k - 2; a < b; a++ {
				if loss := max(dp[a], cost[b][a]); loss < next[b] {
					next[b], prev[k][b] = loss, a
				}
			}
		}
		if next[255] < best {
			count, best = k, next[255]
		}
		dp = next
	}
	pts := make([]models.ToneCurvePoint, count)
	x := 255
	for k := count; k > 0; k-- {
		pts[k-1] = models.ToneCurvePoint{Input: x, Output: y[x]}
		x = prev[k][x]
	}
	return pts, nil
}

// Both cubic interpolants pass through the same knots. The fitted model
// uses their difference, the local PCHIP slope and the blurred residual.
func (s *settings) storedCurve(pts []models.ToneCurvePoint) {
	n := len(pts)
	var x, y, h, d, second, slope [10]float64
	for i, p := range pts {
		x[i], y[i] = float64(p.Input)/255, float64(p.Output)/255
		if i > 0 {
			h[i-1] = x[i] - x[i-1]
			d[i-1] = (y[i] - y[i-1]) / h[i-1]
		}
	}
	// Natural cubic, solved by tridiagonal elimination.
	var diag [10]float64
	for i := 1; i < n-1; i++ {
		diag[i] = 2 * (h[i-1] + h[i])
		second[i] = 6 * (d[i] - d[i-1])
		if i > 1 {
			f := h[i-1] / diag[i-1]
			diag[i] -= f * h[i-1]
			second[i] -= f * second[i-1]
		}
	}
	for i := n - 2; i > 0; i-- {
		second[i] = (second[i] - h[i]*second[i+1]) / diag[i]
	}
	// Shape-preserving Hermite slopes, with limited one-sided endpoints.
	slope[0], slope[n-1] = d[0], d[0]
	if n > 2 {
		slope[0] = endpoint(h[0], h[1], d[0], d[1])
		slope[n-1] = endpoint(h[n-2], h[n-3], d[n-2], d[n-3])
		for i := 1; i < n-1; i++ {
			if d[i-1]*d[i] > 0 {
				a, b := 2*h[i]+h[i-1], h[i]+2*h[i-1]
				slope[i] = (a + b) / (a/d[i-1] + b/d[i])
			}
		}
	}
	var residual curve
	j := 0
	for i := range residual {
		z := float64(i) / intervals
		for j < n-2 && z > x[j+1] {
			j++
		}
		b := (z - x[j]) / h[j]
		a := 1 - b
		f := a*y[j] + b*y[j+1] + ((a*a*a-a)*second[j]+(b*b*b-b)*second[j+1])*h[j]*h[j]/6
		p := a*a*(1+2*b)*y[j] + b*b*(1+2*a)*y[j+1] + a*b*h[j]*(a*slope[j]-b*slope[j+1])
		s.natural[i], s.alt[i], residual[i] = f-z, p-f, p-z
		s.active = s.active || f != z
	}
	// gaussian_filter1d(sigma=.035*N, truncate=4, mode=nearest)
	const sigma = .035 * intervals
	radius := int(math.Round(4 * sigma))
	kernel := make([]float64, 2*radius+1)
	sum := 0.0
	for i := range kernel {
		kernel[i] = math.Exp(-.5 * sq(float64(i-radius)/sigma))
		sum += kernel[i]
	}
	for i, v := range residual {
		lo, hi := max(0, i-1), min(intervals, i+1)
		s.slope[i] = (residual[hi] - residual[lo]) * intervals / float64(hi-lo)
		var filtered float64
		for k, w := range kernel {
			filtered += w * residual[min(intervals, max(0, i+k-radius))]
		}
		s.bend[i] = filtered/sum - v
	}
}

func endpoint(h0, h1, d0, d1 float64) float64 {
	v := ((2*h0+h1)*d0 - h0*d1) / (h0 + h1)
	if v*d0 <= 0 {
		return 0
	}
	if d0*d1 < 0 && math.Abs(v) > 3*math.Abs(d0) {
		return 3 * d0
	}
	return v
}
