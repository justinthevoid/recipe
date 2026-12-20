package converter

import (
	"bytes"
	"reflect"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/xmp"
	"github.com/justinthevoid/recipe/internal/models"
)

func TestColorStageCandidateRetainsAutoAndProtectsCurveHue(t *testing.T) {
	for _, fixture := range []struct {
		path  string
		curve bool
	}{
		{"basic", false}, {"heavy", false}, {"curve", true},
	} {
		t.Run(fixture.path, func(t *testing.T) {
			var input []byte
			if fixture.curve {
				input = pinnedNativeSource(t, nativeCurveSourceFixtures[0])
			} else {
				input = syntheticGradedNP3(t, fixture.path == "heavy")
			}
			baseline, err := Convert(input, FormatNP3, FormatXMP)
			if err != nil {
				t.Fatal(err)
			}
			candidate, reason, err := ConvertWithOptionsReport(input, FormatNP3, FormatXMP, ConvertOptions{XMPVisualCalibrationMode: XMPVisualCalibrationColorStageSoft})
			if err != nil || reason != "" {
				t.Fatal(reason, err)
			}
			a, err := xmp.Parse(baseline)
			if err != nil {
				t.Fatal(err)
			}
			b, err := xmp.Parse(candidate)
			if err != nil {
				t.Fatal(err)
			}
			if fixture.curve {
				if !bytes.Contains(candidate, []byte(`crs:CurveRefineSaturation="0"`)) {
					t.Fatal("curve candidate lacks explicit refinement0")
				}
				if b.XMPPointCurveRefineSaturation == nil || *b.XMPPointCurveRefineSaturation != 0 {
					t.Fatal("explicit refinement0 did not survive XMP parsing")
				}
				b.XMPPointCurveRefineSaturation = nil
				if !reflect.DeepEqual(a, b) {
					t.Fatal("curve candidate changed recipe values or original curve points")
				}
			} else {
				if bytes.Contains(candidate, []byte("CurveRefineSaturation")) {
					t.Fatal("basic-family candidate gained a curve setting")
				}
				pairs := [][2]*models.ColorAdjustment{{&a.Red, &b.Red}, {&a.Orange, &b.Orange}, {&a.Yellow, &b.Yellow}, {&a.Green, &b.Green}, {&a.Aqua, &b.Aqua}, {&a.Blue, &b.Blue}, {&a.Purple, &b.Purple}, {&a.Magenta, &b.Magenta}}
				for _, pair := range pairs {
					// Exact expected signed rounding, including odd negative values.
					want := (pair[0].Hue + 1) / 2
					if pair[0].Hue < 0 {
						want = (pair[0].Hue - 1) / 2
					}
					if pair[1].Hue != want {
						t.Fatalf("hue=%d want%d", pair[1].Hue, want)
					}
					pair[1].Hue = pair[0].Hue
				}
				if !reflect.DeepEqual(a, b) {
					t.Fatal("basic candidate changed more than HSL hue")
				}
			}
			after, err := Convert(input, FormatNP3, FormatXMP)
			if err != nil || !bytes.Equal(baseline, after) {
				t.Fatal("opt-in candidate changed subsequent default conversion", err)
			}
		})
	}
}

func TestColorStageCandidateRejectsMixedAndIdentityCurves(t *testing.T) {
	curve := []models.ToneCurvePoint{{Input: 0, Output: 8}, {Input: 255, Output: 255}}
	for name, recipe := range map[string]*models.UniversalRecipe{
		"identity":         {PointCurve: []models.ToneCurvePoint{{Input: 0, Output: 0}, {Input: 255, Output: 255}}},
		"channel":          {PointCurve: curve, PointCurveRed: curve},
		"basic-plus-curve": {Contrast: 20, PointCurve: curve},
		"parametric":       {PointCurve: curve, ToneCurveShadows: 10},
	} {
		t.Run(name, func(t *testing.T) {
			if colorStageMasterCurve(recipe) {
				t.Fatal("unsupported curve admitted")
			}
			if ok, reason := applyColorStageSoftCalibration(recipe); ok || !strings.Contains(reason, "auto calibration retained") {
				t.Fatal("missing selector-miss report", ok, reason)
			}
		})
	}
}
