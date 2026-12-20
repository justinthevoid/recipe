// Command goldengen records the shipping converter's behavior on tracked fixtures.
// Run from the repository root. Never scan local or ignored preset collections.
package main

import (
	"bytes"
	"crypto/sha256"
	"encoding/json"
	"fmt"
	"log"
	"os"
	"os/exec"
	"path"
	"strconv"
	"strings"

	"github.com/justinthevoid/recipe/internal/converter"
	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/formats/xmp"
	"github.com/justinthevoid/recipe/internal/models"
)

const root = "testdata/golden"

type file struct {
	Path   string `json:"path"`
	SHA256 string `json:"sha256"`
}

type fixture struct {
	Input     file `json:"input"`
	Model     file `json:"model"`
	Roundtrip file `json:"roundtrip"`
	Converted file `json:"converted"`
}

func record(name string, data []byte) file {
	return file{name, fmt.Sprintf("%x", sha256.Sum256(data))}
}

func write(name string, data []byte) file {
	name = path.Join(root, name)
	if err := os.MkdirAll(path.Dir(name), 0755); err != nil {
		log.Fatal(err)
	}
	if err := os.WriteFile(name, data, 0644); err != nil {
		log.Fatal(err)
	}
	return record(name, data)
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
	recipe, err := parse(data)
	if err != nil {
		log.Fatalf("%s: %v", name, err)
	}
	convert := func(to string) []byte {
		out, err := converter.Convert(data, format, to)
		if err != nil {
			log.Fatalf("%s -> %s: %v", name, to, err)
		}
		return out
	}
	return fixture{
		Input:     record(name, data),
		Model:     write(name+".json", modelJSON(recipe)),
		Roundtrip: write(name+".roundtrip."+format, convert(format)),
		Converted: write(name+".converted."+other, convert(other)),
	}
}

func main() {
	names, err := exec.Command("git", "ls-files", "-z", "--", "cmd", "internal", "web/public/demo-preset.np3").Output()
	if err != nil {
		log.Fatal(err)
	}
	var fixtures []fixture
	for _, name := range strings.Split(string(names), "\x00") {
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
	write("manifest.json", pretty(fixtures))
	fmt.Printf("Recorded %d fixtures\n", len(fixtures))
}
