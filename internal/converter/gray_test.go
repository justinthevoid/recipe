package converter_test

import (
	"bytes"
	"crypto/sha256"
	"encoding/json"
	"flag"
	"fmt"
	"os"
	"testing"

	"github.com/justinthevoid/recipe/internal/converter"
	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/reverse"
	"github.com/justinthevoid/recipe/models"
)

var updateGray = flag.Bool("update-gray", false, "rewrite testdata/gray.json")

// grayCase is a preset and what the setting-by-setting engine and the matching
// engine with a tiny model write. crates/recipe-core/tests/gray.rs reads the
// same file.
type grayCase struct {
	Name     string `json:"name"`
	Settings string `json:"settings"`
	Gray     bool   `json:"gray"`
	Classic  string `json:"classic"`
	Matched  string `json:"matched"`
}

func (c grayCase) xmp() []byte {
	return []byte(`<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">` +
		`<rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Name="Gray" crs:ProcessVersion="15.4" ` +
		`crs:Contrast2012="18" crs:HueAdjustmentBlue="-20" crs:LuminanceAdjustmentGreen="12" ` + c.Settings + `/></rdf:RDF></x:xmpmeta>`)
}

func saturation(t *testing.T, data []byte) int {
	t.Helper()
	r, err := np3.Parse(data)
	if err != nil {
		t.Fatal(err)
	}
	return r.Saturation
}

// A preset without color must turn the camera's Saturation all the way down
// in every engine, and no other preset may.
func TestBlackAndWhite(t *testing.T) {
	const file = "testdata/gray.json"
	data, err := os.ReadFile(file)
	if err != nil {
		t.Fatal(err)
	}
	var cases []grayCase
	if err := json.Unmarshal(data, &cases); err != nil {
		t.Fatal(err)
	}
	tiny, err := os.ReadFile("../reverse/testdata/mini.bin")
	if err != nil {
		t.Fatal(err)
	}
	mini, err := reverse.Load(bytes.NewReader(tiny))
	if err != nil {
		t.Fatal(err)
	}
	builtin, err := reverse.Load(bytes.NewReader(models.ReverseV5))
	if err != nil {
		t.Fatal(err)
	}
	for i, c := range cases {
		classic, err := converter.Convert(c.xmp(), "xmp", "np3")
		if err != nil {
			t.Fatal(c.Name, err)
		}
		matched, _, err := reverse.Convert(c.xmp(), mini)
		if err != nil {
			t.Fatal(c.Name, err)
		}
		cases[i].Classic = fmt.Sprintf("%x", sha256.Sum256(classic))
		cases[i].Matched = fmt.Sprintf("%x", sha256.Sum256(matched))
		if !*updateGray && cases[i] != c {
			t.Errorf("%s: output changed", c.Name)
		}
		for engine, out := range map[string][]byte{"classic": classic, "matched": matched} {
			// The first engine copies the eight color sliders as they are.
			want := c.Gray && (engine == "matched" || c.Name != "eight color sliders")
			if got := saturation(t, out); (got == -100) != want {
				t.Errorf("%s: %s engine wrote Saturation %d", c.Name, engine, got)
			}
		}
		t.Run(c.Name, func(t *testing.T) {
			t.Parallel()
			out, _, err := reverse.Convert(c.xmp(), builtin)
			if err != nil {
				t.Fatal(err)
			}
			if got := saturation(t, out); (got == -100) != c.Gray {
				t.Errorf("built-in model wrote Saturation %d", got)
			}
		})
	}
	if *updateGray {
		var buf bytes.Buffer
		enc := json.NewEncoder(&buf)
		enc.SetEscapeHTML(false)
		enc.SetIndent("", "  ")
		if err := enc.Encode(cases); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(file, buf.Bytes(), 0644); err != nil {
			t.Fatal(err)
		}
	}
}
