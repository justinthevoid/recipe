package converter_test

import (
	"crypto/sha256"
	"encoding/json"
	"flag"
	"fmt"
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
	synthetic   = "written for this fix: "
)

// allowedChanges lists what may differ from the baseline for each file.
var allowedChanges = map[string]struct{ results, reason string }{
	"internal/formats/np3/testdata/curve_tests/CLI_synthetic_look.np3":        {"settings xmp", blackCurve},
	"internal/formats/np3/testdata/curve_tests/synthetic_look_converted.np3":  {"settings xmp", blackCurve},
	"internal/formats/np3/testdata/curve_tests/Parametric_All_Lift_25.np3":    {"settings np3 xmp", blackCurve},
	"internal/formats/np3/testdata/curve_tests/Parametric_Classic_SCurve.np3": {"settings np3 xmp", blackCurve},
	"internal/formats/np3/testdata/history/32dbb91-full.np3":                  {"settings xmp", blackCurve},
	"internal/formats/np3/testdata/history/fea3951-full.np3":                  {"settings xmp", blackCurve},

	"internal/formats/np3/testdata/history/275ff1b-full.np3":      {"np3", saveChanged},
	"internal/formats/np3/testdata/history/3bc652b-full-edit.np3": {"np3", saveChanged},
	"internal/formats/np3/testdata/history/8d9b2c7-basic.np3":     {"np3", saveChanged},
	"internal/formats/np3/testdata/history/8d9b2c7-full.np3":      {"np3", saveChanged},
	"internal/formats/np3/testdata/history/a09bda6-full.np3":      {"np3", saveChanged},
	"internal/formats/np3/testdata/history/e1fc8bb-full-edit.np3": {"np3", saveChanged},

	"cmd/goldengen/testdata/moved-name.np3":       {"settings np3 xmp", synthetic + "a record before the name shifted every setting"},
	"cmd/goldengen/testdata/unknown-record.np3":   {"settings np3 xmp", synthetic + "an unknown record shifted the settings after it"},
	"cmd/goldengen/testdata/padded-neutral.np3":   {"settings np3 xmp", synthetic + "zero padding became contrast and saturation"},
	"cmd/goldengen/testdata/old-comment.np3":      {"settings np3 xmp", synthetic + "the same, with an older comment"},
	"cmd/goldengen/testdata/camera-raw-forms.xmp": {"settings np3 xmp", synthetic + "settings written as elements were lost"},
	"cmd/goldengen/testdata/rdf-containers.xmp":   {"settings np3 xmp", synthetic + "containers outside RDF were read"},
	"cmd/goldengen/testdata/no-description.xmp":   {"settings np3 xmp", synthetic + "the same, and nothing else is there. The website refused files without settings already"},
	"cmd/goldengen/testdata/nonfinite.xmp":        {"settings np3 xmp", synthetic + "NaN is refused"},
	"cmd/goldengen/testdata/hex-number.xmp":       {"settings np3 xmp", synthetic + "hexadecimal numbers are refused, as Rust always did"},
	"cmd/goldengen/testdata/negative-nan.xmp":     {"settings np3 xmp", synthetic + "refused before too, with another message"},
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
		var changed []string
		for _, key := range []string{"settings", "np3", "xmp"} {
			if got[key] != before[name][key] {
				changed = append(changed, key)
			}
		}
		if changes := strings.Join(changed, " "); changes != allowedChanges[name].results {
			t.Errorf("%s: changed %q, allowed %q\nbefore %v\nnow    %v", name, changes, allowedChanges[name].results, before[name], got)
		}
	}
	for name := range before {
		if now[name] == nil {
			t.Errorf("%s is no longer tested", name)
		}
	}
}

func hash(b []byte) string { return fmt.Sprintf("%x", sha256.Sum256(b))[:16] }
