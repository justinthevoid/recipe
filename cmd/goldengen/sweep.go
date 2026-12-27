package main

import (
	"bytes"
	"crypto/sha256"
	"fmt"
	"log"
	"log/slog"
	"math"
	"strconv"
	"strings"

	"github.com/justinthevoid/recipe/internal/converter"
)

// A sweep converts every supported XMP setting over its normal range, then
// random combinations, and stores only hashes. The Rust tests and the WASM
// check build the same presets from the stored ranges and compare.
type sweep struct {
	Settings     []sweepSetting `json:"settings"`
	WhiteBalance grid           `json:"whiteBalance"`
	Combinations []string       `json:"combinations"` // one hash for every 50 presets
	V5           []string       `json:"v5"`           // one hash for each preset
	Texts        texts          `json:"texts"`
}

// texts covers what has no range: names, descriptions, camera profiles and the
// red, green and blue curves. Words are XML text and are joined at random.
// Every hash covers 50 presets, each written as NP3 and as XMP.
type texts struct {
	Words  []string `json:"words"`
	SHA256 []string `json:"sha256"`
}

type sweepSetting struct {
	Name string `json:"name"`
	Min  int    `json:"min"`
	Max  int    `json:"max"`
	Step int    `json:"step"`
	// Decimals moves the decimal point left.
	Decimals int    `json:"decimals"`
	SHA256   string `json:"sha256"`
}

// grid combines every Step-th value of both incremental settings. Each hash
// covers one temperature.
type grid struct {
	Step   int      `json:"step"`
	SHA256 []string `json:"sha256"`
}

const sweepChunk = 50

// beyond follows each setting's normal range. Both languages must refuse or
// limit these values alike.
var beyond = []int{math.MinInt64, math.MinInt32 - 1, -1000, 1000, math.MaxInt32 + 1, math.MaxInt64}

func sweepSettings() []sweepSetting {
	var all []sweepSetting
	add := func(low, high, step, decimals int, names ...string) {
		for _, name := range names {
			all = append(all, sweepSetting{Name: name, Min: low, Max: high, Step: step, Decimals: decimals})
		}
	}
	add(-500, 500, 5, 2, "Exposure2012")
	add(50, 300, 5, 2, "SharpenRadius")
	add(-100, 100, 1, 0, "Contrast2012", "Highlights2012", "Shadows2012", "Whites2012", "Blacks2012",
		"Saturation", "Vibrance", "Clarity2012", "Texture", "Dehaze", "IncrementalTemperature", "IncrementalTint",
		"PostCropVignetteAmount", "PostCropVignetteRoundness", "SplitToningBalance",
		"ColorGradeHighlightLum", "ColorGradeMidtoneLum", "ColorGradeShadowLum", "ColorGradeGlobalLum",
		"RedHue", "RedSaturation", "GreenHue", "GreenSaturation", "BlueHue", "BlueSaturation", "ShadowTint",
		"ParametricShadows", "ParametricDarks", "ParametricLights", "ParametricHighlights")
	add(0, 150, 1, 0, "Sharpness")
	add(-150, 150, 1, 0, "Tint")
	add(2000, 50000, 500, 0, "Temperature")
	add(0, 100, 1, 0, "CurveRefineSaturation", "SharpenDetail", "SharpenEdgeMasking", "PostCropVignetteMidpoint",
		"PostCropVignetteFeather", "GrainAmount", "GrainSize", "GrainFrequency", "SplitToningShadowSaturation",
		"SplitToningHighlightSaturation", "ColorGradeHighlightSat", "ColorGradeMidtoneSat", "ColorGradeShadowSat",
		"ColorGradeGlobalSat", "ColorGradeBlending", "ParametricShadowSplit", "ParametricMidtoneSplit",
		"ParametricHighlightSplit")
	add(0, 360, 1, 0, "SplitToningShadowHue", "SplitToningHighlightHue", "ColorGradeHighlightHue",
		"ColorGradeMidtoneHue", "ColorGradeShadowHue", "ColorGradeGlobalHue")
	for _, color := range []string{"Red", "Orange", "Yellow", "Green", "Aqua", "Blue", "Purple", "Magenta"} {
		for _, kind := range []string{"Hue", "Saturation", "Luminance"} {
			add(-100, 100, 1, 0, kind+"Adjustment"+color, kind+color)
		}
	}
	return all
}

func (s sweepSetting) text(value int) string {
	if s.Decimals == 0 {
		return strconv.Itoa(value)
	}
	sign := ""
	if value < 0 {
		sign, value = "-", -value
	}
	return fmt.Sprintf("%s%d.%02d", sign, value/100, value%100)
}

// sweepPreset holds settings in the order they are written.
type sweepPreset struct{ attributes, elements strings.Builder }

func (p *sweepPreset) set(name, value string, element bool) {
	if element {
		fmt.Fprintf(&p.elements, "<crs:%s>%s</crs:%s>", name, value, name)
	} else {
		fmt.Fprintf(&p.attributes, " crs:%s=\"%s\"", name, value)
	}
}

func (p *sweepPreset) xmp() []byte {
	return []byte(`<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">` +
		`<rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"` + p.attributes.String() + `>` +
		p.elements.String() + `</rdf:Description></rdf:RDF></x:xmpmeta>`)
}

// convert returns the NP3, or the error text.
func (p *sweepPreset) convert() ([]byte, bool) { return p.convertTo("np3") }

func (p *sweepPreset) convertTo(format string) ([]byte, bool) {
	out, err := converter.Convert(p.xmp(), "xmp", format)
	if err != nil {
		return []byte(err.Error() + "\n"), false
	}
	return out, true
}

// both converts one or two settings as attributes and as elements.
func both(settings ...string) []byte {
	var outputs [2][]byte
	for form := range outputs {
		var p sweepPreset
		for i := 0; i < len(settings); i += 2 {
			p.set(settings[i], settings[i+1], form == 1)
		}
		outputs[form], _ = p.convert()
	}
	if !bytes.Equal(outputs[0], outputs[1]) {
		log.Fatalf("%v: the attribute and element forms differ", settings)
	}
	return outputs[0]
}

type sequence uint64

// next returns a number from 0 to n-1.
func (s *sequence) next(n int) int {
	*s = *s*6364136223846793005 + 1442695040888963407
	return int(uint64(*s) >> 33 % uint64(n))
}

// curve often sets a tone curve.
func (s *sequence) curve(p *sweepPreset, name string) {
	if s.next(2) == 0 {
		var points strings.Builder
		for input := 0; input < 256; input += 1 + s.next(120) {
			fmt.Fprintf(&points, "<rdf:li>%d, %d</rdf:li>", input, s.next(256))
		}
		p.set(name, "<rdf:Seq>"+points.String()+"</rdf:Seq>", true)
	}
}

// text joins up to seven words. It is an attribute, an element or a list with
// two languages.
func (s *sequence) text(p *sweepPreset, name string, words []string) {
	value := ""
	for range s.next(8) {
		value += words[s.next(len(words))]
	}
	form := s.next(3)
	if form == 2 {
		value = `<rdf:Alt><rdf:li xml:lang="fr">Autre</rdf:li><rdf:li xml:lang="x-default">` + value + `</rdf:li></rdf:Alt>`
	}
	p.set(name, value, form > 0)
}

// preset sets about a quarter of the settings, and often a tone curve.
func (s *sequence) preset(settings []sweepSetting) *sweepPreset {
	p := &sweepPreset{}
	for _, setting := range settings {
		if s.next(4) == 0 {
			value := setting.Min + setting.Step*s.next((setting.Max-setting.Min)/setting.Step+1)
			p.set(setting.Name, setting.text(value), s.next(2) == 0)
		}
	}
	s.curve(p, "ToneCurvePV2012")
	return p
}

func runSweep(gridStep, combinations, v5, texts int) sweep {
	slog.SetLogLoggerLevel(slog.LevelError) // As in main.
	hash := func(data []byte) string { return fmt.Sprintf("%x", sha256.Sum256(data)) }
	result := sweep{Settings: sweepSettings(), WhiteBalance: grid{Step: gridStep}}
	for i := range result.Settings {
		s := &result.Settings[i]
		var all []byte
		for value := s.Min; value <= s.Max; value += s.Step {
			all = append(all, both(s.Name, s.text(value))...)
		}
		for _, value := range beyond {
			all = append(all, both(s.Name, strconv.Itoa(value))...)
		}
		s.SHA256 = hash(all)
	}
	for temperature := -100; temperature <= 100; temperature += gridStep {
		var all []byte
		for tint := -100; tint <= 100; tint += gridStep {
			all = append(all, both("IncrementalTemperature", strconv.Itoa(temperature), "IncrementalTint", strconv.Itoa(tint))...)
		}
		result.WhiteBalance.SHA256 = append(result.WhiteBalance.SHA256, hash(all))
	}
	random := sequence(1)
	var chunk []byte
	for i := range combinations {
		out, _ := random.preset(result.Settings).convert()
		chunk = append(chunk, out...)
		if (i+1)%sweepChunk == 0 {
			result.Combinations = append(result.Combinations, hash(chunk))
			chunk = nil
		}
	}
	random = sequence(2)
	for range v5 {
		out, ok := random.preset(result.Settings).convert()
		if ok {
			packet, err := converter.ConvertWithOptions(out, "np3", "xmp", converter.ConvertOptions{Engine: converter.EngineV5})
			if err != nil {
				packet = []byte(err.Error())
			}
			out = packet
		}
		result.V5 = append(result.V5, hash(out))
	}
	// No literal line breaks: Go keeps one in an attribute value, but XML and
	// Rust read it as a space.
	result.Texts.Words = []string{
		"Portra", "400 ", " ", "&#10;", "&#9;", "&#160;", "&amp;", "&lt;b>", "&quot;", "'", "/", "\u00e9", "e\u0301",
		"\u65e5\u672c", "\U0001f600", "\u200b", "&#x7f;", "A long name that a Picture Control cannot hold",
	}
	random = sequence(3)
	for i := range texts {
		p := random.preset(result.Settings)
		for _, name := range []string{"Name", "Description", "CameraProfile"} {
			random.text(p, name, result.Texts.Words)
		}
		for _, color := range []string{"Red", "Green", "Blue"} {
			random.curve(p, "ToneCurvePV2012"+color)
		}
		for _, format := range []string{"np3", "xmp"} {
			out, _ := p.convertTo(format)
			chunk = append(chunk, out...)
		}
		if (i+1)%sweepChunk == 0 {
			result.Texts.SHA256 = append(result.Texts.SHA256, hash(chunk))
			chunk = nil
		}
	}
	return result
}
