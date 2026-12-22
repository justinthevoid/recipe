package xmp

import (
	"encoding/xml"
	"fmt"
	"math"

	"github.com/justinthevoid/recipe/internal/models"
)

// PredictorInput preserves fields the normal transfer discards or defaults.
// Only the single outer RDF resource owns global adjustments, never a mask.
type PredictorInput struct {
	*models.UniversalRecipe
	Kelvin, AbsoluteTint   int
	LensVignette, Blending int
	Global                 models.ColorGradingZone
}

func ParsePredictor(data []byte) (*PredictorInput, error) {
	var packet struct {
		XMLName xml.Name `xml:"adobe:ns:meta/ xmpmeta"`
		RDF     []struct {
			Resources []struct {
				Description
				Lens string `xml:"http://ns.adobe.com/camera-raw-settings/1.0/ VignetteAmount,attr"`
			} `xml:"http://www.w3.org/1999/02/22-rdf-syntax-ns# Description"`
		} `xml:"http://www.w3.org/1999/02/22-rdf-syntax-ns# RDF"`
	}
	if err := validateXMLStructure(data); err != nil {
		return nil, err
	}
	if err := xml.Unmarshal(data, &packet); err != nil {
		return nil, err
	}
	if len(packet.RDF) != 1 || len(packet.RDF[0].Resources) != 1 {
		return nil, fmt.Errorf("reverse model requires one global RDF Description")
	}
	resource := packet.RDF[0].Resources[0]
	d := &resource.Description
	recipe, err := recipeFromDescription(d, ParseOptions{})
	if err != nil {
		return nil, err
	}
	if math.IsNaN(recipe.Exposure) {
		return nil, fmt.Errorf("nonfinite exposure")
	}
	in := &PredictorInput{UniversalRecipe: recipe}
	for _, f := range []struct {
		name, raw string
		dst       *int
		lo, hi    int
	}{
		{"Temperature", d.Temperature, &in.Kelvin, 0, 50000},
		{"Tint", d.Tint, &in.AbsoluteTint, -150, 150},
		{"VignetteAmount", resource.Lens, &in.LensVignette, -100, 100},
		{"ColorGradeBlending", d.ColorGradeBlending, &in.Blending, 0, 100},
		{"ColorGradeGlobalHue", d.ColorGradeGlobalHue, &in.Global.Hue, 0, 360},
		{"ColorGradeGlobalSat", d.ColorGradeGlobalSat, &in.Global.Chroma, 0, 100},
		{"ColorGradeGlobalLum", d.ColorGradeGlobalLum, &in.Global.Brightness, -100, 100},
	} {
		v, err := parseInt(f.raw, f.name)
		if err != nil {
			return nil, err
		}
		if v < f.lo || v > f.hi {
			return nil, fmt.Errorf("invalid %s", f.name)
		}
		*f.dst = v
	}
	return in, nil
}
