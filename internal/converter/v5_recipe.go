package converter

import (
	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/formats/xmp"
	"github.com/justinthevoid/recipe/internal/models"
)

// GenerateV5 exports the look representable by the existing NP3 writer.
// Quantization, curve priority and unsupported fields are identical to
// generating a Flexible Color NP3 first. Keep the full recipe for editing.
func GenerateV5(recipe *models.UniversalRecipe) ([]byte, error) {
	// Reject invalid wheels before the NP3 writer can clamp or discard them.
	if recipe != nil {
		if err := recipe.ValidateGradingForLUT(); err != nil {
			return nil, &ConversionError{Operation: "generate", Format: FormatNP3, Cause: err}
		}
	}
	data, err := np3.Generate(recipe)
	if err != nil {
		return nil, &ConversionError{Operation: "generate", Format: FormatNP3, Cause: err}
	}
	return ConvertWithOptions(data, FormatNP3, FormatXMP, ConvertOptions{Engine: EngineV5})
}

// GenerateV5FromCanonicalXMP requires the four canonical Adobe grading
// attributes, including explicit zeros. It never falls back to legacy aliases.
func GenerateV5FromCanonicalXMP(data []byte) ([]byte, error) {
	recipe, err := xmp.ParseWithOptions(data, xmp.ParseOptions{CanonicalColorGrading: true})
	if err != nil {
		return nil, &ConversionError{Operation: "parse", Format: FormatXMP, Cause: err}
	}
	return GenerateV5(recipe)
}
