package xmp

import (
	"slices"
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

func TestPointCurveBudget(t *testing.T) {
	points := make([]models.ToneCurvePoint, 256)
	for i := range points {
		points[i] = models.ToneCurvePoint{Input: i, Output: 255 * (1 - i%2)}
	}
	for _, n := range []int{7, 16, 17, 256} {
		source := slices.Clone(points[:n])
		got := SimplifyToneCurveForXMP(source)
		if len(got) != min(16, n) || got[0] != points[0] || got[len(got)-1] != points[n-1] || !validLightroomToneCurve(got) {
			t.Fatalf("%d: invalid point selection %v", n, got)
		}
		if !slices.Equal(source, points[:n]) || (n <= 16 && !slices.Equal(got, source)) {
			t.Fatalf("%d: changed authored points", n)
		}
	}
	// A subtle dip and collinear knots still carry author intent.
	curve := []models.ToneCurvePoint{{Input: 0, Output: 12}, {Input: 11, Output: 10}, {Input: 30, Output: 30}, {Input: 65, Output: 65}, {Input: 125, Output: 125}, {Input: 203, Output: 203}, {Input: 255, Output: 255}}
	data, err := Generate(&models.UniversalRecipe{PointCurve: curve})
	if err != nil {
		t.Fatal(err)
	}
	parsed, err := Parse(data)
	if err != nil || !slices.Equal(parsed.PointCurve, curve) {
		t.Fatalf("authored curve changed: %v %v", parsed, err)
	}
}
