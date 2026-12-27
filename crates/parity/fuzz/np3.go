package main

import (
	"encoding/binary"
	"math/rand/v2"
	"slices"
)

// Record tags that a parser knows, and one that it does not.
var tags = []uint32{
	0, 2, 0x150, 0x200, 0x300, 0x400, 0x480, 0x500, 0x600, 0x700, 0x800, 0x1400, 0x1600, 0x1900, 0x1a00,
	0x1b00, 0x1c00, 0x1d00, 0x1e00, 0x1f00, 0x2000, 0x10100, 0x10200, 0xffffffff,
}

var edgeBytes = []byte{0, 1, 2, 3, 4, 15, 16, 20, 21, 27, 28, 29, 31, 32, 126, 127, 128, 129, 200, 228, 254, 255}

func pick[T any](r *rand.Rand, items []T) T { return items[r.IntN(len(items))] }

func edgeByte(r *rand.Rand) byte {
	if r.IntN(2) == 0 {
		return pick(r, edgeBytes)
	}
	return byte(r.Uint32())
}

func randomBytes(r *rand.Rand, n int) []byte {
	out := make([]byte, n)
	fill := r.IntN(4)
	for i := range out {
		switch fill {
		case 1:
			out[i] = 0xff
		case 2:
			out[i] = edgeByte(r)
		case 3:
			out[i] = byte(r.Uint32())
		}
	}
	return out
}

type tagged struct {
	tag     uint32
	length  uint32 // as declared
	payload []byte
}

// split reads as many records as there are, and what follows them.
func split(data []byte) (records []tagged, rest []byte) {
	if len(data) < 4 {
		return nil, data
	}
	rest = data[4:]
	for len(rest) >= 8 {
		tag, n := binary.BigEndian.Uint32(rest), binary.BigEndian.Uint32(rest[4:])
		if tag == 0 || int(n) > len(rest)-8 {
			break
		}
		records = append(records, tagged{tag, n, slices.Clone(rest[8 : 8+n])})
		rest = rest[8+n:]
	}
	return records, rest
}

func join(records []tagged, rest []byte) []byte {
	out := []byte("NCP\x00")
	for _, record := range records {
		out = binary.BigEndian.AppendUint32(out, record.tag)
		out = binary.BigEndian.AppendUint32(out, record.length)
		out = append(out, record.payload...)
	}
	return append(out, rest...)
}

func gamma(r *rand.Rand) []byte {
	g := randomBytes(r, 578)
	if r.IntN(8) > 0 {
		copy(g, "I0\x00\xff\x00\xff\x01\x00")
	}
	if r.IntN(8) > 0 {
		g[0], g[1] = 'I', '0'
	}
	count := 2 + r.IntN(19)
	if r.IntN(6) == 0 {
		count = r.IntN(256)
	}
	g[8] = byte(count)
	x := r.IntN(20)
	for i := range min(count, 27) {
		g[9+2*i], g[10+2*i] = byte(x), byte(r.Uint32())
		x += 1 + r.IntN(24)
	}
	if r.IntN(3) > 0 {
		for i := range 257 {
			v := i * 32767 / 256
			if r.IntN(4) == 0 {
				v = r.IntN(65536)
			}
			binary.BigEndian.PutUint16(g[64+2*i:], uint16(v))
		}
	}
	return g
}

func newRecord(r *rand.Rand) tagged {
	tag := pick(r, tags)
	var payload []byte
	switch {
	case tag == 2 && r.IntN(5) > 0:
		payload = gamma(r)
	case (tag == 0x200 || tag == 0x10100) && r.IntN(4) > 0:
		payload = []byte(oddText(r))
		if tag == 0x200 && r.IntN(3) > 0 {
			payload = append(payload, make([]byte, 20)...)[:20]
		}
	default:
		payload = randomBytes(r, pick(r, []int{0, 1, 2, 2, 2, 3, 4, 20, 28, 578, 768, 770, 772}))
	}
	return tagged{tag, uint32(len(payload)), payload}
}

func mutateRecords(r *rand.Rand, data []byte) []byte {
	records, rest := split(data)
	rest = slices.Clone(rest)
	for range 1 + r.IntN(3) {
		if len(records) == 0 {
			records = append(records, newRecord(r))
			continue
		}
		i := r.IntN(len(records))
		record := &records[i]
		switch r.IntN(12) {
		case 0:
			records = slices.Delete(records, i, i+1)
		case 1:
			records = slices.Insert(records, r.IntN(len(records)+1), *record)
		case 2:
			j := r.IntN(len(records))
			records[i], records[j] = records[j], records[i]
		case 3:
			record.length = pick(r, []uint32{0, 1, 2, 3, 0x7fffffff, 0x80000000, 0xffffffff, record.length + 1, record.length - 1, r.Uint32()})
		case 4:
			record.tag = pick(r, tags)
		case 5:
			*record = newRecord(r)
		case 6, 7:
			records = slices.Insert(records, r.IntN(len(records)+1), newRecord(r))
		case 8:
			rest = append(make([]byte, pick(r, []int{0, 1, 2, 3, 4, 5, 7, 8, 88, 92, 600})), randomBytes(r, r.IntN(3)*r.IntN(12))...)
		default:
			record.payload = slices.Clone(record.payload)
			for range 1 + r.IntN(4) {
				if len(record.payload) > 0 {
					record.payload[r.IntN(len(record.payload))] = edgeByte(r)
				}
			}
		}
	}
	return join(records, rest)
}

// buildNP3 writes a plausible file and then breaks some of it.
func buildNP3(r *rand.Rand) []byte {
	records := []tagged{}
	add := func(tag uint32, payload []byte) {
		records = append(records, tagged{tag, uint32(len(payload)), payload})
	}
	value := func() byte {
		if r.IntN(3) == 0 {
			return edgeByte(r)
		}
		return byte(28 + r.IntN(201))
	}
	add(0x100, []byte("0310"))
	name := append([]byte(oddText(r)), make([]byte, 20)...)[:20]
	add(0x200, name)
	curve := r.IntN(3) == 0
	for tag := uint32(0x300); tag <= 0x1e00; tag += 0x100 {
		payload := []byte{0xff, 4}
		switch tag {
		case 0x300:
			payload = []byte{0, 0x20}
		case 0x600:
			payload[0] = byte(116 + r.IntN(49))
		case 0x700, 0x1600:
			payload[0] = byte(108 + r.IntN(41))
		case 0x1900, 0x1a00, 0x1b00, 0x1c00, 0x1d00, 0x1e00:
			payload = []byte{value(), 1}
			if curve && tag != 0x1e00 {
				payload[0] = 1
			}
		}
		add(tag, payload)
	}
	blender := make([]byte, 28)
	for i := range 24 {
		blender[i] = value()
	}
	copy(blender[24:], "\x01\x01\x01\x00")
	add(0x1f00, blender)
	grade := make([]byte, 0, 20)
	for range 3 {
		grade = binary.BigEndian.AppendUint16(grade, uint16(0x8000+r.IntN(365)))
		grade = append(grade, byte(128+r.IntN(101)), value())
	}
	grade = append(grade, 1, 1, 1, 0, byte(128+r.IntN(101)), 1, value(), 1)
	add(0x2000, grade)
	if r.IntN(2) == 0 {
		text := append([]byte(oddText(r)), 0)
		if len(text)%2 != 0 {
			text = append(text, 0)
		}
		add(0x10100, text)
	}
	if curve {
		add(2, gamma(r))
	}
	data := join(records, make([]byte, pick(r, []int{4, 4, 4, 0, 92})))
	if r.IntN(3) == 0 {
		data = mutateRecords(r, data)
	}
	return data
}

func mutateNP3(r *rand.Rand, seeds [][]byte) []byte {
	data := slices.Clone(pick(r, seeds))
	switch r.IntN(14) {
	case 0, 1:
		return buildNP3(r)
	case 2, 3, 4, 5:
		return mutateRecords(r, data)
	case 6:
		other := pick(r, seeds)
		i, j := r.IntN(len(data)+1), r.IntN(len(other)+1)
		if r.IntN(2) == 0 {
			j = min(i, len(other))
		}
		return append(data[:i], other[j:]...)
	case 7:
		data = data[:r.IntN(len(data)+1)]
	case 8:
		data = append(data, randomBytes(r, r.IntN(1200))...)
	case 9: // an older curve block
		at := pick(r, []int{388, 389, 392, 404, 480, len(data)})
		data = append(data, make([]byte, max(0, at-len(data)))...)
		data = append(data[:at:at], []byte("BI0")...)
		data = append(data, gamma(r)...)
		data = data[:len(data)-r.IntN(2)*r.IntN(578)]
	}
	for range 1 + r.IntN(6) {
		if len(data) == 0 {
			break
		}
		i := r.IntN(len(data))
		switch r.IntN(6) {
		case 0:
			data[i] ^= 1 << r.IntN(8)
		case 1:
			data = slices.Delete(data, i, min(len(data), i+1+r.IntN(12)))
		case 2:
			data = slices.Insert(data, i, randomBytes(r, 1+r.IntN(12))...)
		case 3:
			if len(data) > 3 {
				data[3+r.IntN(min(len(data)-3, 650))] = edgeByte(r)
			}
		default:
			data[i] = edgeByte(r)
		}
	}
	if r.IntN(4) > 0 && len(data) >= 3 {
		copy(data, "NCP")
	}
	return data
}
