package presetinspect

import (
	_ "embed"
	"errors"
	"math"
	"slices"
	"strconv"
	"strings"
	"sync"
)

const (
	nsMeta      = "adobe:ns:meta/"
	nsRDF       = "http://www.w3.org/1999/02/22-rdf-syntax-ns#"
	nsCameraRaw = "http://ns.adobe.com/camera-raw-settings/1.0/"
	tablePrefix = "Table_"
	lookPrefix  = "Look."
	lookPath    = "crs:Look/crs:"

	lookSettings = lookPrefix + "Parameters"
	settingsPath = lookPath + "Parameters/crs:"
)

//go:embed xmp_fields.txt
var xmpFieldTable string

type xmpField struct{ group, id, kind, min, max string }

var xmpFields = sync.OnceValue(func() []xmpField {
	var fields []xmpField
	for _, w := range fieldLines(xmpFieldTable) {
		f := xmpField{group: w[0], id: w[1], kind: w[2]}
		if len(w) > 3 {
			f.min, f.max = w[3], w[4]
		}
		fields = append(fields, f)
	}
	return fields
})

type shape int

const (
	simple shape = iota
	list
	structure
	unsupported
)

// value is an XMP property value, whichever RDF spelling the file used.
type value struct {
	shape  shape
	reason string // why an unsupported value is malformed, if not its shape
	text   string // simple values
	raw    string // the text, or the XML of anything else
	items  []value
	lang   string // set on language alternatives
	props  []property
}

type property struct {
	name  xmlName
	value value
}

func inspectXMP(data []byte) (string, error) {
	root, err := parseXML(data)
	if err != nil {
		return "", err
	}
	rdf := root
	if root.name == (xmlName{nsMeta, "xmpmeta"}) {
		for _, child := range root.children {
			if child.name == (xmlName{nsRDF, "RDF"}) {
				rdf = child
				break
			}
		}
	}
	if rdf.name != (xmlName{nsRDF, "RDF"}) {
		return "", errors.New("no rdf:RDF element")
	}

	r := &report{}
	c := collector{report: r, found: map[string]result{}, path: "crs:"}
	described := references(rdf)
	for _, child := range rdf.children {
		if child.name != (xmlName{nsRDF, "Description"}) {
			continue
		}
		props := properties(child)
		if !isShared(child, described) {
			c.collect(props)
		} else if slices.ContainsFunc(props, func(p property) bool { return p.name.space == nsCameraRaw }) {
			raw, full := cut(child.source, maxRawBytes)
			r.addUnknown(unknown{name: "rdf:Description", raw: raw, fullSize: full})
		}
	}
	// The look has the preset's report, its settings one of their own.
	look := collector{report: r, found: c.found, prefix: lookPrefix, path: lookPath}
	look.collectNested(&c, "Look")
	settings := collector{report: &report{}, found: map[string]result{}, path: settingsPath}
	settings.collectNested(&look, lookSettings)
	for _, f := range xmpFields() {
		if res, ok := c.found[f.id]; ok {
			r.add(f.group, f.id, res)
		} else {
			r.addAbsent(f.id)
		}
		if res, ok := settings.found[f.id]; ok {
			settings.report.add(f.group, f.id, res)
		}
	}
	out := r.json("xmp", "")
	if len(look.nested) > 0 {
		out += `,"lookParameters":{"fields":{` + settings.report.fields.String() + `}` + settings.report.unknownJSON() + `}`
	}
	return out + "}", nil
}

// references lists the resources that properties point at or describe.
func references(rdf *element) map[string]bool {
	found := map[string]bool{}
	var walk func(node *element)
	walk = func(node *element) {
		for _, a := range node.attrs {
			switch a.name {
			case xmlName{nsRDF, "resource"}, xmlName{nsRDF, "about"}:
				found[a.value] = true
			case xmlName{nsRDF, "ID"}:
				found["#"+a.value] = true
			case xmlName{nsRDF, "nodeID"}:
				found["_:"+a.value] = true
			}
		}
		for _, child := range node.children {
			walk(child)
		}
	}
	for _, description := range rdf.children {
		for _, child := range description.children {
			walk(child)
		}
	}
	return found
}

// isShared reports whether a top-level description holds the value of some
// property, not the preset's own settings. An empty rdf:about is the file.
func isShared(node *element, described map[string]bool) bool {
	for _, a := range node.attrs {
		switch a.name {
		case xmlName{nsRDF, "nodeID"}:
			if described["_:"+a.value] {
				return true
			}
		case xmlName{nsRDF, "about"}:
			if a.value != "" && described[a.value] {
				return true
			}
		case xmlName{nsRDF, "ID"}:
			if described["#"+a.value] {
				return true
			}
		}
	}
	return false
}

// properties lists a node's attribute and element properties in file order.
func properties(node *element) []property {
	var props []property
	for _, a := range node.attrs {
		if isProperty(a.name) {
			props = append(props, property{a.name, value{text: a.value, raw: a.value}})
		}
	}
	for _, child := range node.children {
		props = append(props, property{child.name, readValue(child)})
	}
	return props
}

func isProperty(name xmlName) bool {
	return name.space != "" && name.space != nsXML && (name.space != nsRDF || name.local == "value")
}

// readValue reads a property element in any of the forms XMP allows.
func readValue(node *element) value {
	v := value{shape: unsupported, raw: node.source}
	parseType, resource := "", ""
	hasResource := false
	for _, a := range node.attrs {
		switch a.name {
		case xmlName{nsRDF, "parseType"}:
			parseType = a.value
		case xmlName{nsRDF, "resource"}:
			resource, hasResource = a.value, true
		case xmlName{nsRDF, "nodeID"}:
			v.reason = "reference"
		case xmlName{nsXML, "lang"}:
			v.lang = a.value
		}
	}
	hasText := strings.Trim(node.text, xmlSpace) != ""
	inline := false
	for _, a := range node.attrs {
		inline = inline || isProperty(a.name)
	}
	switch {
	case v.reason != "":
		return v
	case parseType != "" && parseType != "Resource", hasText && (inline || len(node.children) > 0):
		return v
	case parseType == "Resource" || inline && len(node.children) == 0:
		if hasText {
			return v
		}
		return v.withProperties(properties(node))
	case inline:
		return v
	case len(node.children) == 0:
		v.shape, v.text = simple, node.text
		if hasResource && !hasText {
			v.text = resource
		}
		v.raw = v.text
		return v
	case len(node.children) > 1 || node.children[0].name.space != nsRDF:
		return v
	}
	inner := node.children[0]
	switch inner.name.local {
	case "Description":
		if strings.Trim(inner.text, xmlSpace) == "" {
			return v.withProperties(properties(inner))
		}
	case "Seq", "Bag", "Alt":
		if strings.Trim(inner.text, xmlSpace) != "" {
			return v
		}
		for _, item := range inner.children {
			if item.name != (xmlName{nsRDF, "li"}) {
				return v
			}
			v.items = append(v.items, readValue(item))
		}
		v.shape = list
	}
	return v
}

// withProperties makes v a structure, or the plain value that an rdf:value
// property qualifies.
func (v value) withProperties(props []property) value {
	var qualified *value
	for i, p := range props {
		if p.name != (xmlName{nsRDF, "value"}) {
			continue
		}
		if qualified != nil {
			v.reason = "duplicate"
			return v
		}
		qualified = &props[i].value
	}
	if qualified == nil {
		v.shape, v.props = structure, props
		return v
	}
	qualified.lang = v.lang // The converter reads only the list item's own.
	return *qualified
}

// blank reports an empty element, which stands for an empty list or structure.
func (v value) blank() bool {
	return v.shape == simple && strings.Trim(v.text, xmlSpace) == ""
}

// collector sorts Camera Raw properties into known fields and unknown ones.
// The look's own properties use the same code with a "Look." prefix, and the
// settings inside the look use it with a report of their own.
type collector struct {
	report       *report
	found        map[string]result
	prefix, path string
	conflicting  bool // one of several looks: nothing says which one applies
	tables       []string
	tableIDs     map[string]bool
	nested       [][]property // contents of every Look, or Look.Parameters
}

// collectNested reads what the parent found under one structure field.
func (c *collector) collectNested(parent *collector, id string) {
	c.conflicting = parent.found[id].reason == "duplicate"
	for _, props := range parent.nested {
		c.collect(props)
	}
}

func (c *collector) collect(props []property) {
	for _, p := range props {
		if p.name.space != nsCameraRaw {
			continue
		}
		if id, ok := p.table(); ok {
			c.addTable(id, p.value.raw)
			continue
		}
		field, known := c.lookup(p.name.local)
		if !known {
			raw, full := cut(p.value.raw, maxRawBytes)
			c.report.addUnknown(unknown{name: c.path + p.name.local, raw: raw, fullSize: full})
			continue
		}
		if p.value.shape == structure && (field.id == "Look" || field.id == lookSettings) {
			c.nested = append(c.nested, p.value.props)
		}
		if _, seen := c.found[field.id]; seen || c.conflicting {
			c.duplicate(field.id, p.value.raw)
		} else {
			c.found[field.id] = interpret(field, p.value)
		}
	}
}

// duplicate marks a field that the file sets more than once.
func (c *collector) duplicate(id, raw string) {
	if c.found[id].reason != "duplicate" {
		c.found[id] = malformed("duplicate", raw)
	}
}

// table returns the ID of an embedded table.
func (p property) table() (string, bool) {
	id, ok := strings.CutPrefix(p.name.local, tablePrefix)
	return id, ok && p.name.space == nsCameraRaw && p.value.shape == simple
}

// lookup finds a property in the table. A dot is legal in an XML name, so a
// property cannot pass for a look field by being called "Look.Name".
func (c *collector) lookup(local string) (xmpField, bool) {
	if strings.Contains(local, ".") {
		return xmpField{}, false
	}
	for _, f := range xmpFields() {
		if f.kind != "tables" && len(f.id) == len(c.prefix)+len(local) &&
			strings.HasPrefix(f.id, c.prefix) && strings.HasSuffix(f.id, local) {
			return f, true
		}
	}
	return xmpField{}, false
}

func (c *collector) addTable(id, raw string) {
	key := c.prefix + "Tables"
	if c.conflicting || c.tableIDs[id] {
		c.duplicate(key, raw)
	}
	all := c.found[key]
	if all.reason == "duplicate" {
		return
	}
	if c.tableIDs == nil {
		c.tableIDs = map[string]bool{}
	}
	c.tableIDs[id] = true
	if len(c.tables) < maxTableIDs {
		c.tables = append(c.tables, quote(shortName(id)))
		all = result{state: "set", value: "[" + strings.Join(c.tables, ",") + "]"}
	} else {
		all.fullSize = len(c.tableIDs)
	}
	c.found[key] = all
}

func interpret(f xmpField, v value) result {
	if f.kind == "text" && v.shape == list {
		raw := v.raw
		v = preferred(v.items)
		v.raw = raw
	}
	if v.reason != "" {
		return malformed(v.reason, v.raw)
	}
	wrongShape := malformed("wrong_shape", v.raw)
	switch f.kind {
	case "curve":
		return curve(v)
	case "list", "pointColors":
		if f.kind == "pointColors" && v.noPointColors() {
			return withRaw(result{state: "inactive"}, v.raw)
		}
		if v.shape == list || v.blank() {
			return withRaw(result{state: "set", value: itoa(len(v.items))}, v.raw)
		}
		return wrongShape
	case "struct", "lensBlur":
		if f.kind == "lensBlur" && v.switchedOff() {
			return withRaw(result{state: "inactive"}, v.raw)
		}
		if v.shape == structure || v.blank() {
			count := 0
			for _, p := range v.props {
				if p.name.space == nsCameraRaw {
					count++
				}
			}
			return withRaw(result{state: "set", value: itoa(count)}, v.raw)
		}
		return wrongShape
	case "text":
		if v.shape != simple {
			return wrongShape
		}
		return textResult(v.text)
	}
	if v.shape != simple {
		return wrongShape
	}
	if f.kind == "bool" {
		switch lowerASCII(strings.Trim(v.text, xmlSpace)) {
		case "true":
			return withRaw(result{state: "set", value: "true"}, v.raw)
		case "false":
			return withRaw(result{state: "set", value: "false"}, v.raw)
		}
		return malformed("not_a_boolean", v.raw)
	}
	n, ok := number(v.text)
	if !ok {
		return malformed("not_a_number", v.raw)
	}
	if f.kind == "integer" {
		if _, ok := integer(v.text); !ok {
			return malformed("not_an_integer", v.raw)
		}
	}
	return withRaw(ranged(n, f.min, f.max), v.raw)
}

// noPointColors reports a list that holds nothing but swatches of -1, which is
// how Lightroom writes "no point color".
func (v value) noPointColors() bool {
	for _, item := range v.items {
		if item.shape != simple {
			return false
		}
		for _, part := range strings.Split(item.text, ",") {
			if n, _ := number(part); n != "-1" {
				return false
			}
		}
	}
	return len(v.items) > 0
}

// switchedOff reports a structure whose Active property is false.
func (v value) switchedOff() bool {
	off := false
	for _, p := range v.props {
		if p.name == (xmlName{nsCameraRaw, "Active"}) {
			if p.value.shape != simple || lowerASCII(strings.Trim(p.value.text, xmlSpace)) != "false" {
				return false
			}
			off = true
		}
	}
	return off
}

// preferred picks the text of a language alternative that the converter uses:
// the default language unless it is blank, else the last entry.
func preferred(items []value) value {
	for _, item := range items {
		if strings.EqualFold(item.lang, "x-default") && !item.blank() {
			return item
		}
	}
	if len(items) > 0 {
		return items[len(items)-1]
	}
	return value{}
}

// curve reads "input, output" pairs. Points are reported as written, without
// sorting or dropping any.
func curve(v value) result {
	if v.shape != list && !v.blank() {
		return malformed("wrong_shape", v.raw)
	}
	if len(v.items) > maxCurvePoints {
		return malformed("too_many_points", v.raw)
	}
	r := result{state: "set"}
	points := make([]string, 0, len(v.items))
	last := math.Inf(-1)
	for _, item := range v.items {
		parts := strings.Split(item.text, ",")
		if item.shape != simple || len(parts) != 2 {
			return malformed("bad_points", v.raw)
		}
		for i, part := range parts {
			n, ok := integer(part)
			if !ok {
				return malformed("bad_points", v.raw)
			}
			if !within(n, "0", "255") {
				r.state, r.min, r.max = "out_of_range", "0", "255"
			}
			parts[i] = n
		}
		// Input values must rise, as in an NP3 curve.
		x, _ := strconv.ParseFloat(parts[0], 64)
		if x <= last {
			return malformed("bad_points", v.raw)
		}
		last = x
		points = append(points, "["+parts[0]+","+parts[1]+"]")
	}
	if len(points) < 2 {
		return malformed("bad_points", v.raw)
	}
	r.value = "[" + strings.Join(points, ",") + "]"
	return r
}
