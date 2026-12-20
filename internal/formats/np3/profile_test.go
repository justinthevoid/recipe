package np3

import (
	"testing"
)

// Custom Picture Controls distributed via Nikon Imaging Cloud are always
// built on the Flexible Color PC — the preset name is not authoritative and
// must never drive Adobe profile selection. Every NP3 we parse should emit
// "Camera Flexible Color" in the resulting XMP, regardless of name.
func TestCameraProfileAlwaysFlexibleColor(t *testing.T) {
	names := []string{
		"My Preset",
		"Nikon Neutral 01",
		"Flat Profile",
		"BW Mono",
		"Portrait Soft",
		"Landscape Vivid",
		"Super Vivid",
		"nEuTrAl",
		"Day's End",
	}

	for _, name := range names {
		t.Run(name, func(t *testing.T) {
			data := make([]byte, 480)
			copy(data[0:], []byte{'N', 'C', 'P'})
			copy(data[20:], []byte(name))

			recipe, err := Parse(data)
			if err != nil {
				t.Fatalf("Parse failed: %v", err)
			}

			if got, want := recipe.CameraProfileName, "Camera Flexible Color"; got != want {
				t.Errorf("CameraProfileName = %q, want %q", got, want)
			}
		})
	}
}
