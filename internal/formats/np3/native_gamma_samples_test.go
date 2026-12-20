package np3

import (
	"bytes"
	"encoding/binary"
	"testing"
)

func TestNativeGammaSamplesMatchSyntheticPresets(t *testing.T) {
	for index, fixture := range nativeFixtures {
		t.Run(fixture.path, func(t *testing.T) {
			original := nativeFixture(t, index)
			snapshot := bytes.Clone(original)
			sourceRecord := nativePayloads(t, original)[nativeGammaTag]

			got, recognized, err := InspectNativeGammaSamples(original)
			if err != nil || !recognized {
				t.Fatalf("original native sample record not recognized: %v (%v)", recognized, err)
			}
			if len(got) != 257 || len(sourceRecord) != 578 {
				t.Fatalf("incorrect native sample/record length: %d/%d", len(got), len(sourceRecord))
			}
			for i, word := range got {
				at := 64 + 2*i
				want := binary.BigEndian.Uint16(sourceRecord[at : at+2])
				if word != want {
					t.Fatalf("sample %d: got %04x, original bytes decode %04x", i, word, want)
				}
			}
			if !bytes.Equal(original, snapshot) {
				t.Fatal("source buffer changed during read-only sample inspection")
			}
		})
	}
}

func TestNativeGammaSamplesPreserveFullUint16Range(t *testing.T) {
	original := nativeFixture(t, 0)
	mutated := bytes.Clone(original)
	payload := nativePayloads(t, mutated)[nativeGammaTag]
	// In-memory-only mutations: the parser must preserve literal UINT16
	// values, not clip to an assumed Q15/32767 display domain.
	copy(payload[64:68], []byte{0x12, 0x34, 0xfe, 0xdc})
	copy(payload[len(payload)-2:], []byte{0xff, 0xff})
	words, recognized, err := InspectNativeGammaSamples(mutated)
	if err != nil || !recognized {
		t.Fatalf("structurally valid sample changes were refused: recognized=%v err=%v", recognized, err)
	}
	if words[0] != 0x1234 || words[1] != 0xfedc || words[256] != 0xffff {
		t.Fatalf("samples must preserve raw unsigned words, got %04x %04x %04x", words[0], words[1], words[256])
	}
}

func TestNativeGammaSamplesFailClosedOutsideTaggedNCP0310(t *testing.T) {
	legacy := make([]byte, 480)
	copy(legacy, "NCP")
	words, recognized, err := InspectNativeGammaSamples(legacy)
	if recognized || err != nil || words != [NativeGammaSampleCount]uint16{} {
		t.Fatalf("legacy NP3 should not be treated as native tagged record: %v %v", recognized, err)
	}

	original := nativeFixture(t, 0)
	broken := bytes.Clone(original)
	payload := nativePayloads(t, broken)[nativeGammaTag]
	payload[8] = 21 // native max graphical points is 20
	words, recognized, err = InspectNativeGammaSamples(broken)
	if !recognized || err == nil || words != [NativeGammaSampleCount]uint16{} {
		t.Fatalf("malformed native tagged record must fail closed: recognized=%v err=%v", recognized, err)
	}
}
