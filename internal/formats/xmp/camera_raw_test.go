package xmp

import (
	"fmt"
	"strconv"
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

// XML 1.0 cannot hold these characters, not even escaped.
func TestControlCharactersNeverReachXML(t *testing.T) {
	out, err := Generate(&models.UniversalRecipe{Name: "A\x01B\x0b\ufffe\U0001f600", CameraProfileName: "C\x02"})
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(string(out), "A\ufffdB\ufffd\ufffd\U0001f600") || strings.ContainsFunc(string(out), func(c rune) bool { return c < ' ' && c != '\n' }) {
		t.Errorf("%q", out)
	}
	if _, err := Parse(out); err != nil {
		t.Error(err)
	}
}

// One odd value of a setting NP3 cannot hold must not cost the whole preset.
func TestUnusedSettingsAreNotLimited(t *testing.T) {
	r := mustParse(t, description(`crs:Contrast2012="7" crs:Texture="105" crs:PostCropVignetteAmount="-101" crs:PostCropVignetteMidpoint="-5" crs:PostCropVignetteFeather="105" crs:PostCropVignetteRoundness="101"`, ""))
	if r.Contrast != 7 || r.Texture != 105 || r.VignetteAmount != -101 || r.VignetteMidpoint != -5 || r.VignetteFeather != 105 || r.VignetteRoundness != 101 {
		t.Errorf("%+v", r)
	}
}

func TestMidtoneHueIsLimitedWhenWritten(t *testing.T) {
	for value, want := range map[string]int{"-1": 0, "0": 0, "54": 54, "360": 360, "361": 360} {
		out, err := Generate(mustParse(t, description(`crs:ColorGradeMidtoneSat="10" crs:ColorGradeMidtoneHue="`+value+`"`, "")))
		if err != nil {
			t.Fatal(err)
		}
		if r, err := Parse(out); err != nil || r.ColorGrading.Midtone.Hue != want {
			t.Errorf("%s is written as %+v, %v", value, r, err)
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

func TestOnlyRDFContainersCount(t *testing.T) {
	seq := "<%s:Seq><%s:li>0, 9</%s:li><%s:li>255, 255</%s:li></%s:Seq>"
	other, rdf := strings.ReplaceAll(seq, "%s", "o"), strings.ReplaceAll(seq, "%s", "rdf")
	r := mustParse(t, `<rdf:Description crs:Contrast2012="12"><crs:ToneCurvePV2012>`+rdf+strings.ReplaceAll(other, "0, 9", "0, 7")+`</crs:ToneCurvePV2012>
<crs:ToneCurvePV2012Red>`+other+`</crs:ToneCurvePV2012Red><crs:Name><rdf:Alt><rdf:li>Mine</rdf:li><o:li>Not mine</o:li></rdf:Alt><o:Alt><rdf:li>Other</rdf:li></o:Alt></crs:Name></rdf:Description>
<o:Description crs:Shadows2012="98"><crs:Contrast2012>99</crs:Contrast2012></o:Description>`)
	if r.Contrast != 12 || r.Shadows != 0 || r.Name != "Mine" || len(r.PointCurve) != 2 || r.PointCurve[0].Output != 9 || len(r.PointCurveRed) != 0 {
		t.Fatalf("%+v", r)
	}
	for _, body := range []string{"", `<o:Description crs:Contrast2012="12"/>`} {
		if _, err := Parse(document(body)); err == nil || err.Error() != "parse xmp: missing rdf:Description" {
			t.Errorf("%q: %v", body, err)
		}
	}
}

func TestLastNameAndDescriptionWin(t *testing.T) {
	alt := func(field, text string) string {
		return "<crs:" + field + "><rdf:Alt><rdf:li>" + text + "</rdf:li></rdf:Alt></crs:" + field + ">"
	}
	for _, field := range []string{"Name", "Description"} {
		for _, c := range []struct{ body, want string }{
			{description("", alt(field, "Old")) + description("crs:"+field+`="New"`, ""), "New"},
			{description("", alt(field, "Old")+"<crs:"+field+"> New </crs:"+field+">"), "New"},
			{description("crs:"+field+`="Old"`, alt(field, "New")), "New"},
			{description("crs:"+field+`="Old"`, alt(field, "")), "Old"},
			{description("", "<crs:"+field+">Note</crs:"+field+">"), "Note"},
			{description("crs:"+field+"=\"A\tnote\"", ""), "A note"},
		} {
			r := mustParse(t, c.body)
			if got := map[string]string{"Name": r.Name, "Description": r.Description}[field]; got != c.want {
				t.Errorf("%s: %q, want %q", c.body, got, c.want)
			}
		}
	}
}

func TestOnlyDecimalNumbersCount(t *testing.T) {
	for value, want := range map[string]float64{"1.25": 1.25, "+0.50": 0.5, "-1": -1, ".5": 0.5, "1.": 1, "1e-1": 0.1, "+1.5E+0": 1.5} {
		if r := mustParse(t, description(`crs:Exposure2012="`+value+`"`, "")); r.Exposure != want {
			t.Errorf("%s reads %g", value, r.Exposure)
		}
	}
	for value, reason := range map[string]string{
		"-NaN": "not a finite number", "+inf": "not a finite number",
		"0x1p0": "", "1_0e-1": "", "1_0": "", ".": "", "e1": "", "1e": "", "+": "", "1,5": "", " 1": "", "--1": "",
	} {
		if reason == "" {
			reason = `strconv.ParseFloat: parsing "` + value + `": invalid syntax`
		}
		want := `parse xmp (Exposure2012): invalid value "` + value + `": ` + reason
		if _, err := Parse(document(description(`crs:Exposure2012="`+value+`"`, ""))); err == nil || err.Error() != want {
			t.Errorf("%v, want %s", err, want)
		}
	}
}

func TestCanonicalGradingChecksRangesFirst(t *testing.T) {
	body := document(description(`crs:Contrast2012="101"`, ""))
	want := "validate xmp (Contrast): value 101 out of range (expected -100 to +100)"
	if _, err := ParseWithOptions(body, ParseOptions{CanonicalColorGrading: true}); err == nil || err.Error() != want {
		t.Errorf("%v, want %s", err, want)
	}
}

// Settings inside a look can be written as a block of their own.
func TestReferencedSettingsBelongToTheirOwner(t *testing.T) {
	inner := func(attrs string) string {
		return description(attrs+` crs:Shadows2012="70"`, "<crs:Contrast2012>80</crs:Contrast2012>")
	}
	own := func(look string) string { return description(`rdf:about="" crs:Contrast2012="15"`, look) }
	for body, want := range map[string]int{
		own(`<crs:Look rdf:nodeID="p"/>`) + inner(`rdf:nodeID="p"`):                                   15,
		inner(`rdf:nodeID="p"`) + own(`<crs:Look rdf:nodeID="p"/>`):                                   15,
		own(`<crs:Look rdf:resource="urn:p"/>`) + inner(`rdf:about="urn:p"`):                          15,
		own(`<crs:Look rdf:resource="#p"/>`) + inner(`rdf:ID="p"`):                                    15,
		own(`<crs:Look><rdf:Description rdf:about="urn:p"/></crs:Look>`) + inner(`rdf:about="urn:p"`): 15,
		own("") + inner(`rdf:about="urn:p"`):                                                          80,
		inner(`rdf:nodeID="p"`):                                                                       80,
		own(`<crs:Look rdf:nodeID="q"/>`) + inner(`rdf:nodeID="p"`):                                   80,
		own("") + inner(`rdf:ID="p"`):                                                                 80,
		own("") + inner(`rdf:about=""`):                                                               80,
	} {
		r := mustParse(t, body)
		if shadows := map[int]int{15: 0, 80: 70}[want]; r.Contrast != want || r.Shadows != shadows {
			t.Errorf("%s: contrast %d, shadows %d, want contrast %d", body, r.Contrast, r.Shadows, want)
		}
	}
}

func TestNestingIsLimited(t *testing.T) {
	const want = "parse xmp: elements are nested more than 256 levels deep"
	nested := func(tag string, n int) string {
		return description(`crs:Contrast2012="15"`, "<crs:Texture>"+strings.Repeat("<"+tag+">", n)+"5"+strings.Repeat("</"+tag+">", n)+"</crs:Texture>")
	}
	for _, tag := range []string{"rdf:value", "o:a"} {
		if r := mustParse(t, nested(tag, 252)); r.Contrast != 15 {
			t.Errorf("%s: contrast %d", tag, r.Contrast)
		}
		for _, n := range []int{253, 20000} {
			for _, canonical := range []bool{false, true} {
				_, err := ParseWithOptions(document(nested(tag, n)), ParseOptions{CanonicalColorGrading: canonical})
				if err == nil || err.Error() != want {
					t.Errorf("%s nested %d deep: %v", tag, n, err)
				}
			}
		}
	}
}

// RDF moves a value with notes into rdf:value.
func TestQualifiedValuesAreRead(t *testing.T) {
	contrast := func(attrs, children string) string {
		return description("", "<crs:Contrast2012 "+attrs+">"+children+"</crs:Contrast2012>")
	}
	for body, want := range map[string]int{
		contrast("", "<rdf:Description><rdf:value>25</rdf:value><o:note>x</o:note></rdf:Description>"):                    25,
		contrast("", `<rdf:Description rdf:value="25" o:note="x"/>`):                                                      25,
		contrast(`rdf:parseType="Resource"`, "<rdf:value> 25 </rdf:value><o:note>x</o:note>"):                             25,
		contrast(`rdf:value="25" o:note="x"`, ""):                                                                         25,
		contrast(`rdf:parseType="Resource"`, `<rdf:value rdf:parseType="Resource"><rdf:value>25</rdf:value></rdf:value>`): 25,
		contrast(`rdf:parseType="Resource"`, "<rdf:value>25</rdf:value><rdf:value>26</rdf:value>"):                        0,
		contrast("", "<rdf:value>25</rdf:value>"):                                                                         0,
		contrast(`rdf:parseType="Literal"`, "<rdf:Description><rdf:value>25</rdf:value></rdf:Description>"):               0,
	} {
		if r := mustParse(t, body); r.Contrast != want {
			t.Errorf("%s: contrast %d, want %d", body, r.Contrast, want)
		}
	}
	r := mustParse(t, description("", `<crs:Name rdf:parseType="Resource"><rdf:value><rdf:Alt><rdf:li xml:lang="x-default" rdf:parseType="Resource"><rdf:value>Mine</rdf:value></rdf:li></rdf:Alt></rdf:value></crs:Name>
<crs:ToneCurvePV2012><rdf:Description><rdf:value><rdf:Seq><rdf:li>0, 9</rdf:li><rdf:li rdf:value="255, 255"/></rdf:Seq></rdf:value></rdf:Description></crs:ToneCurvePV2012>`))
	if r.Name != "Mine" || len(r.PointCurve) != 2 || r.PointCurve[0].Output != 9 {
		t.Errorf("name %q, curve %v", r.Name, r.PointCurve)
	}
}

func TestWholeNumberLimits(t *testing.T) {
	const most, least = 1<<63 - 1, -1 << 63
	for _, value := range []int{1 << 31, -1<<31 - 1, most, least} {
		number := strconv.Itoa(value)
		attrs, elements := "", ""
		for _, name := range []string{"Texture", "Dehaze", "PostCropVignetteAmount", "SharpenDetail", "IncrementalTemperature", "RedHue", "ParametricDarks", "ColorGradeMidtoneLum"} {
			attrs += " crs:" + name + `="` + number + `"`
			elements += "<crs:" + name + ">" + number + "</crs:" + name + ">"
		}
		for _, body := range []string{description(attrs, ""), description("", elements)} {
			r := mustParse(t, body)
			for _, got := range []int{r.Texture, r.Dehaze, r.VignetteAmount, r.SharpnessDetail, r.IncrementalTemperature, r.CameraProfile.RedHue, r.ToneCurveDarks, r.ColorGrading.Midtone.Brightness} {
				if got != value {
					t.Errorf("%d reads %d", value, got)
				}
			}
		}
		want := "validate xmp (Contrast): value " + number + " out of range (expected -100 to +100)"
		if _, err := Parse(document(description("", "<crs:Contrast2012>"+number+"</crs:Contrast2012>"))); err == nil || err.Error() != want {
			t.Errorf("%v, want %s", err, want)
		}
	}
	for value, reason := range map[string]string{"9223372036854775808": "value out of range", "-9223372036854775809": "value out of range", "1.5": "invalid syntax", "1_0": "invalid syntax"} {
		want := `parse xmp (Texture): invalid value "` + value + `": strconv.Atoi: parsing "` + value + `": ` + reason
		if _, err := Parse(document(description("", "<crs:Texture>"+value+"</crs:Texture>"))); err == nil || err.Error() != want {
			t.Errorf("%v, want %s", err, want)
		}
	}
}

func TestCanonicalGradingErrors(t *testing.T) {
	const good = `<crs:SplitToningHighlightHue>200</crs:SplitToningHighlightHue><crs:SplitToningHighlightSaturation>4</crs:SplitToningHighlightSaturation><crs:SplitToningShadowHue>195</crs:SplitToningShadowHue><crs:SplitToningShadowSaturation>12</crs:SplitToningShadowSaturation>`
	owner := "parse xmp (rdf:Description): explicit canonical grading requires one RDF Description inside the XMP metadata/RDF container"
	field := func(name string) string {
		return "parse xmp (" + name + "): canonical grading attributes must be nonempty, unique and in the Camera Raw namespace"
	}
	for _, c := range []struct{ body, want string }{
		{description("", good), ""},
		{description("", strings.Replace(good, "200", "20<rdf:Description/>", 1)), owner},
		{description("", strings.Replace(good, "200", "20<o:a><o:Description/></o:a>", 1)), owner},
		{description("", strings.Replace(good, "200", "20<o:a/>", 1)), field("SplitToningHighlightHue")},
		{description("", strings.Replace(good, "200", "<rdf:value>20</rdf:value>", 1)), field("SplitToningHighlightHue")},
		{description(`crs:SplitToningHighlightHue="200"`, good), field("SplitToningHighlightHue")},
		{description("", "<crs:SplitToningBalance/><crs:SplitToningHighlightHue/>"), field("SplitToningBalance")},
		{description("", "<crs:SplitToningShadowHue/><crs:SplitToningHighlightHue/>"), field("SplitToningShadowHue")},
		{description(`o:ColorGradeShadowSat="1" crs:SplitToningHighlightHue=""`, ""), field("ColorGradeShadowSat")},
		{description(`crs:SplitToningHighlightHue=""`, "<o:Description/>"), owner},
		{description(`crs:SplitToningHighlightHue=""`, "") + description("", ""), owner},
		{description(`crs:Tint="151" crs:ColorGradeHighlightHue="30"`, strings.Replace(good, "200", "15", 1)),
			"parse xmp (SplitToningHighlightHue): canonical value 15 conflicts with ColorGradeHighlightHue value 30"},
		{description(`crs:Tint="151"`, good),
			"build xmp: build recipe: validation errors: [tint value 151 is out of range (must be between -150 and +150)]"},
		{"", owner},
		{"<o:a>" + description("", good) + "</o:a>", owner},
	} {
		_, err := ParseWithOptions(document(c.body), ParseOptions{CanonicalColorGrading: true})
		if got := fmt.Sprint(err); err == nil && c.want != "" || err != nil && got != c.want {
			t.Errorf("%s:\ngot  %v\nwant %s", c.body, err, c.want)
		}
	}
}
