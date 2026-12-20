package converter

import (
	"bytes"
	"crypto/sha256"
	"encoding/binary"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/formats/xmp"
	"github.com/justinthevoid/recipe/internal/models"
)

var nativeCurveSourceFixtures = []struct {
	path string
	sha  string
}{
	{"preset-3.np3", "4ff8065d64470a8f8e71cd6dc12f888c13a43ddda05e8b8a4fd57f69112a706d"},
	{"bi0-curve-offset.np3", "5ddc1e0cd4c2ebdc595cde744e51fbd4d777c25dbd0deada66b24d58be076144"},
	{"preset-2.np3", "eed2973bd97157cffda2b8aef533a0901a5f10b7709eba215e21c5cef36fa10f"},
	{"preset-4.NP3", "535d08e3c0fa578225ffbf3d090ea03adc7d5c56c921c39ca3c186278a621a1a"},
	{"densify-curves-input.np3", "99a002e67503f55db702b4ac45f3a65e4876908f705645a240ff3c6e2b4143e2"},
}

func pinnedNativeSource(t *testing.T, entry struct{ path, sha string }) []byte {
	t.Helper()
	path := filepath.Join("..", "formats", "np3", "testdata", entry.path)
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	if got := fmt.Sprintf("%x", sha256.Sum256(data)); got != entry.sha {
		t.Fatalf("source fixture %s SHA changed: %s", entry.path, got)
	}
	before := bytes.Clone(data)
	t.Cleanup(func() {
		actual, err := os.ReadFile(path)
		if err != nil || !bytes.Equal(actual, before) {
			t.Errorf("pinned original fixture changed: %s", entry.path)
		}
	})
	// Vary the synthetic headers and exercise both point-count selector boundaries.
	gamma := data[len(data)-4-578:]
	if entry.path != "preset-2.np3" {
		gamma[4] = 3
	}
	switch entry.path {
	case "preset-3.np3", "densify-curves-input.np3":
		data[62], data[63] = 0, 0
		basic := syntheticGradedNP3(t, false)
		for _, off := range []int{np3.OffsetContrast, np3.OffsetHighlights, np3.OffsetShadows, np3.OffsetWhiteLevel, np3.OffsetBlackLevel} {
			data[off] = 128
		}
		copy(data[332:360], bytes.Repeat([]byte{128}, 28))
		copy(data[368:388], basic[368:388])
		if entry.path == "preset-3.np3" {
			copy(gamma[8:64], []byte{6, 1, 8, 40, 30, 80, 76, 120, 130, 180, 187, 255, 255})
			data[np3.OffsetRedChroma], data[np3.OffsetBlueChroma] = 183, 183
			copy(data[368:388], []byte{0, 0, 128, 128, 0, 0, 128, 128, 0, 0, 128, 128, 0, 0, 0, 0, 128, 128, 0, 0})
		} else {
			copy(gamma[8:64], []byte{9, 0, 5, 24, 14, 48, 25, 76, 60, 98, 90, 123, 130, 154, 170, 220, 236, 255, 255})
			data[np3.OffsetRedChroma], data[np3.OffsetRedBrightness] = 208, 178
		}
	}
	return data
}

// Parse the serialized XMP to check every authored point.
func TestPreserveNativeCurvePointsEmitsExactOriginalSequence(t *testing.T) {
	defaultChanged := 0
	nonNeutralHeaders := 0
	for _, f := range nativeCurveSourceFixtures {
		t.Run(f.path, func(t *testing.T) {
			source := pinnedNativeSource(t, f)
			baseline := bytes.Clone(source)
			original, err := np3.Parse(source)
			if err != nil {
				t.Fatal(err)
			}
			carrier, recognized, err := np3.InspectNativeCurveCarrier(source)
			if err != nil || !recognized {
				t.Fatalf("expected source native curve: recognized=%v err=%v", recognized, err)
			}
			if carrier.HasNonNeutralRange() || carrier.HasNonUnitScalar() {
				nonNeutralHeaders++
			}
			out, status, err := ConvertWithOptionsReport(source, FormatNP3, FormatXMP, ConvertOptions{
				DisableXMPVisualCalibration: true,
				PreserveNativeCurvePoints:   true,
			})
			if err != nil {
				t.Fatal(err)
			}
			if !strings.Contains(status, "rendered parity is unverified") ||
				!strings.Contains(status, "257-sample gamma") {
				t.Fatalf("missing truthful conversion diagnostic: %q", status)
			}
			if (carrier.HasNonNeutralRange() || carrier.HasNonUnitScalar()) &&
				!strings.Contains(status, "range/scalar controls") {
				t.Fatalf("non-neutral source header not identified: %q", status)
			}
			parsed, err := xmp.Parse(out)
			if err != nil {
				t.Fatalf("parse generated XMP: %v", err)
			}
			if !reflect.DeepEqual(parsed.PointCurve, original.PointCurve) {
				t.Fatalf("source point sequence was modified: source=%v XMP=%v", original.PointCurve, parsed.PointCurve)
			}
			again, _, err := ConvertWithOptionsReport(source, FormatNP3, FormatXMP, ConvertOptions{
				DisableXMPVisualCalibration: true,
				PreserveNativeCurvePoints:   true,
			})
			if err != nil || !bytes.Equal(out, again) {
				t.Fatalf("source-fidelity export not deterministic: %v", err)
			}
			defaultXML, _, err := ConvertWithOptionsReport(source, FormatNP3, FormatXMP, ConvertOptions{
				DisableXMPVisualCalibration: true,
			})
			if err != nil {
				t.Fatal(err)
			}
			defaultParsed, err := xmp.Parse(defaultXML)
			if err != nil {
				t.Fatal(err)
			}
			if !reflect.DeepEqual(defaultParsed.PointCurve, original.PointCurve) {
				defaultChanged++
			}
			if !bytes.Equal(source, baseline) {
				t.Fatal("original input buffer was mutated")
			}
		})
	}
	if nonNeutralHeaders != 4 {
		t.Fatalf("expected four synthetic non-neutral headers, got %d", nonNeutralHeaders)
	}
	if defaultChanged == 0 {
		t.Fatal("expected at least one synthetic sequence altered by default XMP simplification")
	}
}

// syntheticNativePointCount replaces the point count and coordinates in a copy of the record.
func syntheticNativePointCount(t *testing.T, source []byte, count int) []byte {
	t.Helper()
	changed := bytes.Clone(source)
	for pos := 4; pos+8 <= len(changed)-4; {
		tag := binary.BigEndian.Uint32(changed[pos : pos+4])
		size := uint64(binary.BigEndian.Uint32(changed[pos+4 : pos+8]))
		if size > uint64(len(changed)-4-(pos+8)) {
			t.Fatal("unexpected malformed source TLV")
		}
		if tag == 2 {
			if count < 2 || count > 20 {
				t.Fatal("synthetic count must stay in validated native layout")
			}
			payload := changed[pos+8 : pos+8+int(size)]
			if len(payload) != 578 {
				t.Fatal("invalid native tag-2 payload")
			}
			payload[8] = byte(count)
			for i := 0; i < count; i++ {
				value := byte(i * 255 / (count - 1))
				payload[9+2*i], payload[10+2*i] = value, value
			}
			return changed
		}
		pos += 8 + int(size)
	}
	t.Fatal("native gamma record not found")
	return nil
}

func TestPreserveNativeCurvePointsRefusesUnvalidatedAdobePointCounts(t *testing.T) {
	source := pinnedNativeSource(t, nativeCurveSourceFixtures[0])
	opts := ConvertOptions{DisableXMPVisualCalibration: true, PreserveNativeCurvePoints: true}
	within := syntheticNativePointCount(t, source, 16)
	out, reason, err := ConvertWithOptionsReport(within, FormatNP3, FormatXMP, opts)
	if err != nil || len(out) == 0 || reason == "" {
		t.Fatalf("sixteen-point native reference should be emitted: output=%d reason=%q err=%v", len(out), reason, err)
	}
	got, err := xmp.Parse(out)
	if err != nil || len(got.PointCurve) != 16 {
		t.Fatalf("sixteen original point values were not emitted: %v", err)
	}

	unsupported := syntheticNativePointCount(t, source, 17)
	if _, recognized, err := np3.InspectNativeCurveCarrier(unsupported); !recognized || err != nil {
		t.Fatalf("synthetic native header must be structurally valid: recognized=%v err=%v", recognized, err)
	}
	out, reason, err = ConvertWithOptionsReport(unsupported, FormatNP3, FormatXMP, opts)
	if err == nil || len(out) != 0 || reason != "" {
		t.Fatalf("unverified seventeen-point Adobe support should be refused: output=%d reason=%q err=%v", len(out), reason, err)
	}
}

// The calibration selector must count the first point even when its input is zero.
func TestCorrectedNativeFirstPointInvalidatesLegacyAutoClassifier(t *testing.T) {
	for _, entry := range []struct {
		fixtureIndex int
		points       int
		firstX       int
		firstY       int
	}{
		{0, 6, 1, 8},
		{4, 9, 0, 5},
	} {
		f := nativeCurveSourceFixtures[entry.fixtureIndex]
		t.Run(f.path, func(t *testing.T) {
			source := pinnedNativeSource(t, f)
			current, err := np3.Parse(source)
			if err != nil {
				t.Fatal(err)
			}
			if len(current.PointCurve) != entry.points ||
				current.PointCurve[0].Input != entry.firstX || current.PointCurve[0].Output != entry.firstY {
				t.Fatalf("source-corrected first point or count changed: %+v", current.PointCurve)
			}
			observed, ok, _ := ResolveXMPVisualCalibrationMode(current, XMPVisualCalibrationAuto)
			if !ok || observed != XMPVisualCalibrationToneHSLSoft {
				t.Fatalf("selector characterization changed: %s", observed)
			}
			historical := *current
			historical.PointCurve = append([]models.ToneCurvePoint(nil), current.PointCurve[1:]...)
			former, ok, _ := ResolveXMPVisualCalibrationMode(&historical, XMPVisualCalibrationAuto)
			if !ok || former != XMPVisualCalibrationPointCurveSoft {
				t.Fatalf("dropping only the repaired point did not recover former selector: %s", former)
			}
			t.Logf("source-corrected=%d points → %s; erroneous first-point drop=%d → %s", len(current.PointCurve), observed, len(historical.PointCurve), former)
		})
	}
}

func TestSourceCurveReferenceStillDoesNotMapSixHeaderBytes(t *testing.T) {
	opts := ConvertOptions{DisableXMPVisualCalibration: true, PreserveNativeCurvePoints: true}
	cases := 0
	for _, f := range nativeCurveSourceFixtures {
		t.Run(f.path, func(t *testing.T) {
			source := pinnedNativeSource(t, f)
			base, _, err := ConvertWithOptionsReport(source, FormatNP3, FormatXMP, opts)
			if err != nil {
				t.Fatal(err)
			}
			for index := 2; index <= 7; index++ {
				variant := bytes.Clone(source)
				found := false
				for pos := 4; pos+8 <= len(variant)-4; {
					tag := binary.BigEndian.Uint32(variant[pos : pos+4])
					size := uint64(binary.BigEndian.Uint32(variant[pos+4 : pos+8]))
					if size > uint64(len(variant)-4-(pos+8)) {
						t.Fatal("bad source TLV length")
					}
					if tag == 2 {
						variant[pos+8+index] ^= 1
						found = true
						break
					}
					pos += 8 + int(size)
				}
				if !found {
					t.Fatal("native curve record not found")
				}
				_, recognized, err := np3.InspectNativeCurveCarrier(variant)
				if err != nil || !recognized {
					t.Fatalf("header mutation did not preserve valid envelope: %v", err)
				}
				projected, _, err := ConvertWithOptionsReport(variant, FormatNP3, FormatXMP, opts)
				if err != nil || !bytes.Equal(projected, base) {
					t.Fatalf("unexpected output reaction to native header byte %d: %v", index, err)
				}
				cases++
			}
		})
	}
	if cases != 30 {
		t.Fatalf("expected 30 source-header sensitivity checks, got %d", cases)
	}
}

func TestPreserveNativeCurvePointsRefusesIncompatibleOrUnverifiedModes(t *testing.T) {
	source := pinnedNativeSource(t, nativeCurveSourceFixtures[0])
	reference := ConvertOptions{
		DisableXMPVisualCalibration: true,
		PreserveNativeCurvePoints:   true,
	}
	cases := []struct {
		name, from, to string
		options        ConvertOptions
	}{
		{"requires explicit raw transfer", FormatNP3, FormatXMP, ConvertOptions{PreserveNativeCurvePoints: true}},
		{"cannot select explicit auto calibration", FormatNP3, FormatXMP, ConvertOptions{
			DisableXMPVisualCalibration: true, PreserveNativeCurvePoints: true, XMPVisualCalibrationMode: "auto",
		}},
		{"cannot select legacy calibration alias", FormatNP3, FormatXMP, ConvertOptions{
			DisableXMPVisualCalibration: true, PreserveNativeCurvePoints: true, ApplyXMPVisualCalibration: true,
		}},
		{"cannot flatten", FormatNP3, FormatXMP, ConvertOptions{
			DisableXMPVisualCalibration: true, PreserveNativeCurvePoints: true, FlattenCurves: true,
		}},
		{"cannot densify", FormatNP3, FormatXMP, ConvertOptions{
			DisableXMPVisualCalibration: true, PreserveNativeCurvePoints: true, DensifyCurves: true,
		}},
		{"not reverse XMP to NP3", FormatXMP, FormatNP3, reference},
		{"not NP3 to NP3", FormatNP3, FormatNP3, reference},
	}
	for _, test := range cases {
		t.Run(test.name, func(t *testing.T) {
			out, status, err := ConvertWithOptionsReport(source, test.from, test.to, test.options)
			if err == nil || len(out) != 0 || status != "" {
				t.Fatalf("expected atomic option refusal, output=%d status=%q err=%v", len(out), status, err)
			}
			var convErr *ConversionError
			if !errors.As(err, &convErr) || convErr.Operation != "validate" {
				t.Fatalf("expected conversion validation error, got %T: %v", err, err)
			}
		})
	}
}
