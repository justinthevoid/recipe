package main

import (
	"fmt"
	"math/rand/v2"
	"reflect"
	"slices"
	"strconv"
	"strings"
	"unicode/utf16"

	"github.com/justinthevoid/recipe/internal/formats/xmp"
)

const (
	nsMeta = "adobe:ns:meta/"
	nsRDF  = "http://www.w3.org/1999/02/22-rdf-syntax-ns#"
	nsCRS  = "http://ns.adobe.com/camera-raw-settings/1.0/"
)

// Every setting that the converter reads, and some that only inspection does.
var settings = func() []string {
	names := []string{
		"VignetteAmount", "LensProfileEnable", "ConvertToGrayscale", "GrayMixerRed", "Look", "UUID", "ProcessVersion",
		"WhiteBalance", "HasCrop", "ToneCurveName2012", "Group", "SomethingNew",
	}
	description := reflect.TypeFor[xmp.Description]()
	for i := range description.NumField() {
		if name, ok := strings.CutSuffix(description.Field(i).Tag.Get("xml"), ",attr"); ok {
			names = append(names, name)
		}
	}
	return names
}()

var curveNames = []string{"ToneCurvePV2012", "ToneCurvePV2012", "ToneCurvePV2012Red", "ToneCurvePV2012Green", "ToneCurvePV2012Blue", "ToneCurvePV2012Other"}

var oddNumbers = []string{
	"0", "-0", "+0", "+5", "007", "-007", "+-5", "--5", "1e2", "1E2", "1.5", "-1.50", ".5", "5.", ".", "-", "+", "0x10", "0x1p4",
	"0x1p-2", "1_0", "0x_1p2", "", " ", " 5", "5 ", "\t5\n", "\u00a05", "5\u2003", "\u0085" + "5", "\u200b5", "\uff15", "\u2212" + "5",
	"NaN", "nan", "-nan", "+NaN", "Inf", "-inf", "+Infinity", "infinit", "1e999", "-1e999", "1e-999", "4.9e-324", "0.005", "-0.005",
	"0.015", "1.005", "2.675", "-0.001", "4.995", "5.004999999", "5.0000000000000001", "0.1e1", "9223372036854775807", "-9223372036854775808",
	"9223372036854775808", "-9223372036854775809", "2147483648", "99999999999999999999999999", "1,5", "5;", "5%", "True", "false", "None",
	"100", "-100", "101", "-101", "150", "151", "360", "361", "2000", "50000", "1999", "50001", "255", "256", "0.0000000000000000000000001",
}

var textPieces = []string{
	"Portra", " ", "  ", "A", "b", "9", "-", "_", ".", "/", "é", "e\u0301", "\u0301", "שלום", "مرحبا", "\u202e", "\u200f", "日本語", "👩‍👩‍👧", "🇯🇵",
	"\u00a0", "\u2028", "\u3000", "\ufeff", "\ufffd", "\u0085", "\u007f", "ﬁ", "İ", "ß", "ſ", "𝒳", "%s", "\\", "x-default", "0, 0",
}

func oddText(r *rand.Rand) string {
	var b strings.Builder
	n := r.IntN(7)
	if r.IntN(12) == 0 {
		n = 20 + r.IntN(400)
	}
	for range n {
		b.WriteString(pick(r, textPieces))
	}
	if r.IntN(12) == 0 {
		b.WriteString(string([]byte{byte(1 + r.IntN(255))}))
	}
	return b.String()
}

var xmlEscapes = strings.NewReplacer("&", "&amp;", "<", "&lt;", `"`, "&quot;")

// written spells text for XML, now and then with unusual but valid markup.
func written(r *rand.Rand, text string, attribute bool) string {
	text = xmlEscapes.Replace(strings.ToValidUTF8(text, ""))
	if r.IntN(10) > 0 {
		return text
	}
	extra := []string{
		"&#9;", "&#xA;", "&#13;", "&#x20;", "\n", "\r\n", "\r", "\t", "&gt;", "&apos;", "&#x1F600;", "&#0065;", ">",
		"&#0;", "&#1;", "&#xFFFE;", "&#xD800;", "&nbsp;", "&", "&#;", "&#x110000;", "&#38;#60;",
	}
	if !attribute {
		extra = append(extra, "<!-- c -->", "<![CDATA[7]]>", "<![CDATA[]]>", "<?pi x?>", "<![CDATA[ <a> ]]>", "]]>", "<!---->", "<!-- a--b -->", "<rdf:x/>")
	}
	at := r.IntN(len(text) + 1)
	for at > 0 && at < len(text) && text[at]&0xc0 == 0x80 {
		at--
	}
	return text[:at] + pick(r, extra) + text[at:]
}

func number(r *rand.Rand, name string) string {
	switch {
	case r.IntN(150) == 0:
		return pick(r, oddNumbers)
	case name == "Exposure2012" || name == "SharpenRadius":
		return strconv.FormatFloat(float64(r.IntN(1001)-500)/100, 'f', r.IntN(5), 64)
	case name == "CameraProfile" || name == "Name" || name == "Description":
		return oddText(r)
	case name == "Temperature":
		return strconv.Itoa(2000 + r.IntN(20000))
	case strings.Contains(name, "Hue") && (strings.HasPrefix(name, "Split") || strings.HasPrefix(name, "ColorGrade")):
		return strconv.Itoa(r.IntN(361))
	case strings.HasPrefix(name, "Split") || strings.HasPrefix(name, "Grain") || strings.HasPrefix(name, "Sharp") || strings.HasPrefix(name, "ColorGrade") || name == "CurveRefineSaturation":
		return strconv.Itoa(r.IntN(101))
	}
	text := strconv.Itoa(r.IntN(201) - 100)
	if text[0] != '-' && r.IntN(2) == 0 {
		text = "+" + text
	}
	return text
}

func curve(r *rand.Rand, rdf string) string {
	n := pick(r, []int{0, 1, 2, 3, 4, 5, 8, 16, 17, 20, 21, 40, 100, 256, 300})
	style := r.IntN(8)
	var b strings.Builder
	x, step := 0, max(1, 255/max(1, n-1))
	for i := range n {
		y := x
		if r.IntN(2) == 0 {
			y = min(255, max(0, x+r.IntN(61)-30))
		}
		if style == 0 {
			x, y = r.IntN(256), r.IntN(256)
		}
		comma := ", "
		if r.IntN(300) == 0 {
			comma = pick(r, []string{",", " , ", ",,", ";", " ", ",\u00a0", ", 1,", ""})
		}
		point := fmt.Sprint(x) + comma + fmt.Sprint(y)
		if r.IntN(800) == 0 {
			point = pick(r, oddNumbers) + comma + pick(r, oddNumbers)
		}
		fmt.Fprintf(&b, "<%sli>%s</%[1]sli>", rdf, written(r, point, false))
		if style == 1 && i%7 == 3 {
			continue // a repeated input
		}
		x = min(255, x+step+r.IntN(2))
		if style > 1 && x == 255 && i < n-1 && n < 200 {
			x = 255 - (n - i - 2)
		}
	}
	return fmt.Sprintf("<%sSeq>%s</%[1]sSeq>", rdf, b.String())
}

// buildXMP writes a packet, mostly the way some real program could.
func buildXMP(r *rand.Rand) []byte {
	x, rdf, crs := "x:", "rdf:", "crs:"
	if r.IntN(8) == 0 {
		x, rdf, crs = pick(r, []string{"x:", "xmp:", "_:"}), pick(r, []string{"rdf:", "r:", "RDF:"}), pick(r, []string{"crs:", "c:", "crs2:"})
	}
	names := fmt.Sprintf(` xmlns:%s="%s"`, strings.TrimSuffix(rdf, ":"), nsRDF)
	crsName := fmt.Sprintf(` xmlns:%s="%s"`, strings.TrimSuffix(crs, ":"), nsCRS)

	var blocks strings.Builder
	for range pick(r, []int{1, 1, 1, 1, 1, 2, 3}) {
		attributes, elements := crsName, ""
		switch r.IntN(20) {
		case 0:
			attributes += pick(r, []string{` %sabout="uuid:1"`, ` %sID="a"`, ` %snodeID="n"`, ` %sabout="#a"`})
			attributes = strings.Replace(attributes, "%s", rdf, 1)
		default:
			attributes += fmt.Sprintf(` %sabout=""`, rdf)
		}
		if r.IntN(12) == 0 {
			attributes += ` xmlns:o="urn:other" o:Contrast2012="44" Shadows2012="12"`
		}
		used := map[string]bool{}
		chance := pick(r, []int{3, 6, 12, 40})
		for _, name := range settings {
			if r.IntN(chance) != 0 {
				continue
			}
			value := number(r, name)
			if used[name] = true; r.IntN(4) > 0 {
				if name != "Look" {
					attributes += fmt.Sprintf(` %s%s="%s"`, crs, name, written(r, value, true))
				}
				if r.IntN(100) > 0 {
					continue
				}
			}
			value = written(r, value, false)
			switch r.IntN(24) {
			case 0:
				value = fmt.Sprintf("<%sDescription><%[1]svalue>%s</%[1]svalue><%s%s>1</%[3]s%[4]s></%[1]sDescription>", rdf, value, crs, "q")
			case 1:
				value = fmt.Sprintf(`<%sDescription %[1]svalue="%s"/>`, rdf, strings.NewReplacer("<", "&lt;", `"`, "&quot;").Replace(value))
			case 2:
				value = fmt.Sprintf(`<%sAlt><%[1]sli xml:lang="fr">fr</%[1]sli><%[1]sli xml:lang="x-default">%s</%[1]sli></%[1]sAlt>`, rdf, value)
			case 3:
				value = fmt.Sprintf(`<%sDescription %sContrast2012="50" %[2]sName="Inner"/>`, rdf, crs)
			case 4:
				value = fmt.Sprintf(`<%s%s><%[1]sli>%s</%[1]sli></%[1]s%[2]s>`, rdf, pick(r, []string{"Seq", "Bag", "Alt"}), value)
			}
			about := ""
			if r.IntN(60) == 0 {
				about = rdf + pick(r, []string{`resource="uuid:1"`, `parseType="Resource"`, `parseType="Literal"`, `nodeID="n"`, `ID="a"`, `resource="#a"`})
				about = " " + about
			}
			elements += fmt.Sprintf("\n<%s%s%s>%s</%[1]s%[2]s>", crs, name, about, value)
		}
		for _, name := range curveNames {
			if r.IntN(9) == 0 {
				elements += fmt.Sprintf("\n<%s%s>%s</%[1]s%[2]s>", crs, name, curve(r, rdf))
			}
		}
		if r.IntN(30) == 0 {
			elements += pick(r, []string{"<!-- note -->", "text", "<![CDATA[x]]>", "<o:x xmlns:o='urn:o'/>", "<?pi?>"})
		}
		fmt.Fprintf(&blocks, "<%sDescription%s>%s</%[1]sDescription>\n", rdf, attributes, elements)
	}
	body := fmt.Sprintf("<%sxmpmeta xmlns:%s=\"%s\">\n<%sRDF%s>%s</%[4]sRDF>\n</%[1]sxmpmeta>", x, strings.TrimSuffix(x, ":"), nsMeta, rdf, names, blocks.String())
	switch r.IntN(10) {
	case 0, 1:
		body = pick(r, []string{
			`<?xml version="1.0" encoding="UTF-8"?>`, `<?xml version='1.0' encoding='utf-8' standalone="yes"?>`, `<?xml version="1.0"?>`,
			`<?xml version="1.0" encoding="ISO-8859-1"?>`, `<?xml version="1.0" encoding="utf8"?>`, `<?xml version="1.1"?>`,
			"\n" + `<?xml version="1.0"?>`, `<?xml encoding="UTF-8"?>`, `<!DOCTYPE x>`, `<!DOCTYPE x [<!ENTITY e "5">]>`, `<!-- x -->`, "text",
			`<?xml version="1.0" encoding="UTF-16"?>`, `<?xml version="1.0" encoding="us-ascii"?>`, `<?XML version="1.0"?>`,
		}) + "\n" + body
	case 2, 3:
		body = "<?xpacket begin=\"\ufeff\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n" + body + "\n" + strings.Repeat(" ", r.IntN(50)) + "\n<?xpacket end=\"w\"?>"
	case 4:
		body += pick(r, []string{"\n", "\x00", "\x00\x00", "text", "<a/>", "<!-- x -->", "\n\n  ", "<", "\x1a", "\ufeff"})
	}
	return encoded(r, body)
}

// plainXMP writes a packet with usable values only, so that most reach the
// converter. Its curves have few inputs, in any
// order and often repeated unless tidy.
func plainXMP(r *rand.Rand, tidyCurves bool) []byte {
	var attributes, elements strings.Builder
	chance := pick(r, []int{2, 6, 20, 60})
	for _, name := range settings {
		if r.IntN(chance) != 0 {
			continue
		}
		value := ""
		for value == "" || slices.Contains(oddNumbers, value) && !slices.Contains([]string{"0", "100", "-100"}, value) {
			value = number(r, name)
		}
		value = xmlEscapes.Replace(strings.ToValidUTF8(strings.Map(func(c rune) rune {
			if c < ' ' {
				return -1
			}
			return c
		}, value), ""))
		fmt.Fprintf(&attributes, "\n crs:%s=\"%s\"", name, value)
	}
	for _, name := range curveNames[1:] {
		if r.IntN(3) != 0 {
			continue
		}
		inputs := []int{0, 255, 10, 64, 192, 245, r.IntN(256), r.IntN(256), r.IntN(256), r.IntN(256)}[r.IntN(4):]
		fmt.Fprintf(&elements, "<crs:%s><rdf:Seq>", name)
		points := make([]int, pick(r, []int{1, 2, 3, 4, 5, 6, 8, 12, 20, 21, 60, 300}))
		for i := range points {
			points[i] = pick(r, inputs)
		}
		if tidyCurves {
			points = append(points, 0, 255)
		}
		if tidyCurves || r.IntN(3) > 0 {
			slices.Sort(points)
		}
		if tidyCurves || r.IntN(3) == 0 {
			points = slices.Compact(points)
		}
		for _, x := range points {
			fmt.Fprintf(&elements, "<rdf:li>%d, %d</rdf:li>", x, pick(r, []int{x, r.IntN(256)}))
		}
		fmt.Fprintf(&elements, "</rdf:Seq></crs:%s>", name)
	}
	return fmt.Appendf(nil, `<x:xmpmeta xmlns:x="%s"><rdf:RDF xmlns:rdf="%s"><rdf:Description rdf:about="" xmlns:crs="%s"%s>%s</rdf:Description></rdf:RDF></x:xmpmeta>`,
		nsMeta, nsRDF, nsCRS, attributes.String(), elements.String())
}

func encoded(r *rand.Rand, body string) []byte {
	switch r.IntN(30) {
	case 0, 1:
		return []byte("\ufeff" + body)
	case 2:
		units := utf16.Encode([]rune("\ufeff" + body))
		big := r.IntN(2)
		out := make([]byte, 0, 2*len(units))
		for _, u := range units {
			pair := [2]byte{byte(u), byte(u >> 8)}
			out = append(out, pair[big], pair[1-big])
		}
		return out
	case 3:
		return []byte(strings.ReplaceAll(body, "\n", "\r\n"))
	case 4:
		return []byte(strings.ReplaceAll(body, "é", "\xe9"))
	}
	return []byte(body)
}

var xmlTokens = []string{
	"<", ">", "/>", "</", "&", ";", `"`, "'", "=", " ", "\n", "\r", "\t", ":", "crs:", "rdf:", "x:", "xmlns", "xmlns:crs=", "<!--", "-->",
	"<![CDATA[", "]]>", "<?", "?>", "<!DOCTYPE", "\x00", "\xff", "\ufeff", "&amp;", "&#x", "é", "0", "-", "+", ".", ",", "xml:lang",
	"</rdf:Description>", "<rdf:Description>", "<rdf:li>", "</rdf:li>", "<rdf:Seq/>", "<rdf:value>", "rdf:about=\"\"", "crs:Name=\"\"",
	` crs:Contrast2012="9"`, ` crs:Contrast2012 = "9"`, "<crs:Contrast2012>9</crs:Contrast2012>", "<crs:Shadows2012/>", nsCRS, nsRDF,
}

func mutateXMP(r *rand.Rand, seeds [][]byte) []byte {
	var data []byte
	switch r.IntN(10) {
	case 0, 1, 2, 3:
		data = slices.Clone(pick(r, seeds))
	case 4:
		data = buildXMP(r)
	default:
		return buildXMP(r)
	}
	for range 1 + r.IntN(3) {
		if len(data) == 0 {
			break
		}
		i := r.IntN(len(data))
		switch r.IntN(12) {
		case 0:
			data[i] = byte(r.Uint32())
		case 1:
			data = slices.Delete(data, i, min(len(data), i+1+r.IntN(20)))
		case 2, 3:
			data = slices.Insert(data, i, []byte(pick(r, xmlTokens))...)
		case 4:
			data = data[:i]
		case 5: // copy a stretch elsewhere
			end := min(len(data), i+1+r.IntN(300))
			data = slices.Insert(data, r.IntN(len(data)+1), slices.Clone(data[i:end])...)
		case 6:
			other := pick(r, seeds)
			data = append(data[:i], other[r.IntN(len(other)+1):]...)
		default: // another value for an attribute
			start := slices.Index(data[i:], '"')
			if start < 0 {
				continue
			}
			start += i + 1
			end := slices.Index(data[start:], '"')
			if end < 0 {
				continue
			}
			value := pick(r, oddNumbers)
			if r.IntN(3) == 0 {
				value = written(r, oddText(r), true)
			}
			data = slices.Replace(data, start, start+end, []byte(value)...)
		}
	}
	return data
}
