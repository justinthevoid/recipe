package np3

import (
	"bytes"
	"crypto/sha256"
	"encoding/binary"
	"errors"
	"fmt"
	"math"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

var nativeFixtures = []struct {
	path string
	sha  string
	n    int
}{
	{"preset-3.np3", "4ff8065d64470a8f8e71cd6dc12f888c13a43ddda05e8b8a4fd57f69112a706d", 8},
	{"bi0-curve-offset.np3", "5ddc1e0cd4c2ebdc595cde744e51fbd4d777c25dbd0deada66b24d58be076144", 8},
	{"preset-2.np3", "eed2973bd97157cffda2b8aef533a0901a5f10b7709eba215e21c5cef36fa10f", 8},
	{"preset-4.NP3", "535d08e3c0fa578225ffbf3d090ea03adc7d5c56c921c39ca3c186278a621a1a", 6},
	{"densify-curves-input.np3", "99a002e67503f55db702b4ac45f3a65e4876908f705645a240ff3c6e2b4143e2", 6},
}

func nativeFixture(t *testing.T, index int) []byte {
	t.Helper()
	f := nativeFixtures[index]
	p := filepath.Join("testdata", f.path)
	data, err := os.ReadFile(p)
	if err != nil {
		t.Fatal(err)
	}
	if fmt.Sprintf("%x", sha256.Sum256(data)) != f.sha {
		t.Fatal("original fixture changed")
	}
	before := bytes.Clone(data)
	t.Cleanup(func() {
		now, err := os.ReadFile(p)
		if err != nil || !bytes.Equal(before, now) {
			t.Error("original fixture modified")
		}
	})
	// Exercise both neutral and non-neutral synthetic header ranges.
	nativePayloads(t, data)[2][4] = byte(index)
	return data
}

// Separate test-side envelope walk: no production nativeDocument helpers.
func nativePayloads(t *testing.T, data []byte) map[uint32][]byte {
	t.Helper()
	if len(data) < 20 || !bytes.Equal(data[:4], []byte{'N', 'C', 'P', 0}) || !bytes.Equal(data[len(data)-4:], make([]byte, 4)) {
		t.Fatal("bad envelope")
	}
	out := make(map[uint32][]byte)
	pos := 4
	for pos < len(data)-4 {
		if pos+8 > len(data)-4 {
			t.Fatal("truncated tag")
		}
		tag := binary.BigEndian.Uint32(data[pos:])
		size := uint64(binary.BigEndian.Uint32(data[pos+4:]))
		if tag == 0 || out[tag] != nil || size > uint64(len(data)-4-pos-8) {
			t.Fatal("invalid tag or extent")
		}
		out[tag] = data[pos+8 : pos+8+int(size)]
		pos += 8 + int(size)
	}
	if pos != len(data)-4 {
		t.Fatal("footer not at a record boundary")
	}
	return out
}

func mustNativeParse(t *testing.T, data []byte) *models.UniversalRecipe {
	t.Helper()
	r, err := Parse(data)
	if err != nil {
		t.Fatal(err)
	}
	return r
}

func TestNativeTaggedOriginalPointsAndOpaqueGamma(t *testing.T) {
	for i, f := range nativeFixtures {
		t.Run(f.path, func(t *testing.T) {
			data := nativeFixture(t, i)
			fields := nativePayloads(t, data)
			r := mustNativeParse(t, data)
			if len(r.PointCurve) != f.n {
				t.Fatalf("got %d points, need %d", len(r.PointCurve), f.n)
			}
			for j, point := range r.PointCurve {
				if point.Input != int(fields[2][9+2*j]) || point.Output != int(fields[2][10+2*j]) {
					t.Fatal("original graphical point missing or shifted")
				}
			}
			if !bytes.Equal(r.FormatSpecificBinary[nativeGammaKey], fields[2][64:]) || len(r.FormatSpecificBinary[nativeGammaKey]) != 514 {
				t.Fatal("257 sampled values not independently preserved")
			}
			if r.ToneCurveShadows != 0 || r.ToneCurveDarks != 0 || r.ToneCurveLights != 0 || r.ToneCurveHighlights != 0 {
				t.Fatal("native samples were misinterpreted as a parametric curve")
			}
		})
	}
}

func TestNativeTaggedNoEditIsByteIdentical(t *testing.T) {
	for i, f := range nativeFixtures {
		t.Run(f.path, func(t *testing.T) {
			data := nativeFixture(t, i)
			r := mustNativeParse(t, data)
			saved, result, err := GenerateWithWarnings(r)
			if err != nil || !bytes.Equal(saved, data) {
				t.Fatalf("no-op changed bytes or failed: %v", err)
			}
			if result.HasWarnings() {
				t.Fatal("no-op incorrectly warns of discarded original features")
			}
			saved[0] ^= 1
			if !bytes.Equal(data, r.FormatSpecificBinary["np3_raw"]) {
				t.Fatal("output aliases source")
			}
		})
	}
}

func TestNativeTaggedDescriptionRelocatesWholeRecords(t *testing.T) {
	for i, f := range nativeFixtures {
		t.Run(f.path, func(t *testing.T) {
			data := nativeFixture(t, i)
			before := nativePayloads(t, data)
			delete(before, nativeDescriptionTag)
			for _, text := range []string{"", "A", "Synthetic metadata", strings.Repeat("x", 64), strings.Repeat("y", 254)} {
				r := mustNativeParse(t, data)
				r.Description = text
				saved, err := Generate(r)
				if err != nil {
					t.Fatal(err)
				}
				after := nativePayloads(t, saved)
				delete(after, nativeDescriptionTag)
				if !reflect.DeepEqual(before, after) {
					t.Fatal("description edit modified another record")
				}
				reparsed := mustNativeParse(t, saved)
				if reparsed.Description != text || !reflect.DeepEqual(reparsed.PointCurve, r.PointCurve) {
					t.Fatal("description or points did not survive relocation")
				}
				if !bytes.Equal(reparsed.FormatSpecificBinary[nativeGammaKey], r.FormatSpecificBinary[nativeGammaKey]) {
					t.Fatal("description edit changed sampled gamma")
				}
			}
		})
	}
}

func TestNativeTaggedNamesAndMetadataLimits(t *testing.T) {
	data := nativeFixture(t, 0)
	for _, name := range []string{"", "Synthetic", strings.Repeat("N", 19)} {
		r := mustNativeParse(t, data)
		r.Name = name
		saved, err := Generate(r)
		if err != nil || mustNativeParse(t, saved).Name != name {
			t.Fatalf("name save failed: %v", err)
		}
		if !bytes.Equal(nativePayloads(t, saved)[2], nativePayloads(t, data)[2]) {
			t.Fatal("name changed native curve")
		}
	}
	for _, text := range []string{"bad\x00value", "non-ASCII é", strings.Repeat("x", 255)} {
		r := mustNativeParse(t, data)
		r.Description = text
		if output, err := Generate(r); err == nil || output != nil {
			t.Fatal("unsupported description produced output")
		}
	}
}

func TestNativeTaggedUnsupportedCurveAndColorEditsFail(t *testing.T) {
	data := nativeFixture(t, 1)
	for _, edit := range []func(*models.UniversalRecipe){
		func(r *models.UniversalRecipe) { r.PointCurve[0].Output ^= 1 },
		func(r *models.UniversalRecipe) { r.PointCurve = nil },
		func(r *models.UniversalRecipe) { r.Red.Hue++ },
		func(r *models.UniversalRecipe) { r.ToneCurveLights = 1 },
		func(r *models.UniversalRecipe) { r.FormatSpecificBinary[nativeGammaKey][0] ^= 1 },
	} {
		r := mustNativeParse(t, data)
		edit(r)
		if output, err := Generate(r); !errors.Is(err, ErrUnsupportedNativeEdit) || output != nil {
			t.Fatalf("unsupported native edit not refused: %v", err)
		}
	}
}

func TestNativeTaggedScalarEditChangesOnlyItsTag(t *testing.T) {
	data := nativeFixture(t, 1)
	r := mustNativeParse(t, data)
	r.Contrast = 23
	saved, err := Generate(r)
	if err != nil {
		t.Fatal(err)
	}
	before, after := nativePayloads(t, data), nativePayloads(t, saved)
	if after[0x1900][0] != EncodeSigned8(23) || after[0x1900][1] != before[0x1900][1] {
		t.Fatal("wrong native scalar bytes")
	}
	delete(before, 0x1900)
	delete(after, 0x1900)
	if !reflect.DeepEqual(before, after) || mustNativeParse(t, saved).Contrast != 23 {
		t.Fatal("unrelated data changed or scalar did not survive")
	}
	r.MidRangeSharpening = math.NaN()
	if _, err := Generate(r); err == nil {
		t.Fatal("accepted NaN scalar")
	}
}

func TestNativeTaggedRejectsMalformedInsteadOfHeuristicFallback(t *testing.T) {
	data := nativeFixture(t, 0)
	corrupt := func(edit func([]byte)) []byte { b := bytes.Clone(data); edit(b); return b }
	bad := [][]byte{
		data[:len(data)-1], data[:len(data)-4],
		append(bytes.Clone(data), 0),
		corrupt(func(b []byte) { binary.BigEndian.PutUint32(b[392:396], 0xffffffff) }),
		corrupt(func(b []byte) { binary.BigEndian.PutUint32(b[388:392], 0x100) }),
		corrupt(func(b []byte) { b[396+8] = 21 }),
		corrupt(func(b []byte) { b[396+11] = b[396+9] }),
		corrupt(func(b []byte) {
			binary.BigEndian.PutUint32(b[388:392], nativeDescriptionTag)
			binary.BigEndian.PutUint32(b[392:396], 16)
			copy(b[396:413], append([]byte("Imported preset."), 0))
		}),
	}
	for i, value := range bad {
		if _, err := Parse(value); err == nil {
			t.Fatalf("malformed native case %d fell back to heuristic parsing", i)
		}
	}
}

func TestNativeTaggedPreservesUnknownRecord(t *testing.T) {
	data := nativeFixture(t, 0)
	var extra [12]byte
	binary.BigEndian.PutUint32(extra[:4], 0xfeed)
	binary.BigEndian.PutUint32(extra[4:8], 4)
	copy(extra[8:], []byte{9, 8, 7, 6})
	withUnknown := append(bytes.Clone(data[:388]), extra[:]...)
	withUnknown = append(withUnknown, data[388:]...)
	r := mustNativeParse(t, withUnknown)
	r.Description = "Synthetic"
	saved, err := Generate(r)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(nativePayloads(t, saved)[0xfeed], extra[8:]) || !bytes.Equal(nativePayloads(t, saved)[2], nativePayloads(t, data)[2]) {
		t.Fatal("unknown field or curve bytes changed")
	}
}

func TestNativeTaggedRelocatedRecordsKeepParameterValues(t *testing.T) {
	data := nativeFixture(t, 1)
	var extra [12]byte
	binary.BigEndian.PutUint32(extra[:4], 0xfeed)
	binary.BigEndian.PutUint32(extra[4:8], 4)
	copy(extra[8:], []byte{1, 2, 3, 4})
	// Insert after the name and before all scalar/color records, not merely
	// before the curve. This defeats fixed-offset parameter extraction.
	relocated := append(bytes.Clone(data[:44]), extra[:]...)
	relocated = append(relocated, data[44:]...)
	before, after := mustNativeParse(t, data), mustNativeParse(t, relocated)
	before.FormatSpecificBinary = nil
	after.FormatSpecificBinary = nil
	if !reflect.DeepEqual(before, after) {
		t.Fatal("inserting an unknown record changed known parameter values")
	}
	parsed := mustNativeParse(t, relocated)
	saved, err := Generate(parsed)
	if err != nil || !bytes.Equal(saved, relocated) {
		t.Fatalf("relocated native no-op changed data: %v", err)
	}
	parsed.Contrast = 23
	saved, err = Generate(parsed)
	if err != nil || mustNativeParse(t, saved).Contrast != 23 {
		t.Fatalf("relocated scalar edit failed: %v", err)
	}
}

func TestNativeTaggedKnownScalarDecodingMatchesExistingFixtureValues(t *testing.T) {
	for i, fixture := range nativeFixtures {
		t.Run(fixture.path, func(t *testing.T) {
			data := nativeFixture(t, i)
			doc, _, err := readNativeDocument(data)
			if err != nil || doc == nil {
				t.Fatal("fixture native classification failed")
			}
			legacy, err := extractParameters(data)
			if err != nil {
				t.Fatal(err)
			}
			doc.applyNativeCurve(legacy)
			expected, err := buildRecipe(legacy)
			if err != nil {
				t.Fatal(err)
			}
			actual := mustNativeParse(t, data)
			expected.FormatSpecificBinary, actual.FormatSpecificBinary = nil, nil
			if !reflect.DeepEqual(expected, actual) {
				t.Fatal("existing noncurve fixture values changed")
			}
		})
	}
}

func TestNativeTaggedLongLegacyDescriptionDoesNotBecomeNative(t *testing.T) {
	for _, size := range []int{254, 255, 256} {
		r, err := models.NewRecipeBuilder().WithName("Synthetic legacy").Build()
		if err != nil {
			t.Fatal(err)
		}
		r.Description = strings.Repeat("x", size)
		data, err := Generate(r)
		if err != nil {
			t.Fatal(err)
		}
		if doc, native, err := readNativeDocument(data); native || doc != nil || err != nil {
			t.Fatalf("legacy description length %d was misclassified: %v", size, err)
		}
		if _, err := Parse(data); err != nil {
			t.Fatal(err)
		}
	}
}

func TestNativeTaggedCompactLegacyGenerationStillWorks(t *testing.T) {
	r, err := models.NewRecipeBuilder().WithName("Synthetic legacy").WithContrast(10).Build()
	if err != nil {
		t.Fatal(err)
	}
	data, err := Generate(r)
	if err != nil {
		t.Fatal(err)
	}
	if len(data) != 480 {
		t.Fatalf("legacy output layout changed: %d", len(data))
	}
	if doc, native, err := readNativeDocument(data); native || doc != nil || err != nil {
		t.Fatal("compact output misclassified")
	}
	if _, err := Parse(data); err != nil {
		t.Fatal(err)
	}
}
