package xmp

import (
	"bytes"
	"encoding/xml"
	"fmt"
	"io"
	"regexp"
	"strings"
	"unicode"
	"unicode/utf8"
)

// PresetIdentity is library presentation metadata, not image-processing data.
// UUID uses the 32-uppercase-hex representation in Adobe's public preset sample.
type PresetIdentity struct {
	Name  string `json:"name"`
	Group string `json:"group"`
	UUID  string `json:"uuid"`
}

const identityCRS = "http://ns.adobe.com/camera-raw-settings/1.0/"
const identityRDF = "http://www.w3.org/1999/02/22-rdf-syntax-ns#"

var generatedNameAttribute = regexp.MustCompile(`\bcrs:Name="[^"]*"`)
var presetUUIDPattern = regexp.MustCompile(`^[0-9A-F]{32}$`)

// WithPresetIdentity decorates one Recipe-generated XMP without parsing and
// regenerating its adjustments. It accepts the generator's simple envelope,
// not arbitrary imported XMP. Existing identities or ambiguous RDF fail closed.
// Outside the optional Name attribute and the inserted identity properties, every
// source byte is preserved. This does not install or test an Adobe preset.
func WithPresetIdentity(source []byte, id PresetIdentity) ([]byte, error) {
	if len(source) == 0 || len(source) > 1<<20 {
		return nil, fmt.Errorf("preset identity: source size outside allowed range")
	}
	for _, field := range []string{id.Name, id.Group} {
		if !utf8.ValidString(field) || strings.TrimSpace(field) == "" || len(field) > 200 || strings.IndexFunc(field, unicode.IsControl) >= 0 {
			return nil, fmt.Errorf("preset identity: invalid name or group")
		}
	}
	if !presetUUIDPattern.MatchString(id.UUID) {
		return nil, fmt.Errorf("preset identity: UUID must be 32 uppercase hex digits")
	}
	decoder := xml.NewDecoder(bytes.NewReader(source))
	var stack []xml.Name
	var start, end, closeAt int64
	roots, graphs, descriptions, names := 0, 0, 0, 0
	var hasCRS bool
	for {
		before := decoder.InputOffset()
		token, err := decoder.Token()
		if err == io.EOF {
			break
		}
		if err != nil {
			return nil, fmt.Errorf("preset identity: invalid XML: %w", err)
		}
		switch v := token.(type) {
		case xml.Directive:
			return nil, fmt.Errorf("preset identity: XML directives are unsupported")
		case xml.StartElement:
			if len(stack) == 0 {
				roots++
				if roots != 1 || v.Name != (xml.Name{Space: "adobe:ns:meta/", Local: "xmpmeta"}) {
					return nil, fmt.Errorf("preset identity: unexpected root")
				}
			}
			if len(stack) == 1 {
				graphs++
				if graphs != 1 || v.Name != (xml.Name{Space: identityRDF, Local: "RDF"}) {
					return nil, fmt.Errorf("preset identity: unexpected RDF graph")
				}
			}
			if v.Name == (xml.Name{Space: identityRDF, Local: "Description"}) {
				descriptions++
				if descriptions != 1 || len(stack) != 2 {
					return nil, fmt.Errorf("preset identity: ambiguous RDF description")
				}
				start, end = before, decoder.InputOffset()
				seen := map[xml.Name]bool{}
				for _, a := range v.Attr {
					if seen[a.Name] {
						return nil, fmt.Errorf("preset identity: duplicate attribute")
					}
					seen[a.Name] = true
					if a.Name == (xml.Name{Space: "xmlns", Local: "crs"}) && a.Value == identityCRS {
						hasCRS = true
					}
					if a.Name.Space == identityCRS {
						switch a.Name.Local {
						case "Name":
							names++
						case "UUID", "Group":
							return nil, fmt.Errorf("preset identity: source already has a library identity")
						}
					}
				}
			} else if len(stack) == 2 {
				return nil, fmt.Errorf("preset identity: unsupported RDF member")
			}
			if len(stack) == 3 && v.Name.Space == identityCRS && (v.Name.Local == "Name" || v.Name.Local == "Group" || v.Name.Local == "UUID") {
				return nil, fmt.Errorf("preset identity: source already has identity properties")
			}
			stack = append(stack, v.Name)
		case xml.EndElement:
			if len(stack) == 3 && v.Name == (xml.Name{Space: identityRDF, Local: "Description"}) {
				closeAt = before
			}
			if len(stack) == 0 {
				return nil, fmt.Errorf("preset identity: unmatched close")
			}
			stack = stack[:len(stack)-1]
		case xml.CharData:
			if len(stack) == 0 && strings.TrimSpace(string(v)) != "" {
				return nil, fmt.Errorf("preset identity: trailing data")
			}
		}
	}
	if roots != 1 || graphs != 1 || descriptions != 1 || !hasCRS || names > 1 || closeAt < end || len(stack) != 0 || !bytes.HasPrefix(source[closeAt:], []byte("</rdf:Description>")) {
		return nil, fmt.Errorf("preset identity: unsupported generated envelope")
	}
	opening := source[start:end]
	matches := generatedNameAttribute.FindAllIndex(opening, -1)
	if len(matches) != names {
		return nil, fmt.Errorf("preset identity: unexpected Name attribute syntax")
	}
	escape := func(s string) string { var b bytes.Buffer; _ = xml.EscapeText(&b, []byte(s)); return b.String() }
	properties := "\n      <crs:Name><rdf:Alt><rdf:li xml:lang=\"x-default\">" + escape(id.Name) + "</rdf:li></rdf:Alt></crs:Name>\n" +
		"      <crs:Group><rdf:Alt><rdf:li xml:lang=\"x-default\">" + escape(id.Group) + "</rdf:li></rdf:Alt></crs:Group>\n    "
	// An empty recipe name is omitted by the generator. Insert the UUID
	// before the closing bracket in that case, leaving adjustments intact.
	left, right := end-1, end-1
	prefix := " "
	if names == 1 {
		left, right = start+int64(matches[0][0]), start+int64(matches[0][1])
		prefix = ""
	}
	var out bytes.Buffer
	out.Write(source[:left])
	out.WriteString(prefix + `crs:UUID="` + id.UUID + `"`)
	out.Write(source[right:closeAt])
	out.WriteString(properties)
	out.Write(source[closeAt:])
	return out.Bytes(), nil
}
