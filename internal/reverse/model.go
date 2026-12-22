package reverse

import (
	"bytes"
	"crypto/sha256"
	"encoding/binary"
	"fmt"
	"io"
	"math"
)

const (
	magic         = "RCPV3\x00\x00\x01"
	MaxModelBytes = 64 << 20
	controls      = 46
	synthetic     = 0
	fitted        = 1
)

// Predictor separates model loading and inference from file and camera I/O.
type Predictor interface {
	Predict(*Features) (Prediction, error)
}

type Prediction struct {
	Controls    [controls]int
	Settings    Settings
	Placeholder bool
}

type group struct {
	positions []uint32
	chart     [][13]float64
	support   [][PresetWidth]float64
	alpha     []rgb // support-major, chart row next
}

type parameters struct {
	policy  uint32
	b       [ChartWidth]rgb
	groups  []group
	clarity []rgb
	stops   [][15]rgb
	// A test-only model has a small linear readout. A real export can
	// never enter that path, even if the inverse solver is unavailable.
	placeholder []float64
}

// Load reads a bounded little-endian numerical file. No global model is
// installed. Once validated it can be reused by concurrent conversions.
func Load(src io.Reader) (Predictor, error) {
	blob, err := io.ReadAll(io.LimitReader(src, MaxModelBytes+1))
	if err != nil {
		return nil, err
	}
	if len(blob) > MaxModelBytes || len(blob) < 24+sha256.Size || string(blob[:8]) != magic {
		return nil, fmt.Errorf("invalid reverse model size or signature")
	}
	payload := blob[:len(blob)-sha256.Size]
	sum := sha256.Sum256(payload)
	if !bytes.Equal(sum[:], blob[len(payload):]) {
		return nil, fmt.Errorf("reverse model checksum mismatch")
	}
	d := decoder{data: payload[8:]}
	kind, ng, total, policy := d.count(), d.count(), d.count(), d.count()
	if kind > fitted || ng < 1 || ng > 64 || total < 1 || total > 8192 || policy > 3 {
		return nil, fmt.Errorf("invalid reverse model dimensions or policy")
	}
	m := &parameters{policy: uint32(policy), groups: make([]group, ng)}
	for i := range m.b {
		d.read(m.b[i][:])
	}
	seen := make([]bool, total)
	covered := 0
	for k := range m.groups {
		g := &m.groups[k]
		n, size := d.count(), d.count()
		if d.bad || n < 1 || n > 4096 || size < 1 || size > total-covered ||
			int64(n)*int64(size)*24 > int64(len(d.data)) {
			return nil, fmt.Errorf("invalid reverse group %d", k)
		}
		g.positions = make([]uint32, size)
		for i := range g.positions {
			pos := d.count()
			if pos >= total || seen[pos] {
				return nil, fmt.Errorf("invalid chart order in group %d", k)
			}
			seen[pos] = true
			g.positions[i] = uint32(pos)
		}
		covered += size
		g.chart = make([][13]float64, size)
		for i := range g.chart {
			d.read(g.chart[i][:])
			for j, v := range g.chart[i] {
				if v > 1 || v < -1 || ((j < 7 || j == 12) && v < 0) {
					return nil, fmt.Errorf("invalid chart value in group %d", k)
				}
			}
		}
		g.support = make([][PresetWidth]float64, n)
		for i := range g.support {
			d.read(g.support[i][:])
		}
		g.alpha = make([]rgb, n*size)
		for i := range g.alpha {
			d.read(g.alpha[i][:])
		}
	}
	if covered != total {
		return nil, fmt.Errorf("incomplete chart")
	}
	m.clarity = make([]rgb, total*41)
	for i := range m.clarity {
		d.read(m.clarity[i][:])
	}
	m.stops = make([][15]rgb, total)
	for i := range m.stops {
		for j := range m.stops[i] {
			d.read(m.stops[i][j][:])
			for _, v := range m.stops[i][j] {
				if math.Abs(v) > 4 {
					return nil, fmt.Errorf("invalid camera response")
				}
			}
		}
	}
	if kind == synthetic {
		// Fixture-only linear decoder. 46 controls, EV thirds, three ADL scores.
		m.placeholder = make([]float64, (controls+4)*(PresetWidth+3*total))
		d.read(m.placeholder)
	}
	if d.bad || len(d.data) != 0 {
		return nil, fmt.Errorf("invalid reverse model payload")
	}
	return m, nil
}

type decoder struct {
	data []byte
	bad  bool
}

func (d *decoder) count() int {
	if len(d.data) < 4 {
		d.bad = true
		return 0
	}
	n := binary.LittleEndian.Uint32(d.data)
	d.data = d.data[4:]
	return int(n)
}

func (d *decoder) read(dst []float64) {
	if d.bad || len(d.data) < 8*len(dst) {
		d.bad = true
		return
	}
	for i := range dst {
		v := math.Float64frombits(binary.LittleEndian.Uint64(d.data))
		d.data = d.data[8:]
		if !(math.Abs(v) <= 1e9) {
			d.bad = true
			return
		}
		dst[i] = v
	}
}

func kernel(z, u *[PresetWidth]float64) float64 {
	var dot, d2 float64
	for i, v := range z {
		dot += v * u[i]
		d := v - u[i]
		d2 += d * d
	}
	return 4 * (2 + .22*dot + math.Exp(-.6*d2) + 1.25*math.Exp(-.12*d2))
}

// chart restores the original row order before subtracting the spatial
// clarity contribution. No photograph or image-grid input is required.
func (m *parameters) chart(f *Features) (x, y []rgb) {
	total := len(m.stops)
	step := int(math.Round(float64(f.input.Clarity)/5)) + 20
	x, y = make([]rgb, total), make([]rgb, total)
	for _, g := range m.groups {
		weights := make([]float64, len(g.support))
		for j := range weights {
			weights[j] = kernel(&f.Z, &g.support[j])
		}
		for i, row := range g.chart {
			pos := int(g.positions[i])
			x[pos] = rgb(row[:3])
			pred := rgb(row[3:6])
			for j, v := range f.Row(row) {
				for c, w := range m.b[j] {
					pred[c] += v * w
				}
			}
			for j, w := range weights {
				for c, v := range g.alpha[j*len(g.chart)+i] {
					pred[c] += w * v
				}
			}
			for c, v := range pred {
				y[pos][c] = clip(v - m.clarity[step*total+pos][c])
			}
		}
	}
	return x, y
}

func (m *parameters) Predict(f *Features) (Prediction, error) {
	if f == nil || f.input == nil {
		return Prediction{}, fmt.Errorf("reverse prediction needs parsed XMP")
	}
	_, y := m.chart(f)
	if m.placeholder == nil {
		return Prediction{}, fmt.Errorf("reverse v3 chart loaded, calibrated inverse fitting is not available in this build")
	}
	// Training and labels live only in testdata. This decoder exercises
	// the entire I/O contract without representing a calibrated fit.
	v := append([]float64{}, f.Z[:]...)
	for _, color := range y {
		v = append(v, color[:]...)
	}
	var raw [controls + 4]float64
	for i := range raw {
		for j, x := range v {
			raw[i] += m.placeholder[i*len(v)+j] * x
		}
		if !(math.Abs(raw[i]) < 1e6) {
			return Prediction{}, fmt.Errorf("invalid synthetic prediction")
		}
	}
	p := Prediction{Placeholder: true}
	for i := range p.Controls {
		p.Controls[i] = int(math.RoundToEven(raw[i]))
	}
	if f.input.Kelvin > 0 && m.policy&1 != 0 {
		p.Settings.Kelvin = max(4200, min(7000, 100*int(math.RoundToEven(float64(f.input.Kelvin)/100))))
	}
	p.Settings.Thirds = int(math.RoundToEven(raw[controls]))
	for j := 1; j < 3; j++ {
		if raw[controls+1+j] > raw[controls+1+p.Settings.ADL] {
			p.Settings.ADL = j
		}
	}
	return p, nil
}
