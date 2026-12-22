package v5

func (r *Reference) Point(x [3]float64) [3]float64 { return r.p.point(x, r.s) }

// A ReferencePatch caches the two stages preceding tone for one patch
// of the central trial. Neighbouring controls often leave both unchanged.
type ReferencePatch struct {
	input gradeInput
	g     vec
	blend response
}

func (r *Reference) Center(x [3]float64, dst *ReferencePatch) [3]float64 {
	b := atBrightness(vec(x).luma())
	dst.input = r.p.gradeInput(x, b)
	dst.g, _ = r.p.applyGrade(x, r.s, b, dst.input)
	dst.blend = r.p.blend(x, dst.g, r.s, b)
	return r.p.finish(x, dst.g, vec{}, r.s, dst.blend)
}

// Variation compares the quantized responses, including the two blurred
// neighbours of each blender knot. A sector interpolates consecutive knots.
type Variation struct {
	ref     *Reference
	grade   uint64
	tone    bool
	sectors uint32
}

func (r *Reference) RelativeTo(base *Reference) Variation {
	s, b := r.s, base.s
	v := Variation{ref: r, tone: r.tone != base.tone || s.contrast != b.contrast || s.master != b.master}
	for i := 0; i < 64; i++ {
		if s.sat != b.sat || s.grade[i] != b.grade[i] || s.grade[i+1] != b.grade[i+1] {
			v.grade |= 1 << i
		}
	}
	for i := range s.bank {
		if s.bank[i] != b.bank[i] || s.blur[i] != b.blur[i] || s.blur2[i] != b.blur2[i] {
			v.sectors |= 1<<i | 1<<((i+31)%32)
		}
	}
	return v
}

// Changed returns false when the caller can reuse both Lab and loss.
func (v Variation) Changed(x [3]float64, patch *ReferencePatch) ([3]float64, bool) {
	r := v.ref
	if v.grade&patch.input.mask != 0 {
		b := atBrightness(vec(x).luma())
		g, _ := r.p.applyGrade(x, r.s, b, patch.input)
		return r.p.finish(x, g, vec{}, r.s, r.p.blend(x, g, r.s, b)), true
	}
	b := &patch.blend
	if v.sectors&(1<<b.sector) != 0 {
		blend := r.p.blend(x, patch.g, r.s, atBrightness(vec(x).luma()))
		return r.p.finish(x, patch.g, vec{}, r.s, blend), true
	}
	if !v.tone {
		return [3]float64{}, false
	}
	return r.p.finish(x, patch.g, vec{}, r.s, *b), true
}
