package presetinspect

import (
	"bytes"
	"crypto/sha256"
	"encoding/binary"
	"encoding/json"
	"flag"
	"fmt"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/formats/xmp"
	"github.com/justinthevoid/recipe/internal/models"
)

var update = flag.Bool("update", false, "rewrite the synthetic NP3 fixtures and the expected output")

var fixtures = []string{"attributes.xmp", "elements.xmp", "problems.xmp", "references.xmp", "looks.xmp", "settings.xmp", "spellings.xmp", "curve.np3", "sliders.np3", "problems.np3", "old-writer.np3"}

// np3File builds a tagged file from scalar and raw records.
func np3File(records ...any) []byte {
	out := []byte("NCP\x00")
	add := func(tag uint32, payload []byte) {
		out = binary.BigEndian.AppendUint32(out, tag)
		out = binary.BigEndian.AppendUint32(out, uint32(len(payload)))
		out = append(out, payload...)
	}
	add(0x100, []byte("0310"))
	for i := 0; i < len(records); i += 2 {
		switch payload := records[i+1].(type) {
		case string:
			add(uint32(records[i].(int)), []byte(payload))
		case []byte:
			add(uint32(records[i].(int)), payload)
		}
	}
	return append(out, 0, 0, 0, 0)
}

func curveRecord(points ...byte) []byte {
	p := make([]byte, 578)
	copy(p, []byte{'I', '0', 0, 255, 0, 255, 1, 25, byte(len(points) / 2)})
	copy(p[9:], points)
	for i := range 257 {
		binary.BigEndian.PutUint16(p[64+2*i:], uint16(i*128))
	}
	return p
}

func syntheticNP3() map[string][]byte {
	name := "Synthetic preset\x00\x00\x00\x00"
	blender := append(bytes.Repeat([]byte{0x80}, 24), 1, 1, 1, 0)
	blender[1], blender[2], blender[5] = 0x8a, 0x76, 0xff
	grading := []byte{0x81, 0x04, 0x94, 0x80, 0x80, 0, 0x80, 0x80, 0x80, 30, 0x80, 0x7b, 1, 1, 1, 0, 0xb2, 1, 0x71, 1}
	reversed := curveRecord(0, 0, 90, 80, 90, 90)
	copy(reversed[2:], []byte{200, 20})
	return map[string][]byte{
		"curve.np3": np3File(0x200, name, 0x300, "\x00\x20", 0x400, "\x00\x01", 0x500, "\xff\x28", 0x800, "\x80\x04", 0x600, "\x86\x04", 0x700, "\x7f\x04", 0x900, "\xff\x04",
			0x1900, "\x01\x01", 0x1a00, "\x01\x01", 0x1e00, "\x80\x01", 0x1f00, blender, 0x2000, grading,
			0x10100, "Sunrise & 朝\x00", 2, curveRecord(0, 0, 128, 145, 255, 255)),
		"sliders.np3": append(np3File(0x200, name, 0x600, "\x80\x04", 0x800, "\xff\x04", 0x1400, "\x82\x01", 0x1600, "\x7e\x04",
			0x1900, "\x94\x01", 0x1a00, "\x6c\x01", 0x1b00, "\x80\x01", 0x1c00, "\x80\x01", 0x1d00, "\x80\x01", 0x1e00, "\x80\x01",
			0x300, "\x00\x20", 0x300, "\x00\x20", 0x500, "\x80\x01", 0x800, "\x80\x04", 0x9800, "\xff\x04",
			0x1f00, blender, 0x2000, grading), make([]byte, 188)...),
		"problems.np3": np3File(0x200, "\xff\xfe bad text", 0x600, "\xf0\x04", 0x700, "\x80\x01", 0x1600, "\x80",
			0x1900, "\x00\x01", 0x1a00, "\x80\x01", 0x1a00, "\x81\x01", 0x1e00, "\x01\x01",
			0x9900, strings.Repeat("x", 300), 0x12345678, "", 2, reversed),
	}
}

func readFixture(t *testing.T, name string) []byte {
	t.Helper()
	data, err := os.ReadFile(filepath.Join("testdata", name))
	if err != nil {
		t.Fatal(err)
	}
	return data
}

func outcome(data []byte, format string) string {
	out, err := Inspect(data, format)
	if err != nil {
		return "error: " + err.Error()
	}
	return string(out)
}

func format(name string) string { return strings.TrimPrefix(filepath.Ext(name), ".") }

// mutations calls visit with truncated and byte-flipped copies of a file. The
// Rust test walks the same sequence.
func mutations(data []byte, visit func([]byte)) {
	step := max(1, len(data)/150)
	for end := 0; end < len(data); end += step {
		visit(data[:end])
	}
	state := uint32(1)
	next := func() int {
		state = state*1664525 + 1013904223
		return int(state >> 8)
	}
	for range 800 {
		changed := bytes.Clone(data)
		for range 1 + next()%3 {
			changed[next()%len(changed)] ^= byte(1 + next()%255)
		}
		visit(changed)
	}
}

// TestGolden pins the exact output, including a digest over damaged files. The
// Rust suite checks the same files.
func TestGolden(t *testing.T) {
	if *update {
		for name, data := range syntheticNP3() {
			if err := os.WriteFile(filepath.Join("testdata", name), data, 0o644); err != nil {
				t.Fatal(err)
			}
		}
	}
	for _, name := range fixtures {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			data := readFixture(t, name)
			digest := sha256.New()
			accepted, rejected := 0, 0
			mutations(data, func(changed []byte) {
				out := outcome(changed, format(name))
				if strings.HasPrefix(out, "error: ") {
					rejected++
				} else if accepted++; !json.Valid([]byte(out)) {
					t.Fatalf("invalid JSON: %s", out)
				}
				digest.Write([]byte(out + "\n"))
			})
			if accepted == 0 || rejected == 0 {
				t.Errorf("mutations: %d accepted, %d rejected; want some of each", accepted, rejected)
			}
			got := fmt.Sprintf("%s\nmutations sha256 %x\n", outcome(data, format(name)), digest.Sum(nil))
			if *update {
				if err := os.WriteFile(filepath.Join("testdata", name+".golden"), []byte(got), 0o644); err != nil {
					t.Fatal(err)
				}
			}
			if want := string(readFixture(t, name+".golden")); got != want {
				t.Errorf("got  %s\nwant %s", got, want)
			}
		})
	}
}

type decodedField struct {
	State, Reason, Raw string
	Value              any
	Range              []float64
	CutFrom            int
}

type decoded struct {
	Fields         map[string]decodedField
	LookParameters *struct {
		Fields             map[string]decodedField
		NotUnderstood      []struct{ Name string }
		NotUnderstoodCount int
	}
	NotSettings   []struct{ Name, Raw, Meaning string }
	Absent        []string
	NotUnderstood []struct {
		Name, Raw string
		Unset     bool
		CutFrom   int
	}
	NotUnderstoodCount int
}

func decode(t *testing.T, data []byte, format string) decoded {
	t.Helper()
	out, err := Inspect(data, format)
	if err != nil {
		t.Fatal(err)
	}
	var d decoded
	if err := json.Unmarshal(out, &d); err != nil {
		t.Fatal(err)
	}
	return d
}

// Recipe's first tagged writers put values where a later record order expects
// them, so their records hold the values of other controls. old-writer.np3 has
// sharpening 1 and contrast 12. None of its controls may pass as readable.
func TestOldWriterControlsAreNotTrusted(t *testing.T) {
	d := decode(t, readFixture(t, "old-writer.np3"), "np3")
	controls := 0
	for id, f := range d.Fields {
		if id == "version" || id == "name" || id == "basePictureControl" {
			continue
		}
		if controls++; f.State != "malformed" || f.Reason != "unexpected_unit" {
			t.Errorf("%s: %+v", id, f)
		}
	}
	if controls != 33 {
		t.Errorf("%d controls", controls)
	}
}

func TestStates(t *testing.T) {
	type want struct {
		id, state, reason string
		value             any
	}
	for name, wants := range map[string][]want{
		"attributes.xmp": {
			{"Exposure2012", "set", "", 0.5}, {"Contrast2012", "set", "", 0.0}, {"WhiteBalance", "set", "", "Custom"},
			{"Temperature", "set", "", 5500.0}, {"HasCrop", "set", "", true}, {"CropAngle", "set", "", -1.25},
			{"Name", "set", "", `Light & "Shade"`}, {"ToneCurvePV2012Red", "set", "", []any{[]any{0.0, 10.0}, []any{255.0, 245.0}}},
			{"Shadows2012", "", "", nil}, {"IncrementalTint", "", "", nil}, {"Look", "", "", nil},
		},
		"elements.xmp": {
			{"Exposure2012", "set", "", -1.25}, {"Contrast2012", "set", "", 15.0}, {"Shadows2012", "set", "", 20.0},
			{"Whites2012", "set", "", -5.0}, {"Blacks2012", "set", "", -7.0}, {"IncrementalTint", "set", "", 0.0},
			{"Look.Name", "set", "", "Synthetic Look"}, {"Look.Amount", "set", "", 0.5}, {"Look.Group", "set", "", "Profiles"},
			{"Look.Parameters", "set", "", 4.0}, {"Look.Tables", "", "", nil}, {"Tables", "set", "", []any{"CD34"}},
			{"MaskGroupBasedCorrections", "set", "", 2.0}, {"RetouchAreas", "set", "", 0.0}, {"PaintBasedCorrections", "set", "", 0.0},
			{"ToneCurvePV2012", "", "", nil}, {"Tint", "", "", nil},
		},
		"problems.xmp": {
			{"Exposure2012", "out_of_range", "", 7.5}, {"Contrast2012", "malformed", "not_a_number", nil},
			{"Highlights2012", "malformed", "not_a_number", nil}, {"Shadows2012", "malformed", "not_an_integer", nil},
			{"Temperature", "malformed", "not_an_integer", nil}, {"HasCrop", "malformed", "not_a_boolean", nil},
			{"CropTop", "out_of_range", "", -0.1}, {"Clarity2012", "malformed", "duplicate", nil}, {"Tint", "set", "", 0.0},
			{"ToneCurvePV2012", "out_of_range", "", []any{[]any{0.0, 0.0}, []any{300.0, -4.0}}},
			{"ToneCurvePV2012Red", "malformed", "bad_points", nil}, {"ToneCurvePV2012Green", "malformed", "wrong_shape", nil},
			{"ToneCurvePV2012Blue", "malformed", "bad_points", nil}, {"Vibrance", "malformed", "wrong_shape", nil},
			{"Name", "malformed", "wrong_shape", nil}, {"MaskGroupBasedCorrections", "malformed", "wrong_shape", nil},
			{"Look.Name", "", "", nil}, {"Tables", "", "", nil},
		},
		"references.xmp": {
			{"Exposure2012", "malformed", "duplicate", nil}, {"Temperature", "set", "", 5500.0}, {"Vibrance", "set", "", 4.0},
			{"Name", "set", "", "EN"}, {"Group", "set", "", "EN"}, {"Description", "malformed", "duplicate", nil},
			{"Look", "malformed", "reference", nil}, {"Look.Name", "", "", nil}, {"Contrast2012", "", "", nil},
			{"Shadows2012", "", "", nil}, {"Whites2012", "", "", nil}, {"Blacks2012", "set", "", -6.0},
		},
		"looks.xmp": {
			{"Exposure2012", "set", "", 1.0}, {"Name", "set", "", "Preset"}, {"Contrast2012", "", "", nil},
			{"Look", "malformed", "duplicate", nil}, {"Look.Name", "malformed", "duplicate", nil},
			{"Look.Group", "malformed", "duplicate", nil}, {"Look.Amount", "malformed", "duplicate", nil},
			{"Look.UUID", "malformed", "duplicate", nil}, {"Look.Parameters", "malformed", "duplicate", nil},
			{"Look.Tables", "", "", nil}, {"Look.Cluster", "", "", nil}, {"Tables", "", "", nil},
		},
		"settings.xmp": {
			{"AutoTone", "set", "", true}, {"AutoGrayscaleMix", "set", "", false}, {"CompatibleVersion", "set", "", "251658240"},
			{"SupportsAmount2", "set", "", true}, {"HDREditMode", "set", "", 1.0}, {"HDRMaxValue", "set", "", 4.0}, {"SDRClarity", "set", "", 5.0},
			{"UprightVersion", "set", "", 151388160.0}, {"UprightPreview", "set", "", false}, {"CropConstrainToUnitSquare", "set", "", 1.0},
			{"HighlightRecovery", "set", "", 35.0}, {"FillLight", "out_of_range", "", 120.0}, {"Exposure", "out_of_range", "", 999.0},
			{"PerspectiveX", "set", "", -140.0}, {"RGBTableAmount", "set", "", 0.5}, {"Tables", "malformed", "duplicate", nil},
			{"PointColors", "inactive", "", nil}, {"LensBlur", "inactive", "", nil}, {"ToneCurvePV2012", "malformed", "bad_points", nil},
			{"ToneCurvePV2012Red", "malformed", "bad_points", nil}, {"ToneCurvePV2012Green", "malformed", "bad_points", nil},
			{"Look", "set", "", 4.0}, {"Look.Name", "set", "", "Film"}, {"Look.Amount", "out_of_range", "", 2.5},
			{"Look.Tables", "set", "", []any{"CD34"}}, {"Look.Parameters", "set", "", 11.0},
			{"ConvertToGrayscale", "", "", nil}, {"Exposure2012", "", "", nil}, {"LookTable", "", "", nil},
		},
		"spellings.xmp": {
			{"Name", "set", "", "Photo"}, {"Group", "set", "", "Default"}, {"Description", "set", "", "Texte"}, {"ContactInfo", "set", "", "Bild"}, {"Shadows2012", "set", "", 7.0}, {"Copyright", "set", "", ""},
			{"Exposure2012", "set", "", 0.1}, {"SharpenRadius", "set", "", 1.25}, {"Contrast2012", "set", "", 25.0},
			{"CropTop", "set", "", 0.0}, {"CropLeft", "set", "", 0.015}, {"CropBottom", "malformed", "not_a_number", nil},
			{"CropRight", "malformed", "not_a_number", nil}, {"CropAngle", "out_of_range", "", -120.0},
			{"ToneCurvePV2012", "malformed", "bad_points", nil},
		},
		"curve.np3": {
			{"basePictureControl", "set", "", 40.0}, {"version", "set", "", "0310"}, {"name", "set", "", "Synthetic preset"}, {"comment", "set", "", "Sunrise & 朝"},
			{"sharpening", "set", "", 1.5}, {"clarity", "set", "", -0.25}, {"contrast", "inactive", "", nil},
			{"saturation", "set", "", 0.0}, {"shadows", "", "", nil}, {"redChroma", "set", "", 10.0}, {"orangeBrightness", "inactive", "", nil},
			{"shadowsGradeHue", "set", "", 260.0}, {"gradeBlending", "set", "", 50.0}, {"gradeBalance", "set", "", -15.0},
			{"curvePoints", "set", "", []any{[]any{0.0, 0.0}, []any{128.0, 145.0}, []any{255.0, 255.0}}}, {"curveGamma", "set", "", 1.25},
		},
		"sliders.np3": {
			{"basePictureControl", "malformed", "unexpected_unit", nil},
			{"sharpening", "set", "", 0.0},
			{"midRangeSharpening", "set", "", -0.5}, {"contrast", "set", "", 20.0}, {"highlights", "set", "", -20.0},
			{"comment", "", "", nil}, {"curvePoints", "", "", nil},
		},
		"problems.np3": {
			{"name", "malformed", "not_text", nil}, {"sharpening", "out_of_range", "", 28.0}, {"clarity", "malformed", "unexpected_unit", nil},
			{"midRangeSharpening", "malformed", "wrong_size", nil}, {"contrast", "out_of_range", "", -128.0},
			{"highlights", "malformed", "duplicate", nil}, {"saturation", "out_of_range", "", -127.0}, {"curvePoints", "malformed", "bad_points", nil},
			{"curveBounds", "malformed", "bad_bounds", nil},
		},
	} {
		d := decode(t, readFixture(t, name), format(name))
		for _, w := range wants {
			got, present := d.Fields[w.id]
			if present == slices.Contains(d.Absent, w.id) {
				t.Errorf("%s %s: must be either a field or absent", name, w.id)
			}
			if got.State != w.state || got.Reason != w.reason || !reflect.DeepEqual(got.Value, w.value) {
				t.Errorf("%s %s = %+v, want %+v", name, w.id, got, w)
			}
			if (got.Range != nil) != (w.state == "out_of_range") || present && w.state != "set" && got.Raw == "" &&
				w.id != "ToneCurvePV2012" && w.id != "Highlights2012" {
				t.Errorf("%s %s: missing or stray range or raw value: %+v", name, w.id, got)
			}
		}
	}
}

func TestNotUnderstood(t *testing.T) {
	for name, want := range map[string][]string{
		"attributes.xmp": {"crs:FutureSlider"},
		"elements.xmp":   {"crs:Look/crs:Odd"},
		"problems.xmp":   {"crs:Look.Name", "crs:Tables", "crs:Long", "crs:FutureList", "crs:FutureInline"},
		"references.xmp": {"crs:FutureShared", "crs:FutureNode", "rdf:Description", "rdf:Description", "rdf:Description"},
		"looks.xmp":      {"crs:Look/crs:Odd"},
		"settings.xmp":   {"crs:Recovery"},
		"curve.np3":      {"0x00000400", "0x00000800"},
		"sliders.np3":    {"0x00001400", "0x00000300", "0x00000800", "0x00009800"},
		"problems.np3":   {"0x00009900", "0x12345678"},
	} {
		d := decode(t, readFixture(t, name), format(name))
		var got []string
		for _, u := range d.NotUnderstood {
			got = append(got, u.Name)
			if len(u.Raw) > maxRawBytes {
				t.Errorf("%s: raw value of %s is not bounded", name, u.Name)
			}
			if cut := u.Name == "crs:Long" || u.Name == "0x00009900"; cut != (u.CutFrom > 0) {
				t.Errorf("%s: %s cutFrom = %d", name, u.Name, u.CutFrom)
			}
			if u.Unset != (u.Raw == "ff04") {
				t.Errorf("%s: %s unset = %v", name, u.Name, u.Unset)
			}
		}
		if !slices.Equal(got, want) || d.NotUnderstoodCount != len(want) {
			t.Errorf("%s: not understood = %v (%d), want %v", name, got, d.NotUnderstoodCount, want)
		}
	}
}

// What an embedded look does is listed on its own, never among the preset's
// settings.
func TestLookParameters(t *testing.T) {
	d := decode(t, readFixture(t, "settings.xmp"), "xmp")
	look := d.LookParameters
	if look == nil {
		t.Fatal("no lookParameters")
	}
	want := map[string]string{
		"Version": "set", "ConvertToGrayscale": "set", "LookTable": "set", "Exposure2012": "set", "Contrast2012": "malformed",
		"ToneCurvePV2012": "set", "PointColors": "set", "LensBlur": "set", "Look": "set", "Tables": "set",
	}
	got := map[string]string{}
	for id, f := range look.Fields {
		got[id] = f.State
	}
	if !reflect.DeepEqual(got, want) {
		t.Errorf("states = %v, want %v", got, want)
	}
	if v := look.Fields["Exposure2012"].Value; v != 0.5 {
		t.Errorf("Exposure2012 = %v", v)
	}
	if len(look.NotUnderstood) != 1 || look.NotUnderstood[0].Name != "crs:Look/crs:Parameters/crs:Odd" {
		t.Errorf("not understood = %v", look.NotUnderstood)
	}

	for name, data := range map[string]string{
		"two looks":      string(readFixture(t, "looks.xmp")),
		"two parameters": head + `><crs:Look><rdf:Description><crs:Parameters crs:Contrast2012="5"/><crs:Parameters crs:Table_AB12="x"/></rdf:Description></crs:Look>` + tail,
	} {
		look := decode(t, []byte(data), "xmp").LookParameters
		if look == nil {
			t.Errorf("%s: no lookParameters", name)
			continue
		}
		for _, id := range []string{"Contrast2012", "Tables"} {
			if look.Fields[id].Reason != "duplicate" {
				t.Errorf("%s: %s = %+v", name, id, look.Fields[id])
			}
		}
	}
	if decode(t, readFixture(t, "attributes.xmp"), "xmp").LookParameters != nil {
		t.Error("lookParameters without a look")
	}

	many := head + `><crs:Look><rdf:Description><crs:Parameters` + numbered(` crs:New%d="1"`, 1000) + `/></rdf:Description></crs:Look>` + tail
	if look := decode(t, []byte(many), "xmp").LookParameters; look == nil || len(look.NotUnderstood) != maxListed || look.NotUnderstoodCount != 1000 {
		t.Errorf("lookParameters is not bounded: %+v", look)
	}
}

// Nothing in a plain Recipe export may look like an unknown setting.
func TestCleanNP3(t *testing.T) {
	data, err := np3.Generate(&models.UniversalRecipe{Name: "Clean"})
	if err != nil {
		t.Fatal(err)
	}
	d := decode(t, data, "np3")
	if d.NotUnderstoodCount != 0 || len(d.NotSettings) != 18 {
		t.Errorf("not understood = %+v, not settings = %+v", d.NotUnderstood, d.NotSettings)
	}
	if first := d.NotSettings[0]; first.Name != "0x00000300" || first.Raw != "0020" || first.Meaning != "format" {
		t.Errorf("first = %+v", first)
	}
	if base := d.Fields["basePictureControl"]; base.State != "set" {
		t.Errorf("basePictureControl = %+v", base)
	}
}

// A field the XMP parser reads must never be missing from the table.
func TestTableCoversParser(t *testing.T) {
	known := map[string]bool{}
	for _, f := range xmpFields() {
		if known[f.id] {
			t.Errorf("%s is listed twice", f.id)
		}
		known[f.id] = true
	}
	desc := reflect.TypeOf(xmp.Description{})
	for i := range desc.NumField() {
		tag := desc.Field(i).Tag.Get("xml")
		tag = tag[strings.LastIndex(tag, " ")+1:]
		name := strings.TrimSuffix(strings.TrimSuffix(tag, ",attr"), ">Seq")
		if tag == "-" { // Filled by code, and named after its setting.
			name = strings.TrimPrefix(desc.Field(i).Name, "Preset")
		}
		if desc.Field(i).Name != "XMLName" && !known[name] {
			t.Errorf("the parser reads %s but the table does not list it", name)
		}
	}
}

func TestTablesMatchRust(t *testing.T) {
	for name, table := range map[string]string{"xmp_fields.txt": xmpFieldTable, "np3_fields.txt": np3FieldTable, "np3_records.txt": np3RecordTable} {
		rust, err := os.ReadFile(filepath.Join("../../crates/recipe-core/src/inspect", name))
		if err != nil {
			t.Fatal(err)
		}
		if string(rust) != table {
			t.Errorf("the Go and Rust copies of %s differ", name)
		}
	}
}

const (
	head = `<rdf:RDF xmlns:rdf="` + nsRDF + `" xmlns:crs="` + nsCameraRaw + `"><rdf:Description`
	tail = `</rdf:Description></rdf:RDF>`
)

func TestErrors(t *testing.T) {
	np3 := np3File(0x200, strings.Repeat("n", 300))
	for _, c := range []struct{ name, format, data, want string }{
		{"format", "dng", "", "unknown format: dng (expected np3 or xmp)"},
		{"empty xmp", "xmp", "", "no root element"},
		{"not xmp", "xmp", "<html></html>", "no rdf:RDF element"},
		{"binary", "xmp", "\xff\xfe<\x00", "not valid UTF-8"},
		{"control", "xmp", "<a>\x01</a>", "illegal character"},
		{"encoding", "xmp", `<?xml version="1.0" encoding="latin1"?><a/>`, "only UTF-8"},
		{"entities", "xmp", `<!DOCTYPE a [<!ENTITY b "c">]><a>&b;</a>`, "document type"},
		{"unknown entity", "xmp", "<a>&b;</a>", "invalid entity"},
		{"character reference", "xmp", "<a>&#xD800;</a>", "invalid entity"},
		{"prefix", "xmp", `<a b:c="1"/>`, "undeclared namespace prefix"},
		{"same attribute", "xmp", `<a xmlns:p="u" xmlns:q="u" p:c="1" q:c="1"/>`, "duplicate attribute"},
		{"xml prefix", "xmp", `<a xmlns:xml="u"/>`, "invalid namespace declaration"},
		{"xml namespace", "xmp", `<a xmlns:b="` + nsXML + `"/>`, "invalid namespace declaration"},
		{"xmlns prefix", "xmp", `<a xmlns:xmlns="u"/>`, "invalid namespace declaration"},
		{"empty namespace", "xmp", `<a xmlns:b=""/>`, "invalid namespace declaration"},
		{"long namespace", "xmp", `<a xmlns:b="` + strings.Repeat("u", maxNamespaceBytes+1) + `"/>`, "namespace is too long"},
		{"CDATA end", "xmp", "<a>]]></a>", "illegal ]]>"},
		{"unclosed", "xmp", "<a><b></b>", "unexpected end of file"},
		{"mismatch", "xmp", "<a><b></a></b>", "mismatched end tag"},
		{"two roots", "xmp", "<a/><b/>", "more than one root"},
		{"depth", "xmp", strings.Repeat("<a>", maxDepth+1), "nested too deeply"},
		{"elements", "xmp", "<a>" + strings.Repeat("<b/>", maxElements), "too many elements"},
		{"attributes", "xmp", "<a" + numbered(` a%d=""`, maxAttributes+1) + "/>", "too many attributes"},
		{"namespaces", "xmp", "<a" + numbered(` xmlns:a%d="u"`, maxNamespaces+1) + "/>", "too many namespace"},
		{"large xmp", "xmp", strings.Repeat(" ", maxXMPBytes+1), "too large"},
		{"empty np3", "np3", "", "too small"},
		{"magic", "np3", strings.Repeat("x", 300), "not an NP3 file"},
		{"no records", "np3", "NCP\x02\x10" + strings.Repeat("\x00", 400), "no tagged records"},
		{"cut np3", "np3", string(np3[:310]), "truncated record"},
		{"huge length", "np3", string(np3[:16]) + "\x00\x00\x02\x00\xff\xff\xff\xff" + strings.Repeat("x", 300), "truncated record"},
		{"records", "np3", string(np3[:16]) + strings.Repeat("\x00\x00\x99\x00\x00\x00\x00\x00", maxNP3Records), "too many records"},
		{"large np3", "np3", strings.Repeat("x", maxNP3Bytes+1), "too large"},
	} {
		_, err := Inspect([]byte(c.data), c.format)
		if err == nil || !strings.Contains(err.Error(), c.want) {
			t.Errorf("%s: error = %v, want %q", c.name, err, c.want)
		}
	}
}

// Unusual, but well-formed.
func TestValidXML(t *testing.T) {
	for _, attrs := range []string{
		` xmlns:xml="` + nsXML + `"`, ` xmlns=""`, ` xmlns:b="` + strings.Repeat("u", maxNamespaceBytes) + `"`,
	} {
		if _, err := Inspect([]byte(head+attrs+">]]&gt; ]] ><![CDATA[]]]]>"+tail), "xmp"); err != nil {
			t.Errorf("%s: %v", attrs, err)
		}
	}
}

func numbered(pattern string, n int) string {
	var b strings.Builder
	for i := range n {
		fmt.Fprintf(&b, pattern, i)
	}
	return b.String()
}

func TestOutputIsBounded(t *testing.T) {
	text := strings.Repeat("é", 5000)
	data := head + ` crs:CameraProfile="` + text + `"` + numbered(` crs:New%d="`+text[:400]+`"`, 1000) +
		numbered(` crs:Table_%d="x"`, 1000) + ">" + tail
	d := decode(t, []byte(data), "xmp")
	if len(d.NotUnderstood) != maxListed || d.NotUnderstoodCount != 1000 {
		t.Errorf("listed %d of %d unknown properties", len(d.NotUnderstood), d.NotUnderstoodCount)
	}
	if f := d.Fields["CameraProfile"]; len(f.Value.(string)) != maxTextBytes || f.CutFrom != len(text) {
		t.Errorf("text value is %d bytes, cutFrom %d", len(f.Value.(string)), f.CutFrom)
	}
	if f := d.Fields["Tables"]; len(f.Value.([]any)) != maxTableIDs || f.CutFrom != 1000 {
		t.Errorf("listed %d tables, cutFrom %d", len(f.Value.([]any)), f.CutFrom)
	}
	long := strings.Repeat("A", maxNameBytes+1)
	if f := decode(t, []byte(head+` crs:Table_`+long+`="x">`+tail), "xmp").Fields["Tables"]; !reflect.DeepEqual(f.Value, []any{long[1:] + "..."}) {
		t.Errorf("long table ID = %+v", f)
	}
	curve := head + "><crs:ToneCurvePV2012><rdf:Seq>" + strings.Repeat("<rdf:li>1,1</rdf:li>", maxCurvePoints+1) +
		"</rdf:Seq></crs:ToneCurvePV2012>" + tail
	if f := decode(t, []byte(curve), "xmp").Fields["ToneCurvePV2012"]; f.Reason != "too_many_points" || len(f.Raw) != maxRawBytes {
		t.Errorf("long curve = %+v", f)
	}
}

func TestInputIsNotModified(t *testing.T) {
	for _, name := range fixtures {
		data := readFixture(t, name)
		before := bytes.Clone(data)
		outcome(data, format(name))
		if !bytes.Equal(before, data) {
			t.Errorf("%s was modified", name)
		}
	}
}
