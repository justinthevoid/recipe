//go:build js && wasm
// +build js,wasm

package main

import (
	"bytes"
	"encoding/json"
	"fmt"
	"syscall/js"

	"github.com/justinthevoid/recipe/internal/converter"
	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/formats/xmp"
	"github.com/justinthevoid/recipe/internal/lut"
	"github.com/justinthevoid/recipe/internal/models"
	"github.com/justinthevoid/recipe/internal/presetinspect"
	"github.com/justinthevoid/recipe/internal/reverse"
)

// newPromise creates a Promise and releases its executor, which would otherwise
// keep the call's arguments alive. JavaScript runs the executor before the
// constructor returns and never calls it again.
func newPromise(executor js.Func) js.Value {
	defer executor.Release()
	return js.Global().Get("Promise").New(executor)
}

// convert exposes the converter.Convert function to JavaScript.
//
// JavaScript signature:
//
//	convert(inputBytes: Uint8Array, fromFormat: string, toFormat: string,
//	        flattenCurves?: boolean, densifyCurves?: boolean, engine?: string,
//	        model?: Uint8Array) -> Promise<Uint8Array | {bytes, card, warnings}>
//
// Parameters:
//   - inputBytes: Uint8Array containing the source file data
//   - fromFormat: Source format ("np3", "xmp", or "" for auto-detect)
//   - toFormat: Target format ("np3" or "xmp")
//   - flattenCurves: optional; NP3→XMP curve → basic params
//   - densifyCurves: optional; NP3→XMP 16-point monotonic cubic densification
//   - engine: "v5" selects the forward Look or, with a model, the reverse card
//   - model: local reverse parameter bytes, required for "v3" and reverse "v5"
func convertWrapper(this js.Value, args []js.Value) interface{} {
	handler := js.FuncOf(func(this js.Value, promiseArgs []js.Value) interface{} {
		resolve := promiseArgs[0]
		reject := promiseArgs[1]

		go func() {
			if len(args) < 3 {
				reject.Invoke("convert requires 3 arguments: inputBytes, fromFormat, toFormat")
				return
			}

			inputJS := args[0]
			inputLen := inputJS.Get("length").Int()
			inputBytes := make([]byte, inputLen)
			js.CopyBytesToGo(inputBytes, inputJS)

			fromFormat := args[1].String()
			toFormat := args[2].String()

			opts := converter.ConvertOptions{}
			if len(args) >= 4 && args[3].Type() == js.TypeBoolean {
				opts.FlattenCurves = args[3].Bool()
			}
			if len(args) >= 5 && args[4].Type() == js.TypeBoolean {
				opts.DensifyCurves = args[4].Bool()
			}

			if len(args) >= 6 && args[5].Type() == js.TypeString {
				opts.Engine = args[5].String()
			}

			var model reverse.Predictor
			if len(args) >= 7 && !args[6].IsUndefined() {
				value := args[6]
				if (opts.Engine != converter.EngineV3 && opts.Engine != converter.EngineV5) || value.Type() != js.TypeObject ||
					!value.InstanceOf(js.Global().Get("Uint8Array")) || value.Get("byteLength").Float() > reverse.MaxModelBytes {
					reject.Invoke("model must be a bounded Uint8Array for engine v3 or v5")
					return
				}
				data := make([]byte, value.Get("byteLength").Int())
				js.CopyBytesToGo(data, value)
				loaded, err := reverse.Load(bytes.NewReader(data))
				if err != nil {
					reject.Invoke(err.Error())
					return
				}
				model = loaded
			}
			outputBytes, card, skipReason, err := converter.ConvertWithCard(inputBytes, fromFormat, toFormat, opts, model)
			if err != nil {
				reject.Invoke(err.Error())
				return
			}
			if skipReason != "" && card == nil {
				if console := js.Global().Get("console"); console.Truthy() {
					console.Call("warn", skipReason)
				}
			}

			outputJS := js.Global().Get("Uint8Array").New(len(outputBytes))
			js.CopyBytesToJS(outputJS, outputBytes)
			if card != nil {
				data, err := json.Marshal(card)
				if err != nil {
					reject.Invoke(err.Error())
					return
				}
				resolve.Invoke(map[string]any{
					"bytes": outputJS, "card": js.Global().Get("JSON").Call("parse", string(data)),
					"warnings": []any{skipReason},
				})
				return
			}
			resolve.Invoke(outputJS)
		}()

		return nil
	})

	return newPromise(handler)
}

// detectFormat exposes the converter.DetectFormat function to JavaScript.
//
// JavaScript signature:
//
//	detectFormat(inputBytes: Uint8Array) -> Promise<string>
func detectFormatWrapper(this js.Value, args []js.Value) interface{} {
	handler := js.FuncOf(func(this js.Value, promiseArgs []js.Value) interface{} {
		resolve := promiseArgs[0]
		reject := promiseArgs[1]

		go func() {
			if len(args) < 1 {
				reject.Invoke("detectFormat requires 1 argument: inputBytes")
				return
			}

			inputJS := args[0]
			inputLen := inputJS.Get("length").Int()
			inputBytes := make([]byte, inputLen)
			js.CopyBytesToGo(inputBytes, inputJS)

			format, err := converter.DetectFormat(inputBytes)
			if err != nil {
				reject.Invoke(err.Error())
				return
			}

			resolve.Invoke(format)
		}()

		return nil
	})

	return newPromise(handler)
}

// getVersion returns the Recipe version string.
func getVersionWrapper(this js.Value, args []js.Value) interface{} {
	return "1.0.0-wasm"
}

// extractParameters exposes parameter extraction to JavaScript.
//
// JavaScript signature:
//
//	extractParameters(inputBytes: Uint8Array, format: string) -> Promise<string>
func extractParametersWrapper(this js.Value, args []js.Value) interface{} {
	handler := js.FuncOf(func(this js.Value, promiseArgs []js.Value) interface{} {
		resolve := promiseArgs[0]
		reject := promiseArgs[1]

		go func() {
			if len(args) < 2 {
				reject.Invoke("extractParameters requires 2 arguments: inputBytes, format")
				return
			}

			inputJS := args[0]
			inputLen := inputJS.Get("length").Int()
			inputBytes := make([]byte, inputLen)
			js.CopyBytesToGo(inputBytes, inputJS)

			format := args[1].String()

			var params map[string]interface{}
			var err error

			switch format {
			case "np3":
				params, err = extractNP3Parameters(inputBytes)
			case "xmp":
				params, err = extractXMPParameters(inputBytes)
			default:
				reject.Invoke(fmt.Sprintf("unknown format: %s (expected np3 or xmp)", format))
				return
			}

			if err != nil {
				reject.Invoke(fmt.Sprintf("parameter extraction failed: %v", err))
				return
			}

			jsonBytes, err := json.Marshal(params)
			if err != nil {
				reject.Invoke(fmt.Sprintf("JSON encoding failed: %v", err))
				return
			}

			resolve.Invoke(string(jsonBytes))
		}()

		return nil
	})

	return newPromise(handler)
}

// extractNP3Parameters extracts parameters from NP3 file
func extractNP3Parameters(data []byte) (map[string]interface{}, error) {
	recipe, err := np3.Parse(data)
	if err != nil {
		return nil, fmt.Errorf("parse NP3: %w", err)
	}

	params := map[string]interface{}{
		"Exposure":    recipe.Exposure,
		"Contrast":    recipe.Contrast,
		"Highlights":  recipe.Highlights,
		"Shadows":     recipe.Shadows,
		"Whites":      recipe.Whites,
		"Blacks":      recipe.Blacks,
		"Vibrance":    recipe.Vibrance,
		"Saturation":  recipe.Saturation,
		"Clarity":     recipe.Clarity,
		"Sharpness":   recipe.Sharpness,
		"Temperature": recipe.Temperature,
		"Tint":        recipe.Tint,
	}

	if recipe.Name != "" {
		params["Name"] = recipe.Name
	}

	return params, nil
}

// extractXMPParameters extracts parameters from XMP file
func extractXMPParameters(data []byte) (map[string]interface{}, error) {
	recipe, err := xmp.Parse(data)
	if err != nil {
		return nil, fmt.Errorf("parse XMP: %w", err)
	}

	params := map[string]interface{}{
		"Exposure2012":   recipe.Exposure,
		"Contrast2012":   recipe.Contrast,
		"Highlights2012": recipe.Highlights,
		"Shadows2012":    recipe.Shadows,
		"Whites2012":     recipe.Whites,
		"Blacks2012":     recipe.Blacks,
		"Vibrance":       recipe.Vibrance,
		"Saturation":     recipe.Saturation,
		"Clarity2012":    recipe.Clarity,
		"Sharpness":      recipe.Sharpness,
		"Temperature":    recipe.Temperature,
		"Tint":           recipe.Tint,
		"Dehaze":         recipe.Dehaze,
		"Texture":        recipe.Texture,
	}

	return params, nil
}

// The Promise constructor invokes its executor synchronously. Release that
// callback after construction even when the conversion itself is still running.
func byteGenerator(signature string, generate func(js.Value) ([]byte, error)) js.Func {
	return js.FuncOf(func(_ js.Value, args []js.Value) interface{} {
		handler := js.FuncOf(func(_ js.Value, callbacks []js.Value) interface{} {
			resolve, reject := callbacks[0], callbacks[1]
			go func() {
				if len(args) < 1 {
					reject.Invoke(signature)
					return
				}
				output, err := generate(args[0])
				if err != nil {
					reject.Invoke(err.Error())
					return
				}
				result := js.Global().Get("Uint8Array").New(len(output))
				js.CopyBytesToJS(result, output)
				resolve.Invoke(result)
			}()
			return nil
		})
		defer handler.Release()
		return js.Global().Get("Promise").New(handler)
	})
}

func recipeGenerator(name string, generate func(*models.UniversalRecipe) ([]byte, error)) js.Func {
	return byteGenerator(name+" requires 1 argument: recipeJSON", func(input js.Value) ([]byte, error) {
		var recipe models.UniversalRecipe
		if err := json.Unmarshal([]byte(input.String()), &recipe); err != nil {
			return nil, fmt.Errorf("JSON decode failed: %w", err)
		}
		return generate(&recipe)
	})
}

// extractFullRecipe exposes full recipe extraction to JavaScript.
//
// JavaScript signature:
//
//	extractFullRecipe(inputBytes: Uint8Array, format: string) -> Promise<string>
func extractFullRecipeWrapper(this js.Value, args []js.Value) interface{} {
	handler := js.FuncOf(func(this js.Value, promiseArgs []js.Value) interface{} {
		resolve := promiseArgs[0]
		reject := promiseArgs[1]

		go func() {
			if len(args) < 2 {
				reject.Invoke("extractFullRecipe requires 2 arguments: inputBytes, format")
				return
			}

			inputJS := args[0]
			inputLen := inputJS.Get("length").Int()
			inputBytes := make([]byte, inputLen)
			js.CopyBytesToGo(inputBytes, inputJS)

			format := args[1].String()

			var recipe *models.UniversalRecipe
			var err error

			switch format {
			case "np3":
				recipe, err = np3.Parse(inputBytes)
			case "xmp":
				recipe, err = xmp.Parse(inputBytes)
			default:
				reject.Invoke(fmt.Sprintf("unknown format: %s", format))
				return
			}

			if err != nil {
				reject.Invoke(fmt.Sprintf("parse failed: %v", err))
				return
			}

			jsonBytes, err := json.Marshal(recipe)
			if err != nil {
				reject.Invoke(fmt.Sprintf("JSON encode failed: %v", err))
				return
			}

			resolve.Invoke(string(jsonBytes))
		}()

		return nil
	})

	return newPromise(handler)
}

// inspect reports what a preset sets, without converting it.
//
// JavaScript signature:
//
//	inspect(inputBytes: Uint8Array, format: string) -> Promise<string>
func inspectWrapper(this js.Value, args []js.Value) interface{} {
	handler := js.FuncOf(func(this js.Value, promiseArgs []js.Value) interface{} {
		resolve := promiseArgs[0]
		reject := promiseArgs[1]

		go func() {
			if len(args) < 2 {
				reject.Invoke("inspect requires 2 arguments: inputBytes, format")
				return
			}

			inputBytes := make([]byte, args[0].Get("length").Int())
			js.CopyBytesToGo(inputBytes, args[0])

			jsonBytes, err := presetinspect.Inspect(inputBytes, args[1].String())
			if err != nil {
				reject.Invoke(err.Error())
				return
			}

			resolve.Invoke(string(jsonBytes))
		}()

		return nil
	})

	return newPromise(handler)
}

// generateLUT exposes LUT generation for WebGL preview rendering to JavaScript.
func generateLUTWrapper(this js.Value, args []js.Value) interface{} {
	handler := js.FuncOf(func(this js.Value, promiseArgs []js.Value) interface{} {
		resolve := promiseArgs[0]
		reject := promiseArgs[1]

		go func() {
			if len(args) < 2 {
				reject.Invoke("generateLUT requires 2 arguments: recipeJSON, size")
				return
			}

			recipeJSON := args[0].String()
			size := args[1].Int()

			var recipe models.UniversalRecipe
			if err := json.Unmarshal([]byte(recipeJSON), &recipe); err != nil {
				reject.Invoke(fmt.Sprintf("JSON decode failed: %v", err))
				return
			}

			lutData, err := lut.Generate3DLUTForPreview(&recipe, size)
			if err != nil {
				reject.Invoke(fmt.Sprintf("LUT generation failed: %v", err))
				return
			}

			outputJS := js.Global().Get("Uint8Array").New(len(lutData))
			js.CopyBytesToJS(outputJS, lutData)

			resolve.Invoke(outputJS)
		}()

		return nil
	})

	return newPromise(handler)
}

func main() {
	c := make(chan struct{}, 0)

	js.Global().Set("convert", js.FuncOf(convertWrapper))
	js.Global().Set("detectFormat", js.FuncOf(detectFormatWrapper))
	js.Global().Set("extractParameters", js.FuncOf(extractParametersWrapper))
	js.Global().Set("extractFullRecipe", js.FuncOf(extractFullRecipeWrapper))
	js.Global().Set("inspect", js.FuncOf(inspectWrapper))
	js.Global().Set("generate", recipeGenerator("generate", func(r *models.UniversalRecipe) ([]byte, error) {
		bytes, err := np3.Generate(r)
		if err != nil {
			return nil, fmt.Errorf("NP3 generation failed: %w", err)
		}
		return bytes, nil
	}))
	js.Global().Set("generateV5", recipeGenerator("generateV5", converter.GenerateV5))
	js.Global().Set("generateV5FromCanonicalXMP", byteGenerator("generateV5FromCanonicalXMP requires 1 argument: inputBytes", func(input js.Value) ([]byte, error) {
		if !input.InstanceOf(js.Global().Get("Uint8Array")) {
			return nil, fmt.Errorf("generateV5FromCanonicalXMP requires Uint8Array")
		}
		data := make([]byte, input.Length())
		js.CopyBytesToGo(data, input)
		return converter.GenerateV5FromCanonicalXMP(data)
	}))
	js.Global().Set("generateLUT", js.FuncOf(generateLUTWrapper))
	js.Global().Set("getVersion", js.FuncOf(getVersionWrapper))

	js.Global().Call("dispatchEvent", js.Global().Get("Event").New("wasmReady"))

	println("Recipe WASM module loaded successfully")
	println("Available functions: convert(), detectFormat(), extractParameters(), extractFullRecipe(), inspect(), generate(), generateV5(), generateV5FromCanonicalXMP(), generateLUT(), getVersion()")

	<-c
}
