package np3

import (
	"os"
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

// The name has its own 20-byte slot. Reading past it picked up a stray space from the parameters.
func TestNameStaysInItsSlot(t *testing.T) {
	data, err := Generate(&models.UniversalRecipe{Name: "Sorbet"})
	if err != nil {
		t.Fatal(err)
	}
	fixture, err := os.ReadFile("testdata/curve_tests/CLI_synthetic_look.np3")
	if err != nil {
		t.Fatal(err)
	}
	for want, file := range map[string][]byte{"Sorbet": data, "Recipe synthetic 06": fixture} {
		recipe, err := Parse(file)
		if err != nil {
			t.Fatal(err)
		}
		if recipe.Name != want {
			t.Fatalf("name = %q, want %q", recipe.Name, want)
		}
	}
}
