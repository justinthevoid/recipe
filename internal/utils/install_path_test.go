package utils

import (
	"runtime"
	"strings"
	"testing"
)

func TestLightroomProfilesDir(t *testing.T) {
	dir, err := LightroomProfilesDir("Day_s_End")
	switch runtime.GOOS {
	case "windows":
		if err != nil {
			t.Fatalf("unexpected error on windows: %v", err)
		}
		if !strings.Contains(dir, "Adobe") || !strings.Contains(dir, "CameraProfiles") ||
			!strings.Contains(dir, "Recipe") || !strings.HasSuffix(dir, "Day_s_End") {
			t.Fatalf("windows path malformed: %q", dir)
		}
	case "darwin":
		if err != nil {
			t.Fatalf("unexpected error on darwin: %v", err)
		}
		if !strings.Contains(dir, "Library/Application Support/Adobe/CameraRaw/CameraProfiles/Recipe") ||
			!strings.HasSuffix(dir, "Day_s_End") {
			t.Fatalf("darwin path malformed: %q", dir)
		}
	default:
		if err == nil {
			t.Fatalf("expected error on %s, got dir %q", runtime.GOOS, dir)
		}
		if !strings.Contains(err.Error(), "unsupported on "+runtime.GOOS) {
			t.Fatalf("unexpected error message on %s: %v", runtime.GOOS, err)
		}
	}
}
