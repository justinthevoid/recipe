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

// Shared with crates/recipe-core/tests/boundaries.rs so Go and Rust stay in step.
func TestNameAttributeIsBoundToCRSAndFoldsWhitespace(t *testing.T) {
	element := `<crs:Name><rdf:Alt><rdf:li xml:lang="x-default">Element</rdf:li></rdf:Alt></crs:Name>`
	for _, c := range []struct{ attrs, children, want string }{
		{`xmlns:other="urn:x" other:Name="Other" crs:Name="Recipe"`, "", "Recipe"},
		{`xmlns:other="urn:x" crs:Name="Recipe" other:Name="Other"`, "", "Recipe"},
		{`xmlns:other="urn:x" other:Name="Other"`, "", ""},
		{"crs:Name=\"Foo\nBar\"", "", "Foo Bar"},
		{`crs:Name="Foo&#10;Bar"`, "", "Foo Bar"},
		{`crs:Name=" Foo&#9;Bar "`, "", "Foo Bar"},
		{`crs:Name="Attribute"`, element, "Element"},
	} {
		packet := `<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/">
 <rdf:RDF><rdf:Description ` + c.attrs + `>` + c.children + `</rdf:Description></rdf:RDF></x:xmpmeta>`
		recipe, err := Parse([]byte(packet))
		if err != nil {
			t.Fatalf("%s: %v", c.attrs, err)
		}
		if recipe.Name != c.want {
			t.Errorf("%s: name = %q, want %q", c.attrs, recipe.Name, c.want)
		}
	}
}
