package converter

import (
	"bytes"
	"os"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/formats/xmp"
)

// This XMP exercises loss reporting at the public conversion boundary. The
// original XMP stays intact; the report must leave generator bytes unchanged.
const reportWarningXMP = `<x:xmpmeta xmlns:x="adobe:ns:meta/">
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
 crs:Exposure2012="0.25" crs:Contrast2012="12" crs:Clarity2012="15"
 crs:Texture="10" crs:Dehaze="5" crs:ParametricShadows="9">
<crs:ToneCurvePV2012><rdf:Seq>
<rdf:li>0, 0</rdf:li><rdf:li>128, 145</rdf:li><rdf:li>255, 255</rdf:li>
</rdf:Seq></crs:ToneCurvePV2012>
<crs:ToneCurvePV2012Red><rdf:Seq>
<rdf:li>0, 0</rdf:li><rdf:li>128, 140</rdf:li><rdf:li>255, 255</rdf:li>
</rdf:Seq></crs:ToneCurvePV2012Red>
<crs:ToneCurvePV2012Green><rdf:Seq>
<rdf:li>0, 0</rdf:li><rdf:li>128, 120</rdf:li><rdf:li>255, 255</rdf:li>
</rdf:Seq></crs:ToneCurvePV2012Green>
<crs:ToneCurvePV2012Blue><rdf:Seq>
<rdf:li>0, 0</rdf:li><rdf:li>128, 150</rdf:li><rdf:li>255, 255</rdf:li>
</rdf:Seq></crs:ToneCurvePV2012Blue>
</rdf:Description></rdf:RDF></x:xmpmeta>`

func TestConvertReportSurfacesNP3WarningsWithoutChangingBytes(t *testing.T) {
	source := []byte(reportWarningXMP)
	original := bytes.Clone(source)
	recipe, err := xmp.Parse(source)
	if err != nil {
		t.Fatal(err)
	}
	want, err := np3.Generate(recipe)
	if err != nil {
		t.Fatal(err)
	}
	warnings := []string{
		"NP3 conversion warning [Advisory] Clarity (15): Clarity affects mid-tone contrast via frequency separation",
		"NP3 conversion warning [Advisory] Texture (10): Texture affects fine detail enhancement",
		"NP3 conversion warning [Advisory] Dehaze (5): Dehaze removes atmospheric haze",
		"NP3 conversion warning [Critical] PointCurveRed (3 points): NP3 only supports master tone curve, not per-channel curves",
		"NP3 conversion warning [Critical] PointCurveGreen (3 points): NP3 only supports master tone curve, not per-channel curves",
		"NP3 conversion warning [Critical] PointCurveBlue (3 points): NP3 only supports master tone curve, not per-channel curves",
		"NP3 conversion warning [Critical] Basic tone adjustments (Contrast:12 Highlights:0 Shadows:0 Whites:0 Blacks:0 Dehaze:5): NP3 master curve replaces the five tone sliders. These adjustments and the Dehaze approximation were omitted.",
		"NP3 conversion warning [Advisory] Parametric Curve Sliders (Shadows:9 Darks:0 Lights:0 Highlights:0): XMP parametric curve zone sliders are not supported in NP3",
	}
	for _, tc := range []struct {
		name   string
		from   string
		opts   ConvertOptions
		prefix string
	}{
		{name: "explicit", from: FormatXMP},
		{name: "auto_detected"},
		{
			name:   "existing_skip_reason",
			from:   FormatXMP,
			opts:   ConvertOptions{XMPVisualCalibrationMode: XMPVisualCalibrationAuto},
			prefix: "XMP visual calibration skipped: requires NP3→XMP\n",
		},
	} {
		t.Run(tc.name, func(t *testing.T) {
			out, report, err := ConvertWithOptionsReport(source, tc.from, FormatNP3, tc.opts)
			if err != nil {
				t.Fatal(err)
			}
			if !bytes.Equal(out, want) {
				t.Fatal("reporting changed NP3 preset bytes")
			}
			wantReport := tc.prefix + strings.Join(warnings, "\n")
			if report != wantReport {
				t.Fatalf("conversion diagnostics differ\ngot:\n%s\nwant:\n%s", report, wantReport)
			}
			if strings.Contains(strings.ToLower(report), "preserved in metadata") {
				t.Fatal("report must not claim unsupported curve metadata preservation")
			}
			if !bytes.Equal(source, original) {
				t.Fatal("source XMP was changed")
			}
		})
	}
	// The compatibility API still returns the same data without a new error.
	out, err := Convert(source, FormatXMP, FormatNP3)
	if err != nil || !bytes.Equal(out, want) {
		t.Fatalf("legacy byte/error API changed: %v", err)
	}
}

func TestConvertReportNoNP3WarningsLeavesReportEmpty(t *testing.T) {
	source := []byte(`<x:xmpmeta xmlns:x="adobe:ns:meta/">
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Exposure2012="0.25"/>
</rdf:RDF></x:xmpmeta>`)
	out, report, err := ConvertWithOptionsReport(source, FormatXMP, FormatNP3, ConvertOptions{})
	if err != nil {
		t.Fatal(err)
	}
	if len(out) == 0 || report != "" {
		t.Fatalf("expected a successful conversion without diagnostics, bytes=%d report=%q", len(out), report)
	}
}

func TestXMPMasterCurveConversion(t *testing.T) {
	for _, tc := range []struct {
		name, description string
		count             int
		warning           string
	}{
		{"master", "", 5, ""},
		{"dense", "", 20, "Master curve reduced"},
		{"comment", "Sunrise & 朝", 3, "Basic tone adjustments"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			source, err := os.ReadFile("../../cmd/goldengen/testdata/curve-" + tc.name + ".xmp")
			if err != nil {
				t.Fatal(err)
			}
			out, report, err := ConvertWithOptionsReport(source, FormatXMP, FormatNP3, ConvertOptions{})
			if err != nil {
				t.Fatal(err)
			}
			if tc.warning == "" && report != "" || !strings.Contains(report, tc.warning) {
				t.Fatalf("warnings: %s", report)
			}
			r, err := np3.Parse(out)
			if err != nil || len(r.PointCurve) != tc.count || r.Description != tc.description {
				t.Fatalf("curve or description lost: %v", err)
			}
			if tc.name == "comment" && (r.Saturation != 8 || r.Contrast != 0 || r.Highlights != 0 || !strings.Contains(report, "Parametric Curve Sliders")) {
				t.Fatal("incorrect adjustment handling")
			}
		})
	}
}
