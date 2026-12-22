package converter_test

import (
	"bytes"
	"compress/zlib"
	"crypto/md5"
	"encoding/binary"
	"encoding/xml"
	"errors"
	"fmt"
	"io"
	"maps"
	"math"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/converter"
)

func v5Fixture(t testing.TB, name string) []byte {
	t.Helper()
	data, err := os.ReadFile(filepath.Join("testdata", "v5", name))
	if err != nil {
		t.Fatal(err)
	}
	return data
}

// Decode the actual packet independently of the writer. Compression and
// XML escaping can differ, but the fingerprint must match the typed stream.
func readV5(t *testing.T, packet []byte, reference bool) (map[string]string, *cube) {
	t.Helper()
	var doc struct {
		Root struct {
			Attr  []xml.Attr `xml:",any,attr"`
			Curve *struct{}  `xml:"ToneCurvePV2012"`
			Look  struct {
				Attr   []xml.Attr `xml:",any,attr"`
				Group  string     `xml:"Group>Alt>li"`
				Params struct {
					Attr []xml.Attr `xml:",any,attr"`
				} `xml:"Parameters>Description"`
			} `xml:"Look>Description"`
		} `xml:"RDF>Description"`
	}
	if err := xml.Unmarshal(packet, &doc); err != nil {
		t.Fatal(err)
	}
	root := doc.Root
	if root.Curve != nil || root.Look.Group != "Recipe LUT" {
		t.Fatal("missing Look or active point curve")
	}
	fields := map[string]string{}
	var id, text string
	for prefix, attrs := range map[string][]xml.Attr{"": root.Attr, "look.": root.Look.Attr, "params.": root.Look.Params.Attr} {
		for _, a := range attrs {
			if a.Name.Space != "http://ns.adobe.com/camera-raw-settings/1.0/" {
				continue
			}
			k := prefix + a.Name.Local
			if strings.HasPrefix(k, "Table_") {
				if id != "" {
					t.Fatal("multiple embedded tables")
				}
				id, text = strings.TrimPrefix(k, "Table_"), a.Value
				continue
			}
			if _, dup := fields[k]; dup {
				t.Fatal("duplicate attribute", k)
			}
			fields[k] = a.Value
		}
	}
	if id == "" || fields["params.RGBTable"] != id {
		t.Fatal("unbound RGBTable")
	}
	// A normal XML parser expands entities, masking an unreadable Base85
	// attribute. Check the physical packet as well as the decoded stream.
	_, attrText, found := bytes.Cut(packet, []byte(" crs:Table_"+id+"=\""))
	literal, _, closed := bytes.Cut(attrText, []byte{'"'})
	if !found || !closed || bytes.Contains(literal, []byte("&#")) || string(literal) != text {
		t.Fatal("RGBTable must contain literal Base85 without XML entities")
	}
	if !reference && len(literal)%5 != 0 {
		t.Fatal("partial Base85 word in v5 table attribute")
	}
	delete(fields, "params.RGBTable")
	if reference {
		fields["Name"] = strings.TrimSpace(fields["Name"])
		fields["look.Name"] = strings.TrimSuffix(fields["look.Name"], " dc036")
	}
	if len(fields["look.UUID"]) != 32 {
		t.Fatal("invalid Look identity")
	}
	delete(fields, "look.UUID")

	const alphabet = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ.-:+=^!/*?`'|()[]{}@%$#"
	var digit [256]int
	for i, c := range []byte(alphabet) {
		digit[c] = i + 1
	}
	raw := make([]byte, 0, len(text)*4/5)
	for len(text) > 0 {
		n := min(len(text), 5)
		if n == 1 {
			t.Fatal("invalid Base85 group")
		}
		var v uint64
		for i := n - 1; i >= 0; i-- {
			d := digit[text[i]]
			if d == 0 {
				t.Fatal("invalid Base85 digit")
			}
			v = v*85 + uint64(d-1)
		}
		for i := 0; i < n-1; i++ {
			raw = append(raw, byte(v))
			v >>= 8
		}
		if v != 0 {
			t.Fatal("Base85 overflow")
		}
		text = text[n:]
	}
	const size = 16 + 32*32*32*6 + 28
	le := binary.LittleEndian
	if len(raw) < 4 || le.Uint32(raw) != size {
		t.Fatal("wrong decoded size")
	}
	if !reference && len(raw)%4 != 0 {
		t.Fatal("unaligned v5 table envelope")
	}
	compressed := bytes.NewReader(raw[4:])
	reader, err := zlib.NewReader(compressed)
	if err != nil {
		t.Fatal(err)
	}
	defer reader.Close()
	stream, err := io.ReadAll(io.LimitReader(reader, size+1))
	if err != nil || len(stream) != size || fmt.Sprintf("%X", md5.Sum(stream)) != id {
		t.Fatal("bad typed stream or fingerprint", err)
	}
	if n := compressed.Len(); n > 3 || !bytes.Equal(raw[len(raw)-n:], make([]byte, n)) {
		t.Fatal("invalid padding after RGBTable zlib checksum")
	}
	for i, value := range []uint32{1, 1, 3, 32} {
		if le.Uint32(stream[i*4:]) != value {
			t.Fatal("invalid RGBTable header")
		}
	}
	tail := stream[size-28:]
	if le.Uint32(tail) != 0 || le.Uint32(tail[4:]) != 1 || le.Uint32(tail[8:]) != 0 || math.Float64frombits(le.Uint64(tail[12:])) != 1 || math.Float64frombits(le.Uint64(tail[20:])) != 1 {
		t.Fatal("expected fixed-strength clipped sRGB")
	}
	out := new(cube)
	for i := range out {
		for k, axis := range [3]int{i / 1024, i / 32 % 32, i % 32} {
			delta := le.Uint16(stream[16+6*i+2*k:])
			value := delta + uint16((axis*65535+16)/31)
			out[i][k] = float64(value) / 65535
		}
	}
	return fields, out
}

func TestV5References(t *testing.T) {
	files, err := filepath.Glob("testdata/v5/*.np3")
	if err != nil || len(files) != 30 {
		t.Fatalf("expected 30 synthetic pairs, got %d (%v)", len(files), err)
	}
	for _, file := range files {
		name := strings.TrimSuffix(filepath.Base(file), ".np3")
		t.Run(name, func(t *testing.T) {
			input := v5Fixture(t, name+".np3")
			out, err := converter.ConvertWithOptions(input, "", "xmp", converter.ConvertOptions{Engine: converter.EngineV5})
			if err != nil {
				t.Fatal(err)
			}
			got, a := readV5(t, out, false)
			want, b := readV5(t, v5Fixture(t, name+".xmp"), true)
			if !maps.Equal(got, want) {
				for k, v := range want {
					if got[k] != v {
						t.Errorf("%s got %q want %q", k, got[k], v)
					}
				}
				for k := range got {
					if _, ok := want[k]; !ok {
						t.Errorf("extra field %s", k)
					}
				}
			}
			peak, changed := 0, 0
			for i, node := range a {
				for k, v := range node {
					d := int(math.Round(math.Abs(v-b[i][k]) * 65535))
					peak = max(peak, d)
					if d != 0 {
						changed++
					}
				}
			}
			diffs := make([]float64, 0, 65*65*65)
			total := 0.
			for r := range 65 {
				for g := range 65 {
					for blue := range 65 {
						x, y := a.sample(r, g, blue), b.sample(r, g, blue)
						d := deltaE00(labD65(x), labD65(y))
						total += d
						diffs = append(diffs, d)
					}
				}
			}
			slices.Sort(diffs)
			n := len(diffs)
			t.Logf("changed=%d max16=%d grid=%d mean=%.8g p95=%.8g p99=%.8g max=%.8g", changed, peak, n, total/float64(n), diffs[n*95/100], diffs[n*99/100], diffs[n-1])
			// Permit one last-place quantization difference across math libraries.
			if peak > 1 || math.IsNaN(total) || diffs[n-1] > .01 {
				t.Fatal("v5 exceeds 1 code or 0.01 ΔE00")
			}
		})
	}
}

func TestV5OptIn(t *testing.T) {
	input := v5Fixture(t, "mixed.np3")
	ordinary, err := converter.Convert(input, "np3", "xmp")
	if err != nil {
		t.Fatal(err)
	}
	explicit, err := converter.ConvertWithOptions(input, "np3", "xmp", converter.ConvertOptions{Engine: "default"})
	if err != nil || !bytes.Equal(explicit, ordinary) || bytes.Contains(ordinary, []byte("crs:Table_")) {
		t.Fatal("default changed", err)
	}
	opts := converter.ConvertOptions{Engine: converter.EngineV5}
	reject := func(src []byte, from, to string, o converter.ConvertOptions) {
		t.Helper()
		out, err := converter.ConvertWithOptions(src, from, to, o)
		var ce *converter.ConversionError
		if !errors.As(err, &ce) || out != nil {
			t.Errorf("expected ConversionError and no output, got %d bytes, %v", len(out), err)
		}
	}
	reject(ordinary, "xmp", "np3", opts)
	reject(input, "np3", "xmp", converter.ConvertOptions{Engine: "other"})
	reject(input, "np3", "xmp", converter.ConvertOptions{Engine: "v5", DensifyCurves: true})
	reject(input, "np3", "xmp", converter.ConvertOptions{Engine: "v5", DisableXMPVisualCalibration: true})
	reject(input[:359], "np3", "xmp", opts)
	bad := bytes.Clone(input)
	bad[15] = '1'
	reject(bad, "np3", "xmp", opts)
	bad = bytes.Clone(input)
	bad[53] = 1
	reject(bad, "np3", "xmp", opts)
	for _, offset := range []int{0x52, 0x110, 0x14c, 0x170, 0x172, 0x180} {
		bad = bytes.Clone(input)
		bad[offset] = 0
		reject(bad, "np3", "xmp", opts)
	}
	bad = v5Fixture(t, "matte.np3")
	bad[len(bad)-6] = 255
	reject(bad, "np3", "xmp", opts)
}

func BenchmarkForwardV5(b *testing.B) {
	for _, name := range []string{"neutral", "mixed", "mixed-curve"} {
		b.Run(name, func(b *testing.B) {
			src := v5Fixture(b, name+".np3")
			b.ReportAllocs()
			for b.Loop() {
				if _, err := converter.ConvertWithOptions(src, "np3", "xmp", converter.ConvertOptions{Engine: converter.EngineV5}); err != nil {
					b.Fatal(err)
				}
			}
		})
	}
}
