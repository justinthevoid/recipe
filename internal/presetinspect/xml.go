package presetinspect

import (
	"errors"
	"fmt"
	"strconv"
	"strings"
	"unicode/utf8"
)

// A small XML reader. encoding/xml and the Rust XML crates disagree about
// undeclared prefixes, duplicate attributes, whitespace and entities, so
// neither can be the reference for byte-identical output on damaged files.
// Document types are refused, which also rules out entity expansion.

const (
	maxXMPBytes       = 16 << 20
	maxDepth          = 256
	maxElements       = 100_000
	maxAttributes     = 4096 // per element
	maxNamespaces     = 64   // in scope at once
	maxNamespaceBytes = 256
	xmlSpace          = " \t\r\n"
	nsXML             = "http://www.w3.org/XML/1998/namespace"
	nsXMLNS           = "http://www.w3.org/2000/xmlns/"
	byteOrderMark     = "\uFEFF"
)

type xmlName struct{ space, local string }

type xmlAttr struct {
	name  xmlName
	value string
}

type element struct {
	name     xmlName
	attrs    []xmlAttr
	children []*element
	text     string // direct character data, joined
	source   string // the element exactly as written
}

type binding struct{ prefix, uri string }

type xmlReader struct {
	src      string
	pos      int
	elements int
	scope    []binding
}

type openElement struct {
	node  *element
	raw   string // name as written, to match the end tag
	start int
	scope int // bindings in scope outside this element
	text  strings.Builder
}

func (x *xmlReader) fail(message string) error {
	return fmt.Errorf("invalid XML at byte %d: %s", x.pos, message)
}

func parseXML(data []byte) (*element, error) {
	if len(data) > maxXMPBytes {
		return nil, errTooLarge
	}
	if !utf8.Valid(data) {
		return nil, errors.New("file is not valid UTF-8")
	}
	x := &xmlReader{src: string(data)}
	for i, c := range x.src {
		if c < 0x20 && c != '\t' && c != '\n' && c != '\r' || c == 0xFFFE || c == 0xFFFF {
			x.pos = i
			return nil, x.fail("illegal character")
		}
	}
	if strings.HasPrefix(x.src, byteOrderMark) {
		x.pos = len(byteOrderMark)
	}

	var stack []*openElement
	var root *element
	// closeTop finishes the innermost element at the current position.
	closeTop := func() {
		top := stack[len(stack)-1]
		stack = stack[:len(stack)-1]
		top.node.text = top.text.String()
		top.node.source = x.src[top.start:x.pos]
		x.scope = x.scope[:top.scope]
		if len(stack) == 0 {
			root = top.node
		} else {
			parent := stack[len(stack)-1].node
			parent.children = append(parent.children, top.node)
		}
	}
	for x.pos < len(x.src) {
		rest := x.src[x.pos:]
		switch {
		case strings.HasPrefix(rest, "<?"):
			body, err := x.until("<?", "?>", "unterminated processing instruction")
			if err != nil {
				return nil, err
			}
			if err := checkEncoding(body); err != nil {
				return nil, err
			}
		case strings.HasPrefix(rest, "<!--"):
			if _, err := x.until("<!--", "-->", "unterminated comment"); err != nil {
				return nil, err
			}
		case strings.HasPrefix(rest, "<![CDATA["):
			if len(stack) == 0 {
				return nil, x.fail("text outside the root element")
			}
			body, err := x.until("<![CDATA[", "]]>", "unterminated CDATA section")
			if err != nil {
				return nil, err
			}
			stack[len(stack)-1].text.WriteString(newlines(body))
		case strings.HasPrefix(rest, "<!"):
			return nil, x.fail("document type declarations are not supported")
		case strings.HasPrefix(rest, "</"):
			if len(stack) == 0 {
				return nil, x.fail("unexpected end tag")
			}
			x.pos += 2
			name, err := x.name()
			if err != nil {
				return nil, err
			}
			if name != stack[len(stack)-1].raw {
				return nil, x.fail("mismatched end tag")
			}
			x.space()
			if !x.take(">") {
				return nil, x.fail("malformed end tag")
			}
			closeTop()
		case rest[0] == '<':
			if len(stack) == 0 && root != nil {
				return nil, x.fail("more than one root element")
			}
			if len(stack) >= maxDepth {
				return nil, x.fail("elements are nested too deeply")
			}
			open, empty, err := x.startTag()
			if err != nil {
				return nil, err
			}
			stack = append(stack, open)
			if empty {
				closeTop()
			}
		default:
			end := strings.IndexByte(rest, '<')
			if end < 0 {
				end = len(rest)
			}
			if len(stack) == 0 {
				if strings.Trim(rest[:end], xmlSpace) != "" {
					return nil, x.fail("text outside the root element")
				}
			} else {
				if strings.Contains(rest[:end], "]]>") {
					return nil, x.fail("illegal ]]>")
				}
				text, err := x.decode(newlines(rest[:end]))
				if err != nil {
					return nil, err
				}
				stack[len(stack)-1].text.WriteString(text)
			}
			x.pos += end
		}
	}
	if len(stack) > 0 {
		return nil, x.fail("unexpected end of file")
	}
	if root == nil {
		return nil, x.fail("no root element")
	}
	return root, nil
}

// checkEncoding accepts an XML declaration only for UTF-8.
func checkEncoding(body string) error {
	target, rest, _ := strings.Cut(strings.Map(func(c rune) rune {
		if strings.ContainsRune(xmlSpace, c) {
			return ' '
		}
		return c
	}, body), " ")
	if target != "xml" {
		return nil
	}
	_, value, found := strings.Cut(rest, "encoding")
	if !found {
		return nil
	}
	value = strings.Trim(value, " =")
	if value != "" && (value[0] == '"' || value[0] == '\'') {
		value, _, _ = strings.Cut(value[1:], value[:1])
	}
	if lowerASCII(value) != "utf-8" {
		return errors.New("only UTF-8 files are supported")
	}
	return nil
}

func lowerASCII(s string) string {
	return strings.Map(func(c rune) rune {
		if c >= 'A' && c <= 'Z' {
			return c + 'a' - 'A'
		}
		return c
	}, s)
}

func (x *xmlReader) until(open, end, message string) (string, error) {
	body := x.src[x.pos+len(open):]
	at := strings.Index(body, end)
	if at < 0 {
		return "", x.fail(message)
	}
	x.pos += len(open) + at + len(end)
	return body[:at], nil
}

func (x *xmlReader) space() bool {
	start := x.pos
	for x.pos < len(x.src) && strings.IndexByte(xmlSpace, x.src[x.pos]) >= 0 {
		x.pos++
	}
	return x.pos > start
}

func (x *xmlReader) take(s string) bool {
	if strings.HasPrefix(x.src[x.pos:], s) {
		x.pos += len(s)
		return true
	}
	return false
}

// name reads a tag or attribute name. All non-ASCII characters are accepted.
func (x *xmlReader) name() (string, error) {
	start := x.pos
	for x.pos < len(x.src) {
		c := x.src[x.pos]
		letter := c >= 'a' && c <= 'z' || c >= 'A' && c <= 'Z' || c == '_' || c >= 0x80
		other := c >= '0' && c <= '9' || c == '-' || c == '.' || c == ':'
		if !letter && (!other || x.pos == start) {
			break
		}
		x.pos++
	}
	name := x.src[start:x.pos]
	if name == "" || strings.Count(name, ":") > 1 || strings.HasSuffix(name, ":") {
		x.pos = start
		return "", x.fail("invalid name")
	}
	return name, nil
}

func (x *xmlReader) startTag() (*openElement, bool, error) {
	open := &openElement{start: x.pos, scope: len(x.scope)}
	if x.elements++; x.elements > maxElements {
		return nil, false, x.fail("too many elements")
	}
	x.pos++
	var err error
	if open.raw, err = x.name(); err != nil {
		return nil, false, err
	}
	type rawAttr struct{ name, value string }
	var attrs []rawAttr
	empty := false
	for {
		spaced := x.space()
		if x.take(">") {
			break
		}
		if x.take("/>") {
			empty = true
			break
		}
		if x.pos == len(x.src) {
			return nil, false, x.fail("unexpected end of file")
		}
		if !spaced {
			return nil, false, x.fail("malformed start tag")
		}
		name, err := x.name()
		if err != nil {
			return nil, false, err
		}
		x.space()
		if !x.take("=") {
			return nil, false, x.fail("attribute has no value")
		}
		x.space()
		value, err := x.attrValue()
		if err != nil {
			return nil, false, err
		}
		prefix, declared := strings.CutPrefix(name, "xmlns")
		if declared && (prefix == "" || prefix[0] == ':') {
			prefix = strings.TrimPrefix(prefix, ":")
			if len(value) > maxNamespaceBytes {
				return nil, false, x.fail("namespace is too long")
			}
			if !validBinding(prefix, value) {
				return nil, false, x.fail("invalid namespace declaration")
			}
			if len(x.scope) >= maxNamespaces {
				return nil, false, x.fail("too many namespace declarations")
			}
			for _, b := range x.scope[open.scope:] {
				if b.prefix == prefix {
					return nil, false, x.fail("duplicate attribute")
				}
			}
			x.scope = append(x.scope, binding{prefix, value})
			continue
		}
		if len(attrs) >= maxAttributes {
			return nil, false, x.fail("too many attributes")
		}
		attrs = append(attrs, rawAttr{name, value})
	}
	open.node = &element{}
	if open.node.name, err = x.resolve(open.raw, true); err != nil {
		return nil, false, err
	}
	seen := make(map[xmlName]bool, len(attrs))
	for _, a := range attrs {
		name, err := x.resolve(a.name, false)
		if err != nil {
			return nil, false, err
		}
		if seen[name] {
			return nil, false, x.fail("duplicate attribute")
		}
		seen[name] = true
		open.node.attrs = append(open.node.attrs, xmlAttr{name, a.value})
	}
	return open, empty, nil
}

// validBinding applies the XML rules for the reserved prefixes and their URIs.
func validBinding(prefix, uri string) bool {
	if prefix == "xml" {
		return uri == nsXML
	}
	return prefix != "xmlns" && uri != nsXML && uri != nsXMLNS && (prefix == "" || uri != "")
}

// resolve replaces a prefix by its namespace URI.
func (x *xmlReader) resolve(raw string, isElement bool) (xmlName, error) {
	prefix, local, found := strings.Cut(raw, ":")
	if !found {
		prefix, local = "", raw
		if !isElement {
			return xmlName{"", local}, nil
		}
	}
	for i := len(x.scope) - 1; i >= 0; i-- {
		if x.scope[i].prefix == prefix {
			return xmlName{x.scope[i].uri, local}, nil
		}
	}
	switch prefix {
	case "":
		return xmlName{"", local}, nil
	case "xml":
		return xmlName{nsXML, local}, nil
	}
	return xmlName{}, x.fail("undeclared namespace prefix")
}

func (x *xmlReader) attrValue() (string, error) {
	if x.pos == len(x.src) || x.src[x.pos] != '"' && x.src[x.pos] != '\'' {
		return "", x.fail("attribute value is not quoted")
	}
	quote := x.src[x.pos]
	end := strings.IndexByte(x.src[x.pos+1:], quote)
	if end < 0 {
		return "", x.fail("unterminated attribute value")
	}
	raw := x.src[x.pos+1 : x.pos+1+end]
	if strings.Contains(raw, "<") {
		return "", x.fail("attribute value contains <")
	}
	// Literal breaks become spaces. Escaped ones survive.
	value, err := x.decode(strings.NewReplacer("\t", " ", "\n", " ").Replace(newlines(raw)))
	if err != nil {
		return "", err
	}
	x.pos += end + 2
	return value, nil
}

func newlines(s string) string {
	return strings.ReplaceAll(strings.ReplaceAll(s, "\r\n", "\n"), "\r", "\n")
}

// decode replaces the five predefined entities and character references.
func (x *xmlReader) decode(s string) (string, error) {
	if !strings.Contains(s, "&") {
		return s, nil
	}
	var b strings.Builder
	for {
		before, after, found := strings.Cut(s, "&")
		b.WriteString(before)
		if !found {
			return b.String(), nil
		}
		end := strings.IndexByte(after, ';')
		if end < 0 {
			return "", x.fail("invalid entity")
		}
		switch name := after[:end]; name {
		case "amp":
			b.WriteByte('&')
		case "lt":
			b.WriteByte('<')
		case "gt":
			b.WriteByte('>')
		case "quot":
			b.WriteByte('"')
		case "apos":
			b.WriteByte('\'')
		default:
			c, ok := charRef(name)
			if !ok {
				return "", x.fail("invalid entity")
			}
			b.WriteRune(c)
		}
		s = after[end+1:]
	}
}

func charRef(name string) (rune, bool) {
	digits, ok := strings.CutPrefix(name, "#")
	base, allowed := 10, "0123456789"
	if hex, isHex := strings.CutPrefix(digits, "x"); isHex {
		digits, base, allowed = hex, 16, "0123456789abcdefABCDEF"
	}
	if !ok || digits == "" || strings.Trim(digits, allowed) != "" {
		return 0, false
	}
	n, err := strconv.ParseUint(digits, base, 64)
	if err != nil || n > utf8.MaxRune || n >= 0xD800 && n < 0xE000 || n == 0xFFFE || n == 0xFFFF ||
		n < 0x20 && n != '\t' && n != '\n' && n != '\r' {
		return 0, false
	}
	return rune(n), true
}
