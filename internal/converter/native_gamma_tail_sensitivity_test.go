package converter

import (
	"bytes"
	"encoding/binary"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/np3"
)

// mutateNativeGammaWord changes one sample in a copy of the tag-2 gamma data.
func mutateNativeGammaWord(t *testing.T, original []byte, sampleIndex int) []byte {
	t.Helper()
	if sampleIndex < 0 || sampleIndex >= np3.NativeGammaSampleCount {
		t.Fatalf("outside native sample range: %d", sampleIndex)
	}
	out := bytes.Clone(original)
	for pos := 4; pos+8 <= len(out)-4; {
		tag := binary.BigEndian.Uint32(out[pos : pos+4])
		size := uint64(binary.BigEndian.Uint32(out[pos+4 : pos+8]))
		if size > uint64(len(out)-4-(pos+8)) {
			t.Fatal("malformed source TLV")
		}
		if tag == 2 {
			if size != 578 {
				t.Fatalf("invalid native tag-2 length: %d", size)
			}
			at := pos + 8 + 64 + 2*sampleIndex
			out[at], out[at+1] = out[at]^0x5a, out[at+1]^0xa5
			return out
		}
		pos += 8 + int(size)
	}
	t.Fatal("no native tag-2 gamma record")
	return nil
}

// Raw XMP transfer uses the graphical points, independently of the sample data.
func TestRecipeXMPReferenceIsUnaffectedBySyntheticNative257WordTail(t *testing.T) {
	options := []struct {
		name string
		opts ConvertOptions
	}{
		{"raw-direct-curve", ConvertOptions{
			DisableXMPVisualCalibration: true,
		}},
		{"verbatim-graphical-reference", ConvertOptions{
			DisableXMPVisualCalibration: true,
			PreserveNativeCurvePoints:   true,
		}},
	}
	const wordsPerFixture = 3
	comparisons := 0
	for _, fixture := range nativeCurveSourceFixtures {
		t.Run(fixture.path, func(t *testing.T) {
			input := pinnedNativeSource(t, fixture)
			original := bytes.Clone(input)
			for _, mode := range options {
				t.Run(mode.name, func(t *testing.T) {
					base, _, err := ConvertWithOptionsReport(input, FormatNP3, FormatXMP, mode.opts)
					if err != nil {
						t.Fatal(err)
					}
					for _, index := range []int{0, 128, 256} {
						mutated := mutateNativeGammaWord(t, input, index)
						if bytes.Equal(mutated, input) {
							t.Fatalf("sample mutation at %d was a no-op", index)
						}
						if !bytes.Equal(mutated[:4], input[:4]) {
							t.Fatal("synthetic gamma change altered file magic")
						}
						changed, _, err := ConvertWithOptionsReport(mutated, FormatNP3, FormatXMP, mode.opts)
						if err != nil {
							t.Fatalf("sample %d synthetic variant refused: %v", index, err)
						}
						if !bytes.Equal(base, changed) {
							t.Fatalf("Recipe XMP output depends on raw gamma WORD[%d] in %s mode; inspect mapping", index, mode.name)
						}
						comparisons++
					}
				})
			}
			if !bytes.Equal(input, original) {
				t.Fatal("original in-memory fixture changed")
			}
		})
	}
	if comparisons != len(nativeCurveSourceFixtures)*len(options)*wordsPerFixture {
		t.Fatalf("incomplete synthetic input sensitivity comparisons: %d", comparisons)
	}
}
