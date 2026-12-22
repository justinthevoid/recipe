package xmp

import (
	"encoding/xml"
	"reflect"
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
	found bool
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
	if name == "Name" || name == "Description" {
		s.setText(name, attributeName(value))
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

func (s *settings) child(d *xml.Decoder, start xml.StartElement) error {
	if start.Name.Space != nsCameraRaw {
		return d.Skip()
	}
	var value struct {
		Text string         `xml:",chardata"`
		Seq  []ToneCurveSeq `xml:"http://www.w3.org/1999/02/22-rdf-syntax-ns# Seq"`
		Alt  []struct {
			Li []localized `xml:"http://www.w3.org/1999/02/22-rdf-syntax-ns# li"`
		} `xml:"http://www.w3.org/1999/02/22-rdf-syntax-ns# Alt"`
	}
	var curve *ToneCurveSeq
	isText := false
	switch start.Name.Local {
	case "ToneCurvePV2012":
		curve = &s.ToneCurvePV2012
	case "ToneCurvePV2012Red":
		curve = &s.ToneCurvePV2012Red
	case "ToneCurvePV2012Green":
		curve = &s.ToneCurvePV2012Green
	case "ToneCurvePV2012Blue":
		curve = &s.ToneCurvePV2012Blue
	case "Name", "Description":
		isText = true
	default:
		if _, known := settingFields[start.Name.Local]; !known {
			return d.Skip()
		}
	}
	if err := d.DecodeElement(&value, &start); err != nil {
		return err
	}
	switch {
	case curve != nil:
		if len(value.Seq) > 0 {
			*curve = value.Seq[len(value.Seq)-1]
		}
	case isText && len(value.Alt) > 0:
		s.setText(start.Name.Local, preferredText(value.Alt[len(value.Alt)-1].Li))
	case start.Name.Local == "Description":
		s.setText(start.Name.Local, strings.TrimSpace(value.Text))
	default:
		s.set(start.Name.Local, strings.TrimSpace(value.Text))
	}
	return nil
}

type localized struct {
	Attrs []xml.Attr `xml:",any,attr"`
	Text  string     `xml:",chardata"`
}

// preferredText picks the x-default text. Without one it keeps the last entry.
func preferredText(items []localized) string {
	last := ""
	for _, item := range items {
		for _, attr := range item.Attrs {
			if attr.Name.Local == "lang" && attr.Name.Space == nsXML && strings.EqualFold(attr.Value, "x-default") && strings.TrimSpace(item.Text) != "" {
				return item.Text
			}
		}
		last = item.Text
	}
	return last
}
