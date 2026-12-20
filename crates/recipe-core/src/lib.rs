//! Local preset conversion. Go remains the reference implementation.
#![forbid(unsafe_code)]
pub mod models;
pub mod np3;
pub mod xmp;
pub use models::UniversalRecipe;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Np3,
    Xmp,
}

/// Apply the default Go conversion path. Equal formats perform a round-trip.
pub fn convert(input: &[u8], from: Format, to: Format) -> Result<Vec<u8>, String> {
    let recipe = match from {
        Format::Np3 => np3::parse(input)?,
        Format::Xmp => xmp::parse(input)?,
    };
    match to {
        Format::Np3 => np3::generate(&recipe),
        Format::Xmp => xmp::generate(&recipe),
    }
}
