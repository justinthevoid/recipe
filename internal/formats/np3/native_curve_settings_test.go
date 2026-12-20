package np3

import (
	"bytes"
	"math"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/xmp"
)

func TestNativeCurveRequestedSettingsMatchOriginalHeaders(t *testing.T) {
	for index, f := range nativeFixtures {
		t.Run(f.path, func(t *testing.T) {
			original := nativeFixture(t, index)
			snapshot := bytes.Clone(original)
			source := nativePayloads(t, original)[nativeGammaTag]
			got, recognized, err := InspectNativeCurveRequestedSettings(original)
			if err != nil || !recognized {
				t.Fatalf("valid native controls refused: %v %v", recognized, err)
			}
			check := func(field string, actual, expected float64) {
				t.Helper()
				if math.Abs(actual-expected) > 1e-12 {
					t.Fatalf("%s: got %.15f, want %.15f", field, actual, expected)
				}
			}
			check("input min", got.InputMin, float64(source[2])/255.0)
			check("input max", got.InputMax, float64(source[3])/255.0)
			check("output min", got.OutputMin, float64(source[4])/255.0)
			check("output max", got.OutputMax, float64(source[5])/255.0)
			check("scalar", got.Scalar, float64(source[6])+float64(source[7])/100.0)
			if !bytes.Equal(original, snapshot) {
				t.Fatal("read-only native curve settings inspection changed original buffer")
			}
		})
	}
}

func TestNativeCurveRequestedSettingsUseOriginalScalarHundredths(t *testing.T) {
	original := nativeFixture(t, 0)
	inMemoryOnly := bytes.Clone(original)
	payload := nativePayloads(t, inMemoryOnly)[nativeGammaTag]
	copy(payload[2:8], []byte{0, 255, 64, 192, 2, 50})
	got, recognized, err := InspectNativeCurveRequestedSettings(inMemoryOnly)
	if err != nil || !recognized {
		t.Fatalf("valid envelope refused: recognized=%v error=%v", recognized, err)
	}
	if got.InputMin != 0 || got.InputMax != 1 {
		t.Fatalf("input bounds did not normalize to [0,1]: %+v", got)
	}
	if math.Abs(got.OutputMin-64.0/255.0) > 1e-12 ||
		math.Abs(got.OutputMax-192.0/255.0) > 1e-12 ||
		math.Abs(got.Scalar-2.50) > 1e-12 {
		t.Fatalf("original normalizations did not survive: %+v", got)
	}
}

// Optional read-only inspection must not change the existing calibrated or
// raw XMP generation input, point sequence, or any subsequent native save.
func TestNativeCurveRequestedSettingsDoNotModifyXMPOrNativeOutput(t *testing.T) {
	for index, fixture := range nativeFixtures {
		t.Run(fixture.path, func(t *testing.T) {
			source := nativeFixture(t, index)
			before := mustNativeParse(t, source)
			xmpBefore, err := xmp.Generate(before)
			if err != nil {
				t.Fatalf("baseline XMP generation failed: %v", err)
			}
			if _, recognized, err := InspectNativeCurveRequestedSettings(source); err != nil || !recognized {
				t.Fatalf("native settings inspection failed: %v", err)
			}
			after := mustNativeParse(t, source)
			xmpAfter, err := xmp.Generate(after)
			if err != nil || !bytes.Equal(xmpBefore, xmpAfter) {
				t.Fatalf("XMP serialization changed after read-only inspection: %v", err)
			}
			saved, err := Generate(after)
			if err != nil || !bytes.Equal(source, saved) {
				t.Fatalf("native no-op save changed after inspection: %v", err)
			}
		})
	}
}

func TestNativeCurveRequestedSettingsRefuseLegacyAndMalformed(t *testing.T) {
	legacy := make([]byte, 480)
	copy(legacy, []byte{'N', 'C', 'P'})
	vals, recognized, err := InspectNativeCurveRequestedSettings(legacy)
	if recognized || err != nil || vals != (NativeCurveRequestedSettings{}) {
		t.Fatalf("legacy layout must remain out of scope: %+v %v %v", vals, recognized, err)
	}
	original := nativeFixture(t, 0)
	broken := bytes.Clone(original)
	payload := nativePayloads(t, broken)[nativeGammaTag]
	payload[8] = 21
	vals, recognized, err = InspectNativeCurveRequestedSettings(broken)
	if !recognized || err == nil || vals != (NativeCurveRequestedSettings{}) {
		t.Fatalf("malformed native curve must fail closed: %+v %v %v", vals, recognized, err)
	}
}
