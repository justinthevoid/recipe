package np3

import (
	"bytes"
	"hash/fnv"
	"reflect"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

// crates/recipe-core/tests/edits.rs makes the same files and edits and expects
// the same digest, so Go and Rust agree on every saved byte and error.
const (
	editCases  = 4000
	editDigest = 0x87dbb65579783e11
)

type sequence uint64

// next returns a number from 0 to n-1.
func (s *sequence) next(n int) int {
	*s = *s*6364136223846793005 + 1442695040888963407
	return int(uint64(*s) >> 33 % uint64(n))
}

// between returns a number from low to high.
func (s *sequence) between(low, high int) int { return low + s.next(high-low+1) }

type editFile struct {
	data    []byte
	tags    map[int]bool
	unknown [][]byte
}

// file makes a readable file: any stored values, some records missing, some
// unknown ones added, and one of several endings.
func (s *sequence) file() editFile {
	f := editFile{data: []byte("NCP\x00"), tags: map[int]bool{}}
	add := func(tag int, payload []byte) {
		f.data = append(f.data, recordBytes(uint32(tag), payload...)...)
		f.tags[tag] = true
	}
	unknown := func(tag int, payload []byte) {
		add(tag, payload)
		f.unknown = append(f.unknown, recordBytes(uint32(tag), payload...))
	}
	add(0x100, []byte("0310"))
	add(0x200, append([]byte("Generated"), make([]byte, 11)...))
	value := func(low, high int) byte {
		if s.next(12) == 0 {
			return []byte{0xff, 0x01, 0x00}[s.next(3)]
		}
		return byte(128 + s.between(low, high))
	}
	for tag := 0x300; tag <= 0x2000; tag += 0x100 {
		if s.next(30) == 0 {
			payload := make([]byte, s.next(9))
			for i := range payload {
				payload[i] = byte(s.next(256))
			}
			unknown(tag+0x80, payload)
		}
		payload := []byte{value(-100, 100), 1}
		switch tag {
		case 0x600:
			payload = []byte{value(-12, 36), 4}
		case 0x700, 0x1600:
			payload = []byte{value(-20, 20), 4}
		case 0x1f00:
			payload = make([]byte, 28)
			for i := range 24 {
				payload[i] = value(-100, 100)
			}
		case 0x2000:
			payload = make([]byte, 20)
			for zone := range 3 {
				hue := s.next(400)
				payload[4*zone], payload[4*zone+1] = byte(0x80|hue>>8), byte(hue)
				payload[4*zone+2], payload[4*zone+3] = 128, value(-100, 100)
				if s.next(2) == 0 {
					payload[4*zone+2] = value(0, 100)
				}
			}
			payload[16], payload[18] = value(0, 100), value(-100, 100)
		}
		if s.next(40) != 0 {
			add(tag, payload)
		}
	}
	comment := []byte("Note\x00\x00")
	switch s.next(9) {
	case 0: // Nothing follows the records.
	case 1:
		f.data = append(f.data, make([]byte, 4)...)
	case 2:
		f.data = append(f.data, make([]byte, max(0, 392-len(f.data)))...)
	case 3:
		f.data = append(f.data, make([]byte, 92)...)
	case 4, 5:
		add(0x10100, comment)
		f.data = append(f.data, make([]byte, 4*s.next(20))...)
	case 6:
		add(0x10100, comment)
		unknown(0x10200, []byte{7, 8})
		f.data = append(f.data, make([]byte, 40)...)
	case 7: // The payload holds what looks like a comment at the standard position.
		fake := append(make([]byte, max(0, 388-len(f.data)-8)), recordBytes(0x10100, comment...)...)
		unknown(0x10200, fake)
		f.data = append(f.data, make([]byte, 4)...)
	case 8: // Something unreadable follows.
		if s.next(2) == 0 {
			add(0x10100, comment)
		}
		f.data = append(f.data, make([]byte, 4*s.next(2))...)
		f.data = append(f.data, bytes.Repeat([]byte{0xff}, 60)...)
	}
	return f
}

// edit changes one setting and returns the tag of its record.
func (s *sequence) edit(r *models.UniversalRecipe) int {
	percent := s.between(-100, 100)
	field := s.next(47)
	switch {
	case field == 0:
		r.Sharpness = s.next(49) * 25 / 8
		return 0x600
	case field == 1:
		r.Clarity = 5 * s.between(-20, 20)
		return 0x700
	case field == 2:
		r.MidRangeSharpening = float64(s.between(-20, 20)) / 4
		return 0x1600
	case field < 9:
		levels := []*int{&r.Contrast, &r.Highlights, &r.Shadows, &r.Whites, &r.Blacks, &r.Saturation}
		*levels[field-3] = percent
		return 0x1900 + 0x100*(field-3)
	case field < 33:
		colors := []*models.ColorAdjustment{&r.Red, &r.Orange, &r.Yellow, &r.Green, &r.Aqua, &r.Blue, &r.Purple, &r.Magenta}
		c := colors[(field-9)/3]
		*[]*int{&c.Hue, &c.Saturation, &c.Luminance}[(field-9)%3] = percent
		return 0x1f00
	case field < 44:
		grading := *r.ColorGrading
		r.ColorGrading = &grading
		if field == 42 {
			grading.Blending = s.next(101)
			return 0x2000
		} else if field == 43 {
			grading.Balance = percent
			return 0x2000
		}
		zone := []*models.ColorGradingZone{&grading.Shadows, &grading.Midtone, &grading.Highlights}[(field-33)/3]
		switch (field - 33) % 3 {
		case 0:
			zone.Hue = s.next(361)
		case 1:
			zone.Chroma = s.next(101)
		case 2:
			zone.Brightness = percent
		}
		return 0x2000
	case field == 44:
		r.Description = []string{"", "New", "Caf\u00e9 at night", strings.Repeat("long ", 40) + "end"}[s.next(4)]
		return 0x10100
	case field == 45:
		r.Name = []string{"", "Renamed", "Twenty characters ok"}[s.next(3)]
		return 0x200
	case s.next(2) == 0:
		r.Exposure = 0.5
	default:
		r.PointCurve = []models.ToneCurvePoint{{Input: 0, Output: 10}, {Input: 255, Output: 250}}
	}
	return 0
}

func settingsOnly(r models.UniversalRecipe) models.UniversalRecipe {
	r.FormatSpecificBinary, r.NP3ColorData, r.NP3RawParams, r.NP3ToneCurveRaw = nil, nil, nil, nil
	return r
}

func TestGeneratedSingleEdits(t *testing.T) {
	s, digest, saves := sequence(1), fnv.New64a(), 0
	for i := range editCases {
		f := s.file()
		before := mustParse(t, f.data)
		keepsBytes(t, before, f.data)
		want := *before
		tag := s.edit(&want)
		saved, err := Generate(&want)
		if err != nil {
			digest.Write([]byte(err.Error()))
			if !strings.Contains(err.Error(), ErrUnsupportedNativeEdit.Error()) {
				t.Fatalf("case %d: %v", i, err)
			}
			tagged := readTaggedControls(f.data)
			fits := f.tags[tag]
			if tag == 0x10100 {
				fits = tagged.padded
			} else if tag == 0x200 {
				fits = len(want.Name) < 20
			}
			if fits {
				t.Fatalf("case %d: refused an edit of record 0x%x: %v", i, tag, err)
			}
			continue
		}
		digest.Write(saved)
		saves++
		after := mustParse(t, saved)
		if want.Description == "" && after.Description == "Imported preset." {
			want.Description = after.Description // The writer's stand-in for no comment.
		}
		if got, want := settingsOnly(*after), settingsOnly(want); !reflect.DeepEqual(got, want) {
			t.Fatalf("case %d, record 0x%x:\ngot  %+v\nwant %+v", i, tag, got, want)
		}
		if tag == 0x10100 {
			for _, record := range f.unknown {
				if !bytes.Contains(saved, record) {
					t.Fatalf("case %d: lost an unknown record", i)
				}
			}
			continue
		}
		changed := 0
		for at := range saved {
			if len(saved) != len(f.data) {
				t.Fatalf("case %d: the size changed", i)
			}
			if saved[at] != f.data[at] {
				changed++
			}
		}
		if changed > 2 && tag != 0x200 {
			t.Fatalf("case %d: one setting changed %d bytes", i, changed)
		}
	}
	if saves < editCases*3/4 {
		t.Errorf("only %d edits were saved", saves)
	}
	if digest.Sum64() != editDigest {
		t.Errorf("digest 0x%x, want 0x%x", digest.Sum64(), uint64(editDigest))
	}
}
