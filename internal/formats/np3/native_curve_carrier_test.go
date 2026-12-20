package np3

import (
	"bytes"
	"testing"
)

func TestNativeCurveCarrierFromSyntheticPresets(t *testing.T) {
	nonNeutral := 0
	for i, f := range nativeFixtures {
		t.Run(f.path, func(t *testing.T) {
			source := nativeFixture(t, i)
			before := bytes.Clone(source)
			carrier, recognized, err := InspectNativeCurveCarrier(source)
			if err != nil || !recognized {
				t.Fatalf("carrier recognized=%v err=%v", recognized, err)
			}
			record := nativePayloads(t, source)[2]
			if carrier.PointCount != f.n || carrier.SampledWordCount != 257 {
				t.Fatalf("unexpected curve layout: %+v", carrier)
			}
			if carrier.InputMinByte != record[2] || carrier.InputMaxByte != record[3] ||
				carrier.OutputMinByte != record[4] || carrier.OutputMaxByte != record[5] ||
				carrier.ScalarWholeByte != record[6] || carrier.ScalarHundredthsByte != record[7] {
				t.Fatal("header bytes changed or shifted")
			}
			if carrier.HasNonNeutralRange() || carrier.HasNonUnitScalar() {
				nonNeutral++
			}
			if !bytes.Equal(source, before) {
				t.Fatal("carrier inspection mutated original bytes")
			}
		})
	}
	if nonNeutral != 4 {
		t.Fatalf("non-neutral native headers = %d, want 4 synthetic fixtures", nonNeutral)
	}
}

func TestNativeCurveCarrierScopedAndFailClosed(t *testing.T) {
	legacy := make([]byte, 480)
	copy(legacy, []byte("NCP"))
	carrier, recognized, err := InspectNativeCurveCarrier(legacy)
	if err != nil || recognized || carrier.PointCount != 0 {
		t.Fatalf("legacy must not be identified as tagged NCP0310: %+v, %v, %v", carrier, recognized, err)
	}

	source := nativeFixture(t, 0)
	payload := nativePayloads(t, source)[2]
	changed := bytes.Clone(source)
	offset := bytes.Index(source, payload)
	if offset < 0 || bytes.LastIndex(source, payload) != offset {
		t.Fatal("source gamma record is absent or ambiguously repeated")
	}
	// The native count is at gamma payload +8; a count >20 must not silently
	// fall back to the old heuristic decoder.
	changed[offset+8] = 21
	_, recognized, err = InspectNativeCurveCarrier(changed)
	if !recognized || err == nil {
		t.Fatalf("malformed tagged curve should refuse, recognized=%v err=%v", recognized, err)
	}
}
