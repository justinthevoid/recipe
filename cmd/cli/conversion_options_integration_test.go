package main

import (
	"bytes"
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"reflect"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/converter"
	np3format "github.com/justinthevoid/recipe/internal/formats/np3"
)

func TestConversionOptionsCLI(t *testing.T) {
	exe := filepath.Join(t.TempDir(), "recipe-test.exe")
	if log, err := exec.Command("go", "build", "-o", exe, ".").CombinedOutput(); err != nil {
		t.Fatalf("build CLI: %v\n%s", err, log)
	}
	input := filepath.Join("..", "..", "internal", "formats", "np3", "testdata", "bi0-curve-offset.np3")
	source, err := os.ReadFile(input)
	if err != nil {
		t.Fatal(err)
	}
	for _, tc := range []struct {
		name string
		args []string
		opts converter.ConvertOptions
	}{
		{"raw", []string{"--xmp-raw-stat-transfer"}, converter.ConvertOptions{DisableXMPVisualCalibration: true}},
		{"points", []string{"--xmp-raw-stat-transfer", "--preserve-native-curve-points"}, converter.ConvertOptions{DisableXMPVisualCalibration: true, PreserveNativeCurvePoints: true}},
		{"auto", []string{"--xmp-visual-calibration"}, converter.ConvertOptions{ApplyXMPVisualCalibration: true}},
		{"mode", []string{"--xmp-visual-calibration-mode", "pointcurve-soft"}, converter.ConvertOptions{XMPVisualCalibrationMode: "pointcurve-soft"}},
		{"conflicting-auto", []string{"--xmp-raw-stat-transfer", "--xmp-visual-calibration"}, converter.ConvertOptions{DisableXMPVisualCalibration: true, ApplyXMPVisualCalibration: true}},
		{"conflicting-mode", []string{"--xmp-raw-stat-transfer", "--xmp-visual-calibration-mode", "tone-soft"}, converter.ConvertOptions{DisableXMPVisualCalibration: true, XMPVisualCalibrationMode: "tone-soft"}},
	} {
		t.Run(tc.name, func(t *testing.T) {
			want, diagnostic, wantErr := converter.ConvertWithOptionsReport(source, "np3", "xmp", tc.opts)
			path := filepath.Join(t.TempDir(), "out.xmp")
			args := append([]string{"convert", input, "--to", "xmp", "--output", path, "--json"}, tc.args...)
			cmd := exec.Command(exe, args...)
			var stderr strings.Builder
			cmd.Stderr = &stderr
			stdout, err := cmd.Output()
			var result ConversionResult
			if json.Unmarshal(stdout, &result) != nil || (err != nil) != (wantErr != nil) || result.Success != (wantErr == nil) {
				t.Fatalf("unexpected CLI result: %v, %s, %s", err, stdout, stderr.String())
			}
			if wantErr != nil {
				if _, err := os.Stat(path); !os.IsNotExist(err) || !strings.Contains(result.Error, wantErr.Error()) {
					t.Fatalf("conflicting flags should fail without writing output: %+v", result)
				}
				return
			}
			if got, err := os.ReadFile(path); err != nil || !bytes.Equal(got, want) || !strings.Contains(stderr.String(), diagnostic) {
				t.Fatalf("CLI bytes or diagnostics differ from converter: %v, %s", err, stderr.String())
			}
		})
	}

	t.Run("v3 model and card", func(t *testing.T) {
		dir := filepath.Join("..", "..", "internal", "reverse", "testdata")
		path := filepath.Join(dir, "sample-03.xmp")
		model := filepath.Join(dir, "mini.bin")
		out := filepath.Join(t.TempDir(), "card.np3")
		args := []string{"convert", path, "--to", "np3", "--output", out}
		for _, extra := range [][]string{
			{"--engine", "v3"}, {"--model", model}, {"--engine", "v3", "--model", path},
			{"--engine", "v3", "--model", model, "--flatten-curves"},
			{"--engine", "v3", "--model", model, "--to", "xmp"},
		} {
			stdout, err := exec.Command(exe, append(append(args, extra...), "--json")...).Output()
			var result ConversionResult
			if err == nil || json.Unmarshal(stdout, &result) != nil || result.Error == "" || result.Card != nil {
				t.Fatalf("unexpected v3 refusal: %v %s", err, stdout)
			}
			if _, err := os.Stat(out); !os.IsNotExist(err) {
				t.Fatal("refused conversion wrote output")
			}
		}
		args = append(args, "--engine", "v3", "--model", model)
		stdout, err := exec.Command(exe, append(args, "--json")...).Output()
		var result ConversionResult
		if err != nil || json.Unmarshal(stdout, &result) != nil || !result.Success || result.Card == nil ||
			result.Card.WhiteBalance != "As shot" || result.Card.Kelvin != 0 || result.Card.EVThirds != 0 || result.Card.ActiveDLighting != "As shot" {
			t.Fatalf("v3 JSON: %v %s", err, stdout)
		}
		buf, err := os.ReadFile(out)
		if err != nil || !bytes.HasPrefix(buf, []byte("NCP\x00")) || !bytes.Contains(buf, []byte(result.Card.Name)) {
			t.Fatalf("v3 output mismatch: %v", err)
		}
		log, err := exec.Command(exe, append(args, "--overwrite")...).CombinedOutput()
		if err != nil {
			t.Fatal(err)
		}
		for _, part := range []string{"White balance  As shot", "0 EV", "Active D-Lighting  As shot", "They are part of the look", result.Card.Name} {
			if !bytes.Contains(log, []byte(part)) {
				t.Fatalf("missing %q in %s", part, log)
			}
		}
	})

	t.Run("v5 forward only", func(t *testing.T) {
		path := filepath.Join("..", "..", "internal", "converter", "testdata", "v5", "mixed-curve.np3")
		dest := filepath.Join(t.TempDir(), "result.xmp")
		cmd := exec.Command(exe, "convert", path, "--to", "xmp", "--engine", "v5", "--output", dest, "--json")
		stdout, err := cmd.Output()
		var result ConversionResult
		if err != nil || json.Unmarshal(stdout, &result) != nil || !result.Success {
			t.Fatalf("v5 CLI: %v %s", err, stdout)
		}
		packet, err := os.ReadFile(dest)
		if err != nil || !bytes.Contains(packet, []byte("crs:Table_")) {
			t.Fatalf("missing v5 Look: %v", err)
		}
		bad := filepath.Join(t.TempDir(), "bad.np3")
		if err := exec.Command(exe, "convert", dest, "--to", "np3", "--engine", "v5", "--flatten-curves", "--output", bad).Run(); err == nil {
			t.Fatal("accepted v5 reverse with other options")
		}
		if _, err := os.Stat(bad); !os.IsNotExist(err) {
			t.Fatal("wrote refused conversion")
		}
	})

	t.Run("default color matching", func(t *testing.T) {
		dir := t.TempDir()
		look := filepath.Join("..", "..", "internal", "reverse", "testdata", "v5-0.xmp")
		convert := func(input, name string, extra ...string) (ConversionResult, []byte) {
			t.Helper()
			out := filepath.Join(dir, name)
			stdout, err := exec.Command(exe, append([]string{"convert", input, "--to", "np3", "--output", out, "--json"}, extra...)...).Output()
			var result ConversionResult
			if err != nil || json.Unmarshal(stdout, &result) != nil || !result.Success {
				t.Fatalf("%s: %v %s", name, err, stdout)
			}
			data, err := os.ReadFile(out)
			if err != nil {
				t.Fatal(err)
			}
			return result, data
		}
		matched, np3 := convert(look, "default.np3")
		explicit, same := convert(look, "v5.np3", "--engine", "v5")
		if matched.Card == nil || explicit.Card == nil || *matched.Card != *explicit.Card || !bytes.Equal(np3, same) {
			t.Fatal("the default should be v5 with the built-in model")
		}
		input, err := os.ReadFile(look)
		if err != nil {
			t.Fatal(err)
		}
		want, err := converter.Convert(input, "xmp", "np3")
		if classic, got := convert(look, "classic.np3", "--engine", "classic"); err != nil || classic.Card != nil || !bytes.Equal(got, want) {
			t.Fatal("classic should keep the setting by setting conversion")
		}
		// v5 rejects a setting it can't read.
		invalid := filepath.Join(dir, "invalid.xmp")
		input = bytes.Replace(input, []byte("crs:Name="), []byte(`crs:ConvertToGrayscale="unknown" crs:Name=`), 1)
		if err := os.WriteFile(invalid, input, 0o644); err != nil {
			t.Fatal(err)
		}
		if exec.Command(exe, "convert", invalid, "--to", "np3", "--engine", "v5", "--output", filepath.Join(dir, "no.np3")).Run() == nil {
			t.Fatal("explicit v5 should not fall back")
		}
		fallback, got := convert(invalid, "invalid.np3")
		want, err = converter.Convert(input, "xmp", "np3")
		if err != nil || fallback.Card != nil || !bytes.Equal(got, want) || len(fallback.Warnings) == 0 || !strings.HasPrefix(fallback.Warnings[0], classicNotice) {
			t.Fatalf("expected a classic fallback with a reason: %+v", fallback)
		}
		// A file made from an NP3 setting by setting goes back to the same settings.
		site := filepath.Join("..", "..", "web", "static", "looks", "Meadow.np3")
		edited := filepath.Join(dir, "Meadow.xmp")
		if log, err := exec.Command(exe, "convert", site, "--to", "xmp", "--engine", "classic", "--output", edited).CombinedOutput(); err != nil {
			t.Fatalf("%v: %s", err, log)
		}
		back, got := convert(edited, "Meadow.np3")
		if back.Card != nil {
			t.Fatalf("expected the settings to be copied: %+v", back)
		}
		original, err := os.ReadFile(site)
		if err != nil {
			t.Fatal(err)
		}
		a, err := np3format.Parse(original)
		if err != nil {
			t.Fatal(err)
		}
		b, err := np3format.Parse(got)
		if err != nil {
			t.Fatal(err)
		}
		if a.Saturation != b.Saturation || a.Red.Hue != b.Red.Hue || a.Green.Saturation != b.Green.Saturation ||
			!reflect.DeepEqual(a.PointCurve, b.PointCurve) || !reflect.DeepEqual(a.ColorGrading, b.ColorGrading) {
			t.Fatalf("Meadow changed on the way back:\n%+v\n%+v", a, b)
		}
	})

	t.Run("default Lightroom look", func(t *testing.T) {
		dir := t.TempDir()
		run := func(input, name string, extra ...string) ([]byte, string, error) {
			t.Helper()
			out := filepath.Join(dir, name)
			log, err := exec.Command(exe, append([]string{"convert", input, "--to", strings.TrimPrefix(filepath.Ext(name), "."), "--output", out}, extra...)...).CombinedOutput()
			data, readErr := os.ReadFile(out)
			if (err == nil) != (readErr == nil) {
				t.Fatalf("%s: %v, %v: %s", name, err, readErr, log)
			}
			return data, string(log), err
		}
		look := filepath.Join("..", "..", "web", "static", "looks", "Meadow.np3")
		data, err := os.ReadFile(look)
		if err != nil {
			t.Fatal(err)
		}
		want, err := converter.ConvertWithOptions(data, "np3", "xmp", converter.ConvertOptions{Engine: converter.EngineV5})
		if err != nil {
			t.Fatal(err)
		}
		if got, log, err := run(look, "default.xmp"); err != nil || !bytes.Equal(got, want) {
			t.Fatalf("the default should be v5: %v: %s", err, log)
		}
		if got, log, err := run(look, "classic.xmp", "--engine", "classic"); err != nil || bytes.Contains(got, []byte("Table_")) {
			t.Fatalf("classic should not write a table: %v: %s", err, log)
		}
		// Not a Flexible Color control.
		old := filepath.Join("..", "..", "internal", "formats", "np3", "testdata", "curve_tests", "CLI_synthetic_look.np3")
		fallback, log, err := run(old, "old.xmp")
		plain, _, plainErr := run(old, "plain.xmp", "--engine", "classic")
		if err != nil || plainErr != nil || !bytes.Equal(fallback, plain) || !strings.Contains(log, lookNotice) {
			t.Fatalf("expected a classic fallback with a reason: %v: %s", err, log)
		}
		for _, engine := range []string{"default", "classic", "v5"} {
			if _, log, err := run(filepath.Join(dir, "default.xmp"), "back.np3", "--engine", engine); err == nil || !strings.Contains(log, tableError) {
				t.Fatalf("%s should refuse a preset with a color table: %s", engine, log)
			}
		}
	})

	t.Run("batch raw transfer", func(t *testing.T) {
		dir := t.TempDir()
		log, err := exec.Command(exe, "batch", input, "--to", "xmp", "--output-dir", dir, "--xmp-raw-stat-transfer").CombinedOutput()
		if err != nil {
			t.Fatalf("%v: %s", err, log)
		}
		got, err := os.ReadFile(filepath.Join(dir, "bi0-curve-offset.xmp"))
		if err != nil {
			t.Fatal(err)
		}
		want, err := converter.ConvertWithOptions(source, "np3", "xmp", converter.ConvertOptions{DisableXMPVisualCalibration: true})
		if err != nil || !bytes.Equal(got, want) {
			t.Fatalf("batch raw transfer mismatch: %v", err)
		}
	})

	t.Run("batch warnings", func(t *testing.T) {
		file := filepath.Join("testdata", "xmp", "preset-1.xmp")
		cmd := exec.Command(exe, "batch", file, "--to", "np3", "--engine", "classic", "--output-dir", t.TempDir(), "--json")
		var stderr strings.Builder
		cmd.Stderr = &stderr
		stdout, err := cmd.Output()
		var result BatchResult
		if err != nil || json.Unmarshal(stdout, &result) != nil || result.SuccessCount != 1 || len(result.Results) != 1 || len(result.Results[0].Warnings) == 0 {
			t.Fatalf("expected batch JSON with warnings: %v, %s, %s", err, stdout, stderr.String())
		}
		for _, warning := range result.Results[0].Warnings {
			if !strings.Contains(stderr.String(), file+": "+warning) || !strings.Contains(warning, "NP3 conversion warning") {
				t.Fatalf("missing file-specific warning: %s", stderr.String())
			}
		}
	})
}
