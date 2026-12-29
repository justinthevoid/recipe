package main

import (
	"bytes"
	"errors"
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
	lookNotice    = "Recipe can't match the whole look for this Picture Control, so it was converted setting by setting. "
	tableError    = "this preset was made from an NP3, and its colors are in a table that can't be converted back. Use the original NP3"
	engineHelp    = "Conversion engine: default (matches the whole look, and converts setting by setting when it can't), classic (setting by setting), v5 (matches the whole look or stops) or v3 (XMP→NP3 with --model). NP3→XMP looks turn on lens corrections and noise reduction"
)

// The batch workers share one parsed copy of the embedded parameters.
var builtinModel = sync.OnceValues(func() (reverse.Predictor, error) {
	return reverse.Load(bytes.NewReader(models.ReverseV5))
})

// convertPreset picks the engine for one file. The default matches colors
// when it can. Presets it cannot fit, and conversions with other options,
// use the classic engine. No engine can read the table in a preset that v5
// made from an NP3.
func convertPreset(input []byte, from, to string, opts converter.ConvertOptions, modelPath string) ([]byte, *reverse.Card, string, error) {
	if from == converter.FormatXMP && to == converter.FormatNP3 && xmp.HasNikonTable(input) {
		return wrapConversion(nil, nil, "", errors.New(tableError))
	}
	model, err := loadReverseModel(opts.Engine, modelPath, to)
	if err != nil {
		return nil, nil, "", err
	}
	automatic := opts == (converter.ConvertOptions{Engine: engineDefault})
	if opts.Engine == engineClassic {
		opts.Engine = engineDefault
	}
	if !automatic {
		return wrapConversion(converter.ConvertWithCard(input, from, to, opts, model))
	}
	if from == converter.FormatNP3 && to == converter.FormatXMP {
		out, card, note, lookErr := converter.ConvertWithCard(input, from, to, converter.ConvertOptions{Engine: converter.EngineV5}, nil)
		if lookErr == nil {
			return out, card, note, nil
		}
		out, card, note, err = converter.ConvertWithCard(input, from, to, opts, nil)
		if err == nil {
			note = strings.TrimSuffix(lookNotice+"("+lookErr.Error()+")\n"+note, "\n")
		}
		return wrapConversion(out, card, note, err)
	}
	if from != converter.FormatXMP || to != converter.FormatNP3 {
		return wrapConversion(converter.ConvertWithCard(input, from, to, opts, nil))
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
