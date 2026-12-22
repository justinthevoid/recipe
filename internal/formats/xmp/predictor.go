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
	recipe, err := recipeFromDescription(d, ParseOptions{}, true)
	if err != nil {
		return nil, err
	}
	if math.IsNaN(recipe.Exposure) {
		return nil, fmt.Errorf("nonfinite exposure")
	}
	in := &PredictorInput{UniversalRecipe: recipe}
	if err := parseBoundedFields(
		boundedField{"Temperature", d.Temperature, &in.Kelvin, 0, 50000},
		boundedField{"Tint", d.Tint, &in.AbsoluteTint, -150, 150},
		boundedField{"VignetteAmount", resource.Lens, &in.LensVignette, -100, 100},
		boundedField{"ColorGradeBlending", d.ColorGradeBlending, &in.Blending, 0, 100},
	); err != nil {
		return nil, err
	}
	if err := globalGrading(d, &in.Global); err != nil {
		return nil, err
	}
	return in, nil
}

func globalGrading(d *Description, g *models.ColorGradingZone) error {
	return parseBoundedFields(
		boundedField{"ColorGradeGlobalHue", d.ColorGradeGlobalHue, &g.Hue, 0, 360},
		boundedField{"ColorGradeGlobalSat", d.ColorGradeGlobalSat, &g.Chroma, 0, 100},
		boundedField{"ColorGradeGlobalLum", d.ColorGradeGlobalLum, &g.Brightness, -100, 100},
	)
}

type boundedField struct {
	name, raw string
	dst       *int
	lo, hi    int
}

func parseBoundedFields(fields ...boundedField) error {
	for _, f := range fields {
		v, err := parseInt(f.raw, f.name)
		if err != nil {
			return err
		}
		if v < f.lo || v > f.hi {
			return fmt.Errorf("invalid %s", f.name)
		}
		*f.dst = v
	}
	return nil
}
