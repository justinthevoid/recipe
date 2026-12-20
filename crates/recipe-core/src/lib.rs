//! Local preset conversion. Go remains the reference implementation.
#![forbid(unsafe_code)]
mod converter;
pub mod models;
pub mod np3;
pub mod xmp;
pub use converter::{ConvertOptions, convert_with_options};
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
