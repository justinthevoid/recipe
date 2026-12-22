package lut

import (
	"bytes"
	"compress/zlib"
	"crypto/md5"
	"encoding/binary"
	"fmt"
	"math"
	"strings"
)

// Adobe's enhanced-table transport is not ordinary Z85: words and base-85
// digits are little-endian, and a partial n-byte word emits n+1 characters.
const adobeTableAlphabet = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ.-:+=^!/*?`'|()[]{}@%$#"

// CompressAndEncodeLUT serializes Generate3DLUT's 32-cube, R-fastest float32
// sRGB samples as an Adobe RGBTable, then adds its compressed text envelope.
// The returned MD5 identifies the canonical typed stream, not raw float bytes.
func CompressAndEncodeLUT(lutData []byte) (string, string, error) {
	stream, err := serializeRGBTable(lutData, LUTSize)
	if err != nil {
		return "", "", err
	}
	return encodeTableStream(stream, false)
}

// EncodeFixedLook wraps a blue-fastest sRGB cube with fixed strength 1.
// Unlike the adjustable preview LUT, the nodes have already been quantized.
func EncodeFixedLook(nodes [][3]uint16) (string, string, error) {
	if len(nodes) != LUTPoints {
		return "", "", fmt.Errorf("fixed Look requires a complete %d cube", LUTSize)
	}
	stream := newTableStream(LUTSize, 1, 1)
	offset := 16
	for i, node := range nodes {
		for ch, axis := range [3]int{i / (LUTSize * LUTSize), i / LUTSize % LUTSize, i % LUTSize} {
			binary.LittleEndian.PutUint16(stream[offset:], node[ch]-identityCode(axis, LUTSize))
			offset += 2
		}
	}
	return encodeTableStream(stream, true)
}

func encodeTableStream(stream []byte, fixedLook bool) (string, string, error) {
	var compressed bytes.Buffer
	if err := binary.Write(&compressed, binary.LittleEndian, uint32(len(stream))); err != nil {
		return "", "", err
	}
	writer := zlib.NewWriter(&compressed)
	if _, err := writer.Write(stream); err != nil {
		_ = writer.Close()
		return "", "", fmt.Errorf("LUT compression: %w", err)
	}
	if err := writer.Close(); err != nil {
		return "", "", fmt.Errorf("LUT compression: %w", err)
	}
	// Camera Raw can hang on a partial Base85 word. Complete the last
	// word outside the zlib stream and the typed table fingerprint.
	if fixedLook {
		for compressed.Len()%4 != 0 {
			compressed.WriteByte(0)
		}
	}
	identity := md5.Sum(stream) // Adobe format identity, not a security primitive.
	return fmt.Sprintf("%X", identity), encodeZ85ForXML(compressed.Bytes()), nil
}

// serializeRGBTable converts R-fastest RGB floats to B-fastest uint16 deltas.
// Divisions stay at most 32 for older Adobe reader compatibility. The existing
// preview generator's float layout and color math are deliberately unchanged.
func serializeRGBTable(samples []byte, divisions int) ([]byte, error) {
	if divisions < 2 || divisions > 32 || len(samples) != divisions*divisions*divisions*12 {
		return nil, fmt.Errorf("RGBTable requires a complete 2..32 cube of RGB float32 samples")
	}
	stream := newTableStream(divisions, 0, 2)
	offset := 16
	for r := 0; r < divisions; r++ {
		for g := 0; g < divisions; g++ {
			for b := 0; b < divisions; b++ {
				source := ((b*divisions+g)*divisions + r) * 12
				for channel, coordinate := range [3]int{r, g, b} {
					value := float64(math.Float32frombits(binary.LittleEndian.Uint32(samples[source+channel*4:])))
					if math.IsNaN(value) || math.IsInf(value, 0) || value < 0 || value > 1 {
						return nil, fmt.Errorf("RGBTable sample (%d,%d,%d) channel %d is not finite SDR [0,1]", r, g, b, channel)
					}
					quantized := uint16(math.Floor(value*65535 + 0.5))
					binary.LittleEndian.PutUint16(stream[offset:], quantized-identityCode(coordinate, divisions))
					offset += 2
				}
			}
		}
	}
	return stream, nil
}

// The predictor and subtraction wrap modulo 2^16, including for two divisions.
func identityCode(coordinate, divisions int) uint16 {
	return uint16((coordinate*65535 + (divisions >> 1)) / (divisions - 1))
}

func newTableStream(divisions int, minAmount, maxAmount float64) []byte {
	stream := make([]byte, 16+divisions*divisions*divisions*6+28)
	put32 := func(offset int, value uint32) { binary.LittleEndian.PutUint32(stream[offset:], value) }
	put32(0, 1) // btt_RGBTable
	put32(4, 1) // version
	put32(8, 3) // dimensions
	put32(12, uint32(divisions))
	offset := len(stream) - 28
	put32(offset, 0)   // sRGB primaries
	put32(offset+4, 1) // sRGB transfer function for the sampled RGB domain
	put32(offset+8, 0) // clip gamut: samples are explicitly SDR [0,1]
	binary.LittleEndian.PutUint64(stream[offset+12:], math.Float64bits(minAmount))
	binary.LittleEndian.PutUint64(stream[offset+20:], math.Float64bits(maxAmount))
	// Zero flags are omitted, as in the SDK's canonical PutStream output.
	return stream
}

func encodeZ85ForXML(data []byte) string {
	var text strings.Builder
	text.Grow(len(data) + len(data)/4 + 2)
	for start := 0; start < len(data); start += 4 {
		count := len(data) - start
		if count > 4 {
			count = 4
		}
		var word uint32
		for j := 0; j < count; j++ {
			word |= uint32(data[start+j]) << (8 * j)
		}
		for j := 0; j < count+1; j++ {
			text.WriteByte(adobeTableAlphabet[word%85])
			word /= 85
		}
	}
	return text.String()
}
