package xmp

import (
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

// Recipe writes crs:Name as an attribute, so its own presets must read back with their name.
func TestGeneratedNameRoundTrips(t *testing.T) {
	data, err := Generate(&models.UniversalRecipe{Name: "Daylight Rich"})
	if err != nil {
		t.Fatal(err)
	}
	recipe, err := Parse(data)
	if err != nil {
		t.Fatal(err)
	}
	if recipe.Name != "Daylight Rich" {
		t.Fatalf("name = %q, want %q", recipe.Name, "Daylight Rich")
	}
}
