package presetinspect

import (
	"bytes"
	_ "embed"
	"encoding/binary"
	"errors"
	"fmt"
	"strconv"
	"strings"
	"sync"
	"unicode/utf8"
)

// An NP3 file is "NCP", a zero byte and a run of records: a four-byte tag, a
// four-byte length and the payload, all big-endian. A zero tag ends the run.
const (
	minNP3Bytes   = 300
	maxNP3Bytes   = 1 << 20
	maxNP3Records = 4096
	firstTag      = 0x100 // format version
	notSet        = 0xFF  // value byte of a control the preset leaves alone
	curveInUse    = 0x01  // value byte of the tone sliders when a curve replaces them
)

//go:embed np3_fields.txt
var np3FieldTable string

//go:embed np3_records.txt
var np3RecordTable string

type np3Field struct {
	group, id, kind     string
	tag                 uint32
	size, offset, scale int
	min, max            string
}

var np3Fields = sync.OnceValue(func() []np3Field {
	var fields []np3Field
	for _, w := range fieldLines(np3FieldTable) {
		tag, _ := strconv.ParseUint(w[2], 0, 32)
		size, _ := strconv.Atoi(w[3])
		offset, _ := strconv.Atoi(w[4])
		scale, _ := strconv.Atoi(w[5])
		f := np3Field{group: w[0], id: w[1], kind: w[6], tag: uint32(tag), size: size, offset: offset, scale: scale}
		if len(w) > 7 {
			f.min, f.max = w[7], w[8]
		}
		fields = append(fields, f)
	}
	return fields
})

// record is a whole record that holds no setting.
type record struct {
	tag     uint32
	payload string // hex
}

// np3Records gives the documented meaning of such records.
var np3Records = sync.OnceValue(func() map[record]string {
	records := map[record]string{}
	for _, w := range fieldLines(np3RecordTable) {
		tag, _ := strconv.ParseUint(w[0], 0, 32)
		records[record{uint32(tag), w[1]}] = w[2]
	}
	return records
})

func inspectNP3(data []byte) (string, error) {
	if len(data) > maxNP3Bytes {
		return "", errTooLarge
	}
	if len(data) < minNP3Bytes {
		return "", errors.New("file is too small")
	}
	if !bytes.HasPrefix(data, []byte("NCP")) {
		return "", errors.New("not an NP3 file")
	}
	// Very old Recipe exports have no records. Their fields sit at fixed offsets
	// among zeros, so nothing in them says which ones were set.
	if binary.BigEndian.Uint32(data[4:]) != firstTag {
		return "", errors.New("no tagged records")
	}
	known := map[uint32]bool{}
	for _, f := range np3Fields() {
		known[f.tag] = true
	}

	r := &report{}
	payloads := map[uint32][]byte{}
	duplicate := map[uint32]bool{}
	var notSettings []string
	listed := map[uint32]bool{}
	terminated := false
	records := 0
	for pos := 4; pos < len(data); {
		rest := data[pos:]
		if len(rest) < 4 || binary.BigEndian.Uint32(rest) == 0 {
			terminated = len(rest) >= 4
			// Older files pad the end with zeros.
			if len(bytes.Trim(rest, "\x00")) > 0 {
				if !terminated {
					return "", errors.New("truncated record")
				}
				raw, full := hexText(rest[4:])
				r.addUnknown(unknown{name: "trailing", raw: raw, fullSize: full})
			}
			break
		}
		if len(rest) < 8 || uint64(binary.BigEndian.Uint32(rest[4:])) > uint64(len(rest)-8) {
			return "", errors.New("truncated record")
		}
		if records++; records > maxNP3Records {
			return "", errors.New("too many records")
		}
		tag, size := binary.BigEndian.Uint32(rest), int(binary.BigEndian.Uint32(rest[4:]))
		payload := rest[8 : 8+size]
		pos += 8 + size
		if !known[tag] {
			raw, full := hexText(payload)
			if meaning := np3Records()[record{tag, raw}]; meaning != "" && !listed[tag] {
				listed[tag] = true
				notSettings = append(notSettings, fmt.Sprintf(`{"name":"0x%08x","raw":"%s","meaning":"%s"}`, tag, raw, meaning))
				continue
			}
			r.addUnknown(unknown{name: fmt.Sprintf("0x%08x", tag), raw: raw, fullSize: full,
				unset: size == 2 && payload[0] == notSet})
		} else if _, seen := payloads[tag]; seen {
			duplicate[tag] = true
		} else {
			payloads[tag] = payload
		}
	}
	for _, f := range np3Fields() {
		payload, ok := payloads[f.tag]
		switch {
		case !ok:
			r.addAbsent(f.id)
		case duplicate[f.tag]:
			r.add(f.group, f.id, malformedHex("duplicate", payload))
		case f.size != 0 && len(payload) != f.size:
			r.add(f.group, f.id, malformedHex("wrong_size", payload))
		default:
			r.add(f.group, f.id, f.read(payload))
		}
	}
	return r.json("np3", `,"terminated":`+strconv.FormatBool(terminated)) +
		`,"notSettings":[` + strings.Join(notSettings, ",") + `]}`, nil
}

func (f np3Field) read(p []byte) result {
	switch f.kind {
	case "text":
		text, _, _ := bytes.Cut(p, []byte{0})
		if !utf8.Valid(text) {
			return malformedHex("not_text", p)
		}
		return textResult(string(text))
	case "base":
		if p[0] != notSet {
			return malformedHex("unexpected_unit", p)
		}
		return withRaw(result{state: "set", value: itoa(int(p[f.offset]))}, fmt.Sprintf("%x", p))
	case "points", "bounds", "gamma", "samples":
		if p[0] != 'I' || p[1] != '0' {
			return malformedHex("unknown_curve", p)
		}
		return f.readCurve(p)
	}

	// Everything else is one value byte (two for a hue) with a unit byte.
	raw := p[f.offset : f.offset+1]
	divisor := 1
	if f.kind == "quarter" {
		divisor = 4
	}
	if f.kind == "hue" {
		raw = p[f.offset : f.offset+2]
	}
	shown := raw
	if f.size == 2 {
		shown = p
	}
	var r result
	switch {
	case raw[0] == notSet && raw[len(raw)-1] == notSet, f.kind == "tone" && raw[0] == curveInUse:
		r = result{state: "inactive"}
	case int(p[f.scale]) != divisor:
		return malformedHex("unexpected_unit", append(bytes.Clone(raw), p[f.scale]))
	case f.kind == "hue":
		r = ranged(itoa(int(raw[0]&0x0F)<<8|int(raw[1])), f.min, f.max)
	default:
		r = ranged(hundredths((int(raw[0])-0x80)*100/divisor), f.min, f.max)
	}
	r.raw, r.hasRaw = fmt.Sprintf("%x", shown), true
	return r
}

func hundredths(n int) string {
	sign := ""
	if n < 0 {
		sign, n = "-", -n
	}
	s, _ := number(fmt.Sprintf("%s%d.%02d", sign, n/100, n%100))
	return s
}

func (f np3Field) readCurve(p []byte) result {
	var values []string
	switch f.kind {
	case "bounds":
		bounds := p[f.offset : f.offset+4]
		// The writer refuses such a curve too.
		if bounds[1] <= bounds[0] || bounds[3] <= bounds[2] {
			return malformedHex("bad_bounds", bounds)
		}
		for _, b := range bounds {
			values = append(values, itoa(int(b)))
		}
	case "gamma":
		whole, part := int(p[f.offset]), int(p[f.offset+1])
		if part > 99 {
			return malformedHex("not_a_number", p[f.offset:f.offset+2])
		}
		r := ranged(hundredths(whole*100+part), f.min, f.max)
		r.raw, r.hasRaw = fmt.Sprintf("%x", p[f.offset:f.offset+2]), true
		return r
	case "points":
		count := int(p[f.offset])
		graph := p[f.offset+1 : 64]
		if count < 2 || count > 20 {
			return malformedHex("bad_points", p[f.offset:64])
		}
		for i := range count {
			x, y := graph[2*i], graph[2*i+1]
			if i > 0 && x <= graph[2*i-2] {
				return malformedHex("bad_points", p[f.offset:64])
			}
			values = append(values, fmt.Sprintf("[%d,%d]", x, y))
		}
	case "samples":
		// Presets in use exceed 32767, so no limit is assumed.
		for at := f.offset; at < f.size; at += 2 {
			values = append(values, itoa(int(binary.BigEndian.Uint16(p[at:]))))
		}
	}
	return result{state: "set", value: "[" + strings.Join(values, ",") + "]"}
}
