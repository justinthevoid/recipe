package models

import "fmt"

// ValidateGradingForLUT also checks the legacy Split Toning fields before
// the NP3 writer scales saturation or merges them into the grading wheels.
func (r *UniversalRecipe) ValidateGradingForLUT() error {
	if err := r.ColorGrading.ValidateForLUT(); err != nil {
		return err
	}
	split := ColorGrading{
		Highlights: ColorGradingZone{Hue: r.SplitHighlightHue, Chroma: r.SplitHighlightSaturation},
		Shadows:    ColorGradingZone{Hue: r.SplitShadowHue, Chroma: r.SplitShadowSaturation},
		Balance:    r.SplitBalance,
	}
	return split.ValidateForLUT()
}

// ValidateForLUT checks the unsigned saturation used by the v3 and v5
// predictors. Legacy Nikon recipes can still carry signed chroma.
func (g *ColorGrading) ValidateForLUT() error {
	if g == nil {
		return nil
	}
	for _, z := range []struct {
		name string
		ColorGradingZone
	}{{"highlights", g.Highlights}, {"midtone", g.Midtone}, {"shadows", g.Shadows}} {
		if err := ValidateColorGradingHue(z.Hue); err != nil {
			return fmt.Errorf("%s: %w", z.name, err)
		}
		if z.Chroma < 0 || z.Chroma > 100 {
			return fmt.Errorf("%s: color grading saturation must be 0-100, got %d", z.name, z.Chroma)
		}
		if err := ValidateColorGradingBrightness(z.Brightness); err != nil {
			return fmt.Errorf("%s: %w", z.name, err)
		}
	}
	if err := ValidateColorGradingBlending(g.Blending); err != nil {
		return err
	}
	return ValidateColorGradingBalance(g.Balance)
}
