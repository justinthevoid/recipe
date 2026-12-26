package v5

import (
	"encoding/json"
	"math"
	"os"
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

// Colors worked out by a separate program from the same numbers, step by
// step and without tables of patches. The Rust port reads this file too.
type example struct {
	Settings map[string]int
	Colors   [][6]float64
}

func examples(t testing.TB) []example {
	t.Helper()
	raw, err := os.ReadFile("testdata/looks.json")
	if err != nil {
		t.Fatal(err)
	}
	var all []example
	if err := json.Unmarshal(raw, &all); err != nil || len(all) != 48 {
		t.Fatalf("%d examples, %v", len(all), err)
	}
	return all
}

func (e example) recipe() *models.UniversalRecipe {
	s := e.Settings
	color := func(name string) models.ColorAdjustment {
		return models.ColorAdjustment{Hue: s[name+"Hue"], Saturation: s[name+"Sat"], Luminance: s[name+"Lum"]}
	}
	zone := func(name string) models.ColorGradingZone {
		return models.ColorGradingZone{Hue: s[name+"Hue"], Chroma: s[name+"Sat"], Brightness: s[name+"Lum"]}
	}
	blending, ok := s["blending"]
	if !ok {
		blending = 50
	}
	return &models.UniversalRecipe{
		Contrast: s["contrast"], Highlights: s["highlights"], Shadows: s["shadows"],
		Whites: s["whites"], Blacks: s["blacks"], Saturation: s["saturation"],
		Red: color("Red"), Orange: color("Orange"), Yellow: color("Yellow"), Green: color("Green"),
		Aqua: color("Aqua"), Blue: color("Blue"), Purple: color("Purple"), Magenta: color("Magenta"),
		ColorGrading: &models.ColorGrading{
			Highlights: zone("Highlight"), Midtone: zone("Midtone"), Shadows: zone("Shadow"),
			Blending: blending, Balance: s["balance"],
		},
	}
}

func near(a, b [3]float64) bool {
	for k, v := range a {
		if !(math.Abs(v-b[k]) < 1e-11) {
			return false
		}
	}
	return true
}

func TestExamples(t *testing.T) {
	for i, e := range examples(t) {
		look, err := Prepare(e.recipe(), nil)
		if err != nil {
			t.Fatal(err)
		}
		for _, c := range e.Colors {
			p := Place([3]float64(c[:3]))
			if got := look.At(&p); !near(got, [3]float64(c[3:])) {
				t.Errorf("example %d: %v makes %v", i, c, got)
			}
		}
	}
}

// The search's shortcuts must give what At gives.
func TestSteps(t *testing.T) {
	all := examples(t)
	looks := make([]*Look, len(all))
	for i, e := range all {
		looks[i], _ = Prepare(e.recipe(), nil)
	}
	for i, center := range looks {
		for _, other := range append([]*Look{looks[(i+1)%len(looks)]}, neighbors(t, all[i])...) {
			change := other.RelativeTo(center)
			for _, c := range all[i].Colors {
				p := Place([3]float64(c[:3]))
				var step Step
				before := center.Center(&p, &step)
				if before != center.At(&p) {
					t.Fatal("center differs")
				}
				got, changed := change.Changed(&p, &step)
				if !changed {
					got = before
				}
				if !near(got, other.At(&p)) {
					t.Fatalf("example %d: %v and %v", i, got, other.At(&p))
				}
			}
		}
	}
}

func neighbors(t *testing.T, e example) (out []*Look) {
	for _, change := range []func(*models.UniversalRecipe){
		func(*models.UniversalRecipe) {},
		func(r *models.UniversalRecipe) { r.Green.Saturation += 5 },
		func(r *models.UniversalRecipe) { r.Saturation -= 5 },
		func(r *models.UniversalRecipe) { r.Shadows += 5 },
		func(r *models.UniversalRecipe) { r.ColorGrading.Midtone.Brightness = 7 },
	} {
		r := e.recipe()
		change(r)
		look, err := Prepare(r, nil)
		if err != nil {
			t.Fatal(err)
		}
		out = append(out, look)
	}
	return out
}

func TestStoredTone(t *testing.T) {
	var samples [257]uint16
	if _, err := StoredTone(&samples); err == nil {
		t.Error("accepted an empty curve")
	}
	for i := range samples {
		samples[i] = uint16(i * 128)
	}
	samples[256] = 32769
	if _, err := StoredTone(&samples); err == nil {
		t.Error("accepted a curve above 32768")
	}
	samples[256] = 32768
	for i := range samples {
		samples[i] /= 2
	}
	// The stored curve replaces the tone sliders.
	look, err := Prepare(&models.UniversalRecipe{Contrast: 50, Highlights: -77, Whites: 20}, &samples)
	if err != nil {
		t.Fatal(err)
	}
	gray := Place([3]float64{.5, .5, .5})
	if got := look.At(&gray); !near(got, [3]float64{8192. / 32767, 8192. / 32767, 8192. / 32767}) {
		t.Error("middle gray became", got)
	}
}
