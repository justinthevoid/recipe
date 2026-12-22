package np3

import (
	"bytes"
	"encoding/binary"
	"fmt"
)

// controlFields gives each control record its value size and the position the
// fixed-offset decoders expect.
var controlFields = [...]struct {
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
	// complete means the records run up to a zero tag or the end of the file,
	// so a control that was not found is really absent.
	complete bool
	// padded means only zeros follow the records, so there is no curve either.
	padded bool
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
		cursor = record.end
	}
	for _, field := range controlFields {
		if tagged.has(field.tag) {
			return tagged
		}
	}
	return nil
}

func (tagged *taggedControls) has(tag uint32) bool {
	_, found := tagged.records[tag]
	return found
}

// storeControls writes edited standard positions back to the records they came
// from. A changed control without a record cannot be saved.
func (tagged *taggedControls) storeControls(data, before, after []byte) error {
	for _, field := range controlFields {
		old, new := before[field.offset:field.offset+field.size], after[field.offset:field.offset+field.size]
		if record, found := tagged.records[field.tag]; found {
			copy(data[record.start:record.end], new)
		} else if !bytes.Equal(old, new) {
			return fmt.Errorf("%w: missing tag 0x%x", ErrUnsupportedNativeEdit, field.tag)
		}
	}
	return nil
}
