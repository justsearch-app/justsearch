//! Bounded OpenDocument reader. External resources are never opened.
use crate::{Document, Error, Limits};
use std::io::{Read, Seek};
pub const VERSION: &str = "2";
pub fn read<R: Read + Seek>(input: R, limits: &Limits) -> Result<Document, Error> {
    read_with(input, limits, None)
}
pub fn read_with<R: Read + Seek>(
    input: R,
    limits: &Limits,
    access: Option<crate::embedding::EmbeddedReader<'_>>,
) -> Result<Document, Error> {
    crate::odf::read(input, limits, "odp", access)
}
pub fn read_path(path: &std::path::Path, limits: &Limits) -> Result<Document, Error> {
    let file = std::fs::File::open(path)?;
    if file.metadata()?.len() > limits.max_input_bytes {
        return Err(Error::TooLarge("input file size"));
    }
    read(std::io::BufReader::new(file), limits)
}
