package converter

import (
	"bytes"
	"encoding/binary"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/np3"
)

// Vary a single byte of tag 0x400 in two synthetic envelopes.
func TestNativeTag400ByteIsUnmappedInCurrentAdobeModes(t *testing.T) {
	modes := []struct {
		name string
		opts ConvertOptions
	}{
		{"production-auto", ConvertOptions{
			XMPVisualCalibrationMode: XMPVisualCalibrationAuto,
		}},
		{"opt-in-color-stage-balanced", ConvertOptions{
			XMPVisualCalibrationMode: XMPVisualCalibrationColorStageBalanced,
		}},
	}
	tested := 0
	for _, index := range []int{0, 4} {
		fixture := nativeCurveSourceFixtures[index]
		t.Run(fixture.path, func(t *testing.T) {
			original := pinnedNativeSource(t, fixture)
			snapshot := bytes.Clone(original)
			altered := bytes.Clone(original)
			found := false
			for pos := 4; pos+8 <= len(altered)-4; {
				tag := binary.BigEndian.Uint32(altered[pos : pos+4])
				size := uint64(binary.BigEndian.Uint32(altered[pos+4 : pos+8]))
				if size > uint64(len(altered)-4-(pos+8)) {
					t.Fatal("invalid native source tag length")
				}
				if tag == 0x400 {
					if found || size != 2 || pos+8 != 62 {
						t.Fatalf("unexpected NP3 tag 0x400 geometry at %d length %d", pos, size)
					}
					if altered[pos+8] != 0 || altered[pos+9] != 0 {
						t.Fatalf("native source 0x400 payload differs: %02x %02x", altered[pos+8], altered[pos+9])
					}
					altered[pos+8] = 2
					found = true
				}
				pos += 8 + int(size)
			}
			if !found {
				t.Fatal("native tag 0x400 absent")
			}
			changed := 0
			for i := range original {
				if original[i] != altered[i] {
					if i != 62 || original[i] != 0 || altered[i] != 2 {
						t.Fatalf("unexpected original NP3 byte changed at %d", i)
					}
					changed++
				}
			}
			if changed != 1 {
				t.Fatalf("NP3 tag 0x400 variant must differ by one byte, got %d", changed)
			}
			carrier, valid, err := np3.InspectNativeCurveCarrier(altered)
			if err != nil || !valid || carrier.SampledWordCount != 257 {
				t.Fatalf("authored data must still be valid NCP0310, carrier=%+v valid=%t err=%v", carrier, valid, err)
			}
			for _, mode := range modes {
				t.Run(mode.name, func(t *testing.T) {
					want, reason, err := ConvertWithOptionsReport(original, FormatNP3, FormatXMP, mode.opts)
					if err != nil {
						t.Fatal(err)
					}
					got, observed, err := ConvertWithOptionsReport(altered, FormatNP3, FormatXMP, mode.opts)
					if err != nil {
						t.Fatal(err)
					}
					if observed != reason || !bytes.Equal(got, want) {
						t.Fatalf("NP3 tag 0x400 unexpectedly changed %s XMP output or diagnostics", mode.name)
					}
					tested++
				})
			}
			if !bytes.Equal(original, snapshot) {
				t.Fatal("source original NP3 buffer mutated")
			}
		})
	}
	if tested != 4 {
		t.Fatalf("expected four XMP comparisons, got %d", tested)
	}
}
