package main

import (
	"bytes"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"sync"

	"github.com/justinthevoid/recipe/internal/converter"
	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/formats/xmp"
	"github.com/justinthevoid/recipe/internal/lut"
	"github.com/justinthevoid/recipe/internal/models"
	"github.com/justinthevoid/recipe/internal/presetinspect"
	"github.com/justinthevoid/recipe/internal/reverse"
)

// Operations, with the numbers that crates/recipe-core/examples/fuzz_worker.rs uses.
const (
	np3ToXMP byte = iota
	np3Flatten
	np3Densify
	np3Raw
	np3V5
	np3ToNP3
	np3Inspect
	np3Model
	np3Chain
	np3Optics
	xmpToNP3
	xmpFlatten
	xmpToXMP
	xmpInspect
	xmpModel
	xmpChain
	xmpCanonical
	xmpCanonicalV5
	xmpCard
	jsonToNP3
	jsonToV5
	jsonToLUT
	detect
	np3NativePoints
	np3Edit
	firstMode byte = 30
)

var modes = []string{
	"auto", "basic-soft", "tone-hsl-soft", "tone-soft", "hsl-luma-soft", "hsl-luma-strong",
	"pointcurve-soft", "hsl-color-restore", "heavy-flexible-color", "color-stage-soft", "color-stage-balanced",
}

var root string

var reverseModel = sync.OnceValue(func() reverse.Predictor {
	data, err := os.ReadFile(filepath.Join(root, "models/reverse-v5.bin"))
	if err != nil {
		panic(err)
	}
	model, err := reverse.Load(bytes.NewReader(data))
	if err != nil {
		panic(err)
	}
	return model
})

func convert(data []byte, from, to string, options converter.ConvertOptions) ([]byte, error) {
	out, report, err := converter.ConvertWithOptionsReport(data, from, to, options)
	if err != nil {
		return nil, err
	}
	return append(append(out, 0), report...), nil
}

func chain(data []byte, from, to string) ([]byte, error) {
	var all []byte
	for range 3 {
		var err error
		if data, err = converter.Convert(data, from, to); err != nil {
			return nil, err
		}
		all = append(all, data...)
		from, to = to, from
	}
	return all, nil
}

func model(recipe *models.UniversalRecipe, err error) ([]byte, error) {
	if err != nil {
		return nil, err
	}
	return json.Marshal(recipe)
}

func fromJSON(data []byte, generate func(*models.UniversalRecipe) ([]byte, error)) ([]byte, error) {
	var recipe models.UniversalRecipe
	if err := json.Unmarshal(data, &recipe); err != nil {
		return nil, fmt.Errorf("JSON: %w", err)
	}
	return generate(&recipe)
}

func answer(operation byte, data []byte) ([]byte, error) {
	const n, x = converter.FormatNP3, converter.FormatXMP
	type options = converter.ConvertOptions
	yes, no := true, false
	switch operation {
	case np3ToXMP:
		return convert(data, n, x, options{})
	case np3Flatten:
		return convert(data, n, x, options{FlattenCurves: true})
	case np3Densify:
		return convert(data, n, x, options{DensifyCurves: true})
	case np3Raw:
		return convert(data, n, x, options{DisableXMPVisualCalibration: true})
	case np3V5:
		return convert(data, n, x, options{Engine: converter.EngineV5})
	case np3ToNP3:
		return convert(data, n, n, options{})
	case np3Inspect:
		return presetinspect.Inspect(data, n)
	case np3Model:
		return model(np3.Parse(data))
	case np3Chain:
		return chain(data, n, x)
	case np3Optics:
		return convert(data, n, x, options{XMPCanonicalGradingExport: true, XMPAutoLateralCA: &yes, XMPLensProfileEnable: &no})
	case np3NativePoints:
		return convert(data, n, x, options{PreserveNativeCurvePoints: true, DisableXMPVisualCalibration: true})
	case xmpToNP3:
		return convert(data, x, n, options{})
	case xmpFlatten:
		return convert(data, x, n, options{FlattenCurves: true})
	case xmpToXMP:
		return convert(data, x, x, options{})
	case xmpInspect:
		return presetinspect.Inspect(data, x)
	case xmpModel:
		return model(xmp.Parse(data))
	case xmpChain:
		return chain(data, x, n)
	case xmpCanonical:
		return convert(data, x, n, options{XMPCanonicalGradingImport: true})
	case xmpCanonicalV5:
		return converter.GenerateV5FromCanonicalXMP(data)
	case xmpCard:
		out, card, err := reverse.Convert(data, reverseModel())
		if err != nil {
			return nil, err
		}
		text, err := json.Marshal(card)
		return append(out, text...), err
	case jsonToNP3:
		return fromJSON(data, np3.Generate)
	case jsonToV5:
		return fromJSON(data, converter.GenerateV5)
	case jsonToLUT:
		return fromJSON(data, func(r *models.UniversalRecipe) ([]byte, error) { return lut.Generate3DLUTForPreview(r, 9) })
	case np3Edit: // the length of a JSON overlay, the overlay and the file
		n := binary.LittleEndian.Uint32(data)
		recipe, err := np3.Parse(data[4+n:])
		if err != nil {
			return nil, err
		}
		if err := json.Unmarshal(data[4:4+n], recipe); err != nil {
			return nil, fmt.Errorf("JSON: %w", err)
		}
		return np3.Generate(recipe)
	case detect:
		format, err := converter.DetectFormat(data)
		return []byte(format), err
	}
	return convert(data, n, x, options{XMPVisualCalibrationMode: modes[operation-firstMode]})
}
