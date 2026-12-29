package xmp

import (
	"fmt"
	"testing"
)

func TestHasNikonTable(t *testing.T) {
	const packet = `<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmlns:other="urn:other" %s>%s</rdf:Description></rdf:RDF></x:xmpmeta>`
	const nikon = `crs:CameraProfile="Camera Flexible Color"`
	for name, tc := range map[string]struct {
		attributes, children string
		want                 bool
	}{
		"look":            {nikon, `<crs:Look><rdf:Description crs:RGBTable="AB"/></crs:Look>`, true},
		"elements":        {"", `<crs:CameraProfile>Camera Flexible Color</crs:CameraProfile><crs:RGBTable>AB</crs:RGBTable>`, true},
		"no table":        {nikon, `<crs:Look crs:Name=""/>`, false},
		"empty table":     {nikon + ` crs:RGBTable=""`, "", false},
		"other profile":   {`crs:CameraProfile="Adobe Standard" crs:RGBTable="AB"`, "", false},
		"other namespace": {nikon + ` other:RGBTable="AB"`, "", false},
		"broken":          {nikon + ` crs:RGBTable="AB"`, "<", false},
	} {
		if got := HasNikonTable(fmt.Appendf(nil, packet, tc.attributes, tc.children)); got != tc.want {
			t.Errorf("%s: %v", name, got)
		}
	}
}
