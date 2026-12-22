package xmp

import (
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

// Everything in this file is synthetic. crates/recipe-core/tests/parsers.rs
// holds the same cases for Rust.

func document(body string) []byte {
	return []byte(`<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmlns:cr="http://ns.adobe.com/camera-raw-settings/1.0/" xmlns:o="urn:other"><rdf:RDF>` + body + `</rdf:RDF></x:xmpmeta>`)
}

func description(attrs, children string) string {
	return "<rdf:Description " + attrs + ">" + children + "</rdf:Description>"
}

func mustParse(t *testing.T, body string) *models.UniversalRecipe {
	t.Helper()
	r, err := Parse(document(body))
	if err != nil {
		t.Fatal(err)
	}
	return r
}

func TestElementFormIsReadLikeAttributes(t *testing.T) {
	r := mustParse(t, description("", `<crs:Exposure2012>1.5</crs:Exposure2012>
<crs:Contrast2012> 2<!-- note -->5
</crs:Contrast2012><crs:HueAdjustmentRed>-7</crs:HueAdjustmentRed><crs:SplitToningShadowHue>210</crs:SplitToningShadowHue>
<crs:CameraProfile>Camera &amp; Standard</crs:CameraProfile><crs:Name>Element name</crs:Name>
<crs:Look><rdf:Description crs:Contrast2012="90"><crs:Exposure2012>4</crs:Exposure2012></rdf:Description></crs:Look>`))
	if r.Exposure != 1.5 || r.Contrast != 25 || r.Red.Hue != -7 || r.CameraProfileName != "Camera & Standard" || r.Name != "Element name" ||
		r.ColorGrading == nil || r.ColorGrading.Shadows.Hue != 210 {
		t.Fatalf("%+v", r)
	}
	if _, err := Parse(document(description("", "<crs:Contrast2012>101</crs:Contrast2012>"))); err == nil {
		t.Fatal("element values skip the range checks")
	}
}

func TestOnlyCameraRawNamespaceCounts(t *testing.T) {
	r := mustParse(t, description(`cr:Exposure2012="1.5" o:Contrast2012="20" Shadows2012="30" crs:Whites2012="4" o:Whites2012="40"`, `<cr:Vibrance>6</cr:Vibrance>
<o:Saturation>50</o:Saturation><o:Name><rdf:Alt><rdf:li>Other</rdf:li></rdf:Alt></o:Name>
<o:ToneCurvePV2012><rdf:Seq><rdf:li>0, 9</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></o:ToneCurvePV2012>`))
	if r.Exposure != 1.5 || r.Vibrance != 6 || r.Whites != 4 || r.Contrast != 0 || r.Shadows != 0 || r.Saturation != 0 || r.Name != "" || len(r.PointCurve) != 0 {
		t.Fatalf("%+v", r)
	}
}

func TestDescriptionBlocksMerge(t *testing.T) {
	curve := func(y string) string {
		return "<crs:ToneCurvePV2012><rdf:Seq><rdf:li>0, " + y + "</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></crs:ToneCurvePV2012>"
	}
	r := mustParse(t, description(`crs:Exposure2012="1.5" crs:Contrast2012="5"`, curve("3"))+
		description(`crs:Contrast2012="7" crs:Texture="8"`, "<crs:Shadows2012>9</crs:Shadows2012>"+curve("4")))
	// A repeated setting takes its last value, for a curve as for a slider.
	if r.Exposure != 1.5 || r.Contrast != 7 || r.Texture != 8 || r.Shadows != 9 || len(r.PointCurve) != 2 || r.PointCurve[0].Output != 4 {
		t.Fatalf("%+v", r)
	}
}

func TestNonfiniteNumbersAreRejected(t *testing.T) {
	for _, field := range []string{"Exposure2012", "SharpenRadius"} {
		for _, value := range []string{"NaN", "nan", "Inf", "-Inf", "infinity", "1e999"} {
			want := "parse xmp (" + field + `): invalid value "` + value + `": not a finite number`
			for _, body := range []string{description("crs:"+field+`="`+value+`"`, ""), description("", "<crs:"+field+">"+value+"</crs:"+field+">")} {
				if _, err := Parse(document(body)); err == nil || err.Error() != want {
					t.Errorf("%s: %v, want %s", body, err, want)
				}
			}
		}
	}
}

func TestDefaultLanguageNameComesFirst(t *testing.T) {
	li := func(lang, text string) string { return `<rdf:li xml:lang="` + lang + `">` + text + "</rdf:li>" }
	for _, c := range []struct{ items, want string }{
		{li("x-default", "Default") + li("fr", "Francais"), "Default"},
		{li("fr", "Francais") + li("x-default", "Default"), "Default"},
		{li("fr", "Francais") + li("X-Default", "Default") + li("de", "Deutsch"), "Default"},
		{li("x-default", "") + li("fr", "Francais"), "Francais"},
		{li("fr", "Francais") + li("de", "Deutsch"), "Deutsch"},
		{"<rdf:li>Plain</rdf:li>", "Plain"},
	} {
		alt := "<rdf:Alt>" + c.items + "</rdf:Alt>"
		r := mustParse(t, description("", "<crs:Name>"+alt+"</crs:Name><crs:Description>"+alt+"</crs:Description>"))
		if r.Name != c.want || r.Description != c.want {
			t.Errorf("%s: name %q, description %q, want %q", c.items, r.Name, r.Description, c.want)
		}
	}
}

func TestTextureVignetteAndMidtoneHueRanges(t *testing.T) {
	for _, c := range []struct {
		field, low, high, below, above, limits string
	}{
		{"Texture", "-100", "100", "-101", "101", "-100 to +100"},
		{"PostCropVignetteAmount", "-100", "100", "-101", "101", "-100 to +100"},
		{"PostCropVignetteMidpoint", "0", "100", "-1", "101", "0 to 100"},
		{"PostCropVignetteFeather", "0", "100", "-1", "101", "0 to 100"},
		{"PostCropVignetteRoundness", "-100", "100", "-101", "101", "-100 to +100"},
		{"ColorGradeMidtoneHue", "0", "360", "-1", "361", "0 to 360"},
	} {
		for _, value := range []string{c.low, c.high} {
			mustParse(t, description("crs:"+c.field+`="`+value+`"`, ""))
		}
		for _, value := range []string{c.below, c.above} {
			want := "validate xmp (" + c.field + "): value " + value + " out of range (expected " + c.limits + ")"
			if _, err := Parse(document(description("crs:"+c.field+`="`+value+`"`, ""))); err == nil || err.Error() != want {
				t.Errorf("%s=%s: %v, want %s", c.field, value, err, want)
			}
		}
	}
}

func TestCanonicalGradingAcceptsElementsOnce(t *testing.T) {
	elements := `<crs:SplitToningHighlightHue>200</crs:SplitToningHighlightHue><crs:SplitToningHighlightSaturation>4</crs:SplitToningHighlightSaturation>
<crs:SplitToningShadowHue>195</crs:SplitToningShadowHue><crs:SplitToningShadowSaturation>12</crs:SplitToningShadowSaturation>`
	options := ParseOptions{CanonicalColorGrading: true}
	r, err := ParseWithOptions(document(description("", elements)), options)
	if err != nil || r.ColorGrading.Highlights.Hue != 200 || r.ColorGrading.Shadows.Chroma != 12 {
		t.Fatal(r, err)
	}
	for name, body := range map[string]string{
		"attribute and element": description(`crs:SplitToningShadowHue="195"`, elements),
		"empty alias":           description("", elements+"<crs:ColorGradeShadowHue/>"),
		"other alias":           description("", strings.Replace(elements, "200", "201", 1)+"<crs:ColorGradeHighlightHue>200</crs:ColorGradeHighlightHue>"),
	} {
		if _, err := ParseWithOptions(document(body), options); err == nil {
			t.Errorf("%s accepted", name)
		}
	}
}
