package np3

import "encoding/binary"

// NativeGammaSampleCount is the number of 16-bit words in NCP0310 tag 2.
const NativeGammaSampleCount = 257

// InspectNativeGammaSamples reads the big-endian words following the 64-byte
// header. It leaves the graphical curve points and the input bytes unchanged.
// Other layouts return recognized=false. Malformed tagged records return an error.
func InspectNativeGammaSamples(data []byte) (samples [NativeGammaSampleCount]uint16, recognized bool, err error) {
	doc, recognized, err := readNativeDocument(data)
	if err != nil || !recognized {
		return [NativeGammaSampleCount]uint16{}, recognized, err
	}

	record := doc.byTag[nativeGammaTag]
	payload := data[record.start:record.end]
	// readNativeDocument already enforces the 578-byte record and I0 marker;
	// the remaining 514 bytes are exactly 257 16-bit values.
	for i := range samples {
		off := 64 + 2*i
		samples[i] = binary.BigEndian.Uint16(payload[off : off+2])
	}
	return samples, true, nil
}
