package xmp

import (
	"bytes"
	"encoding/xml"
	"fmt"
	"reflect"
	"slices"
	"strings"
)

// packet is an XMP file whose Camera Raw settings merge into one Description.
type packet struct {
	XMLName xml.Name `xml:"xmpmeta"`
	RDF     struct {
		Settings settings `xml:"http://www.w3.org/1999/02/22-rdf-syntax-ns# Description"`
	} `xml:"http://www.w3.org/1999/02/22-rdf-syntax-ns# RDF"`
}

// settings reads one rdf:Description at a time. RDF lets a setting be written
// as an attribute or an element, under any prefix bound to the Camera Raw
// namespace, and spread over several blocks. The last value of a setting wins.
type settings struct {
	Description
	emulator     map[string]string
	lensVignette string // VignetteAmount is used only by the reverse predictor.
	found        bool
	source       []byte          // the whole file, to look up references in
	resources    map[string]bool // see described
}

// settingFields maps a Camera Raw setting to its field in Description.
var settingFields = func() map[string]int {
	fields := make(map[string]int)
	description := reflect.TypeFor[Description]()
	for i := range description.NumField() {
		if name, isAttr := strings.CutSuffix(description.Field(i).Tag.Get("xml"), ",attr"); isAttr {
			fields[name[strings.LastIndexByte(name, ' ')+1:]] = i
		}
	}
	return fields
}()

// set stores an attribute or a plain element. An empty name or description
// does not replace an earlier one.
func (s *settings) set(name, value string) {
	if emulatorField(name) {
		if s.emulator == nil {
			s.emulator = make(map[string]string)
		}
		s.emulator[name] = value
	}
	if name == "Name" || name == "Description" {
		s.setText(name, attributeName(value))
	} else if name == "VignetteAmount" {
		s.lensVignette = value
	} else if i, known := settingFields[name]; known {
		reflect.ValueOf(&s.Description).Elem().Field(i).SetString(value)
	}
}

func (s *settings) setText(name, value string) {
	if strings.TrimSpace(value) == "" {
		return
	}
	if name == "Name" {
		s.PresetName = strings.TrimSpace(value)
	} else {
		s.PresetDescription = value
	}
}

func (s *settings) UnmarshalXML(d *xml.Decoder, start xml.StartElement) error {
	s.found = true
	if s.isShared(start.Attr) {
		return d.Skip()
	}
	for _, attr := range start.Attr {
		if attr.Name.Space == nsCameraRaw {
			s.set(attr.Name.Local, attr.Value)
		}
	}
	for {
		token, err := d.Token()
		if err != nil {
			return err
		}
		switch element := token.(type) {
		case xml.EndElement:
			return nil
		case xml.StartElement:
			if err := s.child(d, element); err != nil {
				return err
			}
		}
	}
}

// isShared reports whether a block holds the value of some property, such as
// the settings inside a look, and not the preset's own settings. An empty
// rdf:about is the file itself.
func (s *settings) isShared(attrs []xml.Attr) bool {
	for _, attr := range attrs {
		switch attr.Name {
		case xml.Name{Space: nsRDF, Local: "nodeID"}:
			if s.described()["_:"+attr.Value] {
				return true
			}
		case xml.Name{Space: nsRDF, Local: "about"}:
			if attr.Value != "" && s.described()[attr.Value] {
				return true
			}
		case xml.Name{Space: nsRDF, Local: "ID"}:
			if s.described()["#"+attr.Value] {
				return true
			}
		}
	}
	return false
}

// described lists the resources that properties point at or describe.
func (s *settings) described() map[string]bool {
	if s.resources != nil {
		return s.resources
	}
	s.resources = make(map[string]bool)
	var path []xml.Name
	d := xml.NewDecoder(bytes.NewReader(s.source))
	for {
		token, err := d.Token()
		if err != nil {
			return s.resources // The caller reports a syntax error.
		}
		switch element := token.(type) {
		case xml.EndElement:
			path = path[:len(path)-1]
		case xml.StartElement:
			if len(path) > 2 && path[1] == (xml.Name{Space: nsRDF, Local: "RDF"}) {
				for _, attr := range element.Attr {
					switch attr.Name {
					case xml.Name{Space: nsRDF, Local: "resource"}, xml.Name{Space: nsRDF, Local: "about"}:
						s.resources[attr.Value] = true
					case xml.Name{Space: nsRDF, Local: "ID"}:
						s.resources["#"+attr.Value] = true
					case xml.Name{Space: nsRDF, Local: "nodeID"}:
						s.resources["_:"+attr.Value] = true
					}
				}
			}
			path = append(path, element.Name)
		}
	}
}

// maxDepth is far more than any writer needs. Some of the code here and in
// Rust is recursive.
const maxDepth = 256

func checkDepth(data []byte) error {
	if bytes.Count(data, []byte("<")) <= maxDepth {
		return nil
	}
	depth := 0
	d := xml.NewDecoder(bytes.NewReader(data))
	for {
		token, err := d.RawToken()
		if err != nil {
			return nil // The caller reports a syntax error.
		}
		switch token.(type) {
		case xml.StartElement:
			if depth++; depth > maxDepth {
				return fmt.Errorf("elements are nested more than %d levels deep", maxDepth)
			}
		case xml.EndElement:
			depth--
		}
	}
}

func (s *settings) child(d *xml.Decoder, start xml.StartElement) error {
	if start.Name.Space != nsCameraRaw {
		return d.Skip()
	}
	var curve *ToneCurveSeq
	switch start.Name.Local {
	case "ToneCurvePV2012":
		curve = &s.ToneCurvePV2012
	case "ToneCurvePV2012Red":
		curve = &s.ToneCurvePV2012Red
	case "ToneCurvePV2012Green":
		curve = &s.ToneCurvePV2012Green
	case "ToneCurvePV2012Blue":
		curve = &s.ToneCurvePV2012Blue
	case "Name", "Description", "VignetteAmount":
	default:
		if _, known := settingFields[start.Name.Local]; !known && !emulatorField(start.Name.Local) {
			return d.Skip()
		}
	}
	var value node
	if err := d.DecodeElement(&value, &start); err != nil {
		return err
	}
	value = value.unqualified()
	if curve != nil {
		if seq, found := value.last("Seq"); found {
			curve.Points = nil
			for _, li := range seq.Nodes {
				if li.XMLName == (xml.Name{Space: nsRDF, Local: "li"}) {
					curve.Points = append(curve.Points, li.unqualified().Text)
				}
			}
		}
		return nil
	}
	isText := start.Name.Local == "Name" || start.Name.Local == "Description"
	if alt, found := value.last("Alt"); isText && found {
		s.setText(start.Name.Local, alt.preferredText())
	} else if start.Name.Local == "Description" {
		s.setText(start.Name.Local, strings.TrimSpace(value.Text))
	} else {
		s.set(start.Name.Local, strings.TrimSpace(value.Text))
	}
	return nil
}

// node is an element with everything inside it.
type node struct {
	XMLName xml.Name
	Attrs   []xml.Attr `xml:",any,attr"`
	Text    string     `xml:",chardata"`
	Nodes   []node     `xml:",any"`
}

func (n node) attr(space, local string) (string, bool) {
	for _, attr := range n.Attrs {
		if attr.Name.Space == space && attr.Name.Local == local {
			return attr.Value, true
		}
	}
	return "", false
}

// last finds the last RDF container of one kind directly inside n.
func (n node) last(container string) (node, bool) {
	for _, child := range slices.Backward(n.Nodes) {
		if child.XMLName == (xml.Name{Space: nsRDF, Local: container}) {
			return child, true
		}
	}
	return node{}, false
}

// unqualified returns the element that holds the value of a property. RDF can
// add notes to a value, which then moves into a single rdf:value beside them.
func (n node) unqualified() node {
	holder := n
	parseType, _ := n.attr(nsRDF, "parseType")
	if parseType != "" && parseType != "Resource" {
		return n
	}
	if parseType == "" && len(n.Nodes) > 0 {
		holder = n.Nodes[0]
		if len(n.Nodes) > 1 || holder.XMLName != (xml.Name{Space: nsRDF, Local: "Description"}) {
			return n
		}
	}
	if strings.TrimSpace(n.Text) != "" || strings.TrimSpace(holder.Text) != "" {
		return n
	}
	var values []node
	if value, found := holder.attr(nsRDF, "value"); found {
		values = append(values, node{Text: value})
	}
	for _, child := range holder.Nodes {
		if child.XMLName == (xml.Name{Space: nsRDF, Local: "value"}) {
			values = append(values, child)
		}
	}
	if len(values) != 1 {
		return n
	}
	return values[0].unqualified()
}

// preferredText picks the x-default text. Without one it keeps the last entry.
func (n node) preferredText() string {
	last := ""
	for _, item := range n.Nodes {
		if item.XMLName != (xml.Name{Space: nsRDF, Local: "li"}) {
			continue
		}
		last = item.unqualified().Text
		if lang, _ := item.attr(nsXML, "lang"); strings.EqualFold(lang, "x-default") && strings.TrimSpace(last) != "" {
			return last
		}
	}
	return last
}
