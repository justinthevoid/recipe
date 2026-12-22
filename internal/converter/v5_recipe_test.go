package converter_test

import (
	"bytes"
	"errors"
	"fmt"
	"os"
	"testing"

	"github.com/justinthevoid/recipe/internal/converter"
	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/formats/xmp"
	"github.com/justinthevoid/recipe/internal/models"
)

func TestV5Recipe(t *testing.T) {
	// This synthetic packet includes a master curve, an XML metacharacter
	// and shadow luminance on a zero-chroma grading wheel.
	canonical, err := os.ReadFile("../../cmd/goldengen/testdata/canonical.xmp")
	if err != nil {
		t.Fatal(err)
	}
	r, err := xmp.ParseWithOptions(canonical, xmp.ParseOptions{CanonicalColorGrading: true})
	if err != nil {
		t.Fatal(err)
	}
	explicit := func(r *models.UniversalRecipe) []byte {
		t.Helper()
		data, err := np3.Generate(r)
		if err != nil {
			t.Fatal(err)
		}
		out, err := converter.ConvertWithOptions(data, "np3", "xmp", converter.ConvertOptions{Engine: converter.EngineV5})
		if err != nil {
			t.Fatal(err)
		}
		return out
	}
	want := explicit(r)
	packet, err := converter.GenerateV5FromCanonicalXMP(canonical)
	if err != nil || !bytes.Equal(packet, want) {
		t.Fatalf("canonical XMP differs from the writer path: %v", err)
	}
	if !bytes.Contains(packet, []byte("Synthetic &amp;")) {
		t.Fatal("missing escaped name")
	}
	// A stored master curve overrides tone sliders. Absolute white balance,
	// per-channel curves and other unsupported fields cannot leak into v5.
	r.Contrast = 85
	r.Exposure = 1.2
	r.GrainAmount = 45
	r.Texture = 25
	r.Tint = 10
	r.PointCurveRed = r.PointCurve
	got, err := converter.GenerateV5(r)
	if err != nil || !bytes.Equal(got, want) {
		t.Fatalf("unrepresentable fields affected Look: %v", err)
	}
	if r.Contrast != 85 || r.Exposure != 1.2 || r.GrainAmount != 45 {
		t.Fatal("input modified")
	}

	compact := &models.UniversalRecipe{Name: "Dawn's <sky> & lake", Contrast: 17, Clarity: -17, Sharpness: 82, MidRangeSharpening: 1.37, Vibrance: 10}
	got, err = converter.GenerateV5(compact)
	if err != nil || !bytes.Equal(got, explicit(compact)) {
		t.Fatalf("compact output differs: %v", err)
	}
	if !bytes.Contains(got, []byte("Dawn&#39;s &lt;sky&gt; &amp;")) {
		t.Fatal("only table bytes may bypass XML escaping")
	}
}

func TestV5GradingBeforeEncoding(t *testing.T) {
	for _, n := range []int{101, 516222, 2147483647} {
		r := &models.UniversalRecipe{ColorGrading: &models.ColorGrading{Shadows: models.ColorGradingZone{Brightness: n}}}
		if data, err := converter.GenerateV5(r); data != nil || err == nil {
			t.Errorf("encoded shadow brightness %d", n)
		}
		if data, err := converter.GenerateV5(&models.UniversalRecipe{SplitHighlightSaturation: n}); data != nil || err == nil {
			t.Errorf("scaled invalid split saturation %d", n)
		}
		packet := fmt.Sprintf(`<x:xmpmeta xmlns:x="adobe:ns:meta/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"><rdf:RDF><rdf:Description crs:SplitToningHighlightHue="0" crs:SplitToningHighlightSaturation="0" crs:SplitToningShadowHue="0" crs:SplitToningShadowSaturation="0" crs:ColorGradeShadowLum="%d"/></rdf:RDF></x:xmpmeta>`, n)
		want := fmt.Sprintf("parse xmp: parse xmp (ColorGradeShadowLum): canonical grading value %d out of range [-100, 100]", n)
		if data, err := converter.GenerateV5FromCanonicalXMP([]byte(packet)); data != nil || err == nil || err.Error() != want {
			t.Errorf("got %v, want %s", err, want)
		}
	}
}

func TestV5RecipeRejectsInvalidInput(t *testing.T) {
	reject := func(operation string, data []byte, err error) {
		t.Helper()
		var ce *converter.ConversionError
		if data != nil || !errors.As(err, &ce) || ce.Operation != operation {
			t.Fatalf("expected %s error and no output, got %d bytes and %v", operation, len(data), err)
		}
	}
	for _, r := range []*models.UniversalRecipe{nil, {XMPCanonicalColorGrading: true}, {Description: "bad\x00comment"}} {
		data, err := converter.GenerateV5(r)
		reject("generate", data, err)
	}
	canonical, err := os.ReadFile("../../cmd/goldengen/testdata/canonical.xmp")
	if err != nil {
		t.Fatal(err)
	}
	data, err := converter.GenerateV5FromCanonicalXMP(bytes.Replace(canonical, []byte("crs:SplitToningShadowSaturation=\"0\""), nil, 1))
	reject("parse", data, err)
}
