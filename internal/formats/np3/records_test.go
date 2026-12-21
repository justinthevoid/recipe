package np3

import (
	"bytes"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

func TestIndependentSamples(t *testing.T) {
	files, err := filepath.Glob("testdata/ssssota/*.NP3")
	if err != nil || len(files) != 13 {
		t.Fatalf("samples: %v %d", err, len(files))
	}
	for _, path := range files {
		t.Run(filepath.Base(path), func(t *testing.T) {
			data, err := os.ReadFile(path)
			if err != nil {
				t.Fatal(err)
			}
			r, err := Parse(data)
			if err != nil {
				t.Fatal(err)
			}
			name := strings.TrimSuffix(filepath.Base(path), ".NP3")
			if r.Name != name || r.Sharpness != 62 || r.MidRangeSharpening != 1 || r.Clarity != 10 || r.ColorGrading == nil || r.ColorGrading.Blending != 50 ||
				r.Contrast != 0 || r.Highlights != 0 || r.Shadows != 0 || r.Whites != 0 || r.Blacks != 0 || r.Saturation != 0 {
				t.Fatal("incorrect controls", r.Name)
			}
			if (len(r.PointCurve) > 0) != strings.Contains(name, "tonecurve") {
				t.Fatal("wrong curve mode")
			}
			if out, err := Generate(r); err != nil || !bytes.Equal(data, out) {
				t.Fatalf("no-edit round trip: %v", err)
			}
			// New slider-only files carry the Cloud placeholder.
			if name == "vanilla" {
				return
			}
			r.FormatSpecificBinary = nil
			out, err := Generate(r)
			if len(r.PointCurve) > 0 && linearPointCurve(r.PointCurve) {
				// A linear curve is written as an equivalent slider-mode preset.
				if err != nil || bytes.Contains(out, []byte("I0")) || out[OffsetContrast] == 1 {
					t.Fatalf("linear curve kept curve mode: %v", err)
				}
				return
			}
			if err != nil || !bytes.Equal(data, out) {
				t.Fatalf("fresh write differs: %v, size %d vs %d", err, len(out), len(data))
			}
		})
	}
}

func TestMasterPoints(t *testing.T) {
	r := &models.UniversalRecipe{
		PointCurve: []models.ToneCurvePoint{
			{Input: 300, Output: 260}, {Input: 0, Output: 10},
			{Input: -5, Output: -1}, {Input: 128, Output: 180},
		},
		Saturation: 23, Contrast: 17, Highlights: 9, Shadows: -12,
		Whites: 11, Blacks: -5, Description: "こんにちは",
	}
	data, w, err := GenerateWithWarnings(r)
	if err != nil || !w.HasCritical() {
		t.Fatalf("missing slider warning: %v %v", err, w)
	}
	parsed, err := Parse(data)
	if err != nil || parsed.Saturation != 23 || parsed.Description != r.Description || !slices.Equal(parsed.PointCurve, []models.ToneCurvePoint{{}, {Input: 128, Output: 180}, {Input: 255, Output: 255}}) {
		t.Fatalf("bad curve: %v", err)
	}
	for _, i := range []int{272, 282, 292, 302, 312} {
		if data[i] != 1 {
			t.Errorf("missing sentinel at %d", i)
		}
	}
	r = &models.UniversalRecipe{}
	for i := 0; i <= 255; i++ {
		r.PointCurve = append(r.PointCurve, models.ToneCurvePoint{Input: i, Output: i})
	}
	r.PointCurve[127].Output = 220
	data, w, err = GenerateWithWarnings(r)
	if err != nil || len(w.Warnings) != 1 || w.Warnings[0].Parameter != "PointCurve" {
		t.Fatalf("reduction warning: %v %v", err, w)
	}
	parsed, err = Parse(data)
	if err != nil || len(parsed.PointCurve) != 20 || parsed.PointCurve[0].Input != 0 || parsed.PointCurve[19].Input != 255 || !slices.Contains(parsed.PointCurve, r.PointCurve[127]) {
		t.Fatal("lost endpoints or peak", err)
	}
	r.PointCurve = []models.ToneCurvePoint{{}, {Output: 150}}
	r.Contrast = 19
	data, w, err = GenerateWithWarnings(r)
	if err != nil || !w.HasCritical() || data[272] != 147 {
		t.Fatal("degenerate curve suppressed slider", err)
	}
}

func TestCompactCommentCannotBecomeCurve(t *testing.T) {
	text := strings.Repeat("BI0", 85)
	data, err := Generate(&models.UniversalRecipe{Name: "Neutral", Sharpness: 38, Description: text})
	if err != nil {
		t.Fatal(err)
	}
	parsed, err := Parse(data)
	if err != nil || parsed.Description != text || len(parsed.PointCurve) != 0 || parsed.Contrast != 0 || parsed.Saturation != 0 {
		t.Fatalf("comment or neutral controls misread: %v", err)
	}
}

// A diagonal that starts above black still lifts the shadows, so it is a
// custom curve, not Lightroom's linear default.
func TestClippedDiagonalCurveIsKept(t *testing.T) {
	for _, curve := range [][]models.ToneCurvePoint{
		{{Input: 32, Output: 32}, {Input: 255, Output: 255}},
		{{Input: 0, Output: 0}, {Input: 224, Output: 224}},
	} {
		if linearPointCurve(curve) {
			t.Fatalf("%v treated as linear", curve)
		}
		data, err := Generate(&models.UniversalRecipe{Name: "Clipped", PointCurve: curve})
		if err != nil {
			t.Fatal(err)
		}
		if !bytes.Contains(data, []byte("I0")) || data[OffsetContrast] != 1 {
			t.Fatalf("%v was not written as a curve", curve)
		}
	}
}

func TestLinearMasterCurveKeepsSliders(t *testing.T) {
	r := &models.UniversalRecipe{
		Name:       "Linear",
		Contrast:   -18,
		Highlights: 14,
		PointCurve: []models.ToneCurvePoint{{Input: 0, Output: 0}, {Input: 128, Output: 128}, {Input: 255, Output: 255}},
	}
	data, result, err := GenerateWithWarnings(r)
	if err != nil {
		t.Fatal(err)
	}
	if data[OffsetContrast] == 1 || data[OffsetHighlights] == 1 {
		t.Fatal("linear curve put the preset into curve mode")
	}
	if bytes.Contains(data, []byte("I0")) {
		t.Fatal("linear curve wrote a gamma record")
	}
	for _, w := range result.Warnings {
		if w.Parameter == "PointCurve" || w.Parameter == "Basic tone adjustments" {
			t.Fatalf("unexpected warning: %+v", w)
		}
	}
}
