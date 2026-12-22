package np3

import (
	"bytes"
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"math"
	"os"
	"reflect"
	"runtime"
	"slices"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

// Everything in this file is synthetic. crates/recipe-core/tests/parsers.rs
// holds the same cases for Rust.

// controlBytes returns the header and control records, without a comment or footer.
func controlBytes(t *testing.T, r *models.UniversalRecipe) []byte {
	t.Helper()
	data, err := Generate(r)
	if err != nil {
		t.Fatal(err)
	}
	return data[:OffsetDescriptionLength-4]
}

func adjusted() *models.UniversalRecipe {
	return &models.UniversalRecipe{
		Name: "Shifted", Sharpness: 62, Clarity: 10, MidRangeSharpening: 1,
		Contrast: 11, Highlights: -12, Shadows: 13, Whites: -14, Blacks: 15, Saturation: 16,
		Red: models.ColorAdjustment{Hue: 21, Saturation: -22, Luminance: 23},
		ColorGrading: &models.ColorGrading{
			Shadows:  models.ColorGradingZone{Hue: 210, Chroma: 31, Brightness: -32},
			Blending: 40, Balance: -41,
		},
	}
}

func recordBytes(tag uint32, payload ...byte) []byte {
	out := binary.BigEndian.AppendUint32(nil, tag)
	out = binary.BigEndian.AppendUint32(out, uint32(len(payload)))
	return append(out, payload...)
}

// at is the header of record 0x500, right after the version, name and base records.
const at = 64

func mustParse(t *testing.T, data []byte) *models.UniversalRecipe {
	t.Helper()
	r, err := Parse(data)
	if err != nil {
		t.Fatal(err)
	}
	return r
}

func TestZeroPaddedNeutralParsesAsNeutral(t *testing.T) {
	controls := controlBytes(t, &models.UniversalRecipe{Name: "Neutral", Sharpness: 38})
	for _, size := range []int{392, 393, 480, 978, 1200} {
		t.Run(fmt.Sprint(size), func(t *testing.T) {
			r := mustParse(t, append(bytes.Clone(controls), make([]byte, size-len(controls))...))
			if r.Name != "Neutral" || r.Contrast != 0 || r.Saturation != 0 || r.Sharpness != 37 || len(r.PointCurve) != 0 ||
				r.ToneCurveShadows != 0 || r.ToneCurveDarks != 0 || r.ToneCurveLights != 0 || r.ToneCurveHighlights != 0 {
				t.Fatalf("contrast %d, saturation %d, sharpness %d, %d curve points", r.Contrast, r.Saturation, r.Sharpness, len(r.PointCurve))
			}
		})
	}
}

func TestUntaggedFilesKeepTheEstimate(t *testing.T) {
	data := bytes.Repeat([]byte{0x80}, 380)
	copy(data, "NCP")
	if r := mustParse(t, data); r.Contrast != 3 || r.Saturation != 99 {
		t.Fatalf("contrast %d, saturation %d", r.Contrast, r.Saturation)
	}
}

func TestUnknownRecordDoesNotShiftCurvelessControls(t *testing.T) {
	controls := controlBytes(t, adjusted())
	comment := recordBytes(nativeDescriptionTag, 'N', 'o', 't', 'e', 0, 0)
	for _, tail := range [][]byte{make([]byte, 4), make([]byte, 92), append(bytes.Clone(comment), 0, 0, 0, 0)} {
		want := mustParse(t, slices.Concat(controls, tail))
		data := slices.Concat(controls[:at], recordBytes(0x480, 1, 2, 3, 4, 5, 6), controls[at:], tail)
		got := mustParse(t, data)
		saved, err := Generate(got)
		if err != nil || !bytes.Equal(saved, data) {
			t.Fatalf("no-edit save changed the file: %v", err)
		}
		edited := *got
		edited.Contrast, edited.Red.Hue = 23, -24
		saved, err = Generate(&edited)
		if err != nil {
			t.Fatal(err)
		}
		if r := mustParse(t, saved); r.Contrast != 23 || r.Red.Hue != -24 || r.Highlights != -12 || !bytes.Contains(saved, recordBytes(0x480, 1, 2, 3, 4, 5, 6)) {
			t.Fatalf("edit landed in the wrong record: %+v", r)
		}
		want.FormatSpecificBinary, got.FormatSpecificBinary = nil, nil
		if !reflect.DeepEqual(want, got) {
			t.Fatalf("got %+v\nwant %+v", got, want)
		}
	}
}

func TestMissingControlRecordIsNeutralAndCannotBeEdited(t *testing.T) {
	controls := controlBytes(t, adjusted())
	// Without the ten-byte contrast record, highlights sit where contrast was.
	data := slices.Concat(controls[:OffsetContrast-8], controls[OffsetContrast+2:], make([]byte, 92))
	r := mustParse(t, data)
	if r.Contrast != 0 || r.Highlights != -12 || r.Saturation != 16 || r.Red.Hue != 21 {
		t.Fatalf("contrast %d, highlights %d, saturation %d", r.Contrast, r.Highlights, r.Saturation)
	}
	if saved, err := Generate(r); err != nil || !bytes.Equal(saved, data) {
		t.Fatalf("no-edit save changed the file: %v", err)
	}
	r.Contrast = 5
	if _, err := Generate(r); !errors.Is(err, ErrUnsupportedNativeEdit) {
		t.Fatalf("edit without a record: %v", err)
	}
}

func TestControlRecordSizeIsChecked(t *testing.T) {
	controls := controlBytes(t, adjusted())
	data := slices.Concat(controls[:OffsetContrast-8], recordBytes(0x1900, 0x80, 1, 0, 0), controls[OffsetContrast+2:], make([]byte, 92))
	if _, err := Parse(data); err == nil {
		t.Fatal("accepted a four-byte contrast record")
	}
}

// testdata/history holds one synthetic look saved by each writer Recipe has
// had, named after the commit that wrote it. expected.json lists what the
// parser read before it used tags, minus a black curve it made up from padding.
func TestEveryHistoricalWriterStillReads(t *testing.T) {
	raw, err := os.ReadFile("testdata/history/expected.json")
	if err != nil {
		t.Fatal(err)
	}
	var files map[string]struct {
		Recipe map[string]any
		Error  string
	}
	if err := json.Unmarshal(raw, &files); err != nil {
		t.Fatal(err)
	}
	for name, want := range files {
		t.Run(name, func(t *testing.T) {
			data, err := os.ReadFile("testdata/history/" + name)
			if err != nil {
				t.Fatal(err)
			}
			r, err := Parse(data)
			if want.Error != "" {
				if err == nil || err.Error() != want.Error {
					t.Fatalf("%v, want %s", err, want.Error)
				}
				return
			}
			if err != nil {
				t.Fatal(err)
			}
			if saved, err := Generate(r); err != nil || !bytes.Equal(saved, data) {
				t.Errorf("no-edit save changed the file: %v", err)
			}
			// The same holds for a damaged file that still reads.
			for i := 3; i < len(data); i++ {
				damaged := bytes.Clone(data)
				damaged[i] ^= byte(1 + i%255)
				if r, err := parse(damaged); err == nil {
					keepsBytes(t, r, damaged)
				}
			}
			edited := *r
			edited.Contrast, edited.Sharpness = -31, 75
			saved, err := Generate(&edited)
			if strings.HasPrefix(name, "275ff1b") {
				if !errors.Is(err, ErrUnsupportedNativeEdit) {
					t.Errorf("edited a file without records: %v", err)
				}
			} else if err != nil {
				t.Error(err)
			} else if e := mustParse(t, saved); e.Contrast != -31 || e.Sharpness != 75 || e.Clarity != r.Clarity || !reflect.DeepEqual(e.ColorGrading, r.ColorGrading) {
				t.Errorf("edit read back as %+v", e)
			}
			r.NP3ColorData, r.NP3RawParams, r.NP3ToneCurveRaw, r.Metadata = nil, nil, nil, nil
			text, err := json.Marshal(r)
			if err != nil {
				t.Fatal(err)
			}
			var got map[string]any
			if err := json.Unmarshal(text, &got); err != nil {
				t.Fatal(err)
			}
			if !reflect.DeepEqual(got, want.Recipe) {
				t.Errorf("got  %v\nwant %v", got, want.Recipe)
			}
		})
	}
}

func refuses(t *testing.T, r *models.UniversalRecipe) {
	t.Helper()
	if saved, err := Generate(r); !errors.Is(err, ErrUnsupportedNativeEdit) {
		t.Errorf("saved %d bytes, error %v", len(saved), err)
	}
}

func keepsBytes(t *testing.T, r *models.UniversalRecipe, data []byte) {
	t.Helper()
	if saved, err := Generate(r); err != nil || !bytes.Equal(saved, data) {
		t.Errorf("no-edit save changed the file: %v", err)
	}
}

// Unknown bytes after the last control must not hide a wrong size, and an edit
// needs a record to go to.
func TestControlsBeforeAnUnreadableTail(t *testing.T) {
	controls := controlBytes(t, adjusted())
	junk := append(bytes.Repeat([]byte{0xff}, 8), make([]byte, 84)...)
	data := slices.Concat(controls[:OffsetContrast-8], recordBytes(0x1900, 0x8b, 1, 0, 0), controls[OffsetContrast+2:], junk)
	if _, err := Parse(data); err == nil {
		t.Error("accepted a four-byte contrast record")
	}

	data = slices.Concat(controls, junk)
	r := mustParse(t, data)
	keepsBytes(t, r, data)
	r.Contrast = 19
	if saved, err := Generate(r); err != nil || mustParse(t, saved).Contrast != 19 {
		t.Error(err)
	}

	// Shifted controls are read by tag here too.
	data = slices.Concat(controls[:at], recordBytes(0x480, 1, 2, 3, 4, 5, 6), controls[at:], junk)
	r = mustParse(t, data)
	keepsBytes(t, r, data)
	if r.Contrast != 11 || r.Sharpness != 62 || r.Red.Hue != 21 {
		t.Errorf("contrast %d, sharpness %d, red hue %d", r.Contrast, r.Sharpness, r.Red.Hue)
	}
	r.Description = "Changed"
	refuses(t, r)

	data = slices.Concat(controls[:OffsetContrast-8], junk)
	r = mustParse(t, data)
	keepsBytes(t, r, data)
	r.Saturation = 40
	refuses(t, r)
}

func TestSaveKeepsUneditedBytes(t *testing.T) {
	data := slices.Concat(controlBytes(t, adjusted()), make([]byte, 92))
	data[OffsetHighlights], data[OffsetColorGradingBlending] = 0xff, 0x05
	data[OffsetShadowsHue], data[OffsetShadowsHue+1] = 0x0f, 0xff
	r := mustParse(t, data)
	keepsBytes(t, r, data)
	r.Contrast = 19
	want := bytes.Clone(data)
	want[OffsetContrast] = EncodeSigned8(19)
	keepsBytes(t, r, want)
	r.ColorGrading.Shadows.Hue = 5
	want[OffsetShadowsHue], want[OffsetShadowsHue+1] = EncodeHue12(5)
	keepsBytes(t, r, want)
}

func TestDescriptionEdits(t *testing.T) {
	controls := controlBytes(t, adjusted())
	unknown := recordBytes(0x480, 1, 2, 3, 4, 5, 6)
	comment := recordBytes(nativeDescriptionTag, 'N', 'o', 't', 'e', 0, 0)
	later := recordBytes(0x10200, 7, 8)
	fixed := make([]byte, 92)
	copy(fixed[4:], "\x00\x00\x00\x06Note")
	for name, c := range map[string]struct {
		data []byte
		old  string
	}{
		"shifted":                {slices.Concat(controls[:at], unknown, controls[at:], comment, make([]byte, 4)), "Note"},
		"shifted, more records":  {slices.Concat(controls[:at], unknown, controls[at:], comment, later, make([]byte, 40)), "Note"},
		"shifted, no comment":    {slices.Concat(controls[:at], unknown, controls[at:], make([]byte, 92)), ""},
		"shifted, no footer":     {slices.Concat(controls[:at], unknown, controls[at:]), ""},
		"standard, no comment":   {slices.Concat(controls, make([]byte, 92)), ""},
		"older fixed-offset one": {slices.Concat(controls, fixed), "Note"},
	} {
		t.Run(name, func(t *testing.T) {
			r := mustParse(t, c.data)
			if r.Description != c.old {
				t.Errorf("description %q, want %q", r.Description, c.old)
			}
			keepsBytes(t, r, c.data)
			r.Description, r.Contrast = "Changed", 19
			saved, err := Generate(r)
			if err != nil {
				t.Fatal(err)
			}
			got := mustParse(t, saved)
			if got.Description != "Changed" || got.Contrast != 19 || got.Red.Hue != 21 || got.ColorGrading.Balance != -41 {
				t.Errorf("%q, contrast %d", got.Description, got.Contrast)
			}
			for _, record := range [][]byte{unknown, later} {
				if bytes.Contains(saved, record) != bytes.Contains(c.data, record) {
					t.Error("an unknown record was lost")
				}
			}
		})
	}
	// Something unknown follows the footer, so there is no safe place.
	tail := make([]byte, 92)
	tail[60] = 1
	r := mustParse(t, slices.Concat(controls[:at], unknown, controls[at:], tail))
	r.Description = "Changed"
	refuses(t, r)
}

func TestNamesComeFromTheirRecord(t *testing.T) {
	controls := controlBytes(t, adjusted())
	named := func(name string) []byte {
		data := bytes.Clone(controls)
		clear(data[24:44])
		copy(data[24:44], name)
		return data
	}
	// A record in front of the name, and no record 0x1400: the footer lands at 388.
	moved := slices.Concat(controls[:16], recordBytes(0x150, 1, 2), controls[16:214], controls[224:], make([]byte, 4))
	if len(moved) != 392 {
		t.Fatal(len(moved))
	}
	if r := mustParse(t, moved); r.Name != "Shifted" || r.Contrast != 11 {
		t.Errorf("%q, contrast %d", r.Name, r.Contrast)
	}
	for in, want := range map[string]string{"Café": "Café", "\x00OldPreset": "", "A\x01\tB\xff\xe2\x82C\u0085": "ABC"} {
		for _, size := range []int{392, 480} {
			data := named(in)
			if r := mustParse(t, append(data, make([]byte, size-len(data))...)); r.Name != want {
				t.Errorf("%q in %d bytes reads %q, want %q", in, size, r.Name, want)
			}
		}
	}
	missing := slices.Concat(controls[:16], controls[44:], make([]byte, 92))
	if r := mustParse(t, missing); r.Name != "" || r.Contrast != 11 {
		t.Errorf("%q, contrast %d", r.Name, r.Contrast)
	}
}

func TestLongNameUsesLittleMemory(t *testing.T) {
	controls := controlBytes(t, adjusted())
	data := slices.Concat(controls[:16], recordBytes(nativeNameTag, bytes.Repeat([]byte{'n'}, 16<<10)...), controls[44:], make([]byte, 4))
	var before, after runtime.MemStats
	runtime.ReadMemStats(&before)
	r := mustParse(t, data)
	runtime.ReadMemStats(&after)
	if used := after.TotalAlloc - before.TotalAlloc; len(r.Name) != 16<<10 || used > 1<<20 {
		t.Errorf("a %d-byte name took %d bytes", len(r.Name), used)
	}
}

// Record 0x800 is contrast in older Picture Controls and 0x1400 belongs to
// Quick Sharp. Neither is film grain.
func TestSharpeningRecordsAreNotGrain(t *testing.T) {
	controls := controlBytes(t, adjusted())
	native, err := os.ReadFile("testdata/bi0-curve-offset.np3")
	if err != nil {
		t.Fatal(err)
	}
	for name, data := range map[string][]byte{
		"tagged":  append(bytes.Clone(controls), make([]byte, 92)...),
		"shifted": slices.Concat(controls[:at], recordBytes(0x480, 1, 2, 3, 4, 5, 6), controls[at:], make([]byte, 92)),
		"curve":   native,
	} {
		for _, quickSharp := range []byte{0x81, 0x82} {
			for tag, value := range map[uint32][2]byte{0x800: {0x84, 4}, 0x1400: {quickSharp, 1}} {
				record := binary.BigEndian.AppendUint64(nil, uint64(tag)<<32|2)
				i := bytes.Index(data, record)
				if i < 0 {
					t.Fatalf("%s has no record 0x%x", name, tag)
				}
				copy(data[i+8:], value[:])
			}
			r := mustParse(t, data)
			if r.GrainAmount != 0 || r.GrainSize != 0 {
				t.Errorf("%s: grain amount %d, size %d", name, r.GrainAmount, r.GrainSize)
			}
			keepsBytes(t, r, data)
		}
	}
	untagged := bytes.Repeat([]byte{0x80}, 380)
	copy(untagged, "NCP")
	untagged[0x66], untagged[0xde] = 0x84, 0x81
	if r := mustParse(t, untagged); r.GrainAmount != 0 || r.GrainSize != 0 {
		t.Errorf("untagged: grain amount %d, size %d", r.GrainAmount, r.GrainSize)
	}
}

// A wheel with no chroma still stores its hue and brightness.
func TestGradingEditsReplaceWhatIsStored(t *testing.T) {
	data := append(controlBytes(t, adjusted()), make([]byte, 92)...)
	copy(data[OffsetShadowsHue:], []byte{0x80, 240, 0x80, 0x8a})
	r := mustParse(t, data)
	keepsBytes(t, r, data)
	for _, c := range []struct {
		zone models.ColorGradingZone
		want []byte
	}{
		{models.ColorGradingZone{Hue: 0, Chroma: 25, Brightness: 10}, []byte{0x80, 0x00, 0x99, 0x8a}},
		{models.ColorGradingZone{Hue: 300, Chroma: 0, Brightness: 10}, []byte{0x81, 0x2c, 0x80, 0x8a}},
		{models.ColorGradingZone{Hue: 240, Chroma: 0, Brightness: -5}, []byte{0x80, 240, 0x80, 0x7b}},
		{models.ColorGradingZone{}, []byte{0x80, 0x00, 0x80, 0x80}},
	} {
		r.ColorGrading.Shadows = c.zone
		saved, err := Generate(r)
		if err != nil {
			t.Fatal(err)
		}
		if got := saved[OffsetShadowsHue:][:4]; !bytes.Equal(got, c.want) {
			t.Errorf("%+v is saved as % x, want % x", c.zone, got, c.want)
		}
	}
}

// Some files spell the hue of an unset wheel 00 00, which v5 refuses.
func TestEditedWheelGetsStandardHue(t *testing.T) {
	data := append(controlBytes(t, adjusted()), make([]byte, 92)...)
	unset := []byte{0x00, 0x00, 0x80, 0x8a}
	for _, at := range []int{OffsetShadowsHue, OffsetMidtoneHue, OffsetHighlightsHue} {
		copy(data[at:], unset)
	}
	r := mustParse(t, data)
	keepsBytes(t, r, data)
	r.ColorGrading.Shadows.Chroma = 25
	r.ColorGrading.Highlights.Brightness = 11
	saved, err := Generate(r)
	if err != nil {
		t.Fatal(err)
	}
	want := []byte{0x80, 0x00, 0x99, 0x8a, 0x00, 0x00, 0x80, 0x8a, 0x80, 0x00, 0x80, 0x8b}
	if got := saved[OffsetShadowsHue:][:12]; !bytes.Equal(got, want) {
		t.Errorf("wheels are saved as % x, want % x", got, want)
	}
}

// The bytes also depend on how the angle is rounded.
func TestIncrementalWhiteBalanceBytes(t *testing.T) {
	saved, err := Generate(&models.UniversalRecipe{IncrementalTemperature: 10})
	if err != nil {
		t.Fatal(err)
	}
	want := bytes.Repeat([]byte{0x80, 0x27, 0x85, 0x80}, 3)
	if got := saved[OffsetShadowsHue:][:12]; !bytes.Equal(got, want) {
		t.Errorf("wheels are saved as % x, want % x", got, want)
	}
}

func TestEncodersLimitExtremeValues(t *testing.T) {
	for value, want := range map[int]byte{math.MinInt: 0, -129: 0, -128: 0, 127: 255, 128: 255, math.MaxInt: 255} {
		if got := EncodeSigned8(value); got != want {
			t.Errorf("EncodeSigned8(%d) = %d, want %d", value, got, want)
		}
	}
	for value, want := range map[float64]byte{-1e300: 0, -32: 0, 31.75: 255, 1e300: 255} {
		if got := EncodeScaled4(value); got != want {
			t.Errorf("EncodeScaled4(%g) = %d, want %d", value, got, want)
		}
	}
}

// The standard comment position means nothing when the records end elsewhere.
func TestDescriptionEditsFollowTheRecords(t *testing.T) {
	controls := controlBytes(t, adjusted())
	short := slices.Concat(controls[:214], controls[224:]) // no record 0x1400
	short = append(short, make([]byte, 392-len(short))...)
	fake := recordBytes(nativeDescriptionTag, 'F', 'a', 'k', 'e', 0, 0)
	unknown := recordBytes(0x480, append(make([]byte, 2), fake...)...)
	mimic := slices.Concat(controls[:214], controls[224:], unknown, make([]byte, 4))
	if !bytes.Equal(mimic[controlsEnd:controlsEnd+len(fake)], fake) {
		t.Fatal("the fake comment is not at the standard position")
	}
	for name, data := range map[string][]byte{"missing record": short, "unknown record": mimic} {
		r := mustParse(t, data)
		if r.Description != "" {
			t.Errorf("%s: description %q", name, r.Description)
		}
		keepsBytes(t, r, data)
		r.Description = "New"
		saved, err := Generate(r)
		if err != nil {
			t.Errorf("%s: %v", name, err)
			continue
		}
		if got := mustParse(t, saved); got.Description != "New" || got.Contrast != 11 || got.ColorGrading.Balance != -41 {
			t.Errorf("%s: %+v", name, got)
		}
		if name == "unknown record" && !bytes.Contains(saved, unknown) {
			t.Error("the unknown record was lost")
		}
	}

	// Bytes after the footer have no known meaning, so nothing may replace them.
	junk := slices.Concat(controls[:362], []byte{0, 0, 0, 0, 9, 9}, make([]byte, 24), []byte("\x00\x00\x00\x06Note\x00\x00"), make([]byte, 40))
	r := mustParse(t, junk)
	r.Description = "New"
	refuses(t, r)
}

func TestNameEditsAndSettingsWithoutAPlace(t *testing.T) {
	controls := controlBytes(t, adjusted())
	for name, tail := range map[string][]byte{
		"compact": append(recordBytes(nativeDescriptionTag, 'N', 'o', 't', 'e', 0, 0), 0, 0, 0, 0),
		"padded":  make([]byte, 92),
	} {
		t.Run(name, func(t *testing.T) {
			data := slices.Concat(controls, tail)
			for _, name := range []string{"", "New", "Nineteen characters"} {
				r := mustParse(t, data)
				r.Name = name
				want := bytes.Clone(data)
				clear(want[24:44])
				copy(want[24:44], name)
				keepsBytes(t, r, want)
			}
			for _, change := range []func(r *models.UniversalRecipe){
				func(r *models.UniversalRecipe) { r.Name = "Twenty characters ok" },
				func(r *models.UniversalRecipe) { r.Name = "Caf\u00e9" },
				func(r *models.UniversalRecipe) { r.Name = "Two\nlines" },
				func(r *models.UniversalRecipe) {
					r.PointCurve = []models.ToneCurvePoint{{Input: 0, Output: 10}, {Input: 255, Output: 255}}
				},
				func(r *models.UniversalRecipe) { r.Exposure = 1 },
				func(r *models.UniversalRecipe) { r.Vibrance = 20 },
				func(r *models.UniversalRecipe) { r.GrainAmount = 30 },
				func(r *models.UniversalRecipe) { r.IncrementalTemperature = 10 },
			} {
				r := mustParse(t, data)
				change(r)
				refuses(t, r)
			}
		})
	}
	missing := mustParse(t, slices.Concat(controls[:16], controls[44:], make([]byte, 92)))
	missing.Name = "New"
	refuses(t, missing)
}
