package np3

import (
	"bytes"
	"encoding/binary"
	"errors"
	"fmt"
	"reflect"

	"github.com/justinthevoid/recipe/internal/models"
)

// ErrUnsupportedNativeEdit prevents a native preset save from silently dropping
// changes whose graphical/sample synchronization or representation is unknown.
var ErrUnsupportedNativeEdit = errors.New("unsupported native NP3 edit")

const (
	nativeGammaTag       = uint32(0x00000002)
	nativeNameTag        = uint32(0x00000200)
	nativeDescriptionTag = uint32(0x00010100)
	nativeGammaBytes     = 578
	nativeMaxFileBytes   = 1 << 20
	nativeGammaKey       = "np3_native_gamma257_be"
)

var native0310Prefix = []byte{'N', 'C', 'P', 0, 0, 0, 1, 0, 0, 0, 0, 4, '0', '3', '1', '0'}

type nativeRecord struct {
	tag        uint32
	header     int
	start, end int
}

type nativeDocument struct {
	source  []byte
	records []nativeRecord
	byTag   map[uint32]nativeRecord
	points  []models.ToneCurvePoint
}

// readNativeDocument handles only extended, explicitly tagged NCP0310 files.
// Compact legacy layouts and other versions keep their existing reader. Once
// the extended tagged signature is recognized, broken lengths/duplicates must
// not fall through into heuristic sampled-curve recovery.
func readNativeDocument(data []byte) (*nativeDocument, bool, error) {
	// 4-byte magic + version TLV + gamma TLV + 578-byte payload + footer.
	const minimumNativeSize = 4 + 12 + 8 + nativeGammaBytes + 4
	if !bytes.HasPrefix(data, native0310Prefix) || len(data) < minimumNativeSize {
		return nil, false, nil
	}
	fail := func(message string) (*nativeDocument, bool, error) {
		return nil, true, fmt.Errorf("native NCP0310: %s", message)
	}
	if len(data) > nativeMaxFileBytes {
		return fail("file exceeds size limit")
	}
	doc := &nativeDocument{source: data, byTag: make(map[uint32]nativeRecord)}
	cursor, footer := 4, false
	for cursor < len(data) {
		remaining := len(data) - cursor
		// Fixed-layout legacy descriptions may leave just one to three zero
		// padding bytes. They are not a malformed native gamma footer.
		if _, hasGamma := doc.byTag[nativeGammaTag]; !hasGamma && allZero(data[cursor:]) {
			return nil, false, nil
		}
		if remaining >= 4 && binary.BigEndian.Uint32(data[cursor:cursor+4]) == 0 {
			if remaining != 4 {
				return fail("trailing bytes after footer")
			}
			cursor += 4
			footer = true
			break
		}
		if remaining < 8 || len(doc.records) >= 4096 {
			return fail("truncated or excessive tag headers")
		}
		tag := binary.BigEndian.Uint32(data[cursor : cursor+4])
		length := uint64(binary.BigEndian.Uint32(data[cursor+4 : cursor+8]))
		if _, duplicate := doc.byTag[tag]; duplicate {
			return fail("duplicate tag")
		}
		if length > uint64(remaining-8) {
			return fail("tag length exceeds remaining bytes")
		}
		record := nativeRecord{tag: tag, header: cursor, start: cursor + 8, end: cursor + 8 + int(length)}
		doc.records = append(doc.records, record)
		doc.byTag[tag] = record
		cursor = record.end
	}
	gamma, found := doc.byTag[nativeGammaTag]
	if !found {
		// Some legacy metadata-only files end exactly at the last payload;
		// the native gamma footer contract does not apply to those layouts.
		return nil, false, nil
	}
	if !footer || cursor != len(data) {
		return fail("missing zero footer")
	}
	payload := data[gamma.start:gamma.end]
	if len(payload) != nativeGammaBytes || payload[0] != 'I' || payload[1] != '0' {
		return fail("unsupported native gamma record")
	}
	count := int(payload[8])
	if count < 2 || count > 20 {
		return fail("graphical point count outside 2..20")
	}
	doc.points = make([]models.ToneCurvePoint, count)
	for i := range doc.points {
		doc.points[i] = models.ToneCurvePoint{Input: int(payload[9+2*i]), Output: int(payload[10+2*i])}
		if i > 0 && doc.points[i].Input <= doc.points[i-1].Input {
			return fail("graphical X coordinates must increase strictly")
		}
	}
	return doc, true, nil
}

func allZero(data []byte) bool {
	for _, value := range data {
		if value != 0 {
			return false
		}
	}
	return true
}

func nativeText(data []byte) string {
	if at := bytes.IndexByte(data, 0); at >= 0 {
		data = data[:at]
	}
	return string(data)
}

// parameters locates each known value by tag, then reuses the existing scalar
// and color decoders. The temporary projection is not an exported NP3 file.
// Unknown records can therefore move known fields without changing their values.
func (doc *nativeDocument) parameters() (*np3Parameters, error) {
	params := &np3Parameters{rawData: bytes.Clone(doc.source)}
	projection := bytes.Repeat([]byte{0x80}, 388)
	for _, field := range []struct {
		tag    uint32
		offset int
		size   int
	}{
		{0x600, OffsetSharpening, 2}, {0x700, OffsetClarity, 2},
		{0x800, OffsetGrainAmount, 2}, {0x1400, OffsetGrainSize, 2},
		{0x1600, OffsetMidRangeSharpening, 2}, {0x1900, OffsetContrast, 2},
		{0x1a00, OffsetHighlights, 2}, {0x1b00, OffsetShadows, 2},
		{0x1c00, OffsetWhiteLevel, 2}, {0x1d00, OffsetBlackLevel, 2},
		{0x1e00, OffsetSaturation, 2}, {0x1f00, OffsetRedHue, 28},
		{0x2000, OffsetShadowsHue, 20},
	} {
		if record, found := doc.byTag[field.tag]; found {
			if record.end-record.start != field.size {
				return nil, fmt.Errorf("native tag 0x%x has an unsupported value extent", field.tag)
			}
			copy(projection[field.offset:field.offset+field.size], doc.source[record.start:record.end])
		}
	}
	extractBasicAdjustments(projection, params)
	extractEffects(projection, params)
	extractAdvancedAdjustments(projection, params)
	if _, found := doc.byTag[0x1f00]; found {
		extractColorBlender(projection, params)
	}
	if _, found := doc.byTag[0x2000]; found {
		extractColorGrading(projection, params)
	}
	sanitizeColorBlender(params)
	sanitizeColorGrading(params)
	// Retain the current treatment of out-of-range/sentinel scalar bytes.
	// An absent/neutral native tag is not a reason to infer a value from
	// unrelated text or curve bytes through legacy heuristics.
	if params.sharpening < -3 || params.sharpening > 9 {
		params.sharpening = 0
	}
	if params.clarity < -5 || params.clarity > 5 {
		params.clarity = 0
	}
	if params.midRangeSharpening < -5 || params.midRangeSharpening > 5 {
		params.midRangeSharpening = 0
	}
	for _, value := range []*int{&params.contrast, &params.highlights, &params.shadows, &params.whiteLevel, &params.blackLevel, &params.saturation} {
		if *value < -100 || *value > 100 {
			*value = 0
		}
	}
	doc.applyNativeCurve(params)
	return params, nil
}

// applyNativeCurve preserves the active source count, including a first (0,0).
// The independent 257 BE-u16 values are retained as opaque bytes, not converted
// into a competing parametric curve or inferred from graphical coordinates.
func (doc *nativeDocument) applyNativeCurve(params *np3Parameters) {
	params.toneCurvePointCount = len(doc.points)
	params.toneCurvePoints = make([]toneCurvePoint, len(doc.points))
	start := doc.byTag[nativeGammaTag].start
	for i, point := range doc.points {
		params.toneCurvePoints[i] = toneCurvePoint{position: start + 9 + 2*i, value1: byte(point.Input), value2: byte(point.Output)}
	}
	params.toneCurveRaw = nil
	params.parametricShadows, params.parametricDarks = 0, 0
	params.parametricLights, params.parametricHighlights = 0, 0
	if record, found := doc.byTag[nativeNameTag]; found {
		params.name = nativeText(doc.source[record.start:record.end])
	}
	params.description = ""
	if record, found := doc.byTag[nativeDescriptionTag]; found {
		params.description = nativeText(doc.source[record.start:record.end])
	}
}

func nativeASCII(text string, limit int) error {
	if len(text) > limit {
		return fmt.Errorf("native text exceeds %d bytes", limit)
	}
	for _, value := range []byte(text) {
		if value < 32 || value > 126 {
			return errors.New("native text edits currently require printable ASCII without NUL")
		}
	}
	return nil
}

// generateNative handles an existing tagged document, never a fresh XMP
// conversion. It applies only explicit supported changes, copying every other
// record byte-for-byte. No-edit means byte-identical data, not re-encoding.
func generateNative(doc *nativeDocument, recipe *models.UniversalRecipe, result *models.ConversionResult) ([]byte, error) {
	baseline, err := Parse(doc.source)
	if err != nil {
		return nil, fmt.Errorf("read native save baseline: %w", err)
	}
	before, after := *baseline, *recipe
	before.Name, after.Name = "", ""
	before.Description, after.Description = "", ""
	before.FormatSpecificBinary, after.FormatSpecificBinary = nil, nil
	before.SkipCurveSimplification, after.SkipCurveSimplification = false, false

	patches := make(map[uint32][]byte)
	setScalar := func(tag uint32, changed bool, value byte) error {
		if !changed {
			return nil
		}
		record, exists := doc.byTag[tag]
		if !exists || record.end-record.start != 2 {
			return fmt.Errorf("%w: scalar tag 0x%x has no supported two-byte representation", ErrUnsupportedNativeEdit, tag)
		}
		payload := bytes.Clone(doc.source[record.start:record.end])
		payload[0] = value
		patches[tag] = payload
		return nil
	}
	// Preserve the existing scalar encodings, but only update a located tag
	// when its actual user-facing value changed. Never normalize every tag.
	type integerScalar struct {
		tag uint32
		old int
		new int
	}
	for _, scalar := range []integerScalar{
		{0x1900, baseline.Contrast, recipe.Contrast},
		{0x1a00, baseline.Highlights, recipe.Highlights},
		{0x1b00, baseline.Shadows, recipe.Shadows},
		{0x1c00, baseline.Whites, recipe.Whites},
		{0x1d00, baseline.Blacks, recipe.Blacks},
		{0x1e00, baseline.Saturation, recipe.Saturation},
	} {
		if scalar.old != scalar.new && (scalar.new < -100 || scalar.new > 100) {
			return nil, fmt.Errorf("native scalar tag 0x%x outside -100..100", scalar.tag)
		}
		if err := setScalar(scalar.tag, scalar.old != scalar.new, EncodeSigned8(scalar.new)); err != nil {
			return nil, err
		}
	}
	after.Contrast, after.Highlights, after.Shadows = before.Contrast, before.Highlights, before.Shadows
	after.Whites, after.Blacks, after.Saturation = before.Whites, before.Blacks, before.Saturation
	if recipe.Sharpness != baseline.Sharpness {
		if recipe.Sharpness < 0 || recipe.Sharpness > 150 {
			return nil, errors.New("native sharpness outside 0..150")
		}
		if err := setScalar(0x600, true, EncodeScaled4(float64(recipe.Sharpness)/12.5-3)); err != nil {
			return nil, err
		}
	}
	if recipe.Clarity != baseline.Clarity {
		if recipe.Clarity < -100 || recipe.Clarity > 100 {
			return nil, errors.New("native clarity outside -100..100")
		}
		if err := setScalar(0x700, true, EncodeScaled4(float64(recipe.Clarity)/20)); err != nil {
			return nil, err
		}
	}
	if recipe.MidRangeSharpening != baseline.MidRangeSharpening {
		if !(recipe.MidRangeSharpening >= -5 && recipe.MidRangeSharpening <= 5) {
			return nil, errors.New("native mid-range sharpening outside -5..5")
		}
		if err := setScalar(0x1600, true, EncodeScaled4(recipe.MidRangeSharpening)); err != nil {
			return nil, err
		}
	}
	after.Sharpness, after.Clarity, after.MidRangeSharpening = before.Sharpness, before.Clarity, before.MidRangeSharpening
	gamma := doc.byTag[nativeGammaTag]
	if stored, exists := recipe.FormatSpecificBinary[nativeGammaKey]; exists && !bytes.Equal(stored, doc.source[gamma.start+64:gamma.end]) {
		return nil, fmt.Errorf("%w: sampled gamma edits are unsupported", ErrUnsupportedNativeEdit)
	}
	if !reflect.DeepEqual(before, after) {
		result.AddWarning(models.WarnCritical, "Native tagged edits", "", "An unsupported edit was refused; no preset was generated.", "Only metadata and the supported scalar adjustments can currently be saved without changing the native curve records.")
		return nil, fmt.Errorf("%w: curve, color or other unsupported changes cannot be saved safely", ErrUnsupportedNativeEdit)
	}
	if recipe.Name != baseline.Name {
		if err := nativeASCII(recipe.Name, 19); err != nil {
			return nil, err
		}
		record, exists := doc.byTag[nativeNameTag]
		if !exists || record.end-record.start != 20 {
			return nil, fmt.Errorf("%w: name field is not a 20-byte slot", ErrUnsupportedNativeEdit)
		}
		payload := make([]byte, 20)
		copy(payload, recipe.Name)
		patches[nativeNameTag] = payload
	}
	if recipe.Description != baseline.Description {
		if err := nativeASCII(recipe.Description, 254); err != nil {
			return nil, err
		}
		payload := append([]byte(recipe.Description), 0)
		if len(payload)%2 != 0 {
			payload = append(payload, 0)
		}
		patches[nativeDescriptionTag] = payload
	}
	if len(patches) == 0 {
		return bytes.Clone(doc.source), nil
	}
	var output bytes.Buffer
	output.Write(doc.source[:4])
	writeRecord := func(tag uint32, payload []byte) error {
		if output.Len()+8+len(payload)+4 > nativeMaxFileBytes {
			return errors.New("native edited document exceeds size limit")
		}
		var header [8]byte
		binary.BigEndian.PutUint32(header[:4], tag)
		binary.BigEndian.PutUint32(header[4:], uint32(len(payload)))
		output.Write(header[:])
		output.Write(payload)
		return nil
	}
	_, hasDescription := doc.byTag[nativeDescriptionTag]
	for _, record := range doc.records {
		if record.tag == nativeGammaTag && !hasDescription {
			if payload, changed := patches[nativeDescriptionTag]; changed {
				if err := writeRecord(nativeDescriptionTag, payload); err != nil {
					return nil, err
				}
			}
		}
		if payload, changed := patches[record.tag]; changed {
			if err := writeRecord(record.tag, payload); err != nil {
				return nil, err
			}
		} else {
			output.Write(doc.source[record.header:record.end])
		}
	}
	output.Write(doc.source[len(doc.source)-4:])
	if _, recognized, err := readNativeDocument(output.Bytes()); err != nil || !recognized {
		return nil, fmt.Errorf("native save validation failed: %v", err)
	}
	return output.Bytes(), nil
}
