package np3

import (
	"bytes"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/xmp"
)

// XMP simplification must keep both endpoints of the master curve.
func TestNativeTaggedRepairedEndpointsReachXMP(t *testing.T) {
	for i, fixture := range nativeFixtures {
		t.Run(fixture.path, func(t *testing.T) {
			original := nativeFixture(t, i)
			fields := nativePayloads(t, original)
			native := mustNativeParse(t, original)
			xml, err := xmp.Generate(native)
			if err != nil {
				t.Fatal(err)
			}
			adobe, err := xmp.Parse(xml)
			if err != nil {
				t.Fatal(err)
			}
			if len(adobe.PointCurve) < 2 {
				t.Fatal("native master curve missing from XMP")
			}
			first := adobe.PointCurve[0]
			if first.Input != int(fields[2][9]) || first.Output != int(fields[2][10]) {
				t.Fatal("first native point did not survive direct XMP output")
			}
			if adobe.PointCurve[len(adobe.PointCurve)-1] != native.PointCurve[len(native.PointCurve)-1] {
				t.Fatal("last native point did not survive direct XMP output")
			}
			saved, err := Generate(native)
			if err != nil || !bytes.Equal(original, saved) {
				t.Fatalf("XMP emission changed subsequent native no-op save: %v", err)
			}
		})
	}
}
