package xmp

import (
	"bytes"
	"encoding/json"
	"encoding/xml"
	"errors"
	"io"
	"math"
	"regexp"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

func enhancedProperties(t *testing.T, data []byte) map[string]string {
	t.Helper()
	decoder := xml.NewDecoder(bytes.NewReader(data))
	out := map[string]string{}
	for {
		token, err := decoder.Token()
		if err == io.EOF {
			break
		}
		if err != nil {
			t.Fatal(err)
		}
		if start, ok := token.(xml.StartElement); ok {
			for _, attr := range start.Attr {
				if attr.Name.Space == nsCameraRaw {
					if _, exists := out[attr.Name.Local]; exists {
						t.Fatal("duplicate attribute", attr.Name.Local)
					}
					out[attr.Name.Local] = attr.Value
				}
			}
		}
		if text, ok := token.(xml.CharData); ok && strings.Contains(string(text), "crs:Table_") {
			t.Fatal("payload is element text")
		}
	}
	return out
}

func enhancedSample() *models.UniversalRecipe {
	return &models.UniversalRecipe{Name: "Owned <look> & \"quoted\"", CameraProfileName: "Camera Neutral", Exposure: .3, Contrast: 12, Saturation: 9, Sharpness: 17, GrainAmount: 10, Red: models.ColorAdjustment{Hue: 9, Saturation: 12, Luminance: 3}}
}

func TestEnhancedXMLPayloadBaseAndInputPreservation(t *testing.T) {
	r := enhancedSample()
	before, _ := json.Marshal(r)
	for _, profile := range []bool{false, true} {
		var data []byte
		var err error
		if profile {
			data, err = GenerateProfileWithLUT(r, "Camera Standard", 0)
		} else {
			data, err = GenerateWithLUT(r)
		}
		if err != nil {
			t.Fatal(err)
		}
		props := enhancedProperties(t, data)
		id := props["RGBTable"]
		if !regexp.MustCompile(`^[0-9A-F]{32}$`).MatchString(id) {
			t.Fatal("table identity", id)
		}
		payload := props["Table_"+id]
		if len(payload)%5 != 0 || !strings.Contains(string(data), " crs:Table_"+id+"=\""+payload+"\"") {
			t.Fatal("expected complete, literal Base85 words")
		}
		if !strings.Contains(payload, "'") {
			t.Fatal("test table must exercise literal apostrophes")
		}
		if !regexp.MustCompile(`^[0-9A-F]{32}$`).MatchString(props["UUID"]) {
			t.Fatal("profile UUID")
		}
		if props["SupportsHighDynamicRange"] != "False" {
			t.Fatal("SDR cube claims HDR")
		}
		if profile && (props["CameraProfile"] != "Camera Standard" || props["Name"] != r.Name || props["PresetType"] != "Look") {
			t.Fatal("explicit base/name not preserved")
		}
		if !profile && (props["Exposure2012"] != "0.00" || props["Contrast2012"] != "0" || props["HueAdjustmentRed"] != "0" || props["Sharpness"] != "17") {
			t.Fatal("baked adjustments repeated or spatial adjustment lost", props["Sharpness"])
		}
	}
	after, _ := json.Marshal(r)
	if !bytes.Equal(before, after) {
		t.Fatal("recipe mutated")
	}
	normal, err := Generate(r)
	if err != nil {
		t.Fatal(err)
	}
	props := enhancedProperties(t, normal)
	if props["RGBTable"] != "" || props["CameraProfile"] != "Camera Neutral" || props["Contrast2012"] != "12" {
		t.Fatal("normal path altered")
	}
}

func TestEnhancedPresetDeclaresSDR(t *testing.T) {
	data, err := GenerateWithLUT(enhancedSample())
	if err != nil {
		t.Fatal(err)
	}
	properties := enhancedProperties(t, data)
	if properties["SupportsNormalDynamicRange"] != "True" || properties["SupportsHighDynamicRange"] != "False" {
		t.Fatal("explicit SDR support missing")
	}
}

func TestEnhancedValidationAndExplicitTemperature(t *testing.T) {
	for _, r := range []*models.UniversalRecipe{nil, {Exposure: math.NaN()}, {Exposure: math.Inf(1)}, {Exposure: 6}} {
		for _, profile := range []bool{false, true} {
			var err error
			if profile {
				_, err = GenerateProfileWithLUT(r, "Camera Standard", 0)
			} else {
				_, err = GenerateWithLUT(r)
			}
			var conversion *ConversionError
			if !errors.As(err, &conversion) {
				t.Fatal("expected structured error", err)
			}
		}
	}
	r := enhancedSample()
	for _, offset := range []int{math.MaxInt, math.MinInt, 50000, -5500} {
		if _, err := GenerateProfileWithLUT(r, "Camera Standard", offset); err == nil {
			t.Fatal("invalid offset accepted")
		}
	}
	data, err := GenerateProfileWithLUT(r, "", 0)
	if err != nil {
		t.Fatal(err)
	}
	if props := enhancedProperties(t, data); props["CameraProfile"] != r.CameraProfileName || props["Temperature"] != "" {
		t.Fatal("implicit temperature or lost recipe base")
	}
	data, err = GenerateProfileWithLUT(r, "Camera Standard", 500)
	if err != nil {
		t.Fatal(err)
	}
	if enhancedProperties(t, data)["Temperature"] != "6000" {
		t.Fatal("explicit offset ignored")
	}
}

func TestEnhancedDynamicAttributeEscapingAndIdentity(t *testing.T) {
	id := strings.Repeat("A", 32)
	doc := buildXMPDocument(enhancedSample())
	doc.RDF.Description.LUTAttributes = tableAttributes(id)
	for _, bad := range []string{"<", "&", "\"", "\r", "\n", "\t"} {
		if packet, err := marshalTable(doc, id, bad); err == nil || packet != nil {
			t.Fatalf("unsafe XML attribute accepted: %q", bad)
		}
	}
	a := enhancedProfileUUID(strings.Repeat("a", 100), "base", "one", "")
	b := enhancedProfileUUID(strings.Repeat("a", 100), "base", "two", "")
	if a == b || len(a) != 32 {
		t.Fatal("UUID ignores payload identity")
	}
}
