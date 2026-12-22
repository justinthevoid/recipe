package lut

import (
	"bytes"
	"compress/zlib"
	"crypto/md5"
	"encoding/binary"
	"fmt"
	"io"
	"math"
	"strings"
	"testing"
)

// Independent positional decoder: accumulate the reversed digits instead of
// repeating the writer's division loop.
func decodeTableText(t *testing.T, text string) []byte {
	t.Helper()
	var result []byte
	for len(text) > 0 {
		n := len(text)
		if n > 5 {
			n = 5
		}
		if n == 1 {
			t.Fatal("invalid partial group")
		}
		var value uint64
		for i := n - 1; i >= 0; i-- {
			d := strings.IndexByte(adobeTableAlphabet, text[i])
			if d < 0 {
				t.Fatal("unknown symbol")
			}
			value = value*85 + uint64(d)
		}
		if value > math.MaxUint32 {
			t.Fatal("word overflow")
		}
		for i := 0; i < n-1; i++ {
			result = append(result, byte(value>>(8*i)))
		}
		text = text[n:]
	}
	return result
}

func asymmetricCube(n int) []byte {
	data := make([]byte, n*n*n*12)
	for b := 0; b < n; b++ {
		for g := 0; g < n; g++ {
			for r := 0; r < n; r++ {
				// Different axes and unequal channel coefficients expose transposition.
				values := [3]float32{float32(b) / float32(n-1), float32(r) / float32(n-1) * .5, float32(g) / float32(n-1) * .25}
				for c, v := range values {
					binary.LittleEndian.PutUint32(data[((b*n+g)*n+r)*12+c*4:], math.Float32bits(v))
				}
			}
		}
	}
	return data
}

func TestAdobeASCIIGoldenAndPartialGroups(t *testing.T) {
	for _, test := range []struct {
		input []byte
		want  string
	}{
		{nil, ""}, {[]byte{1}, "10"}, {[]byte{1, 0}, "100"}, {[]byte{1, 0, 0}, "1000"},
		{[]byte{1, 0, 0, 0}, "10000"}, {[]byte{85, 0, 0, 0}, "01000"},
	} {
		if got := encodeZ85ForXML(test.input); got != test.want {
			t.Fatalf("%v: %q != %q", test.input, got, test.want)
		}
	}
	for length := 0; length < 519; length++ {
		data := make([]byte, length)
		for i := range data {
			data[i] = byte(i*73 + length)
		}
		encoded := encodeZ85ForXML(data)
		if !bytes.Equal(decodeTableText(t, encoded), data) {
			t.Fatalf("partial group length %d", length)
		}
		if strings.ContainsAny(encoded, "<>&\"\\") {
			t.Fatal("unsafe Adobe alphabet")
		}
	}
}

func TestAdobeRGBCubeOrderQuantizationAndDomains(t *testing.T) {
	for _, n := range []int{2, 3, 16, 32} {
		data := asymmetricCube(n)
		copyBefore := append([]byte(nil), data...)
		stream, err := serializeRGBTable(data, n)
		if err != nil {
			t.Fatal(err)
		}
		for i, want := range []uint32{1, 1, 3, uint32(n)} {
			if got := binary.LittleEndian.Uint32(stream[i*4:]); got != want {
				t.Fatal("header", i, got)
			}
		}
		for r := 0; r < n; r++ {
			for g := 0; g < n; g++ {
				for b := 0; b < n; b++ {
					for c, coord := range []int{r, g, b} {
						idx := ((r*n+g)*n+b)*6 + c*2 + 16
						delta := binary.LittleEndian.Uint16(stream[idx:])
						prediction := uint16((coord*65535 + n/2) / (n - 1))
						got := delta + prediction
						v := float64(math.Float32frombits(binary.LittleEndian.Uint32(data[((b*n+g)*n+r)*12+c*4:])))
						want := uint16(math.Floor(v*65535 + .5))
						if got != want {
							t.Fatalf("%d cube (%d,%d,%d)/%d: %d != %d", n, r, g, b, c, got, want)
						}
					}
				}
			}
		}
		tail := stream[16+n*n*n*6:]
		if len(tail) != 28 || binary.LittleEndian.Uint32(tail) != 0 || binary.LittleEndian.Uint32(tail[4:]) != 1 || binary.LittleEndian.Uint32(tail[8:]) != 0 {
			t.Fatal("color domain")
		}
		if math.Float64frombits(binary.LittleEndian.Uint64(tail[12:])) != 0 || math.Float64frombits(binary.LittleEndian.Uint64(tail[20:])) != 2 {
			t.Fatal("amount bounds")
		}
		if !bytes.Equal(data, copyBefore) {
			t.Fatal("input mutated")
		}
	}
}

func TestAdobeEnvelopeFingerprintAndRejectMalformed(t *testing.T) {
	input := asymmetricCube(LUTSize)
	id, text, err := CompressAndEncodeLUT(input)
	if err != nil {
		t.Fatal(err)
	}
	binaryEnvelope := decodeTableText(t, text)
	if len(text)%5 != 0 || len(binaryEnvelope)%4 != 0 {
		t.Fatal("RGBTable envelope ends with a partial Base85 word")
	}
	compressed := bytes.NewReader(binaryEnvelope[4:])
	reader, err := zlib.NewReader(compressed)
	if err != nil {
		t.Fatal(err)
	}
	stream, err := io.ReadAll(io.LimitReader(reader, 1<<20))
	_ = reader.Close()
	if err != nil {
		t.Fatal(err)
	}
	if n := compressed.Len(); n > 3 || !bytes.Equal(binaryEnvelope[len(binaryEnvelope)-n:], make([]byte, n)) {
		t.Fatal("invalid padding after RGBTable zlib checksum")
	}
	if len(stream) != int(binary.LittleEndian.Uint32(binaryEnvelope)) {
		t.Fatal("size header")
	}
	digest := md5.Sum(stream)
	if id != fmt.Sprintf("%X", digest) {
		t.Fatal("fingerprint")
	}
	for _, bad := range [][]byte{nil, input[:len(input)-1], append(append([]byte(nil), input...), 0)} {
		if _, _, err := CompressAndEncodeLUT(bad); err == nil {
			t.Fatal("malformed accepted")
		}
	}
	for _, value := range []float32{-1, 2, float32(math.Inf(1)), float32(math.NaN())} {
		bad := append([]byte(nil), input...)
		binary.LittleEndian.PutUint32(bad[100*4:], math.Float32bits(value))
		if _, _, err := CompressAndEncodeLUT(bad); err == nil {
			t.Fatal("invalid float accepted")
		}
	}
}
