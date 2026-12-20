package xmp

import (
	"bytes"
	"encoding/json"
	"reflect"
	"regexp"
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

func TestExplicitCurveRefinementPreservesDefaultAndCurve(t *testing.T) {
	recipe := &models.UniversalRecipe{PointCurve: []models.ToneCurvePoint{{Input: 0, Output: 8}, {Input: 128, Output: 140}, {Input: 255, Output: 255}}}
	baseline, err := Generate(recipe)
	if err != nil {
		t.Fatal(err)
	}
	if bytes.Contains(baseline, []byte("CurveRefineSaturation")) {
		t.Fatal("default gained a new Adobe setting")
	}
	zero := 0
	candidate, err := GenerateWithOptions(recipe, GenerateOptions{CurveRefineSaturation: &zero})
	if err != nil {
		t.Fatal(err)
	}
	line := []byte(`crs:CurveRefineSaturation="0"`)
	if bytes.Count(candidate, line) != 1 {
		t.Fatal("explicit zero omitted or duplicated")
	}
	// Remove precisely the one new attribute, then compare all other XML.
	without := regexp.MustCompile(`(?m)^[\t ]*crs:CurveRefineSaturation="0"\r?\n`).ReplaceAll(candidate, nil)
	if !bytes.Equal(without, baseline) {
		t.Fatal("refinement option changed other generated XML")
	}
	parsed, err := Parse(candidate)
	if err != nil || parsed.XMPPointCurveRefineSaturation == nil || *parsed.XMPPointCurveRefineSaturation != 0 {
		t.Fatal("explicit zero lost on XMP parse", err)
	}
	serialized, err := json.Marshal(parsed)
	if err != nil {
		t.Fatal(err)
	}
	var restored models.UniversalRecipe
	if err := json.Unmarshal(serialized, &restored); err != nil {
		t.Fatal(err)
	}
	if restored.XMPPointCurveRefineSaturation == nil || *restored.XMPPointCurveRefineSaturation != 0 {
		t.Fatal("explicit zero lost on JSON round trip")
	}
	regenerated, err := Generate(&restored)
	if err != nil || bytes.Count(regenerated, line) != 1 || !reflect.DeepEqual(parsed.PointCurve, restored.PointCurve) {
		t.Fatal("refinement/curve lost on regeneration", err)
	}
	for _, value := range []string{"-1", "101", "bad"} {
		invalid := bytes.Replace(candidate, line, []byte(`crs:CurveRefineSaturation="`+value+`"`), 1)
		if _, err := Parse(invalid); err == nil {
			t.Fatalf("accepted invalid parsed refinement%q", value)
		}
	}
	hundred := 100
	explicit, err := GenerateWithOptions(&restored, GenerateOptions{CurveRefineSaturation: &hundred})
	if err != nil || !bytes.Contains(explicit, []byte(`crs:CurveRefineSaturation="100"`)) || *restored.XMPPointCurveRefineSaturation != 0 {
		t.Fatal("explicit override failed or mutated source", err)
	}
	for _, invalid := range []int{-1, 101} {
		if _, err := GenerateWithOptions(recipe, GenerateOptions{CurveRefineSaturation: &invalid}); err == nil {
			t.Fatalf("accepted invalid refinement%d", invalid)
		}
	}
	if _, err := GenerateWithOptions(&models.UniversalRecipe{}, GenerateOptions{CurveRefineSaturation: &zero}); err == nil {
		t.Fatal("accepted refinement without a master curve")
	}
	override, err := GenerateWithCameraProfile(recipe, "Camera Standard")
	if err != nil {
		t.Fatal(err)
	}
	combined, err := GenerateWithOptions(recipe, GenerateOptions{CameraProfileOverride: "Camera Standard"})
	if err != nil || !bytes.Equal(override, combined) {
		t.Fatal("camera-profile wrapper behavior changed", err)
	}
}

func TestRecipeCurveRefinementRequiresEmittedMasterCurve(t *testing.T) {
	zero := 0
	for name, recipe := range map[string]*models.UniversalRecipe{
		"absent":     {},
		"invalid":    {PointCurve: []models.ToneCurvePoint{{Input: 60, Output: 60}, {Input: 30, Output: 20}}},
		"parametric": {ToneCurveShadows: 10, PointCurve: []models.ToneCurvePoint{{Input: 0}, {Input: 255, Output: 255}}},
	} {
		t.Run(name, func(t *testing.T) {
			recipe.XMPPointCurveRefineSaturation = &zero
			if out, err := Generate(recipe); err == nil || out != nil {
				t.Fatalf("generated %d bytes with refinement but no master curve", len(out))
			}
		})
	}
}
