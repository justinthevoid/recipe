package converter

import (
	"bytes"
	"encoding/binary"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/np3"
)

// mutateNativeCurveHeaderByte changes one range or scalar byte without changing the points or samples.
func mutateNativeCurveHeaderByte(t *testing.T, original []byte, index int) []byte {
	t.Helper()
	if index < 2 || index > 7 {
		t.Fatalf("native range/scalar byte index must be in [2,7], got %d", index)
	}
	out := bytes.Clone(original)
	for pos := 4; pos+8 <= len(out)-4; {
		tag := binary.BigEndian.Uint32(out[pos : pos+4])
		size := uint64(binary.BigEndian.Uint32(out[pos+4 : pos+8]))
		if size > uint64(len(out)-4-(pos+8)) {
			t.Fatal("native NCP0310 source TLV length exceeds source")
		}
		if tag == 2 {
			if size != 578 {
				t.Fatalf("invalid native tagged gamma record: %d bytes", size)
			}
			at := pos + 8 + index
			out[at] ^= 1
			return out
		}
		pos += 8 + int(size)
	}
	t.Fatal("no tagged native gamma record in pinned fixture")
	return nil
}

// XMP output omits the six range and scalar bytes.
func TestCurrentAutoAndBalancedXMPKeepNativeRangeScalarHeaderUnmapped(t *testing.T) {
	modes := []struct {
		name string
		opts ConvertOptions
	}{
		{"explicit-production-auto", ConvertOptions{
			XMPVisualCalibrationMode: XMPVisualCalibrationAuto,
		}},
		{"opt-in-color-stage-balanced", ConvertOptions{
			XMPVisualCalibrationMode: XMPVisualCalibrationColorStageBalanced,
		}},
	}

	comparisons := 0
	for _, fixture := range nativeCurveSourceFixtures {
		t.Run(fixture.path, func(t *testing.T) {
			original := pinnedNativeSource(t, fixture)
			snapshot := bytes.Clone(original)
			carrier, recognized, err := np3.InspectNativeCurveCarrier(original)
			if err != nil || !recognized || carrier.SampledWordCount != 257 {
				t.Fatalf("expected native 257-WORD tagged original: %+v recognized=%t err=%v",
					carrier, recognized, err)
			}
			for _, mode := range modes {
				t.Run(mode.name, func(t *testing.T) {
					baseline, status, err := ConvertWithOptionsReport(original, FormatNP3, FormatXMP, mode.opts)
					if err != nil {
						t.Fatal(err)
					}
					for headerByte := 2; headerByte <= 7; headerByte++ {
						mutated := mutateNativeCurveHeaderByte(t, original, headerByte)
						if bytes.Equal(mutated, original) {
							t.Fatalf("header %d source mutation was a no-op", headerByte)
						}
						v, nativeTagged, err := np3.InspectNativeCurveCarrier(mutated)
						if err != nil || !nativeTagged || v.PointCount != carrier.PointCount ||
							v.SampledWordCount != 257 {
							t.Fatalf("header mutation %d lost original tag structure: %+v %t %v",
								headerByte, v, nativeTagged, err)
						}
						got, reason, err := ConvertWithOptionsReport(mutated, FormatNP3, FormatXMP, mode.opts)
						if err != nil {
							t.Fatalf("header %d: %v", headerByte, err)
						}
						if !bytes.Equal(got, baseline) || reason != status {
							t.Fatalf("header byte %d changed %s XMP output or diagnostics",
								headerByte, mode.name)
						}
						comparisons++
					}
				})
			}
			if !bytes.Equal(snapshot, original) {
				t.Fatal("pinned source buffer changed after native header perturbations")
			}
		})
	}
	if comparisons != len(nativeCurveSourceFixtures)*len(modes)*6 {
		t.Fatalf("missing source-bound native header-mutation comparisons: %d", comparisons)
	}
}

// Editing an authored point must change the XMP curve in both modes.
func TestCurrentAutoAndBalancedXMPRespondToAuthoredNativeCurvePoint(t *testing.T) {
	tests := []struct {
		fixtureIndex int
		pointIndex   int
		yIncrease    byte
	}{
		{fixtureIndex: 0, pointIndex: 2, yIncrease: 30},
		{fixtureIndex: 4, pointIndex: 3, yIncrease: 20},
	}
	for _, tc := range tests {
		fixture := nativeCurveSourceFixtures[tc.fixtureIndex]
		t.Run(fixture.path, func(t *testing.T) {
			source := pinnedNativeSource(t, fixture)
			snapshot := bytes.Clone(source)
			mutated := bytes.Clone(source)
			found := false
			for pos := 4; pos+8 <= len(mutated)-4; {
				tag := binary.BigEndian.Uint32(mutated[pos : pos+4])
				size := uint64(binary.BigEndian.Uint32(mutated[pos+4 : pos+8]))
				if size > uint64(len(mutated)-4-(pos+8)) {
					t.Fatal("unexpected source NP3 TLV bounds")
				}
				if tag == 2 {
					if size != 578 {
						t.Fatalf("unexpected tagged curve length %d", size)
					}
					y := pos + 8 + 10 + tc.pointIndex*2
					if tc.pointIndex >= int(mutated[pos+8+8]) || int(mutated[y])+int(tc.yIncrease) > 255 {
						t.Fatal("invalid authored knot mutation")
					}
					mutated[y] += tc.yIncrease
					if !bytes.Equal(mutated[pos+8+64:pos+8+578], source[pos+8+64:pos+8+578]) {
						t.Fatal("authored knot edit unexpectedly modified the 257 saved gamma WORDs")
					}
					found = true
					break
				}
				pos += 8 + int(size)
			}
			if !found {
				t.Fatal("source-authored native curve record not found")
			}
			c, recognized, err := np3.InspectNativeCurveCarrier(mutated)
			if err != nil || !recognized || c.SampledWordCount != 257 {
				t.Fatalf("one authored control point mutation was not a valid native envelope: %+v %v", c, err)
			}
			for _, mode := range []string{
				XMPVisualCalibrationAuto,
				XMPVisualCalibrationColorStageBalanced,
			} {
				t.Run(mode, func(t *testing.T) {
					opts := ConvertOptions{XMPVisualCalibrationMode: mode}
					originalXMP, _, err := ConvertWithOptionsReport(source, FormatNP3, FormatXMP, opts)
					if err != nil {
						t.Fatal(err)
					}
					changedXMP, _, err := ConvertWithOptionsReport(mutated, FormatNP3, FormatXMP, opts)
					if err != nil {
						t.Fatal(err)
					}
					if bytes.Equal(originalXMP, changedXMP) {
						t.Fatalf("source-authored native XY knot has no effect on current %s XMP; lost point sensitivity", mode)
					}
				})
			}
			if !bytes.Equal(source, snapshot) {
				t.Fatal("source NP3 original changed in memory")
			}
		})
	}
}
