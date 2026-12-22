package xmp

import (
	"bytes"
	"crypto/sha256"
	"encoding/xml"
	"fmt"
	"math"
	"strings"

	"github.com/justinthevoid/recipe/internal/lut"
	"github.com/justinthevoid/recipe/internal/models"
)

// The table is an attribute of the preset. Its reference belongs to the
// nested Look parameters, not the top-level description.
type look struct {
	Name                   string         `xml:"crs:Name,attr"`
	Amount                 string         `xml:"crs:Amount,attr"`
	UUID                   string         `xml:"crs:UUID,attr"`
	SupportsAmount         string         `xml:"crs:SupportsAmount,attr"`
	SupportsMonochrome     string         `xml:"crs:SupportsMonochrome,attr"`
	SupportsOutputReferred string         `xml:"crs:SupportsOutputReferred,attr"`
	Group                  lookGroup      `xml:"crs:Group>rdf:Alt>rdf:li"`
	Parameters             lookParameters `xml:"crs:Parameters>rdf:Description"`
}

type lookGroup struct {
	Language string `xml:"xml:lang,attr"`
	Text     string `xml:",chardata"`
}

type lookParameters struct {
	Version        string `xml:"crs:Version,attr"`
	ProcessVersion string `xml:"crs:ProcessVersion,attr"`
	Grayscale      string `xml:"crs:ConvertToGrayscale,attr"`
	CameraProfile  string `xml:"crs:CameraProfile,attr"`
	RGBTable       string `xml:"crs:RGBTable,attr"`
	RGBTableAmount string `xml:"crs:RGBTableAmount,attr"`
}

// GenerateV5 writes the already-composed point transform and the separate
// detail/optics settings used by the forward model. Never bake Clarity.
func GenerateV5(r *models.UniversalRecipe, sharpening float64, nodes [][3]uint16) ([]byte, error) {
	if err := validateEnhancedRecipe(r); err != nil {
		return nil, err
	}
	id, payload, err := lut.EncodeFixedLook(nodes)
	if err != nil {
		return nil, err
	}
	doc := buildXMPDocument(r)
	d := &doc.RDF.Description
	resetBakedLUTAdjustments(d)
	d.ToneCurvePV2012 = nil
	d.ToneCurveName2012 = "Linear"
	d.CurveRefineSaturation = "0"
	d.Vibrance = "0"
	// Keep the wheel positions for editing. Both sets of saturation
	// attributes must be zero so that Adobe cannot apply grading twice.
	d.SplitToningHighlightSaturation, d.SplitToningShadowSaturation = "0", "0"
	if g := r.ColorGrading; g != nil {
		d.SplitToningBalance = formatInt(g.Balance)
		d.SplitToningShadowHue = formatInt(g.Shadows.Hue)
		d.SplitToningHighlightHue = formatInt(g.Highlights.Hue)
		d.ColorGradeShadowHue = d.SplitToningShadowHue
		d.ColorGradeHighlightHue = d.SplitToningHighlightHue
		d.ColorGradeMidtoneHue = formatInt(g.Midtone.Hue)
		d.ColorGradeBlending = formatInt(g.Blending)
	}
	d.ProcessVersion = "15.4"
	d.CameraProfile = "Camera Flexible Color"
	d.AutoLateralCA, d.LensProfileEnable = "1", "1"
	round := func(v float64) string { return formatInt(int(math.RoundToEven(v))) }
	clarity := float64(r.Clarity) / 20
	if clarity < 0 {
		d.Clarity2012 = round(6 * clarity)
	} else {
		d.Clarity2012 = round(9.5 * clarity)
	}
	texture := r.MidRangeSharpening * 5.3
	if r.MidRangeSharpening > 0 {
		texture = r.MidRangeSharpening * 7.5
	}
	d.Sharpness = round(max(0, 5.8*sharpening))
	attr := func(name, value string) xml.Attr { return xml.Attr{Name: xml.Name{Local: "crs:" + name}, Value: value} }
	d.LUTAttributes = []xml.Attr{
		attr("Table_"+id, ""), attr("WhiteBalance", "As Shot"), attr("Texture", round(texture)),
		attr("LensProfileSetup", "LensDefaults"), attr("LuminanceSmoothing", "30"), attr("ColorNoiseReduction", "25"),
	}
	name := "Recipe " + r.Name
	// The last component is the little-endian float64 hex for amount 1.
	uuid := sha256.Sum256([]byte(name + "|" + id + "|000000000000f03f"))
	d.Look = &look{
		Name: name, Amount: "1.000000", UUID: fmt.Sprintf("%X", uuid[:16]),
		SupportsAmount: "false", SupportsMonochrome: "false", SupportsOutputReferred: "false",
		Group: lookGroup{Language: "x-default", Text: "Recipe LUT"},
		Parameters: lookParameters{Version: "18.7", ProcessVersion: d.ProcessVersion, Grayscale: "False",
			CameraProfile: d.CameraProfile, RGBTable: id, RGBTableAmount: "1"},
	}
	packet, err := xml.MarshalIndent(doc, "", "  ")
	if err != nil {
		return nil, err
	}
	// Camera Raw reads the literal attribute text. encoding/xml escapes
	// apostrophes to &#39; even in double quotes, corrupting Base85 for
	// that reader. Fill only this generated slot after normal XML escaping.
	if strings.ContainsAny(payload, "\"<&\r\n\t") {
		return nil, fmt.Errorf("v5 table contains unsafe XML attribute bytes")
	}
	slot := []byte(" crs:Table_" + id + "=\"\"")
	pos := bytes.Index(packet, slot)
	if pos < 0 {
		return nil, fmt.Errorf("v5 table attribute missing")
	}
	pos += len(slot) - 1
	out := make([]byte, 0, len(xml.Header)+len(packet)+len(payload))
	out = append(out, xml.Header...)
	out = append(out, packet[:pos]...)
	out = append(out, payload...)
	return append(out, packet[pos:]...), nil
}
