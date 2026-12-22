package reverse

import (
	"bytes"
	"crypto/sha256"
	"encoding/binary"
	"math"
	"os"
	"reflect"
	"sort"
	"testing"
	"time"

	"github.com/justinthevoid/recipe/internal/lut/v5"
)

// Private, numeric-only validation. No preset paths or content are
// required, and no individual features are printed or written.
func privateFile(t *testing.T, env string) []byte {
	t.Helper()
	path := os.Getenv(env)
	if path == "" {
		t.Skipf("optional %s not supplied", env)
	}
	b, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	return b
}

func privateModel(t *testing.T) (*parameters, decoder) {
	t.Helper()
	b := privateFile(t, "RECIPE_V3_MODEL")
	d := privateFile(t, "RECIPE_V3_CHECK")
	sum := sha256.Sum256(b)
	if len(d) != 140575872 || !bytes.Equal(d[:32], sum[:]) {
		t.Fatal("unbound numeric check bundle")
	}
	p, err := Load(bytes.NewReader(b))
	if err != nil {
		t.Fatal(err)
	}
	m := p.(*parameters)
	if len(m.stops) != 3600 {
		t.Fatal("expected fitted model with 3600 rows")
	}
	return m, decoder{data: d[32:]}
}

type checkRow struct {
	z        [PresetWidth]float64
	init     vector
	step     int
	g        [][ChartWidth]float64
	target   []rgb
	expected Prediction
}

func (r *checkRow) read(t *testing.T, d *decoder) {
	d.read(r.z[:])
	d.read(r.init[:41])
	for i, x := range knots {
		r.init[i+41] = float64(x)
	}
	var v [1]float64
	d.read(v[:])
	r.step = int(v[0])
	r.g = make([][ChartWidth]float64, 3600)
	for i := range r.g {
		d.read(r.g[i][:])
	}
	r.target = make([]rgb, 3600)
	for i := range r.target {
		d.read(r.target[i][:])
	}
	var a [50]float64
	d.read(a[:])
	if d.bad || r.step < -20 || r.step > 20 {
		t.Fatal("bad check data")
	}
	for i := range r.expected.Controls {
		r.expected.Controls[i] = int(a[i])
	}
	r.expected.Settings = Settings{int(a[46]), int(a[47]), int(a[48]), int(a[49])}
}

func (r *checkRow) predict(m *parameters) ([]rgb, []rgb) {
	return m.targets(&r.z, r.step, func(i int, _ [13]float64) [ChartWidth]float64 { return r.g[i] })
}

// Compare the two sets of integer choices through the same CPU point
// model, including the menu response and the projected stored bank.
// These values do not measure agreement with a camera or an Adobe render.
func fittedLab(t *testing.T, m *parameters, x []rgb, pred Prediction) []rgb {
	t.Helper()
	var v vector
	for i, a := range pred.Controls {
		v[5+i] = float64(a)
	}
	ix := make([]int, len(x))
	for i := range ix {
		ix[i] = i
	}
	ctx := fit{curves: make(map[[11]byte]func() (*v5.ReferenceCurve, error))}
	fn, err := ctx.transform(v, stored, true)
	if err != nil {
		t.Fatal(err)
	}
	out := m.adjust(x, pred.Settings, ix)
	for i, p := range out {
		out[i] = lab(fn(p))
	}
	return out
}

func logDistances(t *testing.T, tag string, ds []float64) {
	t.Helper()
	sum := 0.
	for _, v := range ds {
		sum += v
	}
	sort.Float64s(ds)
	if !(ds[len(ds)-1] >= 0 && !math.IsNaN(sum) && !math.IsInf(sum, 0)) {
		t.Fatal("nonfinite chart diagnostic")
	}
	t.Logf("%s, %d patches, DE00 mean %.7g p95 %.7g p99 %.7g max %.7g",
		tag, len(ds), sum/float64(len(ds)), ds[len(ds)*95/100], ds[len(ds)*99/100], ds[len(ds)-1])
}

func TestFrozen(t *testing.T) {
	m, d := privateModel(t)
	checkFrozen(t, m, d, m)
}

// Validate the shipped binary against the pinned research export, then
// score both integer outputs using the original camera responses.
func TestFrozenCompact(t *testing.T) {
	m, d := privateModel(t)
	rounded, _ := privateModel(t)
	roundModel(t, rounded, 32)
	shipped, err := Load(bytes.NewReader(fixture(t, "../../../models/reverse-v3.bin")))
	if err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(shipped, rounded) {
		t.Fatal("shipped model differs from binary32 export")
	}
	checkFrozen(t, m, d, shipped.(*parameters))
}

func checkFrozen(t *testing.T, m *parameters, d decoder, candidate *parameters) {
	fingerprint := sha256.New()
	exact, settings, same, maxDiff := 0, 0, 0, 0
	var distances []float64
	for i := range 20 {
		var row checkRow
		row.read(t, &d)
		started := time.Now()
		x, y := row.predict(m)
		var gap float64
		for j, col := range y {
			for c, v := range col {
				gap = max(gap, math.Abs(v-row.target[j][c]))
			}
		}
		if !(gap < 1e-10) {
			t.Fatalf("row %d target chart max difference %g", i, gap)
		}
		if os.Getenv("RECIPE_V3_CHART_ONLY") != "" {
			continue
		}
		if candidate != m {
			x, y = row.predict(candidate)
		}
		got, err := candidate.inverse(x, y, row.init, row.z[1] > 0)
		if err != nil {
			t.Fatal(err)
		}
		for _, value := range append(got.Controls[:], got.Settings.Kelvin, got.Settings.Tint, got.Settings.Thirds, got.Settings.ADL) {
			fingerprint.Write(binary.LittleEndian.AppendUint32(nil, uint32(value)))
		}
		if got == row.expected {
			exact++
		}
		if got.Settings == row.expected.Settings {
			settings++
		} else {
			t.Logf("case %02d setting difference: Kelvin %+d, tint %+d, thirds %+d, ADL %+d", i, got.Settings.Kelvin-row.expected.Settings.Kelvin, got.Settings.Tint-row.expected.Settings.Tint, got.Settings.Thirds-row.expected.Settings.Thirds, got.Settings.ADL-row.expected.Settings.ADL)
		}
		a, b := fittedLab(t, m, x, got), fittedLab(t, m, x, row.expected)
		start := len(distances)
		for j := range a {
			distances = append(distances, math.Sqrt(norm2(residual(a[j], b[j]))))
		}
		logDistances(t, "fitted chart", distances[start:])
		matches, largest := 0, 0
		for j, a := range got.Controls {
			diff := int(math.Abs(float64(a - row.expected.Controls[j])))
			if j == 25 || j == 27 || j == 30 {
				diff = min(diff, 360-diff)
			}
			largest = max(largest, diff)
			if diff == 0 {
				matches++
			}
		}
		maxDiff = max(maxDiff, largest)
		same += matches
		t.Logf("case %02d chart %.2g, %d/46 exact, max %d, settings %t, elapsed %s", i, gap, matches, largest, got.Settings == row.expected.Settings, time.Since(started))
	}
	if len(d.data) != 0 {
		t.Fatal("trailing check data")
	}
	if os.Getenv("RECIPE_V3_CHART_ONLY") == "" {
		t.Logf("aggregate integer predictions SHA-256 %x", fingerprint.Sum(nil))
		logDistances(t, "all fitted charts", distances)
		t.Logf("exact %d/20, settings %d/20, controls %d/920, max deviation %d", exact, settings, same, maxDiff)
		if exact != 20 {
			t.Error("private integer parity is not exact")
		}
	}
}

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

// Retain the reference coordinates at binary64. Round only the weights,
// supports and measured corrections, including subnormal binary16 steps.
func roundModel(t *testing.T, m *parameters, bits int) {
	quant := func(row []float64) {
		for i, v := range row {
			if bits == 32 {
				row[i] = float64(float32(v))
			} else {
				if math.Abs(v) > 65504 {
					t.Fatal("coefficient outside binary16 range")
				}
				_, e := math.Frexp(v)
				step := math.Ldexp(1, max(-24, e-11))
				row[i] = step * math.RoundToEven(v/step)
			}
		}
	}
	for i := range m.b {
		quant(m.b[i][:])
	}
	for _, g := range m.groups {
		for i := range g.support {
			quant(g.support[i][:])
		}
		for i := range g.alpha {
			quant(g.alpha[i][:])
		}
	}
	for i := range m.clarity {
		quant(m.clarity[i][:])
	}
	for i := range m.stops {
		for j := range m.stops[i] {
			quant(m.stops[i][j][:])
		}
	}
}

func TestChartPrecision(t *testing.T) {
	for _, bits := range []int{32, 16} {
		m, d := privateModel(t)
		roundModel(t, m, bits)
		var distances []float64
		for range 20 {
			var row checkRow
			row.read(t, &d)
			_, y := row.predict(m)
			for j, v := range y {
				distances = append(distances, math.Sqrt(norm2(residual(lab(v), lab(row.target[j])))))
			}
		}
		t.Logf("binary%d", bits)
		logDistances(t, "target charts", distances)
	}
}
