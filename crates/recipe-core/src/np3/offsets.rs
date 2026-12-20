//! Byte positions shared by the reader and writer, from Go's np3/offsets.go.
pub(super) const SHARPENING: usize = 0x52;
pub(super) const CLARITY: usize = 0x5c;
pub(super) const GRAIN_AMOUNT: usize = 0x66;
pub(super) const GRAIN_SIZE: usize = 0xde;
pub(super) const MID_RANGE_SHARPENING: usize = 0xf2;
pub(super) const CONTRAST: usize = 0x110;
pub(super) const HIGHLIGHTS: usize = 0x11a;
pub(super) const SHADOWS: usize = 0x124;
pub(super) const WHITE_LEVEL: usize = 0x12e;
pub(super) const BLACK_LEVEL: usize = 0x138;
pub(super) const SATURATION: usize = 0x142;
pub(super) const RED_HUE: usize = 0x14c;
pub(super) const SHADOWS_HUE: usize = 0x170;
pub(super) const MIDTONE_HUE: usize = 0x174;
pub(super) const HIGHLIGHTS_HUE: usize = 0x178;
pub(super) const BLENDING: usize = 0x180;
pub(super) const BALANCE: usize = 0x182;
pub(super) const DESCRIPTION_LENGTH: usize = 0x188;
pub(super) const DESCRIPTION_TEXT: usize = 0x18c;
pub(super) const POINT_COUNT: usize = 0x194;
pub(super) const POINTS: usize = 0x195;
pub(super) const TONE_CURVE_RAW: usize = 0x1cc;
pub(super) const LEVELS: [usize; 6] = [
    CONTRAST,
    HIGHLIGHTS,
    SHADOWS,
    WHITE_LEVEL,
    BLACK_LEVEL,
    SATURATION,
];
pub(super) const ZONES: [usize; 3] = [SHADOWS_HUE, MIDTONE_HUE, HIGHLIGHTS_HUE];
