package v5

import (
	"math"
	"os"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/models"
)

func TestStoredProjectionAndCurvePriority(t *testing.T) {
	raw, err := os.ReadFile("../../converter/testdata/v5/matte.np3")
	if err != nil {
		t.Fatal(err)
	}
	words, ok, err := np3.InspectNativeGammaSamples(raw)
	if err != nil || !ok {
		t.Fatalf("missing stored samples: %v", err)
	}
	points, err := project(&words)
	if err != nil {
		t.Fatal(err)
	}
	// The authored graph has five points. These are the archived CLI's
	// eight minimax knots from the separately stored sample bank.
	want := [][2]int{{0, 22}, {33, 34}, {56, 49}, {85, 79}, {166, 188}, {187, 211}, {215, 231}, {255, 246}}
	if len(points) != len(want) {
		t.Fatal(points)
	}
	for i, p := range points {
		if p.Input != want[i][0] || p.Output != want[i][1] {
			t.Fatal(points)
		}
	}
	c, err := load()
	if err != nil {
		t.Fatal(err)
	}
	s, err := c.prepare(&models.UniversalRecipe{Contrast: 50, Highlights: -77, Whites: 20}, &words)
	if err != nil {
		t.Fatal(err)
	}
	if s.contrast != 0 || s.master != (curve{}) {
		t.Fatal("stored curve must override tone sliders")
	}
	// Independent SciPy samples include both nearest-extension boundaries.
	for _, tc := range []struct {
		i                         int
		natural, alt, bend, slope float64
	}{
		{0, .08627450980392157, 0, -.010294015549687369, -.804671910262158},
		{118, .011364223849853944, .00009279294104805325, .0012624588198812039, -.5386877459665271},
		{511, .033595687758854686, -.0007231769304362201, -.000017736773889658053, .4363428593039771},
		{821, .07976292595553913, -.0002213598167364328, -.002189831033897943, -.3205064419746577},
		{1024, -.03529411764705881, 0, .010546237005440346, -.8228819953782249},
	} {
		i := tc.i
		for k, d := range []float64{s.natural[i] - tc.natural, s.alt[i] - tc.alt, s.bend[i] - tc.bend, s.slope[i] - tc.slope} {
			if math.Abs(d) > 1e-12 || math.IsNaN(d) {
				t.Errorf("sample %d component %d difference %g", i, k, d)
			}
		}
	}
}

func TestProjectionRejectsInvalidBanks(t *testing.T) {
	var words [257]uint16
	if _, err := project(&words); err == nil {
		t.Fatal("accepted all-zero bank")
	}
	words[256] = 32769
	if _, err := project(&words); err == nil {
		t.Fatal("accepted out-of-range bank")
	}
}
