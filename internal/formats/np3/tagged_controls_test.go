package np3

import (
	"bytes"
	"encoding/binary"
	"errors"
	"fmt"
	"reflect"
	"slices"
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
