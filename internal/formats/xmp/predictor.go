package xmp

import (
	"encoding/xml"
	"fmt"
	"strings"

	"github.com/justinthevoid/recipe/internal/models"
)

// PredictorInput preserves fields the normal transfer discards or defaults.
// Only the single outer RDF resource owns global adjustments, never a mask.
type PredictorInput struct {
	*models.UniversalRecipe
	Kelvin, AbsoluteTint   int
	LensVignette, Blending int
	Global                 models.ColorGradingZone
	emulator               map[string]string
}

func ParsePredictor(data []byte) (*PredictorInput, error) {
	s, err := parseSettings(data, ParseOptions{})
	if err != nil {
		return nil, err
	}
	// Count only direct RDF children. A mask may have its own nested description.
	var packet struct {
		XMLName xml.Name `xml:"adobe:ns:meta/ xmpmeta"`
		RDF     []struct {
			Resources []struct{} `xml:"http://www.w3.org/1999/02/22-rdf-syntax-ns# Description"`
		} `xml:"http://www.w3.org/1999/02/22-rdf-syntax-ns# RDF"`
	}
	if err := xml.Unmarshal(data, &packet); err != nil {
		return nil, err
	}
	if len(packet.RDF) != 1 || len(packet.RDF[0].Resources) != 1 {
		return nil, fmt.Errorf("reverse model requires one global RDF Description")
	}
	d := &s.Description
	recipe, err := recipeFromDescription(s, ParseOptions{}, true)
	if err != nil {
		return nil, err
	}
	in := &PredictorInput{UniversalRecipe: recipe, emulator: s.emulator}
	if err := parseBoundedFields(
		boundedField{"Temperature", d.Temperature, &in.Kelvin, 0, 50000},
		boundedField{"Tint", d.Tint, &in.AbsoluteTint, -150, 150},
		boundedField{"VignetteAmount", s.lensVignette, &in.LensVignette, -100, 100},
		boundedField{"ColorGradeBlending", d.ColorGradeBlending, &in.Blending, 0, 100},
	); err != nil {
		return nil, err
	}
	if err := globalGrading(d, &in.Global); err != nil {
		return nil, err
	}
	return in, nil
}

// Track only global scalar settings used by the v5 networks. In particular,
// the three split defaults apply only to omitted fields, not explicit zero.
func emulatorField(key string) bool {
	switch key {
	case "ProcessVersion", "LensProfileEnable", "ShadowTint", "ParametricShadowSplit", "ParametricMidtoneSplit", "ParametricHighlightSplit", "ConvertToGrayscale",
		"GrayMixerRed", "GrayMixerOrange", "GrayMixerYellow", "GrayMixerGreen", "GrayMixerAqua", "GrayMixerBlue", "GrayMixerPurple", "GrayMixerMagenta":
		return true
	}
	return false
}

// monochrome reads the black-and-white switch. A file without one is black
// and white when it has a monochrome profile or a black-and-white mix, which
// Lightroom writes only for black and white.
func (s *settings) monochrome() bool {
	switch strings.ToLower(strings.TrimSpace(s.emulator["ConvertToGrayscale"])) {
	case "true", "1":
		return true
	case "false", "0":
		return false
	}
	if strings.Contains(strings.ToLower(s.CameraProfile), "monochrome") {
		return true
	}
	for _, color := range mixerColors {
		if v, err := parseFloat64(s.emulator["GrayMixer"+color], ""); err == nil && v != 0 {
			return true
		}
	}
	return false
}

var mixerColors = [8]string{"Red", "Orange", "Yellow", "Green", "Aqua", "Blue", "Purple", "Magenta"}

// EmulatorSettings returns splits, shadow tint, monochrome, process flags,
// lens correction and the black-and-white mix.
func (r *PredictorInput) EmulatorSettings() ([16]float64, error) {
	out := [16]float64{.25, .5, .75, 0, 0, 0, 1, 0}
	for i, k := range []string{"ParametricShadowSplit", "ParametricMidtoneSplit", "ParametricHighlightSplit", "ShadowTint", "LensProfileEnable", "ProcessVersion", "GrayMixerRed", "GrayMixerOrange", "GrayMixerYellow", "GrayMixerGreen", "GrayMixerAqua", "GrayMixerBlue", "GrayMixerPurple", "GrayMixerMagenta"} {
		raw := r.emulator[k]
		if raw == "" {
			continue
		}
		v, err := parseFloat64(raw, k)
		if err != nil {
			return out, err
		}
		if !(v >= -100 && v <= 100) {
			return out, fmt.Errorf("invalid %s", k)
		}
		switch {
		case i < 4:
			out[i] = v / 100
		case i == 4:
			out[7] = v
		case i == 5:
			out[6] = 0
			if v < 8 {
				out[5] = 1
			}
			if v >= 14 {
				out[6] = 1
			}
		default:
			out[2+i] = v / 100
		}
	}
	if raw, ok := r.emulator["ConvertToGrayscale"]; ok {
		switch strings.ToLower(strings.TrimSpace(raw)) {
		case "true", "1", "false", "0":
		default:
			return out, fmt.Errorf("invalid ConvertToGrayscale")
		}
	}
	if r.Monochrome {
		out[4] = 1
	}
	return out, nil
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
