package np3

// NativeCurveCarrier describes the NCP0310 tag-2 header and curve sizes.
// Bytes 2 through 5 hold the input and output ranges. Bytes 6 and 7 encode
// the scalar. The sample count is independent of the graphical point count.
type NativeCurveCarrier struct {
	PointCount       int
	SampledWordCount int

	InputMinByte  byte
	InputMaxByte  byte
	OutputMinByte byte
	OutputMaxByte byte

	ScalarWholeByte      byte
	ScalarHundredthsByte byte
}

// HasNonNeutralRange reports whether either range differs from [0, 255].
func (c NativeCurveCarrier) HasNonNeutralRange() bool {
	return c.InputMinByte != 0 || c.InputMaxByte != 255 ||
		c.OutputMinByte != 0 || c.OutputMaxByte != 255
}

// HasNonUnitScalar reports whether the native requested factor differs from
// byte pair [1,0], without inferring a Camera Raw gamma equivalent.
func (c NativeCurveCarrier) HasNonUnitScalar() bool {
	return c.ScalarWholeByte != 1 || c.ScalarHundredthsByte != 0
}

// InspectNativeCurveCarrier inspects only the exact tagged NCP0310 envelope
// supported by Recipe's source-preserving parser. recognized=false means the
// input belongs to another layout; recognized=true with an error means a
// malformed/unsupported recognized native envelope. No source bytes change.
func InspectNativeCurveCarrier(data []byte) (carrier NativeCurveCarrier, recognized bool, err error) {
	doc, recognized, err := readNativeDocument(data)
	if err != nil || !recognized {
		return NativeCurveCarrier{}, recognized, err
	}
	gamma := doc.byTag[nativeGammaTag]
	payload := data[gamma.start:gamma.end]
	// readNativeDocument already establishes tag length, marker and count.
	return NativeCurveCarrier{
		PointCount:           len(doc.points),
		SampledWordCount:     (len(payload) - 64) / 2,
		InputMinByte:         payload[2],
		InputMaxByte:         payload[3],
		OutputMinByte:        payload[4],
		OutputMaxByte:        payload[5],
		ScalarWholeByte:      payload[6],
		ScalarHundredthsByte: payload[7],
	}, true, nil
}
