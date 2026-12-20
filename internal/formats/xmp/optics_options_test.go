package xmp

import (
	"bytes"
	"regexp"
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

func TestExplicitAdobeOpticsIndependentAndDefaultUnchanged(t *testing.T) {
	recipe := &models.UniversalRecipe{
		Name: "Native Nikon source", CameraProfileName: "Camera Flexible Color",
		Contrast: 25, Sharpness: 30,
	}
	baseline, err := Generate(recipe)
	if err != nil {
		t.Fatal(err)
	}
	unset, err := GenerateWithOptions(recipe, GenerateOptions{})
	if err != nil || !bytes.Equal(baseline, unset) {
		t.Fatal("empty options changed the original XMP bytes", err)
	}
	for _, flag := range []string{"AutoLateralCA", "LensProfileEnable"} {
		if bytes.Contains(baseline, []byte("crs:"+flag+"=")) {
			t.Fatalf("default XMP added an Adobe optical option %s", flag)
		}
	}
	on, off := true, false
	tests := []struct {
		name string
		opt  GenerateOptions
		ca   string
		lens string
	}{
		{"none", GenerateOptions{}, "", ""},
		{"ca-only", GenerateOptions{AutoLateralCA: &on}, "1", ""},
		{"lens-only", GenerateOptions{LensProfileEnable: &on}, "", "1"},
		{"both", GenerateOptions{AutoLateralCA: &on, LensProfileEnable: &on}, "1", "1"},
		{"off", GenerateOptions{AutoLateralCA: &off, LensProfileEnable: &off}, "0", "0"},
		{"mixed", GenerateOptions{AutoLateralCA: &off, LensProfileEnable: &on}, "0", "1"},
	}
	strip := regexp.MustCompile("(?m)^[ \\t]*crs:(AutoLateralCA|LensProfileEnable)=\"[01]\"\\r?\\n")
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			generated, err := GenerateWithOptions(recipe, tt.opt)
			if err != nil {
				t.Fatal(err)
			}
			for attr, expected := range map[string]string{
				"AutoLateralCA": tt.ca, "LensProfileEnable": tt.lens,
			} {
				prefix := []byte("crs:" + attr + "=\"")
				switch {
				case expected == "":
					if bytes.Count(generated, prefix) != 0 {
						t.Fatalf("unexpected Adobe attribute %s", attr)
					}
				case bytes.Count(generated, prefix) != 1 ||
					!bytes.Contains(generated, []byte("crs:"+attr+"=\""+expected+"\"")):
					t.Fatalf("wrong Adobe optics value %s=%q", attr, expected)
				}
			}
			if without := strip.ReplaceAll(generated, nil); !bytes.Equal(without, baseline) {
				t.Fatal("optical options changed unrelated XMP parameters")
			}
			if _, err := Parse(generated); err != nil {
				t.Fatal("XMP with explicit optics was not parseable", err)
			}
		})
	}
	if recipe.Name != "Native Nikon source" || recipe.Contrast != 25 || recipe.Sharpness != 30 {
		t.Fatal("generator mutated Nikon source recipe")
	}
}
