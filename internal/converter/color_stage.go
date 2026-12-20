package converter

import "github.com/justinthevoid/recipe/internal/models"

// applyColorStageSoftCalibration keeps automatic tone adjustments and halves
// HSL hue offsets for recipes with basic tone adjustments and no curves.
func applyColorStageSoftCalibration(recipe *models.UniversalRecipe) (bool, string) {
	if ok, reason := applyXMPVisualCalibration(recipe, XMPVisualCalibrationAuto); !ok {
		return false, reason
	}
	if !hasColorStageCurves(recipe) && !hasColorStageParametricCurve(recipe) && basicToneMagnitude(recipe) > 0 {
		adjustments := []*models.ColorAdjustment{
			&recipe.Red, &recipe.Orange, &recipe.Yellow, &recipe.Green,
			&recipe.Aqua, &recipe.Blue, &recipe.Purple, &recipe.Magenta,
		}
		for _, adjustment := range adjustments {
			adjustment.Hue = scaleSigned(adjustment.Hue, 0.5)
		}
		return true, ""
	}
	if colorStageMasterCurve(recipe) {
		// The generator emits refinement0. Do not alter hue or curve points.
		return true, ""
	}
	return false, "XMP color-stage-soft selector did not match; current auto calibration retained"
}

func hasColorStageCurves(recipe *models.UniversalRecipe) bool {
	return len(recipe.PointCurve) != 0 || len(recipe.PointCurveRed) != 0 ||
		len(recipe.PointCurveGreen) != 0 || len(recipe.PointCurveBlue) != 0
}

func colorStageMasterCurve(recipe *models.UniversalRecipe) bool {
	if recipe == nil || hasColorStageParametricCurve(recipe) || basicToneMagnitude(recipe) != 0 || len(recipe.PointCurve) < 2 ||
		len(recipe.PointCurveRed) != 0 || len(recipe.PointCurveGreen) != 0 || len(recipe.PointCurveBlue) != 0 {
		return false
	}
	for _, point := range recipe.PointCurve {
		if point.Input != point.Output {
			return true
		}
	}
	return false
}

func hasColorStageParametricCurve(recipe *models.UniversalRecipe) bool {
	return recipe.ToneCurveShadows != 0 || recipe.ToneCurveDarks != 0 ||
		recipe.ToneCurveLights != 0 || recipe.ToneCurveHighlights != 0
}
