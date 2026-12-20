package utils

import (
	"path/filepath"
	"strings"
)

// SanitizePresetName maps an arbitrary preset or body name to a string that is
// safe to use as a filesystem path component on every supported platform
// (Windows, macOS, linux).
//
// Rule: any character outside [A-Za-z0-9._-] is replaced with '_', runs of
// '_' are collapsed to a single '_', and leading/trailing '_' are trimmed.
// Space is intentionally NOT in the allowed set — "Day's End" becomes
// "Day_s_End", not "Day_s End".
//
// Trailing dots are removed. Empty and platform-reserved names become
// "unnamed".
func SanitizePresetName(name string) string {
	var b strings.Builder
	b.Grow(len(name))
	prevUnderscore := false
	for _, r := range name {
		allowed := (r >= 'A' && r <= 'Z') ||
			(r >= 'a' && r <= 'z') ||
			(r >= '0' && r <= '9') ||
			r == '.' || r == '-'
		if allowed {
			b.WriteRune(r)
			prevUnderscore = false
			continue
		}
		if !prevUnderscore {
			b.WriteByte('_')
			prevUnderscore = true
		}
	}
	s := strings.TrimRight(strings.Trim(b.String(), "_"), ".")
	if s == "" || !filepath.IsLocal(s) || reservedWindowsStem(name) || reservedWindowsStem(s) {
		return "unnamed"
	}
	return s
}

// Presets may be created on one platform and installed on another. Check
// before and after sanitizing because spaces become underscores.
func reservedWindowsStem(name string) bool {
	stem, _, _ := strings.Cut(name, ".")
	stem = strings.ToUpper(strings.TrimRight(stem, " "))
	switch stem {
	case "CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$":
		return true
	}
	return len(stem) == 4 && (stem[:3] == "COM" || stem[:3] == "LPT") &&
		stem[3] >= '1' && stem[3] <= '9'
}
