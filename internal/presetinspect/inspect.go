// Package presetinspect reports what a preset file really sets.
//
// The converter's parsers fill a UniversalRecipe, where a missing field and an
// explicit zero look the same and unknown data is dropped. Inspect keeps those
// apart. It is read-only and shares no code with the conversion path.
// crates/recipe-core/src/inspect must return the same bytes for every input.
// docs/preset-inspection.md describes the JSON.
package presetinspect

import (
	"errors"
	"fmt"
	"strconv"
	"strings"
	"unicode/utf8"
)

const (
	schemaVersion  = 1
	maxRawBytes    = 256
	maxTextBytes   = 1024
	maxNameBytes   = 128
	maxNumberBytes = 32
	maxListed      = 256
	maxCurvePoints = 256
	maxTableIDs    = 64
)

// Inspect reports the contents of one preset as JSON. Format is "np3" or "xmp".
// It returns an error when the file as a whole cannot be read; a bad value in
// a readable file is reported on its own field.
func Inspect(data []byte, format string) ([]byte, error) {
	var out string
	var err error
	switch format {
	case "np3":
		out, err = inspectNP3(data)
	case "xmp":
		out, err = inspectXMP(data)
	default:
		return nil, fmt.Errorf("unknown format: %s (expected np3 or xmp)", format)
	}
	if err != nil {
		return nil, fmt.Errorf("inspect %s: %w", format, err)
	}
	return []byte(out), nil
}

// fieldLines splits one of the embedded field tables into words.
func fieldLines(table string) [][]string {
	var lines [][]string
	for _, line := range strings.Split(table, "\n") {
		words := strings.Fields(line)
		if len(words) > 0 && words[0] != "#" {
			lines = append(lines, words)
		}
	}
	return lines
}

// result is one field's report. Value and the limits are ready-made JSON.
type result struct {
	state    string // "set", "out_of_range", "inactive" or "malformed"
	reason   string // only when malformed
	value    string
	min, max string
	raw      string
	hasRaw   bool
	fullSize int // original size in bytes when value or raw was cut, else 0
}

func malformed(reason, raw string) result {
	return withRaw(result{state: "malformed", reason: reason}, raw)
}

func withRaw(r result, raw string) result {
	r.raw, r.fullSize = cut(raw, maxRawBytes)
	r.hasRaw = true
	return r
}

// malformedHex reports raw binary data.
func malformedHex(reason string, data []byte) result {
	r := result{state: "malformed", reason: reason, hasRaw: true}
	r.raw, r.fullSize = hexText(data)
	return r
}

func hexText(data []byte) (string, int) {
	if len(data) > maxRawBytes/2 {
		return fmt.Sprintf("%x", data[:maxRawBytes/2]), len(data)
	}
	return fmt.Sprintf("%x", data), 0
}

func textResult(s string) result {
	text, full := cut(s, maxTextBytes)
	return result{state: "set", value: quote(text), fullSize: full}
}

// ranged marks a numeric value that lies outside its limits. The value itself
// is always reported unchanged.
func ranged(value, min, max string) result {
	r := result{state: "set", value: value}
	if min != "" && !within(value, min, max) {
		r.state, r.min, r.max = "out_of_range", min, max
	}
	return r
}

func within(value, min, max string) bool {
	v, _ := strconv.ParseFloat(value, 64)
	lo, _ := strconv.ParseFloat(min, 64)
	hi, _ := strconv.ParseFloat(max, 64)
	return v >= lo && v <= hi
}

// cut shortens s to at most limit bytes on a character boundary. The second
// result is the original size, or 0 when nothing was removed.
func cut(s string, limit int) (string, int) {
	if len(s) <= limit {
		return s, 0
	}
	end := limit
	for !utf8.RuneStart(s[end]) {
		end--
	}
	return s[:end], len(s)
}

// shortName cuts a property name or table ID and shows that it did.
func shortName(s string) string {
	s, full := cut(s, maxNameBytes)
	if full > 0 {
		s += "..."
	}
	return s
}

// number rewrites a decimal such as "+0.50" or "5e-1" as the JSON number 0.5.
// It works on text, so no precision is lost and every platform agrees.
func number(s string) (string, bool) {
	s = strings.Trim(s, xmlSpace)
	if len(s) > maxNumberBytes {
		return "", false
	}
	negative := strings.HasPrefix(s, "-")
	if negative || strings.HasPrefix(s, "+") {
		s = s[1:]
	}
	exponent, hasExponent := "", false
	if i := strings.IndexAny(s, "eE"); i >= 0 {
		s, exponent, hasExponent = s[:i], s[i+1:], true
	}
	whole, fraction, _ := strings.Cut(s, ".")
	if whole+fraction == "" || strings.Trim(whole+fraction, "0123456789") != "" {
		return "", false
	}
	if hasExponent {
		var ok bool
		if whole, fraction, ok = shift(whole, fraction, exponent); !ok {
			return "", false
		}
	}
	whole = strings.TrimLeft(whole, "0")
	fraction = strings.TrimRight(fraction, "0")
	if whole == "" {
		whole = "0"
	}
	if fraction != "" {
		whole += "." + fraction
	}
	if negative && whole != "0" {
		whole = "-" + whole
	}
	return whole, true
}

// shift moves the decimal point as an exponent says. The number must still fit
// the size limit when written out.
func shift(whole, fraction, exponent string) (string, string, bool) {
	digits := strings.TrimPrefix(exponent, "-")
	left := digits != exponent
	if !left {
		digits = strings.TrimPrefix(exponent, "+")
	}
	if digits == "" || strings.Trim(digits, "0123456789") != "" {
		return "", "", false
	}
	if strings.Trim(whole+fraction, "0") == "" {
		return "", "", true
	}
	n, err := strconv.Atoi(digits)
	if err != nil || n > maxNumberBytes {
		return "", "", false
	}
	zeros := strings.Repeat("0", n)
	if left {
		whole = zeros + whole
		whole, fraction = whole[:len(whole)-n], whole[len(whole)-n:]+fraction
	} else {
		fraction += zeros
		whole, fraction = whole+fraction[:n], fraction[n:]
	}
	size := len(strings.TrimLeft(whole, "0")) + len(strings.TrimRight(fraction, "0"))
	return whole, fraction, size <= maxNumberBytes
}

// integer is number for settings that hold whole numbers. As in the converter,
// they take no exponent.
func integer(s string) (string, bool) {
	n, ok := number(s)
	return n, ok && !strings.Contains(n, ".") && !strings.ContainsAny(s, "eE")
}

type unknown struct {
	name, raw string
	unset     bool
	fullSize  int
}

// report collects fields in table order, then writes the JSON by hand. Both
// languages would otherwise need matching encoder settings.
type report struct {
	fields, absent strings.Builder
	unknown        []unknown
	unknownCount   int
}

func (r *report) addUnknown(u unknown) {
	r.unknownCount++
	if len(r.unknown) < maxListed {
		u.name = shortName(u.name)
		r.unknown = append(r.unknown, u)
	}
}

func (r *report) addAbsent(id string) {
	if r.absent.Len() > 0 {
		r.absent.WriteByte(',')
	}
	r.absent.WriteString(quote(id))
}

func (r *report) add(group, id string, f result) {
	b := &r.fields
	if b.Len() > 0 {
		b.WriteByte(',')
	}
	b.WriteString(quote(id) + `:{"group":` + quote(group) + `,"state":` + quote(f.state))
	if f.reason != "" {
		b.WriteString(`,"reason":` + quote(f.reason))
	}
	if f.value != "" {
		b.WriteString(`,"value":` + f.value)
	}
	if f.max != "" {
		b.WriteString(`,"range":[` + f.min + `,` + f.max + `]`)
	}
	if f.hasRaw {
		b.WriteString(`,"raw":` + quote(f.raw))
	}
	writeSize(b, f.fullSize)
	b.WriteByte('}')
}

func itoa(n int) string { return strconv.Itoa(n) }

func writeSize(b *strings.Builder, size int) {
	if size > 0 {
		b.WriteString(`,"cutFrom":` + itoa(size))
	}
}

// json writes the report without its closing brace, so a format can add keys.
func (r *report) json(format, extra string) string {
	return `{"schema":` + itoa(schemaVersion) + `,"format":` + quote(format) + extra +
		`,"fields":{` + r.fields.String() + `},"absent":[` + r.absent.String() + `]` + r.unknownJSON()
}

func (r *report) unknownJSON() string {
	var b strings.Builder
	b.WriteString(`,"notUnderstood":[`)
	for i, u := range r.unknown {
		if i > 0 {
			b.WriteByte(',')
		}
		b.WriteString(`{"name":` + quote(u.name) + `,"raw":` + quote(u.raw))
		if u.unset {
			b.WriteString(`,"unset":true`)
		}
		writeSize(&b, u.fullSize)
		b.WriteByte('}')
	}
	b.WriteString(`],"notUnderstoodCount":` + itoa(r.unknownCount))
	return b.String()
}

// quote writes valid UTF-8 as a JSON string, escaping only what JSON requires.
func quote(s string) string {
	var b strings.Builder
	b.WriteByte('"')
	for _, c := range s {
		switch {
		case c == '"' || c == '\\':
			b.WriteByte('\\')
			b.WriteRune(c)
		case c < 0x20:
			fmt.Fprintf(&b, `\u%04x`, c)
		default:
			b.WriteRune(c)
		}
	}
	b.WriteByte('"')
	return b.String()
}

var errTooLarge = errors.New("file is too large")
