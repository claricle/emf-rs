//! Record-level parser and serializer for Windows metafiles.
//!
//! Three formats are recognized, all read into a typed record model and all
//! written back to the bytes they were read from:
//!
//! * **WMF** — Windows Metafile, with or without the 22-byte placeable header
//!   ([`WmfDocument`]).
//! * **EMF** — Enhanced Metafile ([`EmfDocument`]).
//! * **EMF+** — the Enhanced Metafile Plus records an EMF metafile carries in
//!   its `EMR_COMMENT_EMFPLUS` records ([`EmfPlusStream`]).
//!
//! [`parse`] detects the format and returns a [`Metafile`]. Framing is strict:
//! a truncated record, a size that is not a multiple of four or bytes after the
//! end-of-file record is reported as a [`ParseError`]. Payloads are
//! permissive: a record whose payload does not match the layout its type calls
//! for is kept as a [`Record`] with its bytes intact, so it still round-trips.
//! No input path panics.
//!
//! [`receipts`] measures what that is worth: how many record types the model
//! has a typed layout for, counted from the registries the decoders are built
//! from, and what the committed fixture corpus does under the parser. Nothing it
//! reports is written down by hand.
//!
//! ```
//! let bytes = std::fs::read("tests/fixtures/emf/valid/test-030.emf")?;
//! let metafile = eikogram_emf_core::parse(&bytes)?;
//! assert_eq!(metafile.format(), eikogram_emf_core::Format::Emf);
//! assert_eq!(metafile.to_bytes(), bytes);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
#![forbid(unsafe_code)]

use std::fmt;
use std::io::{self, Write};

#[cfg(test)]
mod tests;

pub mod coverage;
pub mod emf;
pub mod emf_plus;
pub mod error;
pub mod geom;
pub mod receipts;
pub mod record;
pub mod wmf;

mod reader;
mod writer;

pub use emf::{EmfDocument, EmfHeader, EmfPayload, EmfRecord, EmfRecordType, TYPED_RECORD_TYPES};
pub use emf_plus::{
    EmfPlusBody, EmfPlusHeader, EmfPlusPointData, EmfPlusRecord, EmfPlusRecordType, EmfPlusRect,
    EmfPlusRectData, EmfPlusStream, RECORD_TYPES,
};
pub use error::ParseError;
pub use geom::{
    ColorRef, LogBrush, LogBrushEx, LogPaletteEntry, LogPen, LogPenWmf, PointF, PointL, PointR,
    PointS, RectC, RectF, RectL, RectS, SizeL, SizeS, XForm,
};
pub use record::Record;
pub use wmf::{GenericRecord, PlaceableHeader, WmfDocument, WmfHeader, WmfRecord, WmfRecordType};

/// The format a metafile was recognized as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    /// Windows Metafile.
    Wmf,
    /// Enhanced Metafile.
    Emf,
    /// The EMF+ stream of an Enhanced Metafile.
    EmfPlus,
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Wmf => "WMF",
            Self::Emf => "EMF",
            Self::EmfPlus => "EMF+",
        })
    }
}

/// A parsed metafile, in whichever format the input turned out to be.
#[derive(Debug, Clone, PartialEq)]
pub enum Metafile {
    /// A Windows Metafile.
    Wmf(WmfDocument),
    /// An Enhanced Metafile, which may carry an EMF+ stream.
    Emf(EmfDocument),
}

impl Metafile {
    /// The format the input was recognized as.
    ///
    /// An EMF metafile that carries EMF+ records reports [`Format::EmfPlus`],
    /// which is the distinction the Ruby backend draws too.
    pub fn format(&self) -> Format {
        match self {
            Self::Wmf(_) => Format::Wmf,
            Self::Emf(document) => {
                if document.emf_plus().is_some() {
                    Format::EmfPlus
                } else {
                    Format::Emf
                }
            }
        }
    }

    /// The WMF document, when the input was a Windows Metafile.
    pub fn as_wmf(&self) -> Option<&WmfDocument> {
        match self {
            Self::Wmf(document) => Some(document),
            Self::Emf(_) => None,
        }
    }

    /// The EMF document, when the input was an Enhanced Metafile.
    pub fn as_emf(&self) -> Option<&EmfDocument> {
        match self {
            Self::Emf(document) => Some(document),
            Self::Wmf(_) => None,
        }
    }

    /// Bytes that follow the closing EOF record, usually padding.
    pub fn trailing_bytes(&self) -> &[u8] {
        match self {
            Self::Wmf(document) => document.trailing(),
            Self::Emf(document) => document.trailing(),
        }
    }

    /// Number of records after the header, including the closing EOF record.
    pub fn record_count(&self) -> usize {
        match self {
            Self::Wmf(document) => document.record_count(),
            Self::Emf(document) => document.record_count(),
        }
    }

    /// Writes the metafile back to the bytes it was read from.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        match self {
            Self::Wmf(document) => document.write_to(out),
            Self::Emf(document) => document.write_to(out),
        }
    }

    /// Serializes the metafile into a byte vector.
    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            Self::Wmf(document) => document.to_bytes(),
            Self::Emf(document) => document.to_bytes(),
        }
    }
}

/// Detects the format of `input` and parses it.
///
/// Detection follows the signatures the formats define: the placeable key
/// `0x9AC6CDD7` for a placeable WMF, `" EMF"` at offset 0x28 for an EMF, and a
/// `META_HEADER` whose size is nine words for a standard WMF. Anything else is
/// reported as [`ParseError::BadSignature`].
pub fn parse(input: &[u8]) -> Result<Metafile, ParseError> {
    parse_with(input, false)
}

/// Detects the format of `input`, parses it, and requires the whole input to be
/// the metafile.
///
/// This is [`parse`] plus one requirement: no byte may follow the closing EOF
/// record. Real metafiles are sometimes padded past that record — the emf gem's
/// own corpus holds one — so [`parse`] keeps those bytes in
/// [`Metafile::trailing_bytes`] and this function rejects them.
pub fn parse_exact(input: &[u8]) -> Result<Metafile, ParseError> {
    parse_with(input, true)
}

/// Detects the format and dispatches to the document parser.
fn parse_with(input: &[u8], exact: bool) -> Result<Metafile, ParseError> {
    let wmf = |data: &[u8]| {
        if exact {
            WmfDocument::parse_exact(data).map(Metafile::Wmf)
        } else {
            WmfDocument::parse(data).map(Metafile::Wmf)
        }
    };
    let emf = |data: &[u8]| {
        if exact {
            EmfDocument::parse_exact(data).map(Metafile::Emf)
        } else {
            EmfDocument::parse(data).map(Metafile::Emf)
        }
    };

    if input.len() < 4 {
        return Err(ParseError::UnexpectedEof {
            offset: 0,
            needed: 4,
            remaining: input.len(),
        });
    }

    let first = reader::peek_u32(input, 0)?;
    if first == wmf::PLACEABLE_KEY {
        return wmf(input);
    }
    if first == emf::EMR_HEADER {
        // Both an EMF metafile and a memory WMF open with a first word of 1, so
        // the EMF signature at 0x28 decides, and a META_HEADER breaks the tie.
        match reader::peek_u32(input, 0x28) {
            Ok(found) if found == emf::EMF_SIGNATURE => {
                return emf(input);
            }
            Ok(_) if looks_like_wmf(input) => return wmf(input),
            Ok(found) => {
                return Err(ParseError::BadSignature {
                    offset: 0x28,
                    found,
                })
            }
            Err(error) => return Err(error),
        }
    }
    if looks_like_wmf(input) {
        return wmf(input);
    }

    Err(ParseError::BadSignature {
        offset: 0,
        found: first,
    })
}

/// True when `input` opens with a `META_HEADER` whose size is nine words.
fn looks_like_wmf(input: &[u8]) -> bool {
    if input.len() < wmf::HEADER_SIZE {
        return false;
    }
    let metafile_type = reader::peek_u16(input, 0).unwrap_or_default();
    let header_size = reader::peek_u16(input, 2).unwrap_or_default();
    matches!(metafile_type, 1 | 2) && header_size == wmf::HEADER_SIZE_WORDS
}
