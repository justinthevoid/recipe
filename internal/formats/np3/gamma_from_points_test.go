package np3

import (
	"encoding/binary"
	"errors"
	"os"
	"testing"
)

func TestGammaBankFromPoints(t *testing.T) {
	for _, name := range []string{"tonecurve-black", "tonecurve-white", "tonecurve-noop", "tonecurve-max-point", "comment-a-tonecurve"} {
		t.Run(name, func(t *testing.T) {
			data, err := os.ReadFile("testdata/ssssota/" + name + ".NP3")
			if err != nil {
				t.Fatal(err)
			}
			start := 0x18c
			if name == "comment-a-tonecurve" {
				start += 10
			}
			if binary.BigEndian.Uint32(data[start-8:]) != 2 || binary.BigEndian.Uint32(data[start-4:]) != 578 || len(data) != start+578+4 {
				t.Fatal("wrong gamma record layout")
			}
			record := data[start : start+578]
			bank, err := GammaBankFromPoints(record)
			if err != nil {
				t.Fatal(err)
			}
			for j, code := range bank {
				if want := binary.BigEndian.Uint16(record[64+2*j:]); code != want {
					t.Errorf("word %d: got %d, want %d", j, code, want)
				}
			}
		})
	}
}

func TestGammaBoundsAndScalar(t *testing.T) {
	record := make([]byte, 578)
	copy(record, []byte{'I', '0', 16, 239, 10, 245, 2, 0, 2, 0, 0, 255, 255})
	record[64] = 255 // A stale bank must have no influence.
	bank, err := GammaBankFromPoints(record)
	if err != nil || bank[0] != 1285 || bank[128] != 22638 || bank[256] != 31482 {
		t.Fatalf("bounds/scalar: %d %d %d %v", bank[0], bank[128], bank[256], err)
	}
	for i, v := range map[int]byte{0: 0, 3: 16, 5: 10, 6: 0, 8: 21, 11: 0} {
		old := record[i]
		record[i] = v
		if _, err := GammaBankFromPoints(record); !errors.Is(err, ErrGammaPoints) {
			t.Errorf("invalid byte %d accepted", i)
		}
		record[i] = old
	}
}
