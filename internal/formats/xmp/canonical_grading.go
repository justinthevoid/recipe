package xmp

import (
	"bytes"
	"encoding/xml"
	"fmt"
	"io"
	"slices"
	"strings"

	"github.com/justinthevoid/recipe/internal/models"
)

// The three-way grade owns Adobe's shared slots whenever it is present.
func validateGradingExport(recipe *models.UniversalRecipe) error {
	cg := recipe.ColorGrading
	if err := validateCanonicalColorGrading(cg, "generate"); err != nil {
		return err
	}
	fields := []struct {
		name           string
		split, grading int
	}{
		{"SplitToningHighlightHue", recipe.SplitHighlightHue, cg.Highlights.Hue},
		{"SplitToningHighlightSaturation", recipe.SplitHighlightSaturation, cg.Highlights.Chroma},
		{"SplitToningShadowHue", recipe.SplitShadowHue, cg.Shadows.Hue},
		{"SplitToningShadowSaturation", recipe.SplitShadowSaturation, cg.Shadows.Chroma},
	}
	// UniversalRecipe's independent Split fields have no presence bits. The
	// explicit option permits their unused all-zero tuple. Any nonzero tuple
	// must agree in full, including zeros, before it may share the XML slots.
	hasSplit := false
	for _, field := range fields {
		hasSplit = hasSplit || field.split != 0
	}
	if hasSplit {
		for _, field := range fields {
			if field.split != field.grading {
				return &ConversionError{Operation: "generate", Format: "xmp", Field: field.name,
					Cause: fmt.Errorf("independent SplitToning value %d conflicts with canonical ColorGrading value %d", field.split, field.grading)}
			}
		}
	}

	if recipe.SplitBalance != 0 && recipe.SplitBalance != cg.Balance {
		return &ConversionError{Operation: "generate", Format: "xmp", Field: "SplitToningBalance", Cause: fmt.Errorf("independent balance conflicts with ColorGrading")}
	}
	return nil
}

func applyCanonicalColorGrading(desc *descriptionWrapper, cg *models.ColorGrading) {
	desc.SplitToningBalance = formatInt(cg.Balance)
	desc.SplitToningHighlightHue = formatInt(cg.Highlights.Hue)
	desc.SplitToningHighlightSaturation = formatInt(cg.Highlights.Chroma)
	desc.SplitToningShadowHue = formatInt(cg.Shadows.Hue)
	desc.SplitToningShadowSaturation = formatInt(cg.Shadows.Chroma)
}

// Older Recipe exports wrote four zero SplitToning placeholders alongside
// the real ColorGrade aliases. Partial packets still own each explicit zero.
func importCanonicalColorGrading(desc *Description, params *xmpParameters, strict bool) error {
	cg := params.colorGrading
	if cg == nil {
		cg = &models.ColorGrading{}
	}
	fields := []struct {
		name, raw, aliasName, aliasRaw string
		value                          int
		target                         *int
	}{
		{"SplitToningHighlightHue", desc.SplitToningHighlightHue, "ColorGradeHighlightHue", desc.ColorGradeHighlightHue, params.splitHighlightHue, &cg.Highlights.Hue},
		{"SplitToningHighlightSaturation", desc.SplitToningHighlightSaturation, "ColorGradeHighlightSat", desc.ColorGradeHighlightSat, params.splitHighlightSaturation, &cg.Highlights.Chroma},
		{"SplitToningShadowHue", desc.SplitToningShadowHue, "ColorGradeShadowHue", desc.ColorGradeShadowHue, params.splitShadowHue, &cg.Shadows.Hue},
		{"SplitToningShadowSaturation", desc.SplitToningShadowSaturation, "ColorGradeShadowSat", desc.ColorGradeShadowSat, params.splitShadowSaturation, &cg.Shadows.Chroma},
	}
	placeholders := !strict
	for _, field := range fields {
		placeholders = placeholders && field.raw != "" && field.value == 0
	}
	for _, field := range fields {
		if field.raw != "" {
			if !placeholders {
				*field.target = field.value
			}
			params.colorGrading = cg
		}
		if !strict {
			continue
		}
		if field.raw == "" {
			return &ConversionError{Operation: "parse", Format: "xmp", Field: field.name,
				Cause: fmt.Errorf("explicit canonical grading import requires all four highlight/shadow hue and saturation attributes")}
		}
		// Field presence, including an explicit "0", controls conflict checks.
		// Never replace a present alias by testing its numeric value for zero.
		if field.aliasRaw != "" {
			alias, err := parseInt(field.aliasRaw, field.aliasName)
			if err != nil {
				return err
			}
			if alias != field.value {
				return &ConversionError{Operation: "parse", Format: "xmp", Field: field.name,
					Cause: fmt.Errorf("canonical value %d conflicts with %s value %d", field.value, field.aliasName, alias)}
			}
		}
	}
	if desc.SplitToningBalance != "" {
		cg.Balance = params.splitBalance
		params.colorGrading = cg
	}
	if params.colorGrading != nil && desc.ColorGradeBlending == "" {
		cg.Blending = 50
	}
	if strict {
		if err := validateCanonicalColorGrading(cg, "parse"); err != nil {
			return err
		}
	}
	params.splitBalance = 0
	params.splitHighlightHue = 0
	params.splitHighlightSaturation = 0
	params.splitShadowHue = 0
	params.splitShadowSaturation = 0
	return nil
}

// validateCanonicalGradingAttributes checks one explicit RDF owner before
// merging could combine different resources.
// This deliberately narrow opt-in contract leaves default parsing unchanged.
func validateCanonicalGradingAttributes(data []byte) error {
	fields := map[string]bool{
		"SplitToningBalance":      true,
		"SplitToningHighlightHue": true, "SplitToningHighlightSaturation": true,
		"SplitToningShadowHue": true, "SplitToningShadowSaturation": true,
		"ColorGradeHighlightHue": true, "ColorGradeHighlightSat": true,
		"ColorGradeShadowHue": true, "ColorGradeShadowSat": true,
	}
	ownerError := func() error {
		return &ConversionError{Operation: "parse", Format: "xmp", Field: "rdf:Description",
			Cause: fmt.Errorf("explicit canonical grading requires one RDF Description inside the XMP metadata/RDF container")}
	}
	fieldError := func(name string) error {
		return &ConversionError{Operation: "parse", Format: "xmp", Field: name,
			Cause: fmt.Errorf("canonical grading attributes must be nonempty, unique and in the Camera Raw namespace")}
	}
	seen := make(map[string]bool)
	// Report the first bad setting, but only once the owner is known to be right.
	var invalid error
	check := func(name string, valid bool) {
		if (seen[name] || !valid) && invalid == nil {
			invalid = fieldError(name)
		}
		seen[name] = true
	}
	var path []xml.Name
	descriptions := 0
	decoder := xml.NewDecoder(bytes.NewReader(data))
	for {
		token, err := decoder.Token()
		if err == io.EOF {
			if descriptions != 1 {
				return ownerError()
			}
			return invalid
		}
		if err != nil {
			return &ConversionError{Operation: "parse", Format: "xmp", Field: "xml unmarshal", Cause: err}
		}
		switch element := token.(type) {
		case xml.EndElement:
			path = path[:len(path)-1]
		case xml.StartElement:
			if element.Name.Local == "Description" {
				descriptions++
				if descriptions != 1 || element.Name.Space != nsRDF || len(path) != 2 ||
					path[0] != (xml.Name{Space: nsAdobeMeta, Local: "xmpmeta"}) ||
					path[1] != (xml.Name{Space: nsRDF, Local: "RDF"}) {
					return ownerError()
				}
				for _, attr := range element.Attr {
					if !fields[attr.Name.Local] {
						continue
					}
					check(attr.Name.Local, attr.Name.Space == nsCameraRaw && attr.Value != "")
				}
			}
			// The element form of a setting follows the same rules.
			if len(path) == 3 && element.Name.Space == nsCameraRaw && fields[element.Name.Local] {
				var value node
				if err := decoder.DecodeElement(&value, &element); err != nil {
					return &ConversionError{Operation: "parse", Format: "xmp", Field: "xml unmarshal", Cause: err}
				}
				if value.contains("Description") {
					return ownerError()
				}
				check(element.Name.Local, len(value.Nodes) == 0 && strings.TrimSpace(value.Text) != "")
				continue
			}
			path = append(path, element.Name)
		}
	}
}

func (n node) contains(name string) bool {
	return slices.ContainsFunc(n.Nodes, func(child node) bool {
		return child.XMLName.Local == name || child.contains(name)
	})
}

// Nikon chroma is signed; Adobe saturation is not. This opt-in transfer rejects
// unsupported values rather than clamping them or inventing a conversion scale.
func validateCanonicalColorGrading(cg *models.ColorGrading, operation string) error {
	if cg == nil {
		return &ConversionError{Operation: operation, Format: "xmp", Field: "ColorGrading",
			Cause: fmt.Errorf("explicit canonical grading requires ColorGrading")}
	}
	fields := []struct {
		name            string
		value, min, max int
	}{
		{"SplitToningHighlightHue", cg.Highlights.Hue, 0, 360},
		{"SplitToningHighlightSaturation", cg.Highlights.Chroma, 0, 100},
		{"ColorGradeHighlightLum", cg.Highlights.Brightness, -100, 100},
		{"ColorGradeMidtoneHue", cg.Midtone.Hue, 0, 360},
		{"ColorGradeMidtoneSat", cg.Midtone.Chroma, 0, 100},
		{"ColorGradeMidtoneLum", cg.Midtone.Brightness, -100, 100},
		{"SplitToningShadowHue", cg.Shadows.Hue, 0, 360},
		{"SplitToningShadowSaturation", cg.Shadows.Chroma, 0, 100},
		{"ColorGradeShadowLum", cg.Shadows.Brightness, -100, 100},
		{"ColorGradeBlending", cg.Blending, 0, 100},
		{"SplitToningBalance", cg.Balance, -100, 100},
	}
	for _, field := range fields {
		if field.value < field.min || field.value > field.max {
			return &ConversionError{Operation: operation, Format: "xmp", Field: field.name,
				Cause: fmt.Errorf("canonical grading value %d out of range [%d, %d]", field.value, field.min, field.max)}
		}
	}
	return nil
}
