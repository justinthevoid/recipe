package np3

import (
	"bytes"
	"encoding/json"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

func syntheticCanonicalGrading() models.ColorGrading {
	return models.ColorGrading{
		Highlights: models.ColorGradingZone{Hue: 200, Chroma: 4, Brightness: -20},
		Midtone:    models.ColorGradingZone{Hue: 50, Chroma: 10, Brightness: 75},
		Shadows:    models.ColorGradingZone{Hue: 195, Chroma: 12, Brightness: -15},
		Blending:   0,
	}
}

func gradingFromNP3Parameters(p *np3Parameters) models.ColorGrading {
	return models.ColorGrading{
		Highlights: p.highlightsZone, Midtone: p.midtoneZone, Shadows: p.shadowsZone,
		Blending: p.blending, Balance: p.balance,
	}
}

func TestCanonicalColorGradingGeneratedNP3PreservesDeclaredZones(t *testing.T) {
	cases := []struct {
		name    string
		grading models.ColorGrading
	}{
		{name: "explicit all zero"},
		{
			name: "zero chroma retains hue and luminance",
			grading: models.ColorGrading{
				Highlights: models.ColorGradingZone{Hue: 200, Chroma: 0, Brightness: -20},
				Midtone:    models.ColorGradingZone{Hue: 50, Chroma: 0, Brightness: 75},
				Shadows:    models.ColorGradingZone{Hue: 195, Chroma: 0, Brightness: -15},
				Blending:   0,
			},
		},
		{name: "Synthetic zones", grading: syntheticCanonicalGrading()},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			recipe := &models.UniversalRecipe{
				Name: "Canonical grading", SourceFormat: "xmp",
				ColorGrading: &tc.grading, XMPCanonicalColorGrading: true,
			}
			before, err := json.Marshal(recipe)
			if err != nil {
				t.Fatal(err)
			}
			data, _, err := GenerateWithWarnings(recipe)
			if err != nil {
				t.Fatal(err)
			}
			parsed, err := Parse(data)
			if err != nil {
				t.Fatal(err)
			}
			if parsed.ColorGrading == nil || *parsed.ColorGrading != tc.grading {
				t.Fatalf("generated NP3 grading = %+v, want %+v", parsed.ColorGrading, tc.grading)
			}
			after, err := json.Marshal(recipe)
			if err != nil {
				t.Fatal(err)
			}
			if !bytes.Equal(before, after) {
				t.Fatal("NP3 generation mutated the source recipe")
			}
		})
	}
}

func TestCanonicalColorGradingAcceptsIdenticalWholeSplitTuple(t *testing.T) {
	grading := syntheticCanonicalGrading()
	recipe := &models.UniversalRecipe{
		ColorGrading: &grading, XMPCanonicalColorGrading: true,
		SplitHighlightHue: 200, SplitHighlightSaturation: 4,
		SplitShadowHue: 195, SplitShadowSaturation: 12,
	}
	data, err := Generate(recipe)
	if err != nil {
		t.Fatal(err)
	}
	parsed, err := Parse(data)
	if err != nil {
		t.Fatal(err)
	}
	if parsed.ColorGrading == nil || *parsed.ColorGrading != grading {
		t.Fatalf("compatible tuple was scaled or blending was replaced: %+v", parsed.ColorGrading)
	}
}

func TestCanonicalColorGradingRejectsMissingOrConflictingState(t *testing.T) {
	cases := []struct {
		name   string
		change func(*models.UniversalRecipe)
	}{
		{"nil grading", func(r *models.UniversalRecipe) { r.ColorGrading = nil }},
		{"partial lane", func(r *models.UniversalRecipe) { r.SplitHighlightHue = 200 }},
		{"conflicting hue", func(r *models.UniversalRecipe) {
			r.SplitHighlightHue, r.SplitHighlightSaturation = 201, 4
			r.SplitShadowHue, r.SplitShadowSaturation = 195, 12
		}},
		{"conflicting saturation", func(r *models.UniversalRecipe) {
			r.SplitHighlightHue, r.SplitHighlightSaturation = 200, 4
			r.SplitShadowHue, r.SplitShadowSaturation = 195, 11
		}},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			grading := syntheticCanonicalGrading()
			recipe := &models.UniversalRecipe{
				ColorGrading: &grading, XMPCanonicalColorGrading: true,
			}
			tc.change(recipe)
			// Validation must run before raw/native dispatch as well.
			recipe.FormatSpecificBinary = map[string][]byte{"np3_raw": []byte("invalid native fixture")}
			if data, err := Generate(recipe); err == nil || len(data) != 0 ||
				!strings.Contains(err.Error(), "canonical XMP color grading") {
				t.Fatalf("Generate returned %d bytes, err=%v", len(data), err)
			}
			if data, result, err := GenerateWithWarnings(recipe); err == nil || len(data) != 0 ||
				result == nil || !strings.Contains(err.Error(), "canonical XMP color grading") {
				t.Fatalf("GenerateWithWarnings returned %d bytes, result=%v, err=%v", len(data), result, err)
			}
		})
	}
}

func TestUnmarkedColorGradingRetainsLegacyPolicies(t *testing.T) {
	zeroChroma := models.ColorGrading{
		Highlights: models.ColorGradingZone{Hue: 200, Brightness: -20},
		Midtone:    models.ColorGradingZone{Hue: 50, Brightness: 75},
		Shadows:    models.ColorGradingZone{Hue: 195, Brightness: -15},
	}
	synthetic := syntheticCanonicalGrading()
	cases := []struct {
		name   string
		recipe models.UniversalRecipe
		want   models.ColorGrading
	}{
		{
			name:   "zero chroma still falls back for unmarked input",
			recipe: models.UniversalRecipe{ColorGrading: &zeroChroma},
			want:   models.ColorGrading{},
		},
		{
			name: "legacy split saturation retains 0.32 scale and blending 50",
			recipe: models.UniversalRecipe{
				ColorGrading:      &zeroChroma,
				SplitHighlightHue: 200, SplitHighlightSaturation: 4,
				SplitShadowHue: 195, SplitShadowSaturation: 12,
			},
			want: models.ColorGrading{
				Highlights: models.ColorGradingZone{Hue: 200, Chroma: 1},
				Shadows:    models.ColorGradingZone{Hue: 195, Chroma: 3}, Blending: 50,
			},
		},
		{
			name: "legacy nonzero grading keeps existing blending fallback",
			recipe: models.UniversalRecipe{
				ColorGrading:      &synthetic,
				SplitHighlightHue: 200, SplitHighlightSaturation: 4,
				SplitShadowHue: 195, SplitShadowSaturation: 12,
			},
			want: models.ColorGrading{
				Highlights: synthetic.Highlights, Midtone: synthetic.Midtone,
				Shadows: synthetic.Shadows, Blending: 50,
			},
		},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			data, err := Generate(&tc.recipe)
			if err != nil {
				t.Fatal(err)
			}
			parsed, err := Parse(data)
			if err != nil {
				t.Fatal(err)
			}
			if parsed.ColorGrading == nil || *parsed.ColorGrading != tc.want {
				t.Fatalf("legacy grading = %+v, want %+v", parsed.ColorGrading, tc.want)
			}
		})
	}
}

func TestCanonicalColorGradingLeavesIndependentBalancePolicyUnchanged(t *testing.T) {
	for _, balance := range []int{0, -10} {
		grading := syntheticCanonicalGrading()
		grading.Balance = balance
		recipe := &models.UniversalRecipe{
			ColorGrading: &grading, XMPCanonicalColorGrading: true, SplitBalance: 25,
		}
		params, err := convertToNP3Parameters(recipe)
		if err != nil {
			t.Fatal(err)
		}
		want := balance
		if want == 0 {
			want = 25
		}
		if params.balance != want || params.blending != 0 {
			t.Fatalf("balance=%d blending=%d, want %d and 0", params.balance, params.blending, want)
		}
	}
}

func TestCanonicalColorGradingLeavesIncrementalWhiteBalancePolicyUnchanged(t *testing.T) {
	for _, increments := range [][2]int{{20, 0}, {0, -15}, {-12, 9}} {
		marked := &models.UniversalRecipe{
			ColorGrading: &models.ColorGrading{}, XMPCanonicalColorGrading: true,
			IncrementalTemperature: increments[0], IncrementalTint: increments[1],
		}
		legacy := *marked
		legacy.XMPCanonicalColorGrading = false
		got, err := convertToNP3Parameters(marked)
		if err != nil {
			t.Fatal(err)
		}
		want, err := convertToNP3Parameters(&legacy)
		if err != nil {
			t.Fatal(err)
		}
		if gradingFromNP3Parameters(got) != gradingFromNP3Parameters(want) {
			t.Fatalf("incremental WB behavior changed for %v", increments)
		}
		if got.blending != 50 || got.midtoneZone.Chroma == 0 {
			t.Fatal("existing WB approximation must still affect marked grading")
		}
	}
}
