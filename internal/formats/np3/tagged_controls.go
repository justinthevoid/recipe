package np3

import (
	"bytes"
	"encoding/binary"
	"fmt"
	"reflect"

	"github.com/justinthevoid/recipe/internal/models"
)

// controlFields gives each control record its value size and the position the
// fixed-offset decoders expect.
var controlFields = [...]struct {
	tag    uint32
	offset int
	size   int
}{
	{0x600, OffsetSharpening, 2}, {0x700, OffsetClarity, 2},
	{0x1600, OffsetMidRangeSharpening, 2}, {0x1900, OffsetContrast, 2},
	{0x1a00, OffsetHighlights, 2}, {0x1b00, OffsetShadows, 2},
	{0x1c00, OffsetWhiteLevel, 2}, {0x1d00, OffsetBlackLevel, 2},
	{0x1e00, OffsetSaturation, 2}, {0x1f00, OffsetRedHue, 28},
	{0x2000, OffsetShadowsHue, 20},
}

const controlsEnd = OffsetDescriptionLength - 4

// projectControls copies control records to their standard positions. A missing
// record reads as neutral. The result is not an exported NP3 file.
func projectControls(source []byte, records map[uint32]nativeRecord) ([]byte, error) {
	projection := bytes.Repeat([]byte{BiasValue}, controlsEnd)
	for _, hue := range []int{OffsetShadowsHue, OffsetMidtoneHue, OffsetHighlightsHue} {
		projection[hue], projection[hue+1] = EncodeHue12(0)
	}
	for _, field := range controlFields {
		if record, found := records[field.tag]; found {
			if record.end-record.start != field.size {
				return nil, fmt.Errorf("native tag 0x%x has an unsupported value extent", field.tag)
			}
			copy(projection[field.offset:], source[record.start:record.end])
		}
	}
	return projection, nil
}

// taggedControls locates the records of an NCP0310 file that has no stored
// curve. Its records need not sit at the standard positions.
type taggedControls struct {
	records map[uint32]nativeRecord
	// end is where the readable records stop.
	end int
	// complete means the records run up to a zero tag or the end of the file,
	// so a control that was not found is really absent.
	complete bool
	// padded means only zeros follow the records, so there is no curve either.
	padded bool
	// fixed means every control sits at its standard position, so the bytes
	// around the records can be read by position too.
	fixed bool
	// oldOrder marks files whose records do not say where the values are.
	oldOrder bool
}

// oldOrderTags lists the records, each with two value bytes, that follow the
// name in files from Recipe's first tagged writers. Those writers put the
// records in this order but the values at the standard positions. For example,
// sharpening is at 82, inside record 0x800. No other file has this order.
var oldOrderTags = [...]uint32{
	0x300, 0x400, 0x500, 0x800, 0x900, 0xa00, 0xb00, 0xc00, 0xd00, 0xe00, 0xf00, 0x1000, 0x1100, 0x1200,
	0x1300, 0x1500, 0x1700, 0x1800, 0x600, 0x700, 0x1400, 0x1600, 0x1900, 0x1a00, 0x1b00, 0x1c00, 0x1d00, 0x1e00,
}

func (tagged *taggedControls) hasOldOrder(size int) bool {
	for i, tag := range oldOrderTags {
		if record, found := tagged.records[tag]; !found || record.header != 44+10*i || record.end-record.start != 2 {
			return false
		}
	}
	return size >= controlsEnd && !tagged.has(0x2000)
}

// readTaggedControls returns nil when the file has no control records.
func readTaggedControls(data []byte) *taggedControls {
	if !bytes.HasPrefix(data, native0310Prefix) {
		return nil
	}
	tagged := &taggedControls{records: make(map[uint32]nativeRecord)}
	for cursor := 4; ; {
		rest := data[cursor:]
		if allZero(rest) {
			tagged.complete, tagged.padded = true, true
			break
		}
		if len(rest) < 8 {
			break
		}
		tag, length := binary.BigEndian.Uint32(rest), uint64(binary.BigEndian.Uint32(rest[4:]))
		if tag == 0 {
			tagged.complete = true
			break
		}
		if _, duplicate := tagged.records[tag]; duplicate || length > uint64(len(rest)-8) {
			break
		}
		record := nativeRecord{tag: tag, header: cursor, start: cursor + 8, end: cursor + 8 + int(length)}
		tagged.records[tag] = record
		cursor, tagged.end = record.end, record.end
	}
	controls := 0
	tagged.fixed = true
	for _, field := range controlFields {
		if record, found := tagged.records[field.tag]; found {
			controls++
			tagged.fixed = tagged.fixed && record.start == field.offset
		}
	}
	if controls == 0 {
		return nil
	}
	tagged.oldOrder = tagged.hasOldOrder(len(data))
	tagged.fixed = tagged.fixed || tagged.oldOrder
	return tagged
}

// project returns the controls at their standard positions.
func (tagged *taggedControls) project(data []byte) ([]byte, error) {
	if tagged.oldOrder {
		return bytes.Clone(data[:controlsEnd]), nil
	}
	projection, err := projectControls(data, tagged.records)
	if err == nil && tagged.fixed && !tagged.complete {
		// Controls the damaged part hides are still read at their position.
		copy(projection, data)
	}
	return projection, err
}

func (tagged *taggedControls) has(tag uint32) bool {
	_, found := tagged.records[tag]
	return found
}

// storeControls writes edited standard positions back to the records they came
// from. A changed control without a record cannot be saved.
func (tagged *taggedControls) storeControls(data, before, after []byte) error {
	if tagged.oldOrder {
		copy(data, after)
		return nil
	}
	for _, field := range controlFields {
		old, new := before[field.offset:field.offset+field.size], after[field.offset:field.offset+field.size]
		if bytes.Equal(old, new) {
			continue
		}
		record, found := tagged.records[field.tag]
		if !found {
			return fmt.Errorf("%w: missing tag 0x%x", ErrUnsupportedNativeEdit, field.tag)
		}
		copy(data[record.start:record.end], new)
	}
	return nil
}

func writeControls(data []byte, params *np3Parameters) {
	writeBasicAdjustments(data, params)
	writeAdvancedAdjustments(data, params)
	writeColorBlender(data, params)
	writeColorGrading(data, params)
}

// editSource saves params into a copy of the file they were read from. Only
// bytes whose setting changed are written, so a save without edits returns the
// same file. An edit that has no known place in the file is refused.
func editSource(recipe *models.UniversalRecipe, params *np3Parameters) ([]byte, error) {
	source := params.rawData
	baseline, err := parse(source)
	if err != nil {
		return nil, err
	}
	if !reflect.DeepEqual(withoutControls(recipe), withoutControls(baseline)) {
		return nil, fmt.Errorf("%w: the tone curve or a setting that NP3 does not have", ErrUnsupportedNativeEdit)
	}
	old, err := convertToNP3Parameters(baseline)
	if err != nil {
		return nil, err
	}
	tagged := readTaggedControls(source)
	before := source
	if tagged != nil {
		if before, err = tagged.project(source); err != nil {
			return nil, err
		}
	}
	was, now, after := bytes.Clone(before), bytes.Clone(before), bytes.Clone(before)
	writeControls(was, old)
	writeControls(now, params)
	for i := range after {
		if was[i] != now[i] {
			after[i] = now[i]
		}
	}
	for _, hue := range []int{OffsetShadowsHue, OffsetMidtoneHue, OffsetHighlightsHue} {
		// An edited wheel gets the standard hue bytes, which v5 requires.
		if len(after) > hue+3 && !bytes.Equal(was[hue:hue+4], now[hue:hue+4]) {
			copy(after[hue:hue+2], now[hue:hue+2])
		}
	}
	data := bytes.Clone(source)
	if !bytes.Equal(before, after) {
		if tagged == nil {
			return nil, fmt.Errorf("%w: no control records", ErrUnsupportedNativeEdit)
		}
		if err := tagged.storeControls(data, before, after); err != nil {
			return nil, err
		}
	}
	if recipe.Name != baseline.Name {
		if tagged == nil || !tagged.storeName(data, recipe.Name) {
			return nil, fmt.Errorf("%w: no place for the name", ErrUnsupportedNativeEdit)
		}
	}
	if old.description == params.description {
		return data, nil
	}
	return editDescription(data, tagged, params)
}

// withoutControls leaves what an NP3 without a stored curve has no place for.
func withoutControls(recipe *models.UniversalRecipe) models.UniversalRecipe {
	r := *recipe
	r.Name, r.Description, r.ColorGrading, r.FormatSpecificBinary = "", "", nil, nil
	r.Sharpness, r.Clarity, r.MidRangeSharpening = 0, 0, 0
	r.Contrast, r.Highlights, r.Shadows, r.Whites, r.Blacks, r.Saturation = 0, 0, 0, 0, 0, 0
	for _, color := range []*models.ColorAdjustment{&r.Red, &r.Orange, &r.Yellow, &r.Green, &r.Aqua, &r.Blue, &r.Purple, &r.Magenta} {
		*color = models.ColorAdjustment{}
	}
	r.SkipCurveSimplification = false
	return r
}

// storeName writes a name that fits the 20-byte slot of a name record.
func (tagged *taggedControls) storeName(data []byte, name string) bool {
	record, found := tagged.records[nativeNameTag]
	if !found || record.end-record.start != 20 || nativeASCII(name, 19) != nil {
		return false
	}
	clear(data[record.start:record.end])
	copy(data[record.start:], name)
	return true
}

func editDescription(data []byte, tagged *taggedControls, params *np3Parameters) ([]byte, error) {
	if tagged != nil && tagged.standardComment(data) {
		return appendRecords(data[:controlsEnd], params)
	}
	refuse := fmt.Errorf("%w: no place for the description", ErrUnsupportedNativeEdit)
	if tagged == nil || tagged.oldOrder {
		return nil, refuse
	}
	payload, err := commentPayload(params.description)
	if err != nil {
		return nil, err
	}
	head, tail := data[:tagged.end], data[tagged.end:]
	if record, found := tagged.records[nativeDescriptionTag]; found {
		head, tail = data[:record.header], data[record.end:]
	} else if text, found := fixedComment(data, tagged); found && allZero(data[tagged.end:OffsetDescriptionLength]) && allZero(data[OffsetDescriptionText+len(text):]) {
		tail = nil
	} else if !tagged.padded {
		return nil, refuse
	}
	out := bytes.Clone(head)
	out = binary.BigEndian.AppendUint32(out, nativeDescriptionTag)
	out = binary.BigEndian.AppendUint32(out, uint32(len(payload)))
	out = append(append(out, payload...), tail...)
	if len(tail) < 4 && allZero(tail) {
		out = append(out, make([]byte, 4-len(tail))...)
	}
	want, err := parse(data)
	if err != nil {
		return nil, err
	}
	got, err := parse(out)
	if err != nil {
		return nil, fmt.Errorf("%w: %v", refuse, err)
	}
	want.Description = nativeDescription(payload)
	for _, r := range []*models.UniversalRecipe{want, got} {
		// These copies of the file's own bytes are not settings.
		r.FormatSpecificBinary, r.NP3ColorData, r.NP3RawParams, r.NP3ToneCurveRaw = nil, nil, nil, nil
	}
	if !reflect.DeepEqual(want, got) {
		return nil, refuse
	}
	return out, nil
}

// standardComment reports whether the file is laid out as Recipe writes it: the
// controls end at the standard position and only a comment and zeros follow. An
// unknown record can hold the same bytes there, so its records decide.
func (tagged *taggedControls) standardComment(data []byte) bool {
	end := tagged.end
	if record, found := tagged.records[nativeDescriptionTag]; found {
		end = record.header
	}
	return end == controlsEnd && compact0310(data)
}

// fixedComment returns the comment that older Recipe files keep at a fixed
// position, behind an empty record tag.
func fixedComment(data []byte, tagged *taggedControls) ([]byte, bool) {
	if !tagged.fixed || (tagged.end > controlsEnd && !tagged.oldOrder) || len(data) < OffsetDescriptionText || !allZero(data[controlsEnd:OffsetDescriptionLength]) {
		return nil, false
	}
	size := uint64(binary.BigEndian.Uint32(data[OffsetDescriptionLength:]))
	if size == 0 || size > 3*MaxDescriptionLength+2 || size > uint64(len(data)-OffsetDescriptionText) {
		return nil, false
	}
	return data[OffsetDescriptionText : OffsetDescriptionText+size], true
}
