package main

import (
	"bytes"
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/converter"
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
		cmd := exec.Command(exe, "batch", file, "--to", "np3", "--output-dir", t.TempDir(), "--json")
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
