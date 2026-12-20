package utils

import "testing"

func TestSanitizePresetName(t *testing.T) {
	cases := []struct {
		in, want string
	}{
		{"Day's End", "Day_s_End"},
		{"Nikon Z 8", "Nikon_Z_8"},
		{"Nikon Z 5 2 Camera Flexible Color v2", "Nikon_Z_5_2_Camera_Flexible_Color_v2"},
		{"simple", "simple"},
		{"CON.txt", "unnamed"},
		{"nul.XMP", "unnamed"},
		{"COM1.foo", "unnamed"},
		{"lPt9.x", "unnamed"},
		{"prn.. ", "unnamed"},
		{"AuX .xmp", "unnamed"},
		{"NUL.a.b. ", "unnamed"},
		{"COM0.foo", "COM0.foo"},
		{"LPT10.x", "LPT10.x"},
		{"CONtrast.xmp", "CONtrast.xmp"},
		{"with.dot-and_underscore", "with.dot-and_underscore"},
		{"   leading and trailing   ", "leading_and_trailing"},
		{"a   b", "a_b"},
		{"", "unnamed"},
		{"!!!", "unnamed"},
		{"..", "unnamed"}, {"a___b.", "a_b"},
		{"日本語", "unnamed"},
		{"mixed日本ascii", "mixed_ascii"},
	}
	for _, c := range cases {
		if got := SanitizePresetName(c.in); got != c.want {
			t.Errorf("SanitizePresetName(%q) = %q, want %q", c.in, got, c.want)
		}
	}
}
