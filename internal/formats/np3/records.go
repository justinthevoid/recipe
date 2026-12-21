package np3

import (
	"bytes"
	"encoding/binary"
	"errors"
	"unicode/utf16"
	"unicode/utf8"

	"github.com/justinthevoid/recipe/internal/models"
)

// A compact 0310 ends after the controls or a single comment and zero
// footer. Its UTF-8 payload must never be scanned as legacy curve data.
func compact0310(data []byte) bool {
	if len(data) < OffsetDescriptionLength || !bytes.HasPrefix(data, native0310Prefix) {
		return false
	}
	switch binary.BigEndian.Uint32(data[OffsetDescriptionLength-4:]) {
	case 0:
		return len(data) == OffsetDescriptionLength
	case nativeDescriptionTag:
		if len(data) < OffsetDescriptionText {
			return false
		}
		n := binary.BigEndian.Uint32(data[OffsetDescriptionLength:])
		return n <= 3*MaxDescriptionLength+2 && int(n) <= len(data)-OffsetDescriptionText && allZero(data[OffsetDescriptionText+int(n):])
	}
	return false
}

// Nikon counts UTF-16 code units but stores UTF-8 with a NUL terminator
// and zero padding. The declared byte length includes both.
func commentPayload(text string) ([]byte, error) {
	if !utf8.ValidString(text) || bytes.IndexByte([]byte(text), 0) >= 0 {
		return nil, errors.New("NP3 description must be valid UTF-8 without NUL")
	}
	units := 0
	for i, c := range text {
		units += utf16.RuneLen(c)
		if units > MaxDescriptionLength {
			text = text[:i]
			break
		}
	}
	payload := append([]byte(text), 0)
	if len(payload)%2 != 0 {
		payload = append(payload, 0)
	}
	return payload, nil
}

// Normalize in bounded space. The last value wins for duplicate inputs.
// A linear (identity) curve yields no points, so the sliders stay in effect.
// Remove the least significant interior point (smallest triangle area)
// until the graph fits, preserving both endpoints and sharp bends.
func masterPoints(input []models.ToneCurvePoint) []toneCurvePoint {
	points := boundedPoints(input)
	if len(points) < 2 || isIdentityCurve(points) {
		return nil
	}
	for len(points) > 20 {
		index, best := 1, 1<<30
		for i := 1; i < len(points)-1; i++ {
			a, b, c := points[i-1], points[i], points[i+1]
			area := int(b.value1-a.value1)*(int(c.value2)-int(a.value2)) - int(c.value1-a.value1)*(int(b.value2)-int(a.value2))
			if area < 0 {
				area = -area
			}
			if area < best {
				index, best = i, area
			}
		}
		points = append(points[:index], points[index+1:]...)
	}
	return points
}

// boundedPoints clamps a Lightroom curve to 0-255, sorts it by input and
// keeps the last output for a repeated input.
func boundedPoints(input []models.ToneCurvePoint) []toneCurvePoint {
	var seen [256]bool
	var output [256]byte
	for _, pt := range input {
		x := min(255, max(0, pt.Input))
		seen[x] = true
		output[x] = byte(min(255, max(0, pt.Output)))
	}
	var points []toneCurvePoint
	for x, ok := range seen {
		if ok {
			points = append(points, toneCurvePoint{value1: byte(x), value2: output[x]})
		}
	}
	return points
}

// isIdentityCurve reports whether the points are the full-range diagonal from
// (0,0) to (255,255). Lightroom writes this linear default into most presets;
// treating it as a custom curve would put the NP3 into curve mode and discard
// the five tone sliders. A diagonal that starts above 0 or ends below 255
// still clips the ends, so it stays a custom curve.
func isIdentityCurve(points []toneCurvePoint) bool {
	if len(points) < 2 {
		return false
	}
	first, last := points[0], points[len(points)-1]
	if first.value1 != 0 || first.value2 != 0 || last.value1 != 255 || last.value2 != 255 {
		return false
	}
	for _, pt := range points {
		if pt.value1 != pt.value2 {
			return false
		}
	}
	return true
}

// linearPointCurve reports whether a Lightroom master curve is the linear
// default, which needs no NP3 curve and no warning.
func linearPointCurve(input []models.ToneCurvePoint) bool {
	return isIdentityCurve(boundedPoints(input))
}

func appendRecords(data []byte, p *np3Parameters) ([]byte, error) {
	text := p.description
	placeholder := text == "" && len(p.toneCurvePoints) == 0
	if placeholder {
		// Retain the existing Imaging Cloud fallback for slider-only presets.
		text = "Imported preset."
	}
	if text != "" {
		payload, err := commentPayload(text)
		if err != nil {
			return nil, err
		}
		data = binary.BigEndian.AppendUint32(data, nativeDescriptionTag)
		data = binary.BigEndian.AppendUint32(data, uint32(len(payload)))
		data = append(data, payload...)
	}
	if len(p.toneCurvePoints) > 0 {
		for _, offset := range []int{OffsetContrast, OffsetHighlights, OffsetShadows, OffsetWhiteLevel, OffsetBlackLevel} {
			data[offset] = 1
		}
		record := make([]byte, nativeGammaBytes)
		copy(record, []byte{'I', '0', 0, 255, 0, 255, 1, 0, byte(len(p.toneCurvePoints))})
		for i, pt := range p.toneCurvePoints {
			record[9+2*i], record[10+2*i] = pt.value1, pt.value2
		}
		bank, err := GammaBankFromPoints(record)
		if err != nil {
			return nil, err
		}
		for i, code := range bank {
			binary.BigEndian.PutUint16(record[64+2*i:], code)
		}
		data = binary.BigEndian.AppendUint32(data, nativeGammaTag)
		data = binary.BigEndian.AppendUint32(data, nativeGammaBytes)
		data = append(data, record...)
	}
	data = binary.BigEndian.AppendUint32(data, 0)
	if placeholder {
		data = append(data, make([]byte, 480-len(data))...)
	}
	return data, nil
}
