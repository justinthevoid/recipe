// Command goldengen records the shipping converter's behavior on tracked fixtures.
// Run from the repository root. Never scan local or ignored preset collections.
package main

import (
	"bytes"
	"crypto/sha256"
	"encoding/json"
	"flag"
	"fmt"
	"log"
	"log/slog"
	"os"
	"os/exec"
	"path"
	"strconv"
	"strings"

	"github.com/justinthevoid/recipe/internal/converter"
	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/formats/xmp"
	"github.com/justinthevoid/recipe/internal/lut"
	"github.com/justinthevoid/recipe/internal/models"
	"github.com/justinthevoid/recipe/internal/utils"
)

const root = "testdata/golden"

type file struct {
	Path   string `json:"path"`
	SHA256 string `json:"sha256"`
}

type fixture struct {
	Input     file               `json:"input"`
	Model     *file              `json:"model,omitempty"`
	Roundtrip *file              `json:"roundtrip,omitempty"`
	Converted *file              `json:"converted,omitempty"`
	Error     string             `json:"error,omitempty"`
	Variants  map[string]variant `json:"variants,omitempty"`
}
type variant struct {
	SHA256 string `json:"sha256,omitempty"`
	Output *file  `json:"output,omitempty"`
	Error  string `json:"error,omitempty"`
}

func record(name string, data []byte) file {
	return file{name, fmt.Sprintf("%x", sha256.Sum256(data))}
}

func write(name string, data []byte) *file {
	name = path.Join(root, name)
	if err := os.MkdirAll(path.Dir(name), 0755); err != nil {
		log.Fatal(err)
	}
	if err := os.WriteFile(name, data, 0644); err != nil {
		log.Fatal(err)
	}
	f := record(name, data)
	return &f
}

func pretty(v any) []byte {
	b, err := json.MarshalIndent(v, "", "  ")
	if err != nil {
		log.Fatal(err)
	}
	return append(b, '\n')
}

// Preserve the model's JSON tags and omitempty semantics. Re-encode through
// maps for lexical ordering, keeping integers intact. Use 17 significant digits
// even for very small floats so decoding recovers the exact float64.
func modelJSON(recipe *models.UniversalRecipe) []byte {
	d := json.NewDecoder(bytes.NewReader(pretty(recipe)))
	d.UseNumber()
	var fields map[string]any
	if err := d.Decode(&fields); err != nil {
		log.Fatal(err)
	}
	for _, key := range []string{"exposure", "sharpnessRadius", "midRangeSharpening"} {
		if n, ok := fields[key].(json.Number); ok {
			f, err := n.Float64()
			if err != nil {
				log.Fatal(err)
			}
			fields[key] = json.Number(strconv.FormatFloat(f, 'e', 16, 64))
		}
	}
	return pretty(fields)
}

func generate(name, format string) fixture {
	data, err := os.ReadFile(name)
	if err != nil {
		log.Fatal(err)
	}
	parse, other := np3.Parse, "xmp"
	if format == "xmp" {
		parse, other = xmp.Parse, "np3"
	}
	f := fixture{Input: record(name, data), Variants: map[string]variant{}}
	recipe, err := parse(data)
	if err != nil {
		f.Error = err.Error()
		return f
	}
	f.Model = write(name+".json", modelJSON(recipe))
	convert := func(to string) []byte {
		b, err := converter.Convert(data, format, to)
		if err != nil {
			log.Fatalf("%s -> %s: %v", name, to, err)
		}
		return b
	}
	f.Roundtrip = write(name+".roundtrip."+format, convert(format))
	converted := convert(other)
	f.Converted = write(name+".converted."+other, converted)
	// Content-address identical variant outputs, including no-op transforms.
	hashOnly := false
	save := func(key, ext string) func([]byte, error) {
		return func(out []byte, err error) {
			if err != nil {
				f.Variants[key] = variant{Error: err.Error()}
				return
			}
			if hashOnly {
				f.Variants[key] = variant{SHA256: record("", out).SHA256}
				return
			}
			if ext == other && bytes.Equal(out, converted) {
				f.Variants[key] = variant{Output: f.Converted}
				return
			}
			target := fmt.Sprintf("variants/%x.%s", sha256.Sum256(out), ext)
			f.Variants[key] = variant{Output: write(target, out)}
		}
	}
	option := func(key string, opts converter.ConvertOptions) {
		save(key, other)(converter.ConvertWithOptions(data, format, other, opts))
	}
	option("flatten", converter.ConvertOptions{FlattenCurves: true})
	if format == "xmp" {
		option("canonical-import", converter.ConvertOptions{XMPCanonicalGradingImport: true})
	} else {
		yes, no := true, false
		option("densify", converter.ConvertOptions{DensifyCurves: true})
		option("raw-stat-transfer", converter.ConvertOptions{DisableXMPVisualCalibration: true})
		option("preserve-native-curve-points", converter.ConvertOptions{DisableXMPVisualCalibration: true, PreserveNativeCurvePoints: true})
		option("canonical-export", converter.ConvertOptions{XMPCanonicalGradingExport: true})
		option("optics-on-off", converter.ConvertOptions{XMPAutoLateralCA: &yes, XMPLensProfileEnable: &no})
		option("optics-off-on", converter.ConvertOptions{XMPAutoLateralCA: &no, XMPLensProfileEnable: &yes})
		for _, mode := range []string{
			converter.XMPVisualCalibrationAuto,
			converter.XMPVisualCalibrationBasicSoft,
			converter.XMPVisualCalibrationToneHSLSoft,
			converter.XMPVisualCalibrationToneSoft,
			converter.XMPVisualCalibrationHSLLumaSoft,
			converter.XMPVisualCalibrationHSLLumaStrong,
			converter.XMPVisualCalibrationPointCurveSoft,
			converter.XMPVisualCalibrationHSLColorRestore,
			converter.XMPVisualCalibrationHeavyFlexible,
			converter.XMPVisualCalibrationColorStageSoft,
			converter.XMPVisualCalibrationColorStageBalanced,
		} {
			option(mode, converter.ConvertOptions{XMPVisualCalibrationMode: mode})
		}
		save("camera-profile", "xmp")(xmp.GenerateWithCameraProfile(recipe, "Camera Neutral"))
		save("identity", "xmp")(xmp.WithPresetIdentity(converted, xmp.PresetIdentity{
			Name: "A & B", Group: "Test <Group>", UUID: "00112233445566778899AABBCCDDEEFF",
		}))
		if samples, native, err := np3.InspectNativeGammaSamples(data); err != nil {
			log.Fatal(err)
		} else if native {
			save("gamma", "json")(pretty(samples), nil)
			edited := *recipe
			edited.Description = "Synthetic edit"
			edited.Contrast = 17
			save("native-edit", "np3")(np3.Generate(&edited))
		}
	}
	// Keep the larger cube and compressed XML samples to a representative subset.
	switch name {
	case "internal/formats/np3/testdata/curve_tests/FLEXIBLECOLOR-03.NP3",
		"internal/formats/np3/testdata/preset-1.np3",
		"internal/formats/np3/testdata/bi0-curve-offset.np3",
		"internal/formats/xmp/testdata/preset-1.xmp",
		"internal/formats/xmp/testdata/preset-2.xmp",
		"internal/formats/xmp/testdata/preset-4.xmp":
	default:
		hashOnly = true
	}
	save("preview", "rgba")(lut.Generate3DLUTForPreview(recipe, 9))
	save("lut", "rgb")(lut.Generate3DLUT(recipe))
	save("enhanced", "xmp")(xmp.GenerateWithLUT(recipe))
	save("profile", "xmp")(xmp.GenerateProfileWithLUT(recipe, "Camera Neutral", 250))
	return f
}

// Exercise description length boundaries independently of XMP parsing.
func descriptions() any {
	const name = "cmd/goldengen/testdata/descriptions.json"
	data, err := os.ReadFile(name)
	if err != nil {
		log.Fatal(err)
	}
	var inputs []models.UniversalRecipe
	if err := json.Unmarshal(data, &inputs); err != nil {
		log.Fatal(err)
	}
	var outputs []*file
	for i := range inputs {
		out, err := np3.Generate(&inputs[i])
		if err != nil {
			log.Fatal(err)
		}
		outputs = append(outputs, write(fmt.Sprintf("descriptions/%02d.np3", i), out))
	}
	return map[string]any{"input": record(name, data), "outputs": outputs}
}

// The v5 NP3 inputs have independent numerical XMP references alongside
// them. Keep both out of the general cross-product of legacy options.
// As for other large profiles, pin the complete serialized bytes by hash.
const v5Dir = "internal/converter/testdata/v5/"

func forwardV5(names []string) {
	var cases []fixture
	for _, name := range names {
		if !strings.HasPrefix(name, v5Dir) || path.Ext(name) != ".np3" {
			continue
		}
		data, err := os.ReadFile(name)
		if err != nil {
			log.Fatal(err)
		}
		f := fixture{Input: record(name, data), Variants: map[string]variant{}}
		for _, engine := range []string{"default", converter.EngineV5} {
			packet, err := converter.ConvertWithOptions(data, "np3", "xmp", converter.ConvertOptions{Engine: engine})
			if err != nil {
				log.Fatalf("%s (%s): %v", name, engine, err)
			}
			f.Variants[engine] = variant{SHA256: record("", packet).SHA256}
		}
		cases = append(cases, f)
	}
	if len(cases) != 30 {
		log.Fatalf("expected 30 synthetic v5 inputs, found %d", len(cases))
	}
	write("v5.json", pretty(cases))
	fmt.Printf("Recorded %d forward v5 fixtures\n", len(cases))
}

func main() {
	v5Only := flag.Bool("v5-only", false, "regenerate only synthetic forward v5 cases")
	wideSweep := flag.String("wide-sweep", "", "write a much larger settings sweep to this file and stop")
	flag.Parse()
	if *wideSweep != "" {
		if err := os.WriteFile(*wideSweep, pretty(runSweep(1, 50000, 1000, 20000)), 0644); err != nil {
			log.Fatal(err)
		}
		return
	}
	// The parser logs a nonfatal checksum warning on each synthetic NP3 read.
	slog.SetLogLoggerLevel(slog.LevelError)
	// The inspection fixtures are damaged on purpose and have their own expected output.
	names, err := exec.Command("git", "ls-files", "-z", "--", "cmd", "internal", "web/public/demo-preset.np3",
		":!internal/presetinspect").Output()
	if err != nil {
		log.Fatal(err)
	}
	paths := strings.Split(string(names), "\x00")
	forwardV5(paths)
	if *v5Only {
		return
	}
	namesToCheck := map[string]string{}
	for _, n := range []string{"NUL", "con.txt", "Lpt9 .xmp", "COM1", "COM10", "CONOUT$", "aux", "PRN", "A / B.", "...", "_demo_"} {
		namesToCheck[n] = utils.SanitizePresetName(n)
	}
	filenames := write("filenames.json", pretty(namesToCheck))
	var fixtures []fixture
	for _, name := range paths {
		// The reverse solver has its own NP3 and camera-setting goldens in
		// internal/reverse/testdata. Like v5, it runs separately in parity CI.
		if strings.HasPrefix(name, v5Dir) || strings.HasPrefix(name, "internal/reverse/testdata/") {
			continue
		}
		if !strings.Contains(name, "/testdata/") && name != "web/public/demo-preset.np3" {
			continue
		}
		switch ext := strings.ToLower(path.Ext(name)); ext {
		case ".np3", ".xmp":
			fixtures = append(fixtures, generate(name, ext[1:]))
		}
	}
	if len(fixtures) == 0 {
		log.Fatal("no fixtures found, run from repo root")
	}
	write("sweep.json", pretty(runSweep(5, 2000, 20, 1000)))
	write("manifest.json", pretty(map[string]any{
		"filenames": filenames, "fixtures": fixtures, "descriptions": descriptions(),
	}))
	fmt.Printf("Recorded %d fixtures\n", len(fixtures))
}
