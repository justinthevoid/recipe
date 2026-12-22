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
		Settings settings `xml:"Description"`
	} `xml:"RDF"`
}

// settings reads one rdf:Description at a time. RDF lets a setting be written
// as an attribute or an element, under any prefix bound to the Camera Raw
// namespace, and spread over several blocks. The last value of a setting wins.
type settings struct{ Description }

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

func (s *settings) set(name, value string) {
	if i, known := settingFields[name]; known {
		reflect.ValueOf(&s.Description).Elem().Field(i).SetString(value)
	}
}

func (s *settings) UnmarshalXML(d *xml.Decoder, start xml.StartElement) error {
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
		Seq  []ToneCurveSeq `xml:"Seq"`
		Alt  []struct {
			Li []localized `xml:"li"`
		} `xml:"Alt"`
	}
	var curve *ToneCurveSeq
	var text *NameElement
	switch start.Name.Local {
	case "ToneCurvePV2012":
		curve = &s.ToneCurvePV2012
	case "ToneCurvePV2012Red":
		curve = &s.ToneCurvePV2012Red
	case "ToneCurvePV2012Green":
		curve = &s.ToneCurvePV2012Green
	case "ToneCurvePV2012Blue":
		curve = &s.ToneCurvePV2012Blue
	case "Description":
		text = &s.PresetDescription
	case "Name":
		text = &s.Name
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
	case text != nil && len(value.Alt) > 0:
		text.Alt.Li = preferredText(value.Alt[len(value.Alt)-1].Li)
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
