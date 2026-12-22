package converter_test

import (
	"bytes"
	"os"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/models"
)

func TestV5SyntheticSources(t *testing.T) {
	type recipe = models.UniversalRecipe
	wheel := func(h, c, b int) models.ColorGradingZone {
		return models.ColorGradingZone{Hue: h, Chroma: c, Brightness: b}
	}
	hsl := func(h, s, l int) models.ColorAdjustment {
		return models.ColorAdjustment{Hue: h, Saturation: s, Luminance: l}
	}
	curve := func(coords ...int) []models.ToneCurvePoint {
		var pts []models.ToneCurvePoint
		for i := 0; i < len(coords); i += 2 {
			pts = append(pts, models.ToneCurvePoint{Input: coords[i], Output: coords[i+1]})
		}
		return pts
	}
	dir := "testdata/v5/"

	save := func(name string, r recipe) {
		r.Name = name
		if r.ColorGrading != nil {
			r.XMPCanonicalColorGrading = true
		}
		b, err := np3.Generate(&r)
		if err != nil {
			t.Fatal(err)
		}
		want, err := os.ReadFile(dir + name + ".np3")
		if err != nil {
			t.Fatal(err)
		}
		if !bytes.Equal(b, want) {
			t.Errorf("%s no longer matches the synthetic NP3 writer", name)
		}
	}
	save("neutral", recipe{})
	save("clarity-minus", recipe{Clarity: -75, Sharpness: 110, MidRangeSharpening: -2.5})
	save("clarity-plus", recipe{Clarity: 60, Sharpness: 92, MidRangeSharpening: 3.25})
	save("contrast", recipe{Contrast: 58})
	save("highlights", recipe{Highlights: -42})
	save("shadows", recipe{Shadows: 63})
	save("whites", recipe{Whites: -35})
	save("blacks", recipe{Blacks: 55})
	save("light", recipe{Highlights: 80, Shadows: 30, Whites: 12, Blacks: 10, Contrast: -32})
	save("dark", recipe{Highlights: -60, Shadows: -42, Whites: -14, Blacks: -23, Contrast: 15})
	save("saturation-high", recipe{Saturation: 100})
	save("saturation-low", recipe{Saturation: -100})
	for i, color := range []string{"red", "orange", "yellow", "green", "aqua", "blue", "purple", "magenta"} {
		r := recipe{}
		sign := 1 - 2*(i%2)
		colors := []*models.ColorAdjustment{&r.Red, &r.Orange, &r.Yellow, &r.Green, &r.Aqua, &r.Blue, &r.Purple, &r.Magenta}
		*colors[i] = hsl((14+6*i)*sign, (50-i*3)*sign, (20+i*4)*-sign)
		save(color, r)
	}
	grade := func(s, m, h models.ColorGradingZone, b, bal int) *models.ColorGrading {
		return &models.ColorGrading{Shadows: s, Midtone: m, Highlights: h, Blending: b, Balance: bal}
	}
	save("cool-shadows", recipe{ColorGrading: grade(wheel(221, 42, -15), models.ColorGradingZone{}, models.ColorGradingZone{}, 0, -64)})
	save("midtones", recipe{ColorGrading: grade(models.ColorGradingZone{}, wheel(116, 70, 27), models.ColorGradingZone{}, 75, 42)})
	save("warm-highlights", recipe{ColorGrading: grade(models.ColorGradingZone{}, models.ColorGradingZone{}, wheel(38, 53, 22), 100, 100)})
	save("extremes", recipe{ColorGrading: grade(wheel(359, 100, -85), wheel(174, 80, 55), wheel(289, 97, 68), 94, -100), Contrast: -85, Saturation: 64, Red: hsl(100, -100, 100), Blue: hsl(-90, 80, -70), Clarity: -100})
	mix := recipe{Contrast: 17, Highlights: -21, Shadows: 26, Whites: 8, Blacks: -14, Clarity: -5, Sharpness: 80, MidRangeSharpening: 1.5, Saturation: -30, Orange: hsl(11, -23, 17), Green: hsl(-38, 55, -33), Blue: hsl(-11, 20, 4), ColorGrading: grade(wheel(200, 28, -6), wheel(12, 3, 10), wheel(48, 10, 1), 51, 13)}
	save("mixed", mix)
	save("line", recipe{PointCurve: curve(0, 10, 255, 241)})
	save("matte", recipe{PointCurve: curve(0, 22, 45, 41, 111, 113, 192, 215, 255, 246)})
	save("steep", recipe{PointCurve: curve(0, 0, 55, 21, 102, 61, 151, 180, 206, 230, 255, 255)})
	save("shoulder", recipe{PointCurve: curve(0, 0, 32, 51, 135, 186, 205, 215, 255, 220), Highlights: 50, Clarity: 100})
	mix.PointCurve = curve(0, 7, 30, 21, 64, 63, 120, 142, 173, 179, 229, 233, 255, 249)
	save("mixed-curve", mix)
}
