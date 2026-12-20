package converter

import (
	"bytes"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/np3"
)

// The auto and balanced modes both use the graphical curve for XMP output.
func TestCurrentAutoAndBalancedXMPIgnoreSeparateSaved257WordGamma(t *testing.T) {
	var changedOptInCount, comparisons int
	modes := []struct {
		name string
		opts ConvertOptions
	}{
		{name: "explicit-production-auto", opts: ConvertOptions{
			XMPVisualCalibrationMode: XMPVisualCalibrationAuto,
		}},
		{name: "opt-in-color-stage-balanced", opts: ConvertOptions{
			XMPVisualCalibrationMode: XMPVisualCalibrationColorStageBalanced,
		}},
	}
	for _, fixture := range nativeCurveSourceFixtures {
		t.Run(fixture.path, func(t *testing.T) {
			source := pinnedNativeSource(t, fixture) // SHA-pins the original fixture
			snapshot := bytes.Clone(source)
			carrier, recognized, err := np3.InspectNativeCurveCarrier(source)
			if err != nil || !recognized || carrier.SampledWordCount != 257 {
				t.Fatalf("expected native 257-WORD carrier, recognized=%t carrier=%+v err=%v",
					recognized, carrier, err)
			}
			defaultXMP, err := Convert(source, FormatNP3, FormatXMP)
			if err != nil {
				t.Fatal(err)
			}
			for _, mode := range modes {
				t.Run(mode.name, func(t *testing.T) {
					baseline, baselineReason, err := ConvertWithOptionsReport(
						source, FormatNP3, FormatXMP, mode.opts,
					)
					if err != nil {
						t.Fatal(err)
					}
					if mode.name == "explicit-production-auto" && !bytes.Equal(defaultXMP, baseline) {
						t.Fatal("explicit auto no longer matches actual Convert() default")
					}
					if mode.name == "opt-in-color-stage-balanced" && !bytes.Equal(defaultXMP, baseline) {
						changedOptInCount++
					}
					for _, word := range []int{0, 128, 256} {
						onlyGammaChanged := mutateNativeGammaWord(t, source, word)
						converted, reason, err := ConvertWithOptionsReport(
							onlyGammaChanged, FormatNP3, FormatXMP, mode.opts,
						)
						if err != nil {
							t.Fatalf("sample %d: %v", word, err)
						}
						if !bytes.Equal(converted, baseline) || reason != baselineReason {
							t.Fatalf("sample %d changed emitted Adobe XMP or selector status under %s; native saved gamma is currently unmapped",
								word, mode.name)
						}
						comparisons++
					}
					// Explicit Adobe optical settings must not silently appear
					// in either color-calibration mode.
					for _, marker := range [][]byte{
						[]byte("crs:AutoLateralCA=\""),
						[]byte("crs:LensProfileEnable=\""),
					} {
						if bytes.Contains(baseline, marker) {
							t.Fatalf("unrequested Adobe optical override emitted: %q", marker)
						}
					}
				})
			}
			if !bytes.Equal(snapshot, source) {
				t.Fatal("original in-memory NP3 fixture modified")
			}
		})
	}
	if comparisons != 5*len(modes)*3 {
		t.Fatalf("incomplete gamma-only source-contrast sample set: %d", comparisons)
	}
	if changedOptInCount == 0 {
		t.Fatal("balanced appears to have been silently promoted to the default XMP mode")
	}
}
