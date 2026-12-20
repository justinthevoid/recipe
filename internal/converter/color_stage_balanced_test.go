package converter

import (
	"bytes"
	"reflect"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/xmp"
	"github.com/justinthevoid/recipe/internal/models"
)

func TestBalancedColorStagePreservesR1ExceptBasicHSLLuminance(t *testing.T) {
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
			r1, err := ConvertWithOptions(input, FormatNP3, FormatXMP, ConvertOptions{XMPVisualCalibrationMode: XMPVisualCalibrationColorStageSoft})
			if err != nil {
				t.Fatal(err)
			}
			r2, reason, err := ConvertWithOptionsReport(input, FormatNP3, FormatXMP, ConvertOptions{XMPVisualCalibrationMode: XMPVisualCalibrationColorStageBalanced})
			if err != nil || reason != "" {
				t.Fatal(reason, err)
			}
			if fixture.curve {
				if !bytes.Equal(r1, r2) {
					t.Fatal("balanced mode changed accepted curve-family output")
				}
				return
			}
			a, err := xmp.Parse(r1)
			if err != nil {
				t.Fatal(err)
			}
			b, err := xmp.Parse(r2)
			if err != nil {
				t.Fatal(err)
			}
			pairs := [][2]*models.ColorAdjustment{{&a.Red, &b.Red}, {&a.Orange, &b.Orange}, {&a.Yellow, &b.Yellow}, {&a.Green, &b.Green}, {&a.Aqua, &b.Aqua}, {&a.Blue, &b.Blue}, {&a.Purple, &b.Purple}, {&a.Magenta, &b.Magenta}}
			for _, pair := range pairs {
				value := pair[0].Luminance
				want := (value + 1) / 2
				if value < 0 {
					want = (value - 1) / 2
				}
				if pair[1].Luminance != want {
					t.Fatalf("luminance=%d want%d", pair[1].Luminance, want)
				}
				pair[1].Luminance = value
			}
			if !reflect.DeepEqual(a, b) {
				t.Fatal("balanced mode changed non-luminance recipe state")
			}
		})
	}
}
