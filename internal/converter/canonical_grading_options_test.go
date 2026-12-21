package converter

import (
	"bytes"
	"errors"
	"os"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/formats/xmp"
	"github.com/justinthevoid/recipe/internal/models"
)

const canonicalConverterXMP = `<x:xmpmeta xmlns:x="adobe:ns:meta/">
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
 crs:SplitToningHighlightHue="200" crs:SplitToningHighlightSaturation="4"
 crs:SplitToningShadowHue="195" crs:SplitToningShadowSaturation="12"
 crs:ColorGradeBlending="0">
</rdf:Description></rdf:RDF></x:xmpmeta>`

func syntheticGradedNP3(t *testing.T, heavy bool) []byte {
	t.Helper()
	r := &models.UniversalRecipe{Name: "Synthetic", Contrast: 24, Red: models.ColorAdjustment{Hue: -13, Saturation: 7, Luminance: 15},
		XMPCanonicalColorGrading: true, ColorGrading: &models.ColorGrading{
			Highlights: models.ColorGradingZone{Hue: 200, Chroma: 4},
			Shadows:    models.ColorGradingZone{Hue: 195, Chroma: 12}, Balance: 10}}
	if heavy {
		r.Contrast, r.Highlights = 65, 60
		r.Red.Saturation, r.Green.Saturation, r.Blue.Saturation = 92, 93, 94
		r.Green.Luminance, r.Blue.Luminance = 42, -43
	}
	data, err := np3.Generate(r)
	if err != nil {
		t.Fatal(err)
	}
	return data
}

func canonicalConverterGrading(t *testing.T, input []byte) models.ColorGrading {
	t.Helper()
	recipe, err := np3.Parse(input)
	if err != nil || recipe.ColorGrading == nil {
		t.Fatalf("NP3 grading unavailable: recipe=%+v error=%v", recipe, err)
	}
	return *recipe.ColorGrading
}

func requireCanonicalConverterDiagnostic(t *testing.T, report, direction string) {
	t.Helper()
	for _, text := range []string{
		"Experimental canonical Adobe color-grading " + direction,
		"rendered Nikon/Adobe parity is not established",
	} {
		if !strings.Contains(report, text) {
			t.Fatalf("missing diagnostic %q in %q", text, report)
		}
	}
}

func canonicalConverterRoundTrip(t *testing.T, input []byte, want models.ColorGrading) string {
	t.Helper()
	snapshot := bytes.Clone(input)
	exported, exportReport, err := ConvertWithOptionsReport(input, FormatNP3, FormatXMP, ConvertOptions{
		XMPCanonicalGradingExport:   true,
		DisableXMPVisualCalibration: true,
	})
	if err != nil {
		t.Fatal(err)
	}
	requireCanonicalConverterDiagnostic(t, exportReport, "export")
	if !strings.Contains(exportReport, "XMP visual calibration is disabled") {
		t.Fatalf("raw parameter transfer was not identified: %q", exportReport)
	}
	parsed, err := xmp.ParseWithOptions(exported, xmp.ParseOptions{CanonicalColorGrading: true})
	if err != nil {
		t.Fatal(err)
	}
	if parsed.ColorGrading == nil || *parsed.ColorGrading != want {
		t.Fatalf("canonical XMP grading got %+v want %+v", parsed.ColorGrading, want)
	}
	if !parsed.XMPCanonicalColorGrading ||
		parsed.SplitHighlightHue != 0 || parsed.SplitHighlightSaturation != 0 ||
		parsed.SplitShadowHue != 0 || parsed.SplitShadowSaturation != 0 {
		t.Fatalf("canonical import did not exclusively own grading: %+v", parsed)
	}
	returned, report, err := ConvertWithOptionsReport(exported, FormatXMP, FormatNP3, ConvertOptions{
		XMPCanonicalGradingImport: true,
	})
	if err != nil {
		t.Fatal(err)
	}
	requireCanonicalConverterDiagnostic(t, report, "import")
	if got := canonicalConverterGrading(t, returned); got != want {
		t.Fatalf("NP3 byte roundtrip grading got %+v want %+v", got, want)
	}
	if !bytes.Equal(input, snapshot) {
		t.Fatal("converter modified its source NP3 bytes")
	}
	return exportReport
}

func TestCanonicalGradingConverterSyntheticZonesAndBlendingNP3RoundTrip(t *testing.T) {
	input := syntheticGradedNP3(t, false)
	want := canonicalConverterGrading(t, input)
	if want.Highlights.Chroma != 4 || want.Shadows.Chroma != 12 || want.Blending != 0 || want.Balance != 10 {
		t.Fatalf("Synthetic fixture no longer exercises chroma 4/12, blending 0, balance 10: %+v", want)
	}
	canonicalConverterRoundTrip(t, input, want)
}

func TestCanonicalGradingConverterZeroAndLuminanceOnlyRoundTrips(t *testing.T) {
	for name, want := range map[string]models.ColorGrading{
		"all-zero": {},
		"luminance-only": {
			Highlights: models.ColorGradingZone{Hue: 200, Brightness: -20},
			Midtone:    models.ColorGradingZone{Hue: 50, Brightness: 75},
			Shadows:    models.ColorGradingZone{Hue: 195, Brightness: -15},
		},
	} {
		t.Run(name, func(t *testing.T) {
			input, err := np3.Generate(&models.UniversalRecipe{
				Name: name, ColorGrading: &want, XMPCanonicalColorGrading: true,
			})
			if err != nil {
				t.Fatal(err)
			}
			if got := canonicalConverterGrading(t, input); got != want {
				t.Fatalf("synthetic NP3 did not contain requested grading: got %+v want %+v", got, want)
			}
			canonicalConverterRoundTrip(t, input, want)
		})
	}
}

func TestDefaultGradingImport(t *testing.T) {
	input := []byte(canonicalConverterXMP)
	output, err := Convert(input, FormatXMP, FormatNP3)
	if err != nil {
		t.Fatal(err)
	}
	got := canonicalConverterGrading(t, output)
	if got.Highlights.Hue != 200 || got.Highlights.Chroma != 4 ||
		got.Shadows.Hue != 195 || got.Shadows.Chroma != 12 || got.Blending != 0 {
		t.Fatalf("unexpected saturation or blending fallback: %+v", got)
	}
}

func TestDefaultGradingRoundTrip(t *testing.T) {
	// Public FLEXIBLECOLOR-03 with synthetic grading. Exercise signed balance
	// at both endpoints and preserve hue and luminance at zero saturation.
	input, err := os.ReadFile("../formats/np3/testdata/grading-84.np3")
	if err != nil {
		t.Fatal(err)
	}
	for _, balance := range []int{84, -100, 0, 100} {
		input[0x182] = byte(balance + 128)
		exported, err := Convert(input, FormatNP3, FormatXMP)
		if err != nil {
			t.Fatal(err)
		}
		returned, err := Convert(exported, FormatXMP, FormatNP3)
		if err != nil {
			t.Fatal(err)
		}
		if got, want := canonicalConverterGrading(t, returned), canonicalConverterGrading(t, input); got != want {
			t.Fatalf("round trip got %+v, want %+v", got, want)
		}
		input[0x172] = 128
		input[0x173] = 111
	}
}

func TestCanonicalGradingConverterExportLeavesCalibrationAndOtherFieldsAlone(t *testing.T) {
	input := syntheticGradedNP3(t, false)
	on := true
	for _, tc := range []struct {
		name        string
		opts        ConvertOptions
		calibration string
	}{
		{"default-auto", ConvertOptions{}, "selection \"auto\""},
		{"raw", ConvertOptions{DisableXMPVisualCalibration: true}, "calibration is disabled"},
		{"balanced-with-optics", ConvertOptions{
			XMPVisualCalibrationMode: XMPVisualCalibrationColorStageBalanced,
			XMPAutoLateralCA:         &on, XMPLensProfileEnable: &on,
		}, "selection \"color-stage-balanced\""},
	} {
		t.Run(tc.name, func(t *testing.T) {
			baseline, baselineReport, err := ConvertWithOptionsReport(input, FormatNP3, FormatXMP, tc.opts)
			if err != nil {
				t.Fatal(err)
			}
			opt := tc.opts
			opt.XMPCanonicalGradingExport = true
			actual, report, err := ConvertWithOptionsReport(input, FormatNP3, FormatXMP, opt)
			if err != nil {
				t.Fatal(err)
			}
			if !bytes.Equal(baseline, actual) {
				t.Fatal("strict export changed the default output")
			}
			if bytes.Contains(actual, []byte("crs:ColorGradeHighlightHue=")) ||
				bytes.Contains(actual, []byte("crs:ColorGradeShadowHue=")) {
				t.Fatal("canonical output retained legacy highlight/shadow aliases")
			}
			requireCanonicalConverterDiagnostic(t, report, "export")
			if !strings.Contains(report, tc.calibration) ||
				(baselineReport != "" && !strings.HasPrefix(report, baselineReport+"\n")) {
				t.Fatalf("calibration selection or preceding diagnostics lost: %q", report)
			}
			if tc.name == "raw" {
				source, err := np3.Parse(input)
				if err != nil {
					t.Fatal(err)
				}
				direct, err := xmp.Generate(source)
				if err != nil || !bytes.Equal(baseline, direct) {
					t.Fatalf("default raw converter output differs from legacy format API: %v", err)
				}
			}
		})
	}
}

func TestCanonicalGradingConverterDirectionGatesAndAutodetect(t *testing.T) {
	np3Input := syntheticGradedNP3(t, false)
	xmpInput := []byte(canonicalConverterXMP)
	for _, tc := range []struct {
		name, from, to string
		opts           ConvertOptions
	}{
		{"import-on-export", FormatNP3, FormatXMP, ConvertOptions{XMPCanonicalGradingImport: true}},
		{"import-on-np3-copy", FormatNP3, FormatNP3, ConvertOptions{XMPCanonicalGradingImport: true}},
		{"import-on-xmp-copy", FormatXMP, FormatXMP, ConvertOptions{XMPCanonicalGradingImport: true}},
		{"export-on-import", FormatXMP, FormatNP3, ConvertOptions{XMPCanonicalGradingExport: true}},
		{"export-on-np3-copy", FormatNP3, FormatNP3, ConvertOptions{XMPCanonicalGradingExport: true}},
		{"export-on-xmp-copy", FormatXMP, FormatXMP, ConvertOptions{XMPCanonicalGradingExport: true}},
		{"both-on-export", FormatNP3, FormatXMP, ConvertOptions{XMPCanonicalGradingImport: true, XMPCanonicalGradingExport: true}},
		{"both-on-import", FormatXMP, FormatNP3, ConvertOptions{XMPCanonicalGradingImport: true, XMPCanonicalGradingExport: true}},
	} {
		t.Run(tc.name, func(t *testing.T) {
			output, report, err := ConvertWithOptionsReport([]byte("malformed"), tc.from, tc.to, tc.opts)
			var convErr *ConversionError
			if !errors.As(err, &convErr) || convErr.Operation != "validate" || convErr.Format != tc.to ||
				output != nil || report != "" {
				t.Fatalf("option misuse did not fail before parsing: output=%d report=%q error=%v", len(output), report, err)
			}
		})
	}
	for _, tc := range []struct {
		from, to string
		input    []byte
		opts     ConvertOptions
	}{
		{FormatNP3, FormatXMP, np3Input, ConvertOptions{XMPCanonicalGradingExport: true, DisableXMPVisualCalibration: true}},
		{FormatXMP, FormatNP3, xmpInput, ConvertOptions{XMPCanonicalGradingImport: true}},
	} {
		explicit, explicitReport, err := ConvertWithOptionsReport(tc.input, tc.from, tc.to, tc.opts)
		if err != nil {
			t.Fatal(err)
		}
		auto, autoReport, err := ConvertWithOptionsReport(tc.input, "", tc.to, tc.opts)
		if err != nil || !bytes.Equal(auto, explicit) || autoReport != explicitReport {
			t.Fatalf("autodetect did not propagate canonical option for %s: %v", tc.from, err)
		}
		wrong := ConvertOptions{XMPCanonicalGradingImport: tc.from == FormatNP3, XMPCanonicalGradingExport: tc.from == FormatXMP}
		_, _, err = ConvertWithOptionsReport(tc.input, "", tc.to, wrong)
		var convErr *ConversionError
		if !errors.As(err, &convErr) || convErr.Operation != "validate" {
			t.Fatalf("autodetected direction accepted wrong canonical option: %v", err)
		}
	}
}

func TestCanonicalGradingConverterWrapsParseAndGenerateErrors(t *testing.T) {
	for name, source := range map[string]string{
		"alias-explicit-zero-conflict": strings.Replace(canonicalConverterXMP,
			`crs:ColorGradeBlending="0"`, `crs:ColorGradeBlending="0" crs:ColorGradeHighlightSat="0"`, 1),
		"missing-canonical-field": strings.Replace(canonicalConverterXMP, `crs:SplitToningShadowHue="195"`, "", 1),
		"duplicate-canonical-field": strings.Replace(canonicalConverterXMP,
			`crs:SplitToningShadowHue="195"`, `crs:SplitToningShadowHue="195" crs:SplitToningShadowHue="195"`, 1),
	} {
		t.Run(name, func(t *testing.T) {
			output, _, err := ConvertWithOptionsReport([]byte(source), FormatXMP, FormatNP3, ConvertOptions{XMPCanonicalGradingImport: true})
			var convErr *ConversionError
			if !errors.As(err, &convErr) || convErr.Operation != "parse" ||
				convErr.Format != FormatXMP || convErr.Cause == nil || output != nil {
				t.Fatalf("canonical parse error lost converter context: %v", err)
			}
		})
	}
	for _, zone := range []string{"highlights", "midtone", "shadows"} {
		t.Run("negative-"+zone, func(t *testing.T) {
			cg := models.ColorGrading{}
			switch zone {
			case "highlights":
				cg.Highlights = models.ColorGradingZone{Hue: 200, Chroma: -1}
			case "midtone":
				cg.Midtone = models.ColorGradingZone{Hue: 50, Chroma: -1}
			case "shadows":
				cg.Shadows = models.ColorGradingZone{Hue: 195, Chroma: -1}
			}
			source, err := np3.Generate(&models.UniversalRecipe{Name: "negative", ColorGrading: &cg})
			if err != nil {
				t.Fatal(err)
			}
			output, _, err := ConvertWithOptionsReport(source, FormatNP3, FormatXMP, ConvertOptions{
				XMPCanonicalGradingExport: true, DisableXMPVisualCalibration: true,
			})
			var convErr *ConversionError
			if !errors.As(err, &convErr) || convErr.Operation != "generate" ||
				convErr.Format != FormatXMP || convErr.Cause == nil || output != nil {
				t.Fatalf("unrepresentable canonical export lost converter context: %v", err)
			}
			if _, err := ConvertWithOptions(source, FormatNP3, FormatXMP, ConvertOptions{DisableXMPVisualCalibration: true}); err != nil {
				t.Fatalf("explicit-mode restriction leaked into legacy output: %v", err)
			}
		})
	}
}

func TestCanonicalGradingConverterReportAppendsWithoutDroppingWarnings(t *testing.T) {
	// Zeros make the representation choice inert here, isolating diagnostics.
	source := strings.Replace(reportWarningXMP, `crs:Exposure2012="0.25"`,
		`crs:SplitToningHighlightHue="0" crs:SplitToningHighlightSaturation="0"
 crs:SplitToningShadowHue="0" crs:SplitToningShadowSaturation="0"
 crs:Exposure2012="0.25"`, 1)
	opts := ConvertOptions{XMPVisualCalibrationMode: XMPVisualCalibrationAuto}
	baseline, baseReport, err := ConvertWithOptionsReport([]byte(source), FormatXMP, FormatNP3, opts)
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(baseReport, "XMP visual calibration skipped") ||
		!strings.Contains(baseReport, "NP3 conversion warning [Critical]") {
		t.Fatalf("fixture did not exercise both existing report sources: %q", baseReport)
	}
	opts.XMPCanonicalGradingImport = true
	actual, report, err := ConvertWithOptionsReport([]byte(source), FormatXMP, FormatNP3, opts)
	if err != nil || !bytes.Equal(actual, baseline) {
		t.Fatalf("zero-grading option changed unrelated conversion bytes: %v", err)
	}
	if !strings.HasPrefix(report, baseReport+"\n") {
		t.Fatalf("canonical diagnostic replaced existing warnings: %q", report)
	}
	requireCanonicalConverterDiagnostic(t, report, "import")
}

func TestLegacyGradingImport(t *testing.T) {
	for _, tc := range []struct {
		name     string
		want     models.ColorGrading
		conflict bool
	}{
		{"legacy-recipe", models.ColorGrading{
			Shadows:    models.ColorGradingZone{Hue: 255, Chroma: 7},
			Midtone:    models.ColorGradingZone{Hue: 45, Chroma: 15},
			Highlights: models.ColorGradingZone{Hue: 80, Chroma: 10},
			Blending:   45,
		}, true},
		{"split-toning-only", models.ColorGrading{
			Shadows:    models.ColorGradingZone{Hue: 208, Chroma: 11},
			Highlights: models.ColorGradingZone{Hue: 42, Chroma: 7},
			Balance:    -14, Blending: 50,
		}, false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			data, err := os.ReadFile("../../cmd/goldengen/testdata/" + tc.name + ".xmp")
			if err != nil {
				t.Fatal(err)
			}
			output, err := Convert(data, FormatXMP, FormatNP3)
			if err != nil {
				t.Fatal(err)
			}
			if got := canonicalConverterGrading(t, output); got != tc.want {
				t.Fatalf("NP3 grading got %+v, want %+v", got, tc.want)
			}
			strict, err := xmp.ParseWithOptions(data, xmp.ParseOptions{CanonicalColorGrading: true})
			if tc.conflict {
				if err == nil || !strings.Contains(err.Error(), "conflicts") {
					t.Fatalf("strict import should report conflicting wheels, got %v", err)
				}
			} else if err != nil || strict.ColorGrading == nil || *strict.ColorGrading != tc.want {
				t.Fatalf("unexpected strict import: %+v, %v", strict, err)
			}
		})
	}
}
