package reverse

import (
	"bytes"
	"crypto/sha256"
	"encoding/binary"
	"encoding/json"
	"math"
	"os"
	"strings"
	"testing"
	"unicode/utf8"

	"github.com/justinthevoid/recipe/internal/formats/np3"
)

func fixture(t testing.TB, file string) []byte {
	t.Helper()
	b, err := os.ReadFile("testdata/" + file)
	if err != nil {
		t.Fatal(err)
	}
	return b
}

func TestSyntheticModel(t *testing.T) {
	m, err := Load(bytes.NewReader(fixture(t, "placeholder.bin")))
	if err != nil {
		t.Fatal(err)
	}
	var rows []struct {
		Path     string
		Controls [46]int
		Card
	}
	if err := json.Unmarshal(fixture(t, "expected.json"), &rows); err != nil || len(rows) != 30 {
		t.Fatalf("invalid synthetic cases: %v", err)
	}
	seen := map[string]bool{}
	for _, r := range rows {
		t.Run(r.Path, func(t *testing.T) {
			b, c, err := Convert(fixture(t, r.Path), m)
			if err != nil {
				t.Fatal(err)
			}
			want := r.Card
			want.Placeholder = true
			want.WhiteBalance = "As shot"
			if want.Kelvin != 0 {
				want.WhiteBalance = "Choose color temperature"
			}
			if *c != want {
				t.Errorf("got %+v want %+v", *c, want)
			}
			if seen[c.Name] || len(c.Name) > 19 || string(bytes.TrimRight(b[24:44], "\x00")) != c.Name || b[43] != 0 {
				t.Fatalf("bad or duplicate NP3 name %s", c.Name)
			}
			seen[c.Name] = true
			// Decode fixed NCP0310 fields independently of the model packer.
			var got [46]int
			got[0] = int(b[322]) - 128
			for i := range 24 {
				got[1+i] = int(b[332+3*(i%8)+i/8]) - 128
			}
			for i, offset := range []int{368, 376, 372} {
				j := []int{25, 27, 30}[i]
				got[j] = int(binary.BigEndian.Uint16(b[offset:])) - 0x8000
				got[j+1] = int(b[offset+2]) - 128
			}
			got[29] = int(b[386]) - 128
			for j, offset := range []int{371, 375, 379, 384} {
				got[32+j] = int(b[offset]) - 128
			}
			src, err := np3.InspectFlexibleColor(b)
			if err != nil || src.Samples == nil {
				t.Fatalf("stored curve: %v", err)
			}
			record := b[len(b)-582 : len(b)-4]
			bank, err := np3.GammaBankFromPoints(record)
			if err != nil || bank != *src.Samples || record[8] != 10 {
				t.Fatalf("graph and saved bank disagree: %v", err)
			}
			for j, x := range []byte{0, 18, 38, 63, 92, 125, 161, 196, 228, 255} {
				if record[9+j*2] != x {
					t.Fatal("wrong knot")
				}
				got[36+j] = int(record[10+j*2])
			}
			if got != r.Controls {
				t.Fatalf("got %v want %v", got, r.Controls)
			}
		})
	}
}

func TestCard(t *testing.T) {
	for n, v := range map[int]string{0: "As shot", 1: "Off", 2: "Low", 3: "Normal", 4: "High", 6: "Extra high"} {
		c, err := (Settings{Kelvin: 5565, Tint: -3, Thirds: -2, ADL: n}).card("Test")
		if err != nil || c.FineTune != "" || c.Kelvin != 5560 || c.ActiveDLighting != v || c.EVThirds != -2 {
			t.Fatalf("card: %+v %v", c, err)
		}
		raw, _ := json.Marshal(c)
		if bytes.Contains(raw, []byte("tint")) || bytes.Contains(raw, []byte("fine_tune")) {
			t.Fatal("provisional tint exposed")
		}
	}
	for _, s := range []Settings{{ADL: 5}, {ADL: 7}, {ADL: -1}, {Kelvin: 2400}, {Kelvin: 10001}, {Tint: 1}, {Thirds: -10}, {Thirds: 10}} {
		if _, err := s.card(""); err == nil {
			t.Errorf("accepted %+v", s)
		}
	}
	const title = "秋風の夕焼け"
	a := shortName(title, []byte("a\nb"))
	if a != shortName(title, []byte("a\r\nb")) || a == shortName(title, []byte("other")) || !utf8.ValidString(a) || len(a) > 19 {
		t.Errorf("unstable name %q", a)
	}
}

func TestMalformedParameters(t *testing.T) {
	source := fixture(t, "placeholder.bin")
	for _, bad := range [][]byte{nil, source[:8], source[:len(source)-1], append(bytes.Clone(source), 0)} {
		if _, err := Load(bytes.NewReader(bad)); err == nil {
			t.Error("invalid model accepted")
		}
	}
	mutate := func(edit func([]byte) []byte) []byte {
		data := edit(bytes.Clone(source[:len(source)-32]))
		sum := sha256.Sum256(data)
		return append(data, sum[:]...)
	}
	const start = 24 + 241*3*8
	for _, offset := range []int{8, 12, 16, 20, start, start + 4, start + 8, start + 12} {
		b := mutate(func(data []byte) []byte { binary.LittleEndian.PutUint32(data[offset:], 0xffffffff); return data })
		if _, err := Load(bytes.NewReader(b)); err == nil {
			t.Errorf("accepted invalid value at %d", offset)
		}
	}
	for _, bad := range []func([]byte) []byte{
		func(data []byte) []byte {
			binary.LittleEndian.PutUint64(data[24:], math.Float64bits(math.NaN()))
			return data
		},
		func(data []byte) []byte { data[start+8] = 0; return data },
		func(data []byte) []byte { return data[:len(data)-1] },
		func(data []byte) []byte { return append(data, 0) },
	} {
		if _, err := Load(bytes.NewReader(mutate(bad))); err == nil {
			t.Error("accepted malformed payload")
		}
	}
	// A fitted file must never quietly select the test readout.
	real := mutate(func(data []byte) []byte { data[8] = 1; return data[:len(data)-50*(107+6)*8] })
	m, err := Load(bytes.NewReader(real))
	if err != nil {
		t.Fatal(err)
	}
	if b, c, err := Convert(fixture(t, "sample-00.xmp"), m); err == nil || !strings.Contains(err.Error(), "inverse") || b != nil || c != nil {
		t.Fatalf("unexpected result for missing fitter: %v", err)
	}
}

func BenchmarkSyntheticReverse(b *testing.B) {
	model := fixture(b, "placeholder.bin")
	input := fixture(b, "sample-03.xmp")
	m, err := Load(bytes.NewReader(model))
	if err != nil {
		b.Fatal(err)
	}
	b.Run("load", func(b *testing.B) {
		for b.Loop() {
			if _, err := Load(bytes.NewReader(model)); err != nil {
				b.Fatal(err)
			}
		}
	})
	b.Run("convert", func(b *testing.B) {
		for b.Loop() {
			if _, _, err := Convert(input, m); err != nil {
				b.Fatal(err)
			}
		}
	})
}
