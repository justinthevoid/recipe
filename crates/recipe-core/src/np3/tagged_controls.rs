//! Control records of an NCP0310 file, wherever they sit. Mirrors Go's
//! np3/tagged_controls.go.
use super::native_tagged::{DESCRIPTION, GAMMA, NAME, PREFIX};
use super::offsets::*;
use crate::models::UniversalRecipe;
use std::{collections::BTreeMap, ops::Range};

/// Tag, standard position and value size.
const FIELDS: [(u32, usize, usize); 13] = [
    (0x600, SHARPENING, 2),
    (0x700, CLARITY, 2),
    (0x800, GRAIN_AMOUNT, 2),
    (0x1400, GRAIN_SIZE, 2),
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
}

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
        }
        FIELDS
            .iter()
            .any(|(tag, ..)| tagged.records.contains_key(tag))
            .then_some(tagged)
    }

    fn find<'a>(&self, data: &'a [u8], tag: u32) -> Option<&'a [u8]> {
        self.records.get(&tag).map(|range| &data[range.clone()])
    }

    pub(super) fn project(&self, data: &[u8]) -> Result<Vec<u8>, String> {
        project(|tag| self.find(data, tag))
    }

    pub(super) fn parameters(&self, data: &[u8]) -> Result<UniversalRecipe, String> {
        let mut r = super::parse::extract(&self.project(data)?, false);
        let slot = self.find(data, NAME);
        r.name = super::parse::name(data, slot);
        r.description = self
            .find(data, DESCRIPTION)
            .filter(|text| text.len() <= 770)
            .map(super::parse::text)
            .unwrap_or_default();
        if !super::parse::compact(data) && (!self.padded || self.records.contains_key(&GAMMA)) {
            super::parse::extract_tone_curve(data, &mut r);
        }
        Ok(r)
    }

    /// Write edited standard positions back to the records they came from.
    /// A changed control without a record cannot be saved.
    pub(super) fn store(&self, data: &mut [u8], before: &[u8], after: &[u8]) -> Result<(), String> {
        for (tag, start, len) in FIELDS {
            let field = start..start + len;
            if let Some(record) = self.records.get(&tag) {
                data[record.clone()].copy_from_slice(&after[field]);
            } else if before[field.clone()] != after[field] {
                return Err(format!(
                    "generate NP3: unsupported native NP3 edit: missing tag 0x{tag:x}"
                ));
            }
        }
        Ok(())
    }
}
