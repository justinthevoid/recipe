package np3

// NativeCurveRequestedSettings contains the NCP0310 tag-2 range bounds
// normalized to [0, 1] and a scalar stored in whole units and hundredths.
type NativeCurveRequestedSettings struct {
	InputMin  float64
	InputMax  float64
	OutputMin float64
	OutputMax float64
	Scalar    float64
}

// InspectNativeCurveRequestedSettings reads the header without changing data.
// Other layouts return recognized=false. Malformed tagged records return an error.
func InspectNativeCurveRequestedSettings(data []byte) (settings NativeCurveRequestedSettings, recognized bool, err error) {
	carrier, recognized, err := InspectNativeCurveCarrier(data)
	if err != nil || !recognized {
		return NativeCurveRequestedSettings{}, recognized, err
	}
	const normalize8 = 1.0 / 255.0
	return NativeCurveRequestedSettings{
		InputMin:  float64(carrier.InputMinByte) * normalize8,
		InputMax:  float64(carrier.InputMaxByte) * normalize8,
		OutputMin: float64(carrier.OutputMinByte) * normalize8,
		OutputMax: float64(carrier.OutputMaxByte) * normalize8,
		Scalar:    float64(carrier.ScalarWholeByte) + float64(carrier.ScalarHundredthsByte)*0.01,
	}, true, nil
}
