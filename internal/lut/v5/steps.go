package v5

// A Step keeps what the center of a search made of one patch. A neighbor
// that changes little reuses the rest.
type Step struct {
	corners [4]graded
	blended blended
}

// Center is At, and remembers its steps.
func (l *Look) Center(p *Patch, s *Step) [3]float64 {
	if l.graded {
		s.blended = blended{p.restLight, 0, p.restCb, p.restCr}
		for i := range p.corners {
			s.corners[i] = l.corner(&p.corners[i])
			s.blended.add(l, p.corners[i].weight, s.corners[i].light, &s.corners[i].hue)
		}
	} else {
		s.blended = l.blend(p)
	}
	return l.finish(s.blended)
}

// Variation is how a look differs from the center of a search.
type Variation struct {
	look             *Look
	grade, any, tone bool
	places           [hues]bool // hues that the Color Blender treats differently
}

func (l *Look) RelativeTo(base *Look) Variation {
	v := Variation{look: l, grade: l.graded != base.graded || l.grade != base.grade}
	v.tone = l.light != base.light || l.strength != base.strength || l.contrast != base.contrast || l.tone != base.tone
	for i := range hues {
		if l.knots[0][i] != base.knots[0][i] || l.knots[1][i] != base.knots[1][i] || l.knots[2][i] != base.knots[2][i] {
			v.any = true
			for _, k := range [4]int{hues - 2, hues - 1, 0, 1} {
				v.places[(i+k)%hues] = true
			}
		}
	}
	return v
}

// Changed returns false when the center's color stays as it is.
func (v *Variation) Changed(p *Patch, s *Step) ([3]float64, bool) {
	l := v.look
	if v.grade {
		return l.At(p), true
	}
	if v.any {
		for i := range p.corners {
			h := &p.corners[i].hue
			if l.graded {
				h = &s.corners[i].hue
			}
			if !v.places[h.knot] {
				continue
			}
			if !l.graded {
				return l.At(p), true
			}
			b := blended{p.restLight, 0, p.restCb, p.restCr}
			for j := range p.corners {
				b.add(l, p.corners[j].weight, s.corners[j].light, &s.corners[j].hue)
			}
			return l.finish(b), true
		}
	}
	if !v.tone {
		return [3]float64{}, false
	}
	return l.finish(s.blended), true
}
