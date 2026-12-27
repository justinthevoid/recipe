package main

import (
	"bytes"
	"fmt"
	"os"
	"strings"
	"sync"

	"github.com/justinthevoid/recipe/internal/converter"
	"github.com/justinthevoid/recipe/internal/formats/xmp"
	"github.com/justinthevoid/recipe/internal/reverse"
	"github.com/justinthevoid/recipe/models"
)

const (
	engineDefault = "default"
	// engineClassic translates each setting on its own.
	engineClassic = "classic"
	classicNotice = "Color matching doesn't support this preset, so it was converted setting by setting. "
	nikonNotice   = "This preset is for Nikon's Flexible Color profile, so it was converted setting by setting."
	engineHelp    = "Conversion engine: default (color matching with camera settings for XMP→NP3, setting by setting for NP3→XMP), classic (setting by setting both ways), v5 (color matching only, or a Flexible Color NP3→XMP Look with lens corrections and noise reduction) or v3 (XMP→NP3 with --model)"
)

// The batch workers share one parsed copy of the embedded parameters.
var builtinModel = sync.OnceValues(func() (reverse.Predictor, error) {
	return reverse.Load(bytes.NewReader(models.ReverseV5))
})

// convertPreset picks the engine for one file. The default matches colors
// when it can. Presets it cannot fit, and conversions with other options,
// use the classic engine.
func convertPreset(input []byte, from, to string, opts converter.ConvertOptions, modelPath string) ([]byte, *reverse.Card, string, error) {
	model, err := loadReverseModel(opts.Engine, modelPath, to)
	if err != nil {
		return nil, nil, "", err
	}
	automatic := opts == (converter.ConvertOptions{Engine: engineDefault}) && from == converter.FormatXMP && to == converter.FormatNP3
	if opts.Engine == engineClassic {
		opts.Engine = engineDefault
	}
	if !automatic {
		return wrapConversion(converter.ConvertWithCard(input, from, to, opts, model))
	}
	// Recipe writes this profile when it turns an NP3 into an XMP. The sliders
	// are then the camera's own, and matching would take them for changes to
	// Adobe's colors.
	if r, parseErr := xmp.Parse(input); parseErr == nil && r.CameraProfileName == "Camera Flexible Color" {
		out, card, note, err := converter.ConvertWithCard(input, from, to, opts, nil)
		if err == nil {
			note = strings.TrimSuffix(nikonNotice+"\n"+note, "\n")
		}
		return wrapConversion(out, card, note, err)
	}
	if model, err = builtinModel(); err != nil {
		return nil, nil, "", err
	}
	out, card, note, matchErr := converter.ConvertWithCard(input, from, to, converter.ConvertOptions{Engine: converter.EngineV5}, model)
	if matchErr == nil {
		return out, card, note, nil
	}
	out, card, note, err = converter.ConvertWithCard(input, from, to, opts, nil)
	if err == nil {
		note = strings.TrimSuffix(classicNotice+"("+matchErr.Error()+")\n"+note, "\n")
	}
	return wrapConversion(out, card, note, err)
}

func wrapConversion(out []byte, card *reverse.Card, note string, err error) ([]byte, *reverse.Card, string, error) {
	if err != nil {
		err = fmt.Errorf("conversion failed: %w", err)
	}
	return out, card, note, err
}

func loadReverseModel(engine, path, to string) (reverse.Predictor, error) {
	card := engine == converter.EngineV3 || engine == converter.EngineV5 && (path != "" || to == converter.FormatNP3)
	switch {
	case !card && path != "":
		return nil, fmt.Errorf("--model requires --engine v3 or v5")
	case !card:
		return nil, nil
	case path == "" && engine == converter.EngineV5:
		return builtinModel()
	case path == "":
		return nil, fmt.Errorf("--engine v3 requires --model FILE")
	}
	file, err := os.Open(path)
	if err != nil {
		return nil, err
	}
	defer file.Close()
	return reverse.Load(file)
}
