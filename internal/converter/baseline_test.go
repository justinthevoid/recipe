package converter_test

import (
	"crypto/sha256"
	"encoding/json"
	"flag"
	"fmt"
	"maps"
	"os"
	"path"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/converter"
	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/formats/xmp"
)

// The baseline holds the results from just before the parser fixes of December
// 2026. A file that converted then must still give the same result, unless
// allowedChanges says why not. After a deliberate change to the conversion
// itself, store new results with -update-baseline and empty allowedChanges.
var updateBaseline = flag.Bool("update-baseline", false, "store the current results as the baseline")

const (
	baselineFile = "internal/converter/testdata/baseline.json"

	blackCurve  = "zero padding was read as an all-black tone curve"
	saveChanged = "saving without edits changed the file"
	grayPreset  = "a black-and-white preset became a color NP3"
	synthetic   = "written for this fix: "
)

// allowedChanges pins the new result for each file that may differ from the
// baseline. Everything not listed must be as before.
var allowedChanges = map[string]struct {
	now    results
	reason string
}{
	"internal/converter/testdata/xmp/preset-1.xmp": {results{
		"settings": "ef0ba392f203ff4b",
		"np3":      "c92bb3e8e4fed8f4",
	}, grayPreset},
	"cmd/cli/testdata/xmp/preset-1.xmp": {results{
		"settings": "ef0ba392f203ff4b",
		"np3":      "c92bb3e8e4fed8f4",
	}, grayPreset},
	"internal/inspect/testdata/xmp/preset-1.xmp": {results{
		"settings": "ef0ba392f203ff4b",
		"np3":      "c92bb3e8e4fed8f4",
	}, grayPreset},
	"internal/formats/xmp/testdata/preset-1.xmp": {results{
		"settings": "ef0ba392f203ff4b",
		"np3":      "c92bb3e8e4fed8f4",
	}, grayPreset},
	"internal/converter/testdata/xmp/preset-3.xmp": {results{
		"settings": "b2678d971cc52727",
		"np3":      "09368a2e37f51e66",
	}, grayPreset},
	"internal/formats/xmp/testdata/preset-5.xmp": {results{
		"settings": "b2678d971cc52727",
		"np3":      "09368a2e37f51e66",
	}, grayPreset},
	"internal/formats/np3/testdata/curve_tests/CLI_synthetic_look.np3": {results{
		"settings": "c6823cbbdba5a929",
		"xmp":      "5723c63d7064e9c9",
	}, blackCurve},
	"internal/formats/np3/testdata/curve_tests/synthetic_look_converted.np3": {results{
		"settings": "c6823cbbdba5a929",
		"xmp":      "5723c63d7064e9c9",
	}, blackCurve},
	"internal/formats/np3/testdata/curve_tests/Parametric_All_Lift_25.np3": {results{
		"settings": "a745457717f4c739",
		"np3":      "e718f155f37b4a6c",
		"xmp":      "93ab2884e01c328e",
	}, blackCurve},
	"internal/formats/np3/testdata/curve_tests/Parametric_Classic_SCurve.np3": {results{
		"settings": "2636ce30222602f5",
		"np3":      "eecbef526add5a89",
		"xmp":      "23f73c801b6d6fae",
	}, blackCurve},
	"internal/formats/np3/testdata/history/32dbb91-full.np3": {results{
		"settings": "dad5a515407baa14",
		"xmp":      "e3512e8e930cc18a",
	}, blackCurve},
	"internal/formats/np3/testdata/history/fea3951-full.np3": {results{
		"settings": "6d6842ade4afce08",
		"xmp":      "349c0d5679da4ba0",
	}, blackCurve},
	"internal/formats/np3/testdata/history/275ff1b-full.np3": {results{
		"np3": "7a7479e96cb7bc25",
	}, saveChanged},
	"internal/formats/np3/testdata/history/3bc652b-full-edit.np3": {results{
		"np3": "2ae8371e582700f8",
	}, saveChanged},
	"internal/formats/np3/testdata/history/8d9b2c7-basic.np3": {results{
		"np3": "b12534a3d99bc2f2",
	}, saveChanged},
	"internal/formats/np3/testdata/history/8d9b2c7-full.np3": {results{
		"np3": "3cabf865ac4ec7dd",
	}, saveChanged},
	"internal/formats/np3/testdata/history/a09bda6-full.np3": {results{
		"np3": "b482d9dd8de8f596",
	}, saveChanged},
	"internal/formats/np3/testdata/history/e1fc8bb-full-edit.np3": {results{
		"np3": "496d354216303496",
	}, saveChanged},
	"cmd/goldengen/testdata/moved-name.np3": {results{
		"settings": "8d5761ad88ff0701",
		"np3":      "6566778a308642d5",
		"xmp":      "640e26383fa840f6",
	}, synthetic + "a record before the name shifted every setting"},
	"cmd/goldengen/testdata/unknown-record.np3": {results{
		"settings": "a4f0f5c379381419",
		"np3":      "390fb3496b3dea12",
		"xmp":      "2a8433cedcfd5b0e",
	}, synthetic + "an unknown record shifted the settings after it"},
	"cmd/goldengen/testdata/padded-neutral.np3": {results{
		"settings": "8d5761ad88ff0701",
		"np3":      "5552cce766cffcc1",
		"xmp":      "640e26383fa840f6",
	}, synthetic + "zero padding became contrast and saturation"},
	"cmd/goldengen/testdata/old-comment.np3": {results{
		"settings": "c6f7e2574d3568bf",
		"np3":      "6b23cfccebc0329a",
		"xmp":      "640e26383fa840f6",
	}, synthetic + "the same, with an older comment"},
	"cmd/goldengen/testdata/camera-raw-forms.xmp": {results{
		"settings": "306a455b5585f9aa",
		"np3":      "cb3089f062c72c91",
		"xmp":      "6401d5a8b26315d9",
	}, synthetic + "settings written as elements were lost"},
	"cmd/goldengen/testdata/rdf-containers.xmp": {results{
		"settings": "3b1fc2e557c4f698",
		"np3":      "bd0d4e814be381da",
		"xmp":      "644d9f018781e4ea",
	}, synthetic + "containers outside RDF were read"},
	"cmd/goldengen/testdata/no-description.xmp": {results{
		"settings": "error: parse xmp: missing rdf:Description",
		"np3":      "error: parse xmp: parse xmp: missing rdf:Description",
		"xmp":      "error: parse xmp: parse xmp: missing rdf:Description",
	}, synthetic + "the same, and nothing else is there. The website refused files without settings already"},
	"cmd/goldengen/testdata/nonfinite.xmp": {results{
		"settings": `error: parse xmp (Exposure2012): invalid value "NaN": not a finite number`,
		"np3":      `error: parse xmp: parse xmp (Exposure2012): invalid value "NaN": not a finite number`,
		"xmp":      `error: parse xmp: parse xmp (Exposure2012): invalid value "NaN": not a finite number`,
	}, synthetic + "NaN is refused"},
	"cmd/goldengen/testdata/hex-number.xmp": {results{
		"settings": `error: parse xmp (Exposure2012): invalid value "0x1p0": strconv.ParseFloat: parsing "0x1p0": invalid syntax`,
		"np3":      `error: parse xmp: parse xmp (Exposure2012): invalid value "0x1p0": strconv.ParseFloat: parsing "0x1p0": invalid syntax`,
		"xmp":      `error: parse xmp: parse xmp (Exposure2012): invalid value "0x1p0": strconv.ParseFloat: parsing "0x1p0": invalid syntax`,
	}, synthetic + "hexadecimal numbers are refused, as Rust always did"},
	"cmd/goldengen/testdata/negative-nan.xmp": {results{
		"settings": `error: parse xmp (Exposure2012): invalid value "-NaN": not a finite number`,
		"np3":      `error: parse xmp: parse xmp (Exposure2012): invalid value "-NaN": not a finite number`,
		"xmp":      `error: parse xmp: parse xmp (Exposure2012): invalid value "-NaN": not a finite number`,
	}, synthetic + "refused before too, with another message"},
	"cmd/goldengen/testdata/referenced-look.xmp": {results{
		"settings": "0c2644e2104dbe6f",
		"np3":      "3ac68ed8f49890c2",
		"xmp":      "fe0ace07d74e9a9e",
	}, synthetic + "the settings of a look were taken for the preset's own"},
	"cmd/goldengen/testdata/qualified-values.xmp": {results{
		"settings": "f01ebd2ee23ea94e",
		"np3":      "47836e29f199afd0",
		"xmp":      "12d5b1dd6850bac0",
	}, synthetic + "settings written as elements were lost, and rdf:value holds two of them"},
	"cmd/goldengen/testdata/large-numbers.xmp": {results{
		"settings": "33407111e41b6041",
		"np3":      "465405e6220d73e5",
		"xmp":      "e89da113e42f79d3",
	}, synthetic + "settings written as elements were lost"},
}

// results holds a short hash or an error for each thing made from a fixture.
type results map[string]string

func convertFixture(name string, data []byte) results {
	out := results{}
	save := func(key string, b []byte, err error) {
		if err != nil {
			out[key] = "error: " + err.Error()
			return
		}
		out[key] = hash(b)
	}
	format := strings.ToLower(path.Ext(name))[1:]
	parse := np3.Parse
	if format == "xmp" {
		parse = xmp.Parse
	}
	recipe, err := parse(data)
	model, _ := json.Marshal(recipe)
	save("settings", model, err)
	for _, to := range []string{"np3", "xmp"} {
		b, err := converter.Convert(data, format, to)
		save(to, b, err)
	}
	return out
}

func TestResultsMatchBaseline(t *testing.T) {
	t.Chdir("../..")
	raw, err := os.ReadFile("testdata/golden/manifest.json")
	if err != nil {
		t.Fatal(err)
	}
	var manifest struct {
		Fixtures []struct{ Input struct{ Path string } }
	}
	if err := json.Unmarshal(raw, &manifest); err != nil {
		t.Fatal(err)
	}
	now := map[string]results{}
	for _, f := range manifest.Fixtures {
		data, err := os.ReadFile(f.Input.Path)
		if err != nil {
			t.Fatal(err)
		}
		got := convertFixture(f.Input.Path, data)
		now[f.Input.Path] = got
		if allowedChanges[f.Input.Path].reason == saveChanged && got["np3"] != hash(data) {
			t.Errorf("%s: saving without edits still changes the file", f.Input.Path)
		}
	}
	if *updateBaseline {
		raw, _ := json.MarshalIndent(now, "", " ")
		if err := os.WriteFile(baselineFile, append(raw, '\n'), 0o644); err != nil {
			t.Fatal(err)
		}
		return
	}
	raw, err = os.ReadFile(baselineFile)
	if err != nil {
		t.Fatal(err)
	}
	var before map[string]results
	if err := json.Unmarshal(raw, &before); err != nil {
		t.Fatal(err)
	}
	for name, got := range now {
		want := maps.Clone(before[name])
		if want == nil {
			want = results{}
		}
		maps.Copy(want, allowedChanges[name].now)
		if !maps.Equal(got, want) {
			t.Errorf("%s:\nbefore %v\nwant   %v\nnow    %v", name, before[name], want, got)
		}
		for key, value := range allowedChanges[name].now {
			if value == before[name][key] {
				t.Errorf("%s: %s no longer differs", name, key)
			}
		}
	}
	for name := range allowedChanges {
		if now[name] == nil {
			t.Errorf("%s is no longer tested", name)
		}
	}
	for name := range before {
		if now[name] == nil {
			t.Errorf("%s is no longer tested", name)
		}
	}
}

func hash(b []byte) string { return fmt.Sprintf("%x", sha256.Sum256(b))[:16] }
