package xmp

import (
	"bytes"
	"encoding/xml"
	"io"
	"strings"
)

// HasNikonTable reports whether a preset keeps a Nikon look in a color table,
// as presets made from an NP3 with the v5 engine do. Parse can't read the
// table, so an NP3 made from the other settings would lose the colors.
func HasNikonTable(data []byte) bool {
	var table, nikon bool
	check := func(name xml.Name, value string) {
		if value = strings.TrimSpace(value); name.Space != nsCameraRaw || value == "" {
			return
		}
		table = table || name.Local == "RGBTable"
		nikon = nikon || name.Local == "CameraProfile" && value == "Camera Flexible Color"
	}
	var element xml.Name
	decoder := xml.NewDecoder(bytes.NewReader(data))
	for {
		token, err := decoder.Token()
		if err == io.EOF {
			return table && nikon
		}
		if err != nil {
			return false
		}
		switch t := token.(type) {
		case xml.StartElement:
			element = t.Name
			for _, a := range t.Attr {
				check(a.Name, a.Value)
			}
		case xml.CharData:
			check(element, string(t))
		case xml.EndElement:
			element = xml.Name{}
		}
	}
}
