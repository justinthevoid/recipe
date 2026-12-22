//! Local preset conversion. Go remains the reference implementation.
#![forbid(unsafe_code)]
mod converter;
pub mod models;
pub mod np3;
pub mod reverse;
pub mod xmp;
pub use converter::{
    ConvertOptions, convert_with_options, convert_with_options_report, generate_v5,
    generate_v5_from_canonical_xmp,
};
pub mod inspect;
pub mod wire;
pub use models::UniversalRecipe;
pub mod utils;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Np3,
    Xmp,
}
pub fn convert(input: &[u8], from: Format, to: Format) -> Result<Vec<u8>, String> {
    convert_with_options(input, from, to, Default::default())
}
pub mod lut;

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Self::Np3 => "np3",
            Self::Xmp => "xmp",
        }
    }
    pub fn detect(data: &[u8]) -> Result<Self, String> {
        if data.len() >= 300 && data.starts_with(b"NCP") {
            Ok(Self::Np3)
        } else if data.windows(9).any(|s| s == b"x:xmpmeta") {
            Ok(Self::Xmp)
        } else {
            Err(format!(
                "unknown format: unable to detect from file content (size: {} bytes)",
                data.len()
            ))
        }
    }
    pub fn parse(self, data: &[u8]) -> Result<UniversalRecipe, String> {
        match self {
            Self::Np3 => np3::parse(data),
            Self::Xmp => xmp::parse(data),
        }
    }
}
impl std::str::FromStr for Format {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "np3" => Ok(Self::Np3),
            "xmp" => Ok(Self::Xmp),
            _ => Err(format!(
                r#"unsupported format: {s:?} (must be "np3" or "xmp")"#
            )),
        }
    }
}
