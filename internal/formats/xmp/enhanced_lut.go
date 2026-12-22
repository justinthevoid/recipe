package xmp

import (
	"bytes"
	"crypto/sha256"
	"encoding/xml"
	"fmt"
	"math"
	"strings"

	"github.com/justinthevoid/recipe/internal/models"
)

func validateEnhancedRecipe(recipe *models.UniversalRecipe) error {
	if recipe == nil {
		return &ConversionError{Operation: "generate", Format: "xmp-lut", Cause: fmt.Errorf("recipe is nil")}
	}
	if math.IsNaN(recipe.Exposure) || math.IsInf(recipe.Exposure, 0) {
		return &ConversionError{Operation: "generate", Format: "xmp-lut", Field: "Exposure", Cause: fmt.Errorf("exposure must be finite")}
	}
	return validateRecipe(recipe)
}

func marshalTable(doc *xmpDocWrapper, id, payload string) ([]byte, error) {
	packet, err := xml.MarshalIndent(doc, "", "  ")
	if err != nil {
		return nil, err
	}
	// Camera Raw reads the literal attribute text. encoding/xml escapes
	// apostrophes to &#39; even in double quotes, corrupting Base85 for
	// that reader. Fill only this generated slot after normal XML escaping.
	if strings.ContainsAny(payload, "\"<&\r\n\t") {
		return nil, fmt.Errorf("RGBTable contains unsafe XML attribute bytes")
	}
	slot := []byte(" crs:Table_" + id + "=\"\"")
	pos := bytes.Index(packet, slot)
	if pos < 0 {
		return nil, fmt.Errorf("RGBTable attribute missing")
	}
	pos += len(slot) - 1
	out := make([]byte, 0, len(xml.Header)+len(packet)+len(payload)+1)
	out = append(out, xml.Header...)
	out = append(out, packet[:pos]...)
	out = append(out, payload...)
	return append(out, packet[pos:]...), nil
}

// Leave the table slot empty for marshalTable to fill.
func tableAttributes(id string) []xml.Attr {
	return []xml.Attr{
		{Name: xml.Name{Local: "crs:Table_" + id}},
		// Explicitly unrestricted; the named camera base is resolved per target.
		{Name: xml.Name{Local: "crs:CameraModelRestriction"}, Value: ""},
	}
}

func enhancedProfileUUID(name, base, table, temperature string) string {
	// Length-delimited identity for the enhanced helper only. Ordinary exports
	// retain their existing identity policy. Table changes invalidate this ID.
	identity := sha256.Sum256([]byte(fmt.Sprintf("%q|%q|%q|%q", name, base, table, temperature)))
	return fmt.Sprintf("%X", identity[:16])
}

func resetBakedLUTAdjustments(d *descriptionWrapper) {
	// Neutralize only operations actually baked by lut.applyColorTransform.
	// Explicit zeros prevent a preset from inheriting an old adjustment value.
	d.Exposure2012 = "0.00"
	d.Contrast2012 = "0"
	d.Highlights2012 = "0"
	d.Shadows2012 = "0"
	d.Whites2012 = "0"
	d.Blacks2012 = "0"
	d.Saturation = "0"
	d.HueAdjustmentRed = "0"
	d.SaturationAdjustmentRed = "0"
	d.LuminanceAdjustmentRed = "0"
	d.HueAdjustmentOrange = "0"
	d.SaturationAdjustmentOrange = "0"
	d.LuminanceAdjustmentOrange = "0"
	d.HueAdjustmentYellow = "0"
	d.SaturationAdjustmentYellow = "0"
	d.LuminanceAdjustmentYellow = "0"
	d.HueAdjustmentGreen = "0"
	d.SaturationAdjustmentGreen = "0"
	d.LuminanceAdjustmentGreen = "0"
	d.HueAdjustmentAqua = "0"
	d.SaturationAdjustmentAqua = "0"
	d.LuminanceAdjustmentAqua = "0"
	d.HueAdjustmentBlue = "0"
	d.SaturationAdjustmentBlue = "0"
	d.LuminanceAdjustmentBlue = "0"
	d.HueAdjustmentPurple = "0"
	d.SaturationAdjustmentPurple = "0"
	d.LuminanceAdjustmentPurple = "0"
	d.HueAdjustmentMagenta = "0"
	d.SaturationAdjustmentMagenta = "0"
	d.LuminanceAdjustmentMagenta = "0"
	d.ColorGradeHighlightHue = "0"
	d.ColorGradeHighlightSat = "0"
	d.ColorGradeHighlightLum = "0"
	d.ColorGradeMidtoneHue = "0"
	d.ColorGradeMidtoneSat = "0"
	d.ColorGradeMidtoneLum = "0"
	d.ColorGradeShadowHue = "0"
	d.ColorGradeShadowSat = "0"
	d.ColorGradeShadowLum = "0"
	// Non-LUT operations (white balance, sharpening, grain, custom curves and
	// legacy split toning) remain separate. Adobe stage ordering is not implied.
}
