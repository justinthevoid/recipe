package reverse

import (
	"bytes"
	"crypto/sha256"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"math"
	"os"
	"sort"
	"testing"
)

// Same deterministic synthesis as crates/parity/reverse-v5.mjs. Keep
// trained weights and real chart rows out of these fixtures.
func syntheticV5() []byte {
	data := []byte(v5Magic)
	for _, v := range []uint32{12, 1, 18, 15, 8, 360} {
		data = binary.LittleEndian.AppendUint32(data, v)
	}
	state := uint32(12345)
	random := func() float64 { state = 1664525*state + 1013904223; return float64(state) / (1 << 32) }
	single := func(v float64) { data = binary.LittleEndian.AppendUint32(data, math.Float32bits(float32(v))) }
	double := func(v float64) { data = binary.LittleEndian.AppendUint64(data, math.Float64bits(v)) }
	for range 82182 {
		single((random() - .5) * .4)
	}
	var colors [36]float64
	for i := range colors {
		colors[i] = random()*.85 + .05
		double(colors[i])
	}
	for i := range 12 {
		for j := range 22 {
			switch {
			case j < 3:
				single(colors[i*3+j])
			case j == 9:
				single(random())
			default:
				single(.2 * (random() - .5))
			}
		}
	}
	for step := -20; step <= 20; step++ {
		for _, v := range colors {
			double(float64(step) * (v - .5) * .003)
		}
	}
	for range 12 * 45 {
		double((random() - .5) * .08)
	}
	sum := sha256.Sum256(data)
	return append(data, sum[:]...)
}

func TestV5Synthetic(t *testing.T) {
	data := syntheticV5()
	p, err := Load(bytes.NewReader(data))
	if err != nil {
		t.Fatal(err)
	}
	if Engine(p) != "v5" {
		t.Fatal("wrong engine")
	}
	m := p.(*parameters)
	var targets [3][12]rgb
	raw, err := os.ReadFile("testdata/v5-targets.json")
	if err != nil {
		t.Fatal(err)
	}
	if err = json.Unmarshal(raw, &targets); err != nil {
		t.Fatal(err)
	}
	for i, expected := range targets {
		src, err := os.ReadFile(fmt.Sprintf("testdata/v5-%d.xmp", i))
		if err != nil {
			t.Fatal(err)
		}
		f, err := Parse(src)
		if err != nil {
			t.Fatal(err)
		}
		a, err := f.emulatorInput()
		if err != nil {
			t.Fatal(err)
		}
		y, err := m.emulate(&a, int(math.Round(float64(f.input.Clarity)/5)))
		if err != nil {
			t.Fatal(err)
		}
		maxErr := 0.
		for j, row := range y {
			for k, v := range row {
				maxErr = max(maxErr, math.Abs(v-expected[j][k]))
			}
		}
		t.Logf("sample %d max component error %.8g", i, maxErr)
		if !(maxErr <= 2e-6) {
			t.Errorf("synthetic target %d differs", i)
		}
	}
	for _, test := range []struct {
		at int
		v  uint32
	}{{8, 0}, {12, 3}, {16, 15}, {32, 0x7f800000}, {32 + 82182*4 + 36*8, 0x40000000}} {
		bad := bytes.Clone(data)
		binary.LittleEndian.PutUint32(bad[test.at:], test.v)
		sum := sha256.Sum256(bad[:len(bad)-32])
		copy(bad[len(bad)-32:], sum[:])
		if _, err := Load(bytes.NewReader(bad)); err == nil {
			t.Fatalf("accepted corruption at %d", test.at)
		}
	}
}

// TestV5Private compares the sealed Python solution with the portable
// integer fit through the same projected bank and camera response model.
// Never print the private inputs or fitted controls.
func TestV5Private(t *testing.T) {
	data := privateFile(t, "RECIPE_V5_CHECK")
	if os.Getenv("RECIPE_V5_MODEL") == "" {
		t.Fatal("missing RECIPE_V5_MODEL")
	}
	blob := privateFile(t, "RECIPE_V5_MODEL")
	const rows = 3600
	if len(data) != 64+20*8*(1102+41+1+3*rows+50) {
		t.Fatal("invalid private bundle length")
	}
	digest := sha256.Sum256(blob)
	check := sha256.Sum256(data[:len(data)-32])
	if !bytes.Equal(data[:32], digest[:]) || !bytes.Equal(data[len(data)-32:], check[:]) {
		t.Fatal("invalid private bundle binding")
	}
	loaded, err := Load(bytes.NewReader(blob))
	if err != nil {
		t.Fatal(err)
	}
	m := loaded.(*parameters)
	if m.emulator == nil || len(m.stops) != rows {
		t.Fatal("expected full v5 chart")
	}
	d := decoder{data: data[32 : len(data)-32]}
	hash := sha256.New()
	exact := 0
	for i := range 20 {
		var a emulatorInput
		var ref struct {
			init     vector
			expected Prediction
		}
		d.read(a[:])
		d.read(ref.init[:41])
		for j, x := range knots {
			ref.init[41+j] = float64(x)
		}
		var step [1]float64
		d.read(step[:])
		if d.bad || step[0] != math.Trunc(step[0]) || math.Abs(step[0]) > 20 {
			t.Fatal("invalid private features")
		}
		target, err := m.emulate(&a, int(step[0]))
		if err != nil {
			t.Fatal(err)
		}
		maxErr := 0.
		for _, row := range target {
			var want rgb
			d.read(want[:])
			for k, v := range row {
				maxErr = max(maxErr, math.Abs(want[k]-v))
			}
		}
		var vals [50]float64
		d.read(vals[:])
		if d.bad || !(maxErr <= 5e-5) {
			t.Fatalf("row %d invalid reference or emulator error %.8g", i, maxErr)
		}
		for k := range ref.expected.Controls {
			ref.expected.Controls[k] = int(vals[k])
		}
		want := Settings{int(vals[46]), int(vals[47]), int(vals[48]), int(vals[49])}
		ref.expected.Settings = want
		x := m.emulator.x
		got, err := m.inverse(x, target, ref.init, a[0] > 0)
		if err != nil {
			t.Fatal(err)
		}
		if got == ref.expected {
			exact++
		}
		q := got.Settings
		for _, v := range append(got.Controls[:], q.Kelvin, q.Tint, q.Thirds, q.ADL) {
			hash.Write(binary.LittleEndian.AppendUint32(nil, uint32(v)))
		}
		if q.Kelvin != want.Kelvin || q.Tint != want.Tint || q.ADL != want.ADL || math.Abs(float64(q.Thirds-want.Thirds)) > 1 {
			t.Errorf("row %d card outside tolerance", i)
		}
		left, right := fittedLab(t, m, x, got), fittedLab(t, m, x, ref.expected)
		distances := make([]float64, rows)
		sum := 0.
		for j, v := range left {
			distances[j] = math.Sqrt(norm2(residual(v, right[j])))
			sum += distances[j]
		}
		sort.Float64s(distances)
		mean, p95, p99 := sum/rows, distances[3419], distances[3563]
		t.Logf("row %d emulator max %.7g, fitted mean/p95/p99 %.5g %.5g %.5g", i, maxErr, mean, p95, p99)
		if !(mean <= .5 && p95 <= 1 && p99 <= 2) {
			t.Errorf("row %d fitted chart outside tolerance", i)
		}
	}
	if len(d.data) != 0 {
		t.Fatal("trailing data")
	}
	t.Logf("exact %d/20, integer SHA256 %x", exact, hash.Sum(nil))
}
