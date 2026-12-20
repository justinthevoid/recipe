package xmp

import (
	"bytes"
	"encoding/xml"
	"fmt"
	"io"
	"reflect"
	"strings"
	"testing"

	"github.com/justinthevoid/recipe/internal/models"
)

const identityFixture = `<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" crs:Name="Old &amp; Preset" crs:CameraProfile="Camera Flexible Color" crs:Exposure2012="0.00" crs:Contrast2012="72"><crs:ToneCurvePV2012><rdf:Seq><rdf:li>0, 3</rdf:li><rdf:li>255, 252</rdf:li></rdf:Seq></crs:ToneCurvePV2012></rdf:Description></rdf:RDF></x:xmpmeta>`

func identityForTest() PresetIdentity {
	return PresetIdentity{Name: `Recipe <DEV> "test" & comparison`, Group: "Recipe - development only", UUID: "5CC658C264ED537B925AC80D207E142D"}
}

// Independent XML-token comparison: only top-level library identity is omitted.
// Processing fields and ordered children (including every curve point) remain.
func imageSettingTokens(t *testing.T, data []byte) []string {
	t.Helper()
	d := xml.NewDecoder(bytes.NewReader(data))
	depth, skip := 0, 0
	var tokens []string
	for {
		tok, err := d.Token()
		if err == io.EOF {
			break
		}
		if err != nil {
			t.Fatal(err)
		}
		switch v := tok.(type) {
		case xml.StartElement:
			depth++
			if skip > 0 {
				skip++
				continue
			}
			if depth == 4 && v.Name.Space == identityCRS && (v.Name.Local == "Name" || v.Name.Local == "Group") {
				skip = 1
				continue
			}
			attrs := []xml.Attr{}
			for _, a := range v.Attr {
				if depth == 3 && a.Name.Space == identityCRS && (a.Name.Local == "Name" || a.Name.Local == "UUID") {
					continue
				}
				attrs = append(attrs, a)
			}
			tokens = append(tokens, fmt.Sprintf("S:%v:%v", v.Name, attrs))
		case xml.EndElement:
			depth--
			if skip > 0 {
				skip--
				continue
			}
			tokens = append(tokens, fmt.Sprintf("E:%v", v.Name))
		case xml.CharData:
			if skip == 0 && strings.TrimSpace(string(v)) != "" {
				tokens = append(tokens, "T:"+string(v))
			}
		}
	}
	return tokens
}

func TestPresetIdentityPreservesEveryProcessingToken(t *testing.T) {
	in := []byte(identityFixture)
	saved := bytes.Clone(in)
	out, err := WithPresetIdentity(in, identityForTest())
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(in, saved) {
		t.Fatal("input mutated")
	}
	if !reflect.DeepEqual(imageSettingTokens(t, in), imageSettingTokens(t, out)) {
		t.Fatal("processing XML changed")
	}
	if bytes.Contains(out, []byte(`crs:Name="`)) || !bytes.Contains(out, []byte("<crs:Name><rdf:Alt>")) || !bytes.Contains(out, []byte("<crs:Group>")) {
		t.Fatal("identity not in canonical property form")
	}
	var values []string
	d := xml.NewDecoder(bytes.NewReader(out))
	for {
		v, e := d.Token()
		if e == io.EOF {
			break
		}
		if e != nil {
			t.Fatal(e)
		}
		if c, ok := v.(xml.CharData); ok {
			values = append(values, string(c))
		}
	}
	if !strings.Contains(strings.Join(values, "|"), identityForTest().Name) {
		t.Fatal("escaped name did not round trip")
	}
	changed := bytes.Replace(out, []byte(`crs:Contrast2012="72"`), []byte(`crs:Contrast2012="71"`), 1)
	if reflect.DeepEqual(imageSettingTokens(t, in), imageSettingTokens(t, changed)) {
		t.Fatal("negative control failed")
	}
}

func TestPresetIdentityRejectsAmbiguousInputs(t *testing.T) {
	cases := map[string]string{
		"empty": "", "malformed": "<broken>",

		"existing-uuid":       strings.Replace(identityFixture, `crs:Name=`, `crs:UUID="00000000000000000000000000000000" crs:Name=`, 1),
		"duplicate-name":      strings.Replace(identityFixture, `crs:Name=`, `crs:Name="Other" crs:Name=`, 1),
		"existing-group":      strings.Replace(identityFixture, "</rdf:Description>", "<crs:Group>Old</crs:Group></rdf:Description>", 1),
		"existing-child-name": strings.Replace(identityFixture, "</rdf:Description>", "<crs:Name>Old</crs:Name></rdf:Description>", 1),
		"nested-description":  strings.Replace(identityFixture, "</rdf:Description>", "<rdf:Description></rdf:Description></rdf:Description>", 1),
		"wrong-namespace":     strings.Replace(identityFixture, identityCRS, "urn:wrong", 1),
		"directive":           "<!DOCTYPE data>" + identityFixture,
		"second-root":         identityFixture + identityFixture,
		"trailing-data":       identityFixture + "unsafe",
		"oversize":            strings.Repeat(" ", (1<<20)+1),
	}
	for name, in := range cases {
		t.Run(name, func(t *testing.T) {
			out, err := WithPresetIdentity([]byte(in), identityForTest())
			if err == nil || out != nil {
				t.Fatal("invalid source accepted")
			}
		})
	}
}

func TestPresetIdentityRejectsInvalidLabels(t *testing.T) {
	for _, value := range []string{"", " ", "name\x00", "line\nbreak", strings.Repeat("x", 201), string([]byte{0xff})} {
		t.Run(fmt.Sprintf("name-%x", []byte(value)[:min(8, len(value))]), func(t *testing.T) {
			id := identityForTest()
			id.Name = value
			if _, err := WithPresetIdentity([]byte(identityFixture), id); err == nil {
				t.Fatal("bad name accepted")
			}
		})
		t.Run(fmt.Sprintf("group-%x", []byte(value)[:min(8, len(value))]), func(t *testing.T) {
			id := identityForTest()
			id.Group = value
			if _, err := WithPresetIdentity([]byte(identityFixture), id); err == nil {
				t.Fatal("bad group accepted")
			}
		})
	}
	for _, value := range []string{"", "not-a-uuid", strings.Repeat("a", 32), strings.Repeat("0", 31), strings.Repeat("G", 32)} {
		t.Run("uuid-"+value, func(t *testing.T) {
			id := identityForTest()
			id.UUID = value
			if _, err := WithPresetIdentity([]byte(identityFixture), id); err == nil {
				t.Fatal("bad UUID accepted")
			}
		})
	}
}

func TestPresetIdentityAcceptsGeneratedUnnamedPreset(t *testing.T) {
	source, err := Generate(&models.UniversalRecipe{Contrast: 21})
	if err != nil {
		t.Fatal(err)
	}
	id := identityForTest()
	out, err := WithPresetIdentity(source, id)
	if err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(imageSettingTokens(t, source), imageSettingTokens(t, out)) ||
		bytes.Count(out, []byte(`crs:UUID="`+id.UUID+`"`)) != 1 ||
		bytes.Count(out, []byte("<crs:Name>")) != 1 || bytes.Count(out, []byte("<crs:Group>")) != 1 {
		t.Fatal("missing identity or changed processing settings")
	}
	wrong := bytes.Replace(source, []byte(identityCRS), []byte("urn:wrong"), 1)
	if _, err := WithPresetIdentity(wrong, id); err == nil {
		t.Fatal("unnamed preset accepted without the expected crs namespace")
	}
}
