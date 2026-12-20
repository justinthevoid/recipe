package models

import (
	"bytes"
	"encoding/json"
	"encoding/xml"
	"testing"
)

func TestXMPCanonicalColorGradingProvenanceJSONRoundTrip(t *testing.T) {
	cases := []ColorGrading{
		{},
		{
			Highlights: ColorGradingZone{Hue: 200, Chroma: 0, Brightness: -20},
			Midtone:    ColorGradingZone{Hue: 50, Chroma: 0, Brightness: 75},
			Shadows:    ColorGradingZone{Hue: 195, Chroma: 0, Brightness: -15},
		},
		{
			Highlights: ColorGradingZone{Hue: 200, Chroma: 4, Brightness: -20},
			Midtone:    ColorGradingZone{Hue: 50, Chroma: 10, Brightness: 75},
			Shadows:    ColorGradingZone{Hue: 195, Chroma: 12, Brightness: -15},
		},
	}
	for _, grading := range cases {
		recipe := UniversalRecipe{
			SourceFormat: "xmp", ColorGrading: &grading, XMPCanonicalColorGrading: true,
		}
		data, err := json.Marshal(recipe)
		if err != nil {
			t.Fatal(err)
		}
		if !bytes.Contains(data, []byte("\"xmpCanonicalColorGrading\":true")) {
			t.Fatal("explicit canonical grading provenance missing from JSON")
		}
		var decoded UniversalRecipe
		if err := json.Unmarshal(data, &decoded); err != nil {
			t.Fatal(err)
		}
		if !decoded.XMPCanonicalColorGrading || decoded.ColorGrading == nil ||
			*decoded.ColorGrading != grading {
			t.Fatalf("JSON lost explicit grading state: %+v", decoded)
		}
	}
}

func TestXMPCanonicalColorGradingProvenanceOmittedForDefaultAndXML(t *testing.T) {
	data, err := json.Marshal(UniversalRecipe{})
	if err != nil {
		t.Fatal(err)
	}
	if bytes.Contains(data, []byte("xmpCanonicalColorGrading")) {
		t.Fatal("default JSON must not gain a canonical grading marker")
	}
	var decoded UniversalRecipe
	if err := json.Unmarshal([]byte("{}"), &decoded); err != nil {
		t.Fatal(err)
	}
	if decoded.XMPCanonicalColorGrading {
		t.Fatal("unmarked JSON must retain the legacy policy")
	}
	data, err = xml.Marshal(UniversalRecipe{XMPCanonicalColorGrading: true})
	if err != nil {
		t.Fatal(err)
	}
	if bytes.Contains(bytes.ToLower(data), []byte("canonicalcolorgrading")) {
		t.Fatal("internal provenance must not be serialized as XML")
	}
}
