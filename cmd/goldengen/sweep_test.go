package main

import (
	"reflect"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/xmp"
)

func TestSweepCoversEverySetting(t *testing.T) {
	covered := map[string]bool{"CameraProfile": true, "ToneCurve": true} // They have no range. The texts and curves below cover them.
	for _, s := range sweepSettings() {
		if covered[s.Name] {
			t.Errorf("%s is swept twice", s.Name)
		}
		covered[s.Name] = true
	}
	description := reflect.TypeFor[xmp.Description]()
	for i := range description.NumField() {
		name, attribute := strings.CutSuffix(description.Field(i).Tag.Get("xml"), ",attr")
		if attribute && !covered[name] {
			t.Errorf("%s is not swept", name)
		}
	}
}
