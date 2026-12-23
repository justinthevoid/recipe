package reverse

import (
	"bytes"
	"crypto/sha256"
	"encoding/binary"
	"encoding/json"
	"fmt"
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
	m, err := Load(bytes.NewReader(fixture(t, "mini.bin")))
	if err != nil {
		t.Fatal(err)
	}
	var rows []struct {
		Path, Name string
		Chart      [6]float64
	}
	if err := json.Unmarshal(fixture(t, "expected.json"), &rows); err != nil || len(rows) != 30 {
		t.Fatalf("invalid synthetic cases: %v", err)
	}
	var golden []struct {
		Path, SHA256 string
		Controls     [46]int
		Card         Card
	}
	if err := json.Unmarshal(fixture(t, "mini.json"), &golden); err != nil || len(golden) != len(rows) {
		t.Fatalf("mini goldens: %v", err)
	}
	for index, r := range rows {
		t.Run(r.Path, func(t *testing.T) {
			data := fixture(t, r.Path)
			f, err := Parse(data)
			if err != nil {
				t.Fatal(err)
			}
			_, target := m.(*parameters).chart(f)
			for i, v := range r.Chart {
				if !(math.Abs(target[i/3][i%3]-v) < 1e-12) {
					t.Fatalf("chart mismatch at %d: %g vs %g", i, target[i/3][i%3], v)
				}
			}
			pred, err := m.Predict(f)
			if err != nil {
				t.Fatal(err)
			}
			b, c, err := Convert(data, constantPrediction{pred})
			if err != nil {
				t.Fatal(err)
			}
			if c.Name != r.Name || c.WhiteBalance != "As shot" || c.EVThirds != 0 || c.ActiveDLighting != "As shot" {
				t.Fatalf("unexpected synthetic card %+v", c)
			}
			if len(c.Name) > 19 || string(bytes.TrimRight(b[24:44], "\x00")) != c.Name || b[43] != 0 {
				t.Fatalf("bad NP3 name %s", c.Name)
			}
			want := golden[index]
			if want.Path != r.Path || fmt.Sprintf("%x", sha256.Sum256(b)) != want.SHA256 || *c != want.Card {
				t.Error("mini NP3 or card changed")
			}
			checkStored(t, b, want.Controls)
		})
	}
}

type constantPrediction struct{ p Prediction }

func (p constantPrediction) Predict(*Features) (Prediction, error) { return p.p, nil }

// Both the original external export and the shipped model use the same
// synthetic goldens. TestFrozen checks independent research fits.
func TestExportedSynthetic(t *testing.T) {
	checkGoldens(t, privateFile(t, "RECIPE_V3_MODEL"), false)
}

func TestCompactSynthetic(t *testing.T) {
	checkGoldens(t, fixture(t, "../../../models/reverse-v3.bin"), true)
}

func checkGoldens(t *testing.T, blob []byte, compact bool) {
	model, err := Load(bytes.NewReader(blob))
	if err != nil {
		t.Fatal(err)
	}
	var rows []struct {
		Path, SHA256 string
		Card         Card
		Controls     [46]int
	}
	if err := json.Unmarshal(fixture(t, "exported.json"), &rows); err != nil || len(rows) != 30 {
		t.Fatalf("invalid rows %v", err)
	}
	for _, r := range rows {
		if compact && r.Path != "sample-03.xmp" && os.Getenv("RECIPE_V3_ALL") == "" {
			continue
		}
		t.Run(r.Path, func(t *testing.T) {
			b, c, err := Convert(fixture(t, r.Path), model)
			if err != nil {
				t.Fatal(err)
			}
			checkStored(t, b, r.Controls)
			if *c != r.Card || fmt.Sprintf("%x", sha256.Sum256(b)) != r.SHA256 {
				t.Errorf("NP3 or card differs for %s", r.Path)
			}
		})
	}
}

func checkStored(t *testing.T, b []byte, want [46]int) {
	t.Helper()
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
	if got != want {
		t.Fatalf("got %v want %v", got, want)
	}
}

func TestCardKeepsFittedGradeAndNeutralQuickSharp(t *testing.T) {
	// Hold the fit constant to isolate the writer from the slider transfer.
	p := Prediction{Settings: Settings{Kelvin: 5600}}
	p.Controls[25], p.Controls[26] = 210, 15
	copy(p.Controls[36:], knots[:])
	p.Controls[37]++ // An identity curve has no stored bank.
	data := packet(`crs:IncrementalTemperature="25" crs:IncrementalTint="-5" crs:GrainAmount="80" crs:GrainSize="75"`, "")
	b, card, err := Convert(data, constantPrediction{p})
	if err != nil {
		t.Fatal(err)
	}
	checkStored(t, b, p.Controls)
	if card.Kelvin != 5600 || card.WhiteBalance != "Choose color temperature" {
		t.Errorf("unexpected card white balance: %+v", card)
	}
	if binary.BigEndian.Uint32(b[214:]) != 0x1400 || b[222] != 0x80 {
		t.Error("expected neutral Quick Sharp record 0x1400")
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
	if a := cardName(title); a != "秋風の夕焼け" && (len(a) > 19 || !utf8.ValidString(a) || !strings.HasPrefix(title, a)) {
		t.Errorf("bad name %q", a)
	}
	for in, want := range map[string]string{"  Late \t sun ": "Late sun", " ": "Recipe", "Eighteen letters  and more": "Eighteen letters an"} {
		if got := cardName(in); got != want {
			t.Errorf("cardName(%q) = %q, want %q", in, got, want)
		}
	}
}

func TestMalformedParameters(t *testing.T) {
	source := fixture(t, "mini.bin")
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
	if _, err := Load(bytes.NewReader(mutate(func(data []byte) []byte { data[8] = 0; return data }))); err == nil {
		t.Fatal("unexpected model kind accepted")
	}
}

func BenchmarkSyntheticReverse(b *testing.B) {
	model := fixture(b, "mini.bin")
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

func TestExactLimitingAxis(t *testing.T) {
	var h matrix
	h[3][3] = 1
	var b vector
	b[3] = 42.04
	if got := (span{3, 4}).move(&h, b)[3]; got != -42 {
		t.Fatalf("bounded step %.17g shifts a half-integer trial", got)
	}
}
