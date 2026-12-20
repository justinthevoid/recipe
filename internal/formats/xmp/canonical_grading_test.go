package xmp

import (
	"bytes"
	"encoding/xml"
	"errors"
	"io"
	"reflect"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

func canonicalGradingFixture() *models.UniversalRecipe {
	return &models.UniversalRecipe{
		Name: "Canonical grading fixture", Contrast: 80, Exposure: 1.25,
		CameraProfileName: "Camera Flexible Color",
		Orange:            models.ColorAdjustment{Hue: -3, Saturation: 9, Luminance: -7},
		SplitBalance:      23,
		PointCurve:        []models.ToneCurvePoint{{Input: 0, Output: 0}, {Input: 127, Output: 130}, {Input: 255, Output: 255}},
		ColorGrading: &models.ColorGrading{
			Highlights: models.ColorGradingZone{Hue: 200, Chroma: 4, Brightness: -20},
			Midtone:    models.ColorGradingZone{Hue: 50, Chroma: 10, Brightness: 75},
			Shadows:    models.ColorGradingZone{Hue: 195, Chroma: 12, Brightness: -15},
			Blending:   0,
		},
	}
}

var canonicalGradingXMLFields = map[string]bool{
	"SplitToningHighlightHue": true, "SplitToningHighlightSaturation": true,
	"SplitToningShadowHue": true, "SplitToningShadowSaturation": true,
	"ColorGradeHighlightHue": true, "ColorGradeHighlightSat": true,
	"ColorGradeShadowHue": true, "ColorGradeShadowSat": true,
}

// Compare every other XML token, including curves and metadata, rather than
// merely checking a few unrelated scalar fields.
func withoutCanonicalGradingAttrs(t *testing.T, data []byte) []xml.Token {
	t.Helper()
	decoder := xml.NewDecoder(bytes.NewReader(data))
	var tokens []xml.Token
	for {
		token, err := decoder.Token()
		if err == io.EOF {
			break
		}
		if err != nil {
			t.Fatal(err)
		}
		token = xml.CopyToken(token)
		if start, ok := token.(xml.StartElement); ok {
			attrs := start.Attr[:0]
			for _, attr := range start.Attr {
				if attr.Name.Space != nsCameraRaw || !canonicalGradingXMLFields[attr.Name.Local] {
					attrs = append(attrs, attr)
				}
			}
			start.Attr = attrs
			token = start
		}
		tokens = append(tokens, token)
	}
	return tokens
}

func canonicalGradingAttrs(t *testing.T, data []byte) map[string]string {
	t.Helper()
	decoder := xml.NewDecoder(bytes.NewReader(data))
	attrs := make(map[string]string)
	for {
		token, err := decoder.Token()
		if err == io.EOF {
			return attrs
		}
		if err != nil {
			t.Fatal(err)
		}
		if start, ok := token.(xml.StartElement); ok {
			for _, attr := range start.Attr {
				if attr.Name.Space != nsCameraRaw {
					continue
				}
				if _, exists := attrs[attr.Name.Local]; exists {
					t.Fatalf("duplicate Camera Raw attribute %s", attr.Name.Local)
				}
				attrs[attr.Name.Local] = attr.Value
			}
		}
	}
}

func canonicalGradingErrorField(t *testing.T, err error, field string) {
	t.Helper()
	var conversion *ConversionError
	if !errors.As(err, &conversion) {
		t.Fatalf("expected ConversionError for %s, got %v", field, err)
	}
	if conversion.Field != field {
		t.Fatalf("error field = %q, want %q: %v", conversion.Field, field, err)
	}
}

func TestGenerateCanonicalColorGrading(t *testing.T) {
	recipe := canonicalGradingFixture()
	before := *recipe
	gradingBefore := *recipe.ColorGrading
	before.ColorGrading = &gradingBefore
	before.PointCurve = append([]models.ToneCurvePoint(nil), recipe.PointCurve...)
	legacy, err := Generate(recipe)
	if err != nil {
		t.Fatal(err)
	}
	explicitLegacy, err := GenerateWithOptions(recipe, GenerateOptions{})
	if err != nil || !bytes.Equal(legacy, explicitLegacy) {
		t.Fatalf("zero options changed default output: %v", err)
	}
	canonical, err := GenerateWithOptions(recipe, GenerateOptions{CanonicalColorGrading: true})
	if err != nil {
		t.Fatal(err)
	}
	got := canonicalGradingAttrs(t, canonical)
	want := map[string]string{
		"SplitToningHighlightHue": "200", "SplitToningHighlightSaturation": "4",
		"SplitToningShadowHue": "195", "SplitToningShadowSaturation": "12",
		"ColorGradeHighlightLum": "-20", "ColorGradeMidtoneHue": "50",
		"ColorGradeMidtoneSat": "10", "ColorGradeMidtoneLum": "75",
		"ColorGradeShadowLum": "-15", "ColorGradeBlending": "0", "SplitToningBalance": "23",
	}
	for field, value := range want {
		if got[field] != value {
			t.Errorf("%s = %q, want %q", field, got[field], value)
		}
	}
	legacyAttrs := canonicalGradingAttrs(t, legacy)
	for _, field := range []string{"ColorGradeHighlightHue", "ColorGradeHighlightSat", "ColorGradeShadowHue", "ColorGradeShadowSat"} {
		if _, exists := got[field]; exists {
			t.Errorf("canonical output retained alias %s", field)
		}
		if _, exists := legacyAttrs[field]; !exists {
			t.Errorf("default output lost alias %s", field)
		}
	}
	if legacyAttrs["SplitToningHighlightSaturation"] != "0" || legacyAttrs["SplitToningShadowSaturation"] != "0" {
		t.Fatal("default independent SplitToning lane changed")
	}
	if !reflect.DeepEqual(withoutCanonicalGradingAttrs(t, legacy), withoutCanonicalGradingAttrs(t, canonical)) {
		t.Fatal("canonical export changed unrelated XML")
	}
	if !reflect.DeepEqual(recipe, &before) {
		t.Fatalf("generation mutated input: got %+v, want %+v", recipe, &before)
	}
}

func TestCanonicalColorGradingRoundTrip(t *testing.T) {
	recipe := canonicalGradingFixture()
	data, err := GenerateWithOptions(recipe, GenerateOptions{CanonicalColorGrading: true})
	if err != nil {
		t.Fatal(err)
	}
	before := append([]byte(nil), data...)
	parsed, err := ParseWithOptions(data, ParseOptions{CanonicalColorGrading: true})
	if err != nil {
		t.Fatal(err)
	}
	if !parsed.XMPCanonicalColorGrading || !reflect.DeepEqual(parsed.ColorGrading, recipe.ColorGrading) {
		t.Fatalf("canonical ownership/grading lost: %+v, %+v", parsed, parsed.ColorGrading)
	}
	if parsed.SplitHighlightHue != 0 || parsed.SplitHighlightSaturation != 0 ||
		parsed.SplitShadowHue != 0 || parsed.SplitShadowSaturation != 0 {
		t.Fatal("canonical values also populated the independent legacy SplitToning lane")
	}
	if parsed.SplitBalance != recipe.SplitBalance || !bytes.Equal(data, before) {
		t.Fatal("canonical import changed independent balance or input bytes")
	}
	legacy, err := Parse(data)
	if err != nil {
		t.Fatal(err)
	}
	if legacy.XMPCanonicalColorGrading || legacy.SplitHighlightSaturation != 4 || legacy.SplitShadowSaturation != 12 ||
		legacy.ColorGrading == nil || legacy.ColorGrading.Highlights.Chroma != 0 || legacy.ColorGrading.Shadows.Chroma != 0 {
		t.Fatalf("default parser silently inferred canonical ownership: %+v", legacy)
	}
}

func TestCanonicalColorGradingExportValidation(t *testing.T) {
	tests := []struct {
		name, field string
		change      func(*models.UniversalRecipe)
	}{
		{"missing grading", "ColorGrading", func(r *models.UniversalRecipe) { r.ColorGrading = nil }},
		{"negative highlight", "SplitToningHighlightSaturation", func(r *models.UniversalRecipe) { r.ColorGrading.Highlights.Chroma = -1 }},
		{"negative shadow", "SplitToningShadowSaturation", func(r *models.UniversalRecipe) { r.ColorGrading.Shadows.Chroma = -1 }},
		{"negative midtone", "ColorGradeMidtoneSat", func(r *models.UniversalRecipe) { r.ColorGrading.Midtone.Chroma = -1 }},
		{"saturation too large", "SplitToningShadowSaturation", func(r *models.UniversalRecipe) { r.ColorGrading.Shadows.Chroma = 101 }},
		{"hue too large", "SplitToningHighlightHue", func(r *models.UniversalRecipe) { r.ColorGrading.Highlights.Hue = 361 }},
		{"luminance too small", "ColorGradeMidtoneLum", func(r *models.UniversalRecipe) { r.ColorGrading.Midtone.Brightness = -101 }},
		{"blending too large", "ColorGradeBlending", func(r *models.UniversalRecipe) { r.ColorGrading.Blending = 101 }},
		{"conflicting split", "SplitToningHighlightHue", func(r *models.UniversalRecipe) { r.SplitHighlightHue = 201 }},
		{"partial split zero conflicts", "SplitToningHighlightHue", func(r *models.UniversalRecipe) { r.SplitHighlightSaturation = 4 }},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			recipe := canonicalGradingFixture()
			tt.change(recipe)
			before := *recipe
			if recipe.ColorGrading != nil {
				cg := *recipe.ColorGrading
				before.ColorGrading = &cg
			}
			data, err := GenerateWithOptions(recipe, GenerateOptions{CanonicalColorGrading: true})
			canonicalGradingErrorField(t, err, tt.field)
			if data != nil || !reflect.DeepEqual(recipe, &before) {
				t.Fatal("failed export returned data or mutated input")
			}
		})
	}
	for _, zone := range []string{"highlights", "midtone", "shadows"} {
		t.Run("legacy signed "+zone, func(t *testing.T) {
			recipe := canonicalGradingFixture()
			switch zone {
			case "highlights":
				recipe.ColorGrading.Highlights.Chroma = -10
			case "midtone":
				recipe.ColorGrading.Midtone.Chroma = -10
			case "shadows":
				recipe.ColorGrading.Shadows.Chroma = -10
			}
			if _, err := Generate(recipe); err != nil {
				t.Fatalf("opt-in validation leaked into default export: %v", err)
			}
		})
	}
	t.Run("equal independent values", func(t *testing.T) {
		recipe := canonicalGradingFixture()
		recipe.SplitHighlightHue, recipe.SplitHighlightSaturation = 200, 4
		recipe.SplitShadowHue, recipe.SplitShadowSaturation = 195, 12
		if _, err := GenerateWithOptions(recipe, GenerateOptions{CanonicalColorGrading: true}); err != nil {
			t.Fatal(err)
		}
	})
}

const canonicalGradingFourAttributes = "crs:SplitToningHighlightHue=\"200\" crs:SplitToningHighlightSaturation=\"4\" crs:SplitToningShadowHue=\"195\" crs:SplitToningShadowSaturation=\"12\""

func canonicalGradingDocument(attrs string) []byte {
	return []byte("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description xmlns:crs=\"http://ns.adobe.com/camera-raw-settings/1.0/\" " + attrs + "/></rdf:RDF></x:xmpmeta>")
}

func TestCanonicalColorGradingImportValidation(t *testing.T) {
	tests := []struct {
		name, attrs, field string
	}{
		{"missing all", "", "SplitToningHighlightHue"},
		{"partial canonical", strings.Replace(canonicalGradingFourAttributes, "crs:SplitToningShadowHue=\"195\" ", "", 1), "SplitToningShadowHue"},
		{"present zero alias conflicts", canonicalGradingFourAttributes + " crs:ColorGradeHighlightSat=\"0\"", "SplitToningHighlightSaturation"},
		{"nonzero alias conflicts", canonicalGradingFourAttributes + " crs:ColorGradeShadowHue=\"196\"", "SplitToningShadowHue"},
		{"canonical zero alias nonzero", strings.Replace(canonicalGradingFourAttributes, "Saturation=\"4\"", "Saturation=\"0\"", 1) + " crs:ColorGradeHighlightSat=\"4\"", "SplitToningHighlightSaturation"},
		{"negative saturation", strings.Replace(canonicalGradingFourAttributes, "Saturation=\"4\"", "Saturation=\"-1\"", 1), "SplitHighlightSaturation"},
		{"hue too large", strings.Replace(canonicalGradingFourAttributes, "Hue=\"195\"", "Hue=\"361\"", 1), "SplitShadowHue"},
		{"noninteger saturation", strings.Replace(canonicalGradingFourAttributes, "Saturation=\"4\"", "Saturation=\"4.5\"", 1), "SplitToningHighlightSaturation"},
		{"invalid alias", canonicalGradingFourAttributes + " crs:ColorGradeShadowSat=\"bad\"", "ColorGradeShadowSat"},
		{"negative midtone", canonicalGradingFourAttributes + " crs:ColorGradeMidtoneSat=\"-1\"", "ColorGradeMidtoneSat"},
		{"invalid luminance", canonicalGradingFourAttributes + " crs:ColorGradeHighlightLum=\"101\"", "ColorGradeHighlightLum"},
		{"invalid blending", canonicalGradingFourAttributes + " crs:ColorGradeBlending=\"101\"", "ColorGradeBlending"},
		{"duplicate canonical", canonicalGradingFourAttributes + " crs:SplitToningHighlightHue=\"0\"", "SplitToningHighlightHue"},
		{"duplicate alias", canonicalGradingFourAttributes + " crs:ColorGradeShadowSat=\"12\" crs:ColorGradeShadowSat=\"0\"", "ColorGradeShadowSat"},
		{"empty alias", canonicalGradingFourAttributes + " crs:ColorGradeHighlightHue=\"\"", "ColorGradeHighlightHue"},
		{"wrong namespace alias", canonicalGradingFourAttributes + " xmlns:other=\"urn:other\" other:ColorGradeHighlightHue=\"200\"", "ColorGradeHighlightHue"},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			recipe, err := ParseWithOptions(canonicalGradingDocument(tt.attrs), ParseOptions{CanonicalColorGrading: true})
			canonicalGradingErrorField(t, err, tt.field)
			if recipe != nil {
				t.Fatal("failed import returned a partial recipe")
			}
		})
	}
	t.Run("canonical only", func(t *testing.T) {
		data := canonicalGradingDocument(canonicalGradingFourAttributes)
		recipe, err := ParseWithOptions(data, ParseOptions{CanonicalColorGrading: true})
		if err != nil || recipe == nil || recipe.ColorGrading == nil {
			t.Fatalf("canonical-only import: %v", err)
		}
		if recipe.ColorGrading.Highlights.Chroma != 4 || recipe.ColorGrading.Shadows.Chroma != 12 || !recipe.XMPCanonicalColorGrading {
			t.Fatal("canonical-only fields did not become grading")
		}
		legacy, err := Parse(data)
		if err != nil || legacy.ColorGrading != nil || legacy.SplitHighlightSaturation != 4 || legacy.XMPCanonicalColorGrading {
			t.Fatalf("legacy split-only interpretation changed: %+v, %v", legacy, err)
		}
	})
	t.Run("equal aliases including lexical zero padding", func(t *testing.T) {
		data := canonicalGradingDocument(canonicalGradingFourAttributes + " crs:ColorGradeHighlightHue=\"200\" crs:ColorGradeHighlightSat=\"004\" crs:ColorGradeShadowHue=\"195\" crs:ColorGradeShadowSat=\"12\"")
		if _, err := ParseWithOptions(data, ParseOptions{CanonicalColorGrading: true}); err != nil {
			t.Fatal(err)
		}
	})
	t.Run("legacy mixed explicit zero aliases", func(t *testing.T) {
		data := canonicalGradingDocument(canonicalGradingFourAttributes + " crs:ColorGradeHighlightHue=\"0\" crs:ColorGradeHighlightSat=\"0\" crs:ColorGradeShadowHue=\"0\" crs:ColorGradeShadowSat=\"0\"")
		recipe, err := Parse(data)
		if err != nil || recipe.ColorGrading == nil || *recipe.ColorGrading != (models.ColorGrading{}) || recipe.SplitHighlightSaturation != 4 || recipe.SplitShadowSaturation != 12 {
			t.Fatalf("legacy explicit zero aliases lost presence or ownership: %+v, %v", recipe, err)
		}
	})
	t.Run("legacy mixed zero canonical", func(t *testing.T) {
		data, err := Generate(canonicalGradingFixture())
		if err != nil {
			t.Fatal(err)
		}
		recipe, err := Parse(data)
		if err != nil || recipe.ColorGrading == nil || recipe.ColorGrading.Highlights.Chroma != 4 || recipe.ColorGrading.Shadows.Chroma != 12 || recipe.SplitHighlightSaturation != 0 || recipe.XMPCanonicalColorGrading {
			t.Fatalf("legacy aliases overwritten by zero canonical fields: %+v, %v", recipe, err)
		}
	})
}

func TestCanonicalColorGradingExplicitZeros(t *testing.T) {
	recipe := &models.UniversalRecipe{ColorGrading: &models.ColorGrading{}}
	data, err := GenerateWithOptions(recipe, GenerateOptions{CanonicalColorGrading: true})
	if err != nil {
		t.Fatal(err)
	}
	attrs := canonicalGradingAttrs(t, data)
	for _, field := range []string{"SplitToningHighlightHue", "SplitToningHighlightSaturation", "SplitToningShadowHue", "SplitToningShadowSaturation", "ColorGradeBlending"} {
		if attrs[field] != "0" {
			t.Errorf("%s lost explicit zero", field)
		}
	}
	parsed, err := ParseWithOptions(data, ParseOptions{CanonicalColorGrading: true})
	if err != nil || parsed.ColorGrading == nil || *parsed.ColorGrading != (models.ColorGrading{}) || !parsed.XMPCanonicalColorGrading {
		t.Fatalf("all-zero grading lost explicit ownership: %+v, %v", parsed, err)
	}
	withAliases := canonicalGradingDocument("crs:SplitToningHighlightHue=\"0\" crs:SplitToningHighlightSaturation=\"0\" crs:SplitToningShadowHue=\"0\" crs:SplitToningShadowSaturation=\"0\" crs:ColorGradeHighlightHue=\"0\" crs:ColorGradeHighlightSat=\"0\" crs:ColorGradeShadowHue=\"0\" crs:ColorGradeShadowSat=\"0\"")
	if _, err := ParseWithOptions(withAliases, ParseOptions{CanonicalColorGrading: true}); err != nil {
		t.Fatal(err)
	}
}

func TestCanonicalColorGradingRequiresOneRDFOwner(t *testing.T) {
	base := string(canonicalGradingDocument(canonicalGradingFourAttributes))
	first := string(canonicalGradingDocument("crs:SplitToningHighlightHue=\"200\" crs:SplitToningHighlightSaturation=\"4\""))
	splitOwners := strings.Replace(first, "/></rdf:RDF>",
		" rdf:about=\"A\"/><rdf:Description xmlns:crs=\""+nsCameraRaw+"\" rdf:about=\"B\" crs:SplitToningShadowHue=\"195\" crs:SplitToningShadowSaturation=\"12\"/></rdf:RDF>", 1)
	for name, data := range map[string]string{
		"fields spread across resources": splitOwners,
		"foreign description":            strings.Replace(base, "<rdf:Description", "<other:Description xmlns:other=\"urn:other\"", 1),
		"foreign description with duplicate": strings.Replace(
			strings.Replace(base, "<rdf:Description", "<other:Description xmlns:other=\"urn:other\"", 1),
			"/></rdf:RDF>", " crs:SplitToningHighlightHue=\"0\"/></rdf:RDF>", 1),
		"foreign RDF container": strings.NewReplacer(
			"<rdf:RDF ", "<other:RDF xmlns:other=\"urn:other\" ", "</rdf:RDF>", "</other:RDF>").Replace(base),
		"foreign metadata container": strings.Replace(base, "xmlns:x=\""+nsAdobeMeta+"\"", "xmlns:x=\"urn:other\" xmlns:original=\""+nsAdobeMeta+"\"", 1),
		"additional resource":        strings.Replace(base, "</rdf:RDF>", "<rdf:Description rdf:about=\"other\"/></rdf:RDF>", 1),
		"wrapped owner": strings.NewReplacer(
			"<rdf:Description", "<wrapper><rdf:Description", "/></rdf:RDF>", "/></wrapper></rdf:RDF>").Replace(base),
	} {
		t.Run(name, func(t *testing.T) {
			recipe, err := ParseWithOptions([]byte(data), ParseOptions{CanonicalColorGrading: true})
			canonicalGradingErrorField(t, err, "rdf:Description")
			if recipe != nil {
				t.Fatal("ambiguous RDF ownership returned a recipe")
			}
		})
	}
	t.Run("namespace URI permits alternate prefixes", func(t *testing.T) {
		data := strings.NewReplacer(
			"x:xmpmeta", "m:xmpmeta", "xmlns:x=", "xmlns:m=",
			"rdf:", "r:", "xmlns:rdf=", "xmlns:r=",
			"crs:", "c:", "xmlns:crs=", "xmlns:c=",
		).Replace(base)
		recipe, err := ParseWithOptions([]byte(data), ParseOptions{CanonicalColorGrading: true})
		if err != nil || recipe.ColorGrading == nil || recipe.ColorGrading.Highlights.Chroma != 4 || recipe.ColorGrading.Shadows.Chroma != 12 {
			t.Fatalf("valid namespace aliases rejected: %+v, %v", recipe, err)
		}
	})
}
