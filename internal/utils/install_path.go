package utils

import (
	"fmt"
	"os"
	"path/filepath"
	"runtime"
)

// LightroomProfilesDir returns the per-preset install directory for camera
// profiles. The directory is NOT created by this function — callers are
// responsible for os.MkdirAll when they are ready to write.
//
// Paths match Adobe's Camera Raw profile search:
//
//   - Windows: %APPDATA%\Adobe\CameraRaw\CameraProfiles\Recipe\<preset>\
//   - macOS:   $HOME/Library/Application Support/Adobe/CameraRaw/CameraProfiles/Recipe/<preset>/
//   - linux:   unsupported — Lightroom Classic is not distributed for linux.
//
// The final directory component is sanitized even for direct callers.
func LightroomProfilesDir(presetName string) (string, error) {
	presetName = SanitizePresetName(presetName)
	switch runtime.GOOS {
	case "windows":
		appData := os.Getenv("APPDATA")
		if appData == "" {
			return "", fmt.Errorf("APPDATA environment variable is not set")
		}
		return filepath.Join(appData, "Adobe", "CameraRaw", "CameraProfiles", "Recipe", presetName), nil
	case "darwin":
		home, err := os.UserHomeDir()
		if err != nil {
			return "", fmt.Errorf("cannot resolve home directory: %w", err)
		}
		return filepath.Join(home, "Library", "Application Support", "Adobe", "CameraRaw", "CameraProfiles", "Recipe", presetName), nil
	default:
		return "", fmt.Errorf("Lightroom profile install-target unsupported on %s", runtime.GOOS)
	}
}
