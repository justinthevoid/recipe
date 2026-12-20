package converter

import (
	"bytes"
	"regexp"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/xmp"
)

func TestNP3ToXMPAdobeOpticsExplicitOnlyNoColorMathChange(t *testing.T) {
	input := syntheticGradedNP3(t, false)
	snapshot := bytes.Clone(input)
	opts := ConvertOptions{XMPVisualCalibrationMode: XMPVisualCalibrationColorStageBalanced}
	baseline, reason, err := ConvertWithOptionsReport(input, FormatNP3, FormatXMP, opts)
	if err != nil || reason != "" {
		t.Fatal("unexpected baseline diagnostic", reason, err)
	}
	on, off := true, false
	tests := []struct {
		name    string
		autoCA  *bool
		lens    *bool
		hasCA   bool
		hasLens bool
	}{
		{"lens-only", nil, &on, false, true},
		{"ca-only", &on, nil, true, false},
		{"both", &on, &on, true, true},
		{"off", &off, &off, true, true},
	}
	strip := regexp.MustCompile("(?m)^[ \\t]*crs:(AutoLateralCA|LensProfileEnable)=\"[01]\"\\r?\\n")
	for _, tc := range tests {
		t.Run(tc.name, func(t *testing.T) {
			opt := ConvertOptions{
				XMPVisualCalibrationMode: XMPVisualCalibrationColorStageBalanced,
				XMPAutoLateralCA:         tc.autoCA, XMPLensProfileEnable: tc.lens,
			}
			result, reason, err := ConvertWithOptionsReport(input, FormatNP3, FormatXMP, opt)
			if err != nil || reason != "" {
				t.Fatal("optical conversion failed", reason, err)
			}
			for key, expected := range map[string]bool{
				"AutoLateralCA": tc.hasCA, "LensProfileEnable": tc.hasLens,
			} {
				found := bytes.Contains(result, []byte("crs:"+key+"=\""))
				if found != expected {
					t.Fatalf("attribute %s emitted=%t want=%t", key, found, expected)
				}
			}
			if tc.autoCA == &off && tc.lens == &off &&
				(!bytes.Contains(result, []byte("crs:AutoLateralCA=\"0\"")) ||
					!bytes.Contains(result, []byte("crs:LensProfileEnable=\"0\""))) {
				t.Fatal("explicit Adobe off controls did not emit zeros")
			}
			if without := strip.ReplaceAll(result, nil); !bytes.Equal(without, baseline) {
				t.Fatal("Adobe optics option altered Nikon-derived color, tone, curve, or metadata")
			}
			if _, err := xmp.Parse(result); err != nil {
				t.Fatal("optical XMP is invalid", err)
			}
		})
	}
	if !bytes.Equal(input, snapshot) {
		t.Fatal("source Nikon NP3 was modified")
	}
	// The two controls are intentionally not a no-op on nonzero selector
	// combinations. Unknown formats must not silently accept and drop them.
	if _, _, err := ConvertWithOptionsReport(baseline, FormatXMP, FormatNP3,
		ConvertOptions{XMPLensProfileEnable: &on}); err == nil ||
		!strings.Contains(err.Error(), "explicit Adobe optical corrections") {
		t.Fatal("accepted a direction that cannot preserve the requested Adobe optics")
	}
	if _, _, err := ConvertWithOptionsReport(input, FormatNP3, FormatXMP,
		ConvertOptions{XMPLensProfileEnable: &on, XMPVisualCalibrationMode: XMPVisualCalibrationAuto}); err != nil {
		t.Fatal("explicit Adobe optics unexpectedly depends on balanced color calibration", err)
	}
}
