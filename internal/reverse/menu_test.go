package reverse

import (
	"math"
	"testing"
)

func TestCameraFieldOrder(t *testing.T) {
	// Each signed EV response is measured at two thirds of a stop.
	// Code 6 occupies the last row because code 5 is not a choice.
	for _, tc := range []struct {
		settings Settings
		want     [15]float64
	}{
		{Settings{}, [15]float64{}},
		{Settings{Kelvin: 4200, Thirds: -1, ADL: 1}, [15]float64{1: 1, 8: .5, 10: 1}},
		{Settings{Kelvin: 7000, Thirds: 2, ADL: 6}, [15]float64{5: 1, 9: 1, 14: 1}},
		{Settings{Kelvin: 5600, Tint: -3, ADL: 2}, [15]float64{7: 1, 11: 1}},
		{Settings{Kelvin: 5600, Tint: 3, ADL: 4}, [15]float64{6: 1, 13: 1}},
	} {
		if got := tc.settings.weights(); got != tc.want {
			t.Errorf("%v weights %v want %v", tc.settings, got, tc.want)
		}
	}
	w := (Settings{Kelvin: 5300}).weights()
	if math.Abs(w[2]+w[3]-1) > 1e-14 || math.Abs(w[2]/5000+w[3]/5600-1./5300) > 1e-16 {
		t.Fatalf("WB must interpolate in reciprocal kelvin, got %v", w)
	}
}

func TestCameraResponse(t *testing.T) {
	m := parameters{stops: make([][15]rgb, 2)}
	// One positive third selects half the measured log shift. Verify
	// the offset, clipping and the order of a subsampled chart.
	m.stops[1][9] = rgb{math.Log(4), math.Log(.25), math.Log(4)}
	x := []rgb{{.1, .2, .3}, {.4, 0, .7}}
	got := m.adjust(x, Settings{Thirds: 1}, []int{1, 0})
	for i, want := range []rgb{{.85, 0, 1}, x[0]} {
		for j, v := range want {
			if math.Abs(got[i][j]-v) > 1e-14 {
				t.Fatalf("camera shift %v, expected %v", got[i], want)
			}
		}
	}
}

func TestFinalScore(t *testing.T) {
	// The mean is 2 and the 95th percentile lies between 3 and 4, at 3.8.
	for _, tc := range []struct {
		settings Settings
		want     float64
	}{
		{Settings{}, 2 + .18*3.8},
		{Settings{Thirds: -2}, 2 + .18*3.8 + .02},
		{Settings{Kelvin: 5600}, 2 + .18*3.8 + .015},
		{Settings{ADL: 1}, 2 + .18*3.8 + .01},
	} {
		if got := tc.settings.score([]float64{4, 0, 3, 1, 2}); math.Abs(got-tc.want) > 1e-12 {
			t.Errorf("%v scores %v, want %v", tc.settings, got, tc.want)
		}
	}
}
