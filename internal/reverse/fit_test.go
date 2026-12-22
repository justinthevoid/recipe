package reverse

import (
	"math"
	"testing"
)

func TestDuplicateAxisStep(t *testing.T) {
	line := vector{1}
	lower := math.Nextafter(1, 0)
	for _, tc := range []struct {
		axis  vector
		score float64
		wide  bool
	}{
		{line, 1, true},
		{line, lower, true},
		{vector{2}, 1, true},
		{vector{2}, lower, false},
	} {
		pick, loss, wide := chooseStep(vector{}, 2, []vector{line}, []trial{{loss: 1}}, []vector{tc.axis}, []trial{{loss: tc.score}})
		want, wantLoss := line, 1.
		if !tc.wide {
			want, wantLoss = tc.axis, tc.score
		}
		if pick != want || loss != wantLoss || wide != tc.wide {
			t.Fatalf("axis %g, score %.17g: got step %g, loss %.17g, wide %t", tc.axis[0], tc.score, pick[0], loss, wide)
		}
	}
}
