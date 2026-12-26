use super::{
    look::{Blended, Graded},
    *,
};

/// What the center of a search made of one patch. A neighbor that changes
/// little reuses the rest.
#[derive(Default)]
pub(crate) struct Step {
    corners: [Graded; 4],
    blended: Blended,
}

/// How a look differs from the center of a search.
pub(crate) struct Variation<'a> {
    look: &'a Look,
    grade: bool,
    any: bool,
    tone: bool,
    places: [bool; HUES], // hues that the Color Blender treats differently
}

impl Look {
    /// The color, and the steps to it.
    pub(crate) fn center(&self, p: &Patch) -> (Step, Rgb) {
        let step = if self.graded {
            let corners = from_fn(|i| self.corner(&p.corners[i]));
            Step {
                blended: self.mix(p, &corners),
                corners,
            }
        } else {
            Step {
                blended: self.blend(p),
                ..Default::default()
            }
        };
        let y = self.finish(&step.blended);
        (step, y)
    }

    pub(crate) fn relative_to(&self, base: &Look) -> Variation<'_> {
        let mut v = Variation {
            look: self,
            grade: self.graded != base.graded || self.grade != base.grade,
            any: false,
            tone: self.light != base.light
                || self.strength != base.strength
                || self.contrast != base.contrast
                || self.tone != base.tone,
            places: [false; HUES],
        };
        for i in 0..HUES {
            if (0..3).any(|k| self.knots[k][i] != base.knots[k][i]) {
                v.any = true;
                for k in [HUES - 2, HUES - 1, 0, 1] {
                    v.places[(i + k) % HUES] = true
                }
            }
        }
        v
    }
}

impl Variation<'_> {
    /// None when the center's color stays as it is.
    pub(crate) fn changed(&self, p: &Patch, s: &Step) -> Option<Rgb> {
        let l = self.look;
        if self.grade {
            return Some(l.at(p));
        }
        if self.any {
            if l.graded {
                if s.corners.iter().any(|c| self.places[c.hue.knot]) {
                    return Some(l.finish(&l.mix(p, &s.corners)));
                }
            } else if p.corners.iter().any(|c| self.places[c.hue.knot]) {
                return Some(l.at(p));
            }
        }
        self.tone.then(|| l.finish(&s.blended))
    }
}
