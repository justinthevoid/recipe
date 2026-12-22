package reverse

import (
	"math"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

func packet(attrs, body string) []byte {
	return []byte(`<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:RDF><rdf:Description ` + attrs + `>` + body + `</rdf:Description></rdf:RDF></x:xmpmeta>`)
}

func TestPresetColumns(t *testing.T) {
	data := packet(`crs:Temperature="6150" crs:Tint="-15" crs:Exposure2012="+0.5" crs:CameraProfile="Adobe Standard"
    crs:Contrast2012="-40" crs:Blacks2012="+50" crs:ParametricLights="+8" crs:Dehaze="10" crs:PostCropVignetteAmount="-5" crs:VignetteAmount="15"
    crs:Vibrance="40" crs:Saturation="-30" crs:RedHue="12" crs:BlueSaturation="-20" crs:HueAdjustmentGreen="-30"
    crs:SaturationAdjustmentPurple="50" crs:LuminanceAdjustmentMagenta="-10"
    crs:SplitToningShadowHue="90" crs:SplitToningShadowSaturation="10" crs:ColorGradeMidtoneLum="10"
    crs:SplitToningHighlightHue="180" crs:SplitToningHighlightSaturation="35" crs:ColorGradeGlobalHue="270" crs:ColorGradeGlobalSat="50"`,
		`<crs:ToneCurvePV2012Red><rdf:Seq><rdf:li>0, 255</rdf:li><rdf:li>255, 0</rdf:li></rdf:Seq></crs:ToneCurvePV2012Red>
    <crs:Mask><rdf:Description crs:Exposure2012="3" crs:ColorGradeGlobalSat="1"/></crs:Mask>`)
	f, err := Parse(data)
	if err != nil {
		t.Fatal(err)
	}
	want := [PresetWidth]float64{2, 2.4, .5, -.5, 1.5, 7: 1, 9: -.8, 13: 1, 16: .08, 19: .14, 21: -.05, 22: .15,
		63: -.6, 64: .8, 65: .12, 70: -.2, 74: -.144, 85: .24, 94: -.048, 96: .2, 100: .12, 101: -.7, 105: -1}
	for i := range 10 {
		want[33+i] = 5 * (1 - 2*(.025+.95*float64(i)/9))
	}
	for i, v := range f.Z {
		if math.Abs(v-want[i]) > 1e-12 || math.IsNaN(v) {
			t.Errorf("Z[%d] = %g, want %g", i, v, want[i])
		}
	}
	g := f.Row([13]float64{.1, .2, .3, .25, .25, .25, .5, .1, .2, .3, .4, .5, .6})
	for i, w := range map[int]float64{0: .06, 1: .015, 12: .0225, 18: .015, 30: .025, 33: .05, 38: -.0192, 97: -.00075, 100: .00225, 108: .5, 111: .5, 237: 0} {
		if math.Abs(g[i]-w) > 1e-12 {
			t.Errorf("G[%d] = %g want %g", i, g[i], w)
		}
	}
	if g[238] == 0 && g[239] == 0 && g[240] == 0 {
		t.Error("missing prior")
	}
}

func TestCurvesAndWB(t *testing.T) {
	c, err := newCurve([]models.ToneCurvePoint{{Input: 20, Output: 10}, {Input: 100, Output: 90}, {Input: 180, Output: 50}})
	if err != nil {
		t.Fatal(err)
	}
	// Unequal signed secants. The middle derivative is zero.
	for x, y := range map[int]float64{0: 10, 60: 67.5, 100: 90, 140: 82.5, 255: 50} {
		if got := 255 * c.at(float64(x)/255); math.Abs(got-y) > 1e-12 {
			t.Errorf("curve at %d = %g, want %g", x, got, y)
		}
	}
	for _, attr := range []string{`crs:WhiteBalance="As Shot"`, `crs:WhiteBalance="Custom" crs:IncrementalTemperature="+5" crs:IncrementalTint="-1"`} {
		f, err := Parse(packet(attr, ""))
		if err != nil {
			t.Fatal(err)
		}
		if f.Z[1] != 0 || f.Z[2] != 0 || f.Z[3] != 0 {
			t.Error("inherited WB treated as fixed")
		}
	}
}

func TestBadInputs(t *testing.T) {
	for _, data := range [][]byte{
		packet(`crs:Exposure2012="NaN"`, ""),
		packet(`crs:ColorGradeGlobalLum="bad"`, ""),
		packet("", `<crs:ToneCurvePV2012><rdf:Seq><rdf:li>0, 0</rdf:li><rdf:li>0, 1</rdf:li></rdf:Seq></crs:ToneCurvePV2012>`),
		[]byte(strings.Replace(string(packet("", "")), "</rdf:RDF>", "<rdf:Description/></rdf:RDF>", 1)),
	} {
		if _, err := Parse(data); err == nil {
			t.Errorf("accepted %s", data)
		}
	}
}
