package np3

import (
	"errors"
	"fmt"
	"math"
	"sort"
)

// ErrGammaPoints reports an authored NCP0310 gamma record whose graph points
// cannot define a saved bank.
var ErrGammaPoints = errors.New("invalid NCP0310 authored gamma points")

// GammaBankFromPoints recomputes the 257-word saved bank of a 578-byte
// NCP0310 gamma record (tag 2, beginning with "I0") from its authored
// graph points, input/output bounds and scalar.
//
// The camera uses the saved bank and NX Studio can regenerate it from the
// graph. Keep these representations synchronized by evaluating a natural cubic
// spline through the authored points, evaluated over the input bounds, plus
// a scalar correction over the authored knot span, scaled to the output bounds.
func GammaBankFromPoints(record []byte) ([257]uint16, error) {
	var bank [257]uint16
	if len(record) != nativeGammaBytes || record[0] != 'I' || record[1] != '0' {
		return bank, fmt.Errorf("%w: expected a %d-byte I0 record", ErrGammaPoints, nativeGammaBytes)
	}
	lo, hi, bot, top := float64(record[2]), float64(record[3]), float64(record[4]), float64(record[5])
	gamma := float64(record[6]) + float64(record[7])/100
	count := int(record[8])
	if count < 2 || count > 20 {
		return bank, fmt.Errorf("%w: point count %d", ErrGammaPoints, count)
	}
	if hi <= lo || top <= bot || gamma <= 0 {
		return bank, fmt.Errorf("%w: bounds or scalar", ErrGammaPoints)
	}
	x := make([]float64, count)
	y := make([]float64, count)
	for i := range x {
		x[i] = float64(record[9+2*i])
		y[i] = float64(record[10+2*i])
		if i > 0 && x[i] <= x[i-1] {
			return bank, fmt.Errorf("%w: inputs must strictly increase", ErrGammaPoints)
		}
	}
	m := naturalSecondDerivatives(x, y)
	for j := 0; j < 257; j++ {
		t := float64(j) * (255.0 / 256.0)
		w := clamp01((t-lo)/(hi-lo)) * 255
		u := clamp01((w - x[0]) / (x[count-1] - x[0]))
		a := evalNatural(x, y, m, w) / 255
		a += math.Pow(u, 1/gamma) - u
		code := math.Floor((bot+(top-bot)*clamp01(a))*32767/255 + 0.5)
		bank[j] = uint16(code)
	}
	return bank, nil
}

func clamp01(v float64) float64 { return math.Min(1, math.Max(0, v)) }

// naturalSecondDerivatives solves the natural-spline system with zero end
// second derivatives. The system is symmetric, diagonally dominant and
// tridiagonal, so elimination without pivoting matches partial-pivot LU.
func naturalSecondDerivatives(x, y []float64) []float64 {
	n := len(x)
	m := make([]float64, n)
	if n < 3 {
		return m
	}
	h := make([]float64, n-1)
	d := make([]float64, n-1)
	for i := range h {
		h[i] = x[i+1] - x[i]
		d[i] = (y[i+1] - y[i]) / h[i]
	}
	k := n - 2
	diag := make([]float64, k)
	rhs := make([]float64, k)
	for i := 0; i < k; i++ {
		diag[i] = 2 * (h[i+1] + h[i])
		rhs[i] = 6 * (d[i+1] - d[i])
	}
	for i := 1; i < k; i++ {
		f := h[i] / diag[i-1]
		diag[i] -= f * h[i]
		rhs[i] -= f * rhs[i-1]
	}
	m[k] = rhs[k-1] / diag[k-1]
	for i := k - 2; i >= 0; i-- {
		m[i+1] = (rhs[i] - h[i+1]*m[i+2]) / diag[i]
	}
	return m
}

func evalNatural(x, y, m []float64, t float64) float64 {
	n := len(x)
	u := math.Min(math.Max(t, x[0]), x[n-1])
	i := sort.SearchFloat64s(x, u) - 1 // numpy searchsorted(side="left") - 1
	i = min(max(i, 0), n-2)
	h := x[i+1] - x[i]
	b := (u - x[i]) / h
	a := 1 - b
	return a*y[i] + b*y[i+1] + ((a*a*a-a)*m[i]+(b*b*b-b)*m[i+1])*h*h/6
}
