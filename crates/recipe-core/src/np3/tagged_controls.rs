//! Control records of an NCP0310 file, wherever they sit. Mirrors Go's
//! np3/tagged_controls.go.
use super::native_tagged::{DESCRIPTION, GAMMA, NAME, PREFIX};
use super::offsets::*;
use crate::models::UniversalRecipe;
use std::{collections::BTreeMap, ops::Range};

/// Tag, standard position and value size.
const FIELDS: [(u32, usize, usize); 11] = [
    (0x600, SHARPENING, 2),
    (0x700, CLARITY, 2),
    (0x1600, MID_RANGE_SHARPENING, 2),
    (0x1900, CONTRAST, 2),
    (0x1a00, HIGHLIGHTS, 2),
    (0x1b00, SHADOWS, 2),
    (0x1c00, WHITE_LEVEL, 2),
    (0x1d00, BLACK_LEVEL, 2),
    (0x1e00, SATURATION, 2),
    (0x1f00, RED_HUE, 28),
    (0x2000, SHADOWS_HUE, 20),
];

/// Copy control records to their standard positions. A missing one reads as neutral.
pub(super) fn project<'a>(find: impl Fn(u32) -> Option<&'a [u8]>) -> Result<Vec<u8>, String> {
    let mut projection = vec![128; DESCRIPTION_LENGTH - 4];
    for hue in ZONES {
        projection[hue + 1] = 0;
    }
    for (tag, start, len) in FIELDS {
        if let Some(value) = find(tag) {
            if value.len() != len {
                return Err(format!(
                    "parse NP3: native tag 0x{tag:x} has an unsupported value extent"
                ));
            }
            projection[start..start + len].copy_from_slice(value);
        }
    }
    Ok(projection)
}

pub(super) struct TaggedControls {
    records: BTreeMap<u32, Range<usize>>,
    /// The records run up to a zero tag or the end of the file, so a control
    /// that was not found is really absent.
    pub(super) complete: bool,
    /// Only zeros follow the records, so there is no curve either.
    padded: bool,
    /// Where the readable records stop.
    end: usize,
    /// Every control sits at its standard position, so the bytes around the
    /// records can be read by position too.
    fixed: bool,
    /// The records do not say where the values are.
    old_order: bool,
}

/// The records, each with two value bytes, that follow the name in files from
/// Recipe's first tagged writers. Those writers put the records in this order
/// but the values at the standard positions. For example, sharpening is at 82,
/// inside record 0x800. No other file has this order.
const OLD_ORDER: [u32; 28] = [
    0x300, 0x400, 0x500, 0x800, 0x900, 0xa00, 0xb00, 0xc00, 0xd00, 0xe00, 0xf00, 0x1000, 0x1100,
    0x1200, 0x1300, 0x1500, 0x1700, 0x1800, 0x600, 0x700, 0x1400, 0x1600, 0x1900, 0x1a00, 0x1b00,
    0x1c00, 0x1d00, 0x1e00,
];
const CONTROLS_END: usize = DESCRIPTION_LENGTH - 4;

impl TaggedControls {
    /// None when the file has no control records.
    pub(super) fn read(data: &[u8]) -> Option<Self> {
        if !data.starts_with(PREFIX) {
            return None;
        }
        let mut tagged = Self {
            records: BTreeMap::new(),
            complete: false,
            padded: false,
            end: 4,
            fixed: true,
            old_order: false,
        };
        let mut cursor = 4;
        loop {
            let rest = &data[cursor..];
            if rest.iter().all(|&b| b == 0) {
                (tagged.complete, tagged.padded) = (true, true);
                break;
            }
            let Some((header, payload)) = rest.split_first_chunk::<8>() else {
                break;
            };
            let [a, b, c, d, len @ ..] = *header;
            let (tag, len) = (
                u32::from_be_bytes([a, b, c, d]),
                u32::from_be_bytes(len) as usize,
            );
            if tag == 0 {
                tagged.complete = true;
                break;
            }
            if tagged.records.contains_key(&tag) || len > payload.len() {
                break;
            }
            let start = cursor + 8;
            cursor = start + len;
            tagged.records.insert(tag, start..cursor);
            tagged.end = cursor;
        }
        let mut starts = FIELDS
            .iter()
            .filter_map(|(tag, start, _)| Some((tagged.records.get(tag)?.start, *start)))
            .peekable();
        starts.peek()?;
        tagged.old_order = data.len() >= CONTROLS_END
            && !tagged.records.contains_key(&0x2000)
            && OLD_ORDER.iter().enumerate().all(|(i, tag)| {
                let start = 52 + 10 * i;
                tagged.records.get(tag) == Some(&(start..start + 2))
            });
        tagged.fixed = starts.all(|(start, standard)| start == standard) || tagged.old_order;
        Some(tagged)
    }

    fn find<'a>(&self, data: &'a [u8], tag: u32) -> Option<&'a [u8]> {
        self.records.get(&tag).map(|range| &data[range.clone()])
    }

    /// The controls at their standard positions.
    fn project(&self, data: &[u8]) -> Result<Vec<u8>, String> {
        if self.old_order {
            return Ok(data[..CONTROLS_END].to_vec());
        }
        let mut projection = project(|tag| self.find(data, tag))?;
        if self.fixed && !self.complete {
            // Controls the damaged part hides are still read at their position.
            let len = data.len().min(CONTROLS_END);
            projection[..len].copy_from_slice(&data[..len]);
        }
        Ok(projection)
    }

    pub(super) fn parameters(&self, data: &[u8]) -> Result<UniversalRecipe, String> {
        let mut r = super::parse::extract(&self.project(data)?, false);
        r.name = match self.find(data, NAME) {
            Some(slot) => super::parse::name(slot),
            None if self.complete => String::new(),
            None => super::parse::fixed_name(data),
        };
        r.description = match self.find(data, DESCRIPTION) {
            Some(text) if text.len() <= 770 => super::parse::description(text),
            Some(_) => String::new(),
            None => self
                .fixed_comment(data)
                .map(super::parse::description)
                .unwrap_or_default(),
        };
        if !super::parse::compact(data) && (!self.padded || self.records.contains_key(&GAMMA)) {
            super::parse::extract_tone_curve(data, &mut r);
        }
        Ok(r)
    }

    /// The comment that older Recipe files keep at a fixed position, behind an
    /// empty record tag.
    fn fixed_comment<'a>(&self, data: &'a [u8]) -> Option<&'a [u8]> {
        let (tag, comment) = data.get(CONTROLS_END..)?.split_first_chunk::<4>()?;
        let free = self.end <= CONTROLS_END || self.old_order;
        (self.fixed && free && *tag == [0; 4]).then_some(())?;
        super::parse::sized_comment(comment)
    }

    /// The file is laid out as Recipe writes it: the controls end at the
    /// standard position and only a comment and zeros follow. An unknown record
    /// can hold the same bytes there, so its records decide.
    fn standard_comment(&self, data: &[u8]) -> bool {
        let end = (self.records.get(&DESCRIPTION)).map_or(self.end, |record| record.start - 8);
        end == CONTROLS_END && super::parse::compact(data)
    }

    /// Write a name that fits the 20-byte slot of a name record.
    fn store_name(&self, data: &mut [u8], name: &str) -> Option<()> {
        let slot = data.get_mut(self.records.get(&NAME)?.clone())?;
        let fits =
            slot.len() == 20 && name.len() <= 19 && name.bytes().all(|b| (32..=126).contains(&b));
        fits.then(|| {
            slot.fill(0);
            slot[..name.len()].copy_from_slice(name.as_bytes());
        })
    }

    /// Write edited standard positions back to the records they came from.
    /// A changed control without a record cannot be saved.
    fn store(&self, data: &mut [u8], before: &[u8], after: &[u8]) -> Result<(), String> {
        if self.old_order {
            data[..CONTROLS_END].copy_from_slice(after);
            return Ok(());
        }
        for (tag, start, len) in FIELDS {
            let field = start..start + len;
            if before[field.clone()] == after[field.clone()] {
                continue;
            }
            let Some(record) = self.records.get(&tag) else {
                return Err(refused(&format!("missing tag 0x{tag:x}")));
            };
            data[record.clone()].copy_from_slice(&after[field]);
        }
        Ok(())
    }
}

/// What an NP3 without a stored curve has no place for.
fn without_controls(r: &UniversalRecipe) -> UniversalRecipe {
    let mut r = UniversalRecipe {
        name: String::new(),
        description: String::new(),
        color_grading: None,
        format_specific_binary: Default::default(),
        sharpness: 0,
        clarity: 0,
        mid_range_sharpening: 0.,
        contrast: 0,
        highlights: 0,
        shadows: 0,
        whites: 0,
        blacks: 0,
        saturation: 0,
        skip_curve_simplification: false,
        ..r.clone()
    };
    for color in r.colors_mut() {
        *color = Default::default();
    }
    r
}

pub(super) fn refused(reason: &str) -> String {
    format!("generate NP3: unsupported native NP3 edit: {reason}")
}

/// Save `r` into a copy of the file it was read from. Only bytes whose setting
/// changed are written, so a save without edits returns the same file. An edit
/// that has no known place in the file is refused.
pub(super) fn edit(source: &[u8], r: &UniversalRecipe) -> Result<Vec<u8>, String> {
    let baseline = super::parse(source)?;
    if without_controls(r) != without_controls(&baseline) {
        return Err(refused(
            "the tone curve or a setting that NP3 does not have",
        ));
    }
    let tagged = TaggedControls::read(source);
    let before = match &tagged {
        Some(tagged) => tagged.project(source)?,
        None => source.to_vec(),
    };
    let (mut was, mut now, mut after) = (before.clone(), before.clone(), before.clone());
    super::generate::write_controls(&mut was, &baseline);
    super::generate::write_controls(&mut now, r);
    for (i, byte) in after.iter_mut().enumerate() {
        if was[i] != now[i] {
            *byte = now[i];
        }
    }
    for hue in ZONES {
        // An edited wheel gets the standard hue bytes, which v5 requires.
        if was.get(hue..hue + 4) != now.get(hue..hue + 4) {
            after[hue..hue + 2].copy_from_slice(&now[hue..hue + 2]);
        }
    }
    let mut data = source.to_vec();
    if before != after {
        let tagged = tagged
            .as_ref()
            .ok_or_else(|| refused("no control records"))?;
        tagged.store(&mut data, &before, &after)?;
    }
    if r.name != baseline.name {
        (tagged.as_ref())
            .and_then(|t| t.store_name(&mut data, &r.name))
            .ok_or_else(|| refused("no place for the name"))?;
    }
    if r.description == baseline.description {
        return Ok(data);
    }
    edit_description(data, tagged.as_ref(), &r.description)
}

fn edit_description(
    mut data: Vec<u8>,
    tagged: Option<&TaggedControls>,
    text: &str,
) -> Result<Vec<u8>, String> {
    if tagged.is_some_and(|t| t.standard_comment(&data)) {
        data.truncate(CONTROLS_END);
        return super::generate::append_records(data, text, &[]);
    }
    let refuse = || refused("no place for the description");
    let tagged = tagged.filter(|t| !t.old_order).ok_or_else(refuse)?;
    let payload = super::generate::comment_payload(text)?;
    let zero = |bytes: &[u8]| bytes.iter().all(|&b| b == 0);
    let (head, tail) = if let Some(record) = tagged.records.get(&DESCRIPTION) {
        (&data[..record.start - 8], &data[record.end..])
    } else if let Some(comment) = tagged.fixed_comment(&data)
        && zero(&data[tagged.end..DESCRIPTION_LENGTH])
        && zero(&data[DESCRIPTION_TEXT + comment.len()..])
    {
        (&data[..tagged.end], &[][..])
    } else if tagged.padded {
        data.split_at(tagged.end)
    } else {
        return Err(refuse());
    };
    let mut out = head.to_vec();
    super::generate::append_record(&mut out, DESCRIPTION, &payload);
    out.extend(tail);
    if tail.len() < 4 && zero(tail) {
        out.resize(out.len() + 4 - tail.len(), 0);
    }
    let mut want = super::parse(&data)?;
    let mut got = super::parse(&out).map_err(|e| format!("{}: {e}", refuse()))?;
    want.description = super::parse::description(&payload);
    want.format_specific_binary.clear();
    got.format_specific_binary.clear();
    if want != got {
        return Err(refuse());
    }
    Ok(out)
}
