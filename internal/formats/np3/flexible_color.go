package np3

import (
	"bytes"
	"encoding/binary"
	"fmt"
)

// FlexibleColorSource carries values that cannot be recovered losslessly
// from a UniversalRecipe. The legacy sharpness mapping truncates fractions.
type FlexibleColorSource struct {
	Sharpening float64
	Samples    *[NativeGammaSampleCount]uint16
}

// InspectFlexibleColor limits the v5 model to the NCP0310 layout used to
// calibrate it. In particular, never feed a legacy parser's guessed sliders
// or inferred tone points into the model. Call after Parse.
func InspectFlexibleColor(data []byte) (FlexibleColorSource, error) {
	var source FlexibleColorSource
	if len(data) < OffsetDescriptionLength || !bytes.HasPrefix(data, native0310Prefix) {
		return source, fmt.Errorf("v5 requires a Flexible Color NCP0310 preset")
	}
	// The reference bridge uses fixed offsets through the grading record.
	// Verify all of those TLVs, including the 20-byte name and 0020 base.
	cursor := len(native0310Prefix)
	for tag := 2; tag <= 0x20; tag++ {
		size := 2
		switch tag {
		case 2, 0x20:
			size = 20
		case 0x1f:
			size = 28
		}
		if binary.BigEndian.Uint32(data[cursor:]) != uint32(tag)<<8 || binary.BigEndian.Uint32(data[cursor+4:]) != uint32(size) {
			return source, fmt.Errorf("v5 requires standard NCP0310 controls at tag %#x", tag<<8)
		}
		if tag == 3 && binary.BigEndian.Uint16(data[cursor+8:]) != 0x20 {
			return source, fmt.Errorf("v5 requires the Flexible Color base")
		}
		cursor += 8 + size
	}
	samples, stored, err := InspectNativeGammaSamples(data)
	if err != nil {
		return source, err
	}
	if stored {
		for _, offset := range []int{OffsetContrast, OffsetHighlights, OffsetShadows, OffsetWhiteLevel, OffsetBlackLevel} {
			if binary.BigEndian.Uint16(data[offset:]) != 0x0101 {
				return source, fmt.Errorf("v5 stored curve requires inactive tone sliders")
			}
		}
		source.Samples = &samples
	} else if !compact0310(data) {
		return source, fmt.Errorf("v5 requires a compact or stored-curve NCP0310 preset")
	}
	for _, offset := range []int{OffsetSharpening, OffsetClarity, OffsetMidRangeSharpening} {
		value := DecodeScaled4(data[offset])
		lo, hi := -5., 5.
		if offset == OffsetSharpening {
			lo, hi = -3, 9
		}
		if data[offset+1] != 4 || value < lo || value > hi {
			return source, fmt.Errorf("v5 unsupported detail control at %#x", offset)
		}
	}
	// Parse deliberately sanitizes out-of-range legacy values. Here a
	// malformed control must not silently turn into a neutral adjustment.
	valid := func(offset, lo int) bool {
		b := data[offset]
		return b == 0xff || (DecodeSigned8(b) >= lo && DecodeSigned8(b) <= 100)
	}
	for _, offset := range []int{OffsetContrast, OffsetHighlights, OffsetShadows, OffsetWhiteLevel, OffsetBlackLevel, OffsetSaturation} {
		unset := offset != OffsetSaturation && data[offset] == 1
		if data[offset+1] != 1 || (!unset && !valid(offset, -100)) {
			return source, fmt.Errorf("v5 unsupported slider at %#x", offset)
		}
	}
	for offset := OffsetRedHue; offset <= OffsetMagentaBrightness; offset++ {
		if !valid(offset, -100) {
			return source, fmt.Errorf("v5 unsupported Color Blender value at %#x", offset)
		}
	}
	for _, offset := range []int{OffsetShadowsHue, OffsetMidtoneHue, OffsetHighlightsHue} {
		h := binary.BigEndian.Uint16(data[offset:])
		if (h != 0xffff && (h < 0x8000 || h > 0x8000+360)) || !valid(offset+2, 0) || !valid(offset+3, -100) {
			return source, fmt.Errorf("v5 unsupported grading zone at %#x", offset)
		}
	}
	if !valid(OffsetColorGradingBlending, 0) || !valid(OffsetColorGradingBalance, -100) {
		return source, fmt.Errorf("v5 unsupported grading blend or balance")
	}
	source.Sharpening = DecodeScaled4(data[OffsetSharpening])
	return source, nil
}
