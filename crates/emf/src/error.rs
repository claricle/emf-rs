use crate::Format;

/// Reason a metafile could not be parsed.
///
/// Every variant identifies one framing or header defect. Payload
/// decoding never fails: a record whose payload does not match its typed
/// layout is kept as a generic record instead, so the byte stream always
/// round-trips.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParseError {
    /// The input ended before a field or record was complete.
    #[error("unexpected end of input at offset {offset}: needed {needed} byte(s), {remaining} available")]
    UnexpectedEof {
        /// Offset at which the read was attempted.
        offset: usize,
        /// Number of bytes the read required.
        needed: usize,
        /// Number of bytes that were actually left.
        remaining: usize,
    },

    /// A format signature did not hold the value the format requires.
    #[error("unrecognized metafile signature 0x{found:08X} at offset {offset}")]
    BadSignature {
        /// Offset of the signature field.
        offset: usize,
        /// Value found at that offset.
        found: u32,
    },

    /// A record declared a size that cannot hold its own header.
    #[error(
        "record type {record_type} at offset {offset} declares an invalid size of {size} byte(s)"
    )]
    InvalidRecordSize {
        /// Offset of the record.
        offset: usize,
        /// Record type or function code.
        record_type: u32,
        /// Declared size.
        size: u32,
    },

    /// An EMF or EMF+ record size is not a multiple of four bytes.
    #[error("record type {record_type} at offset {offset} declares {size} byte(s), which is not a multiple of 4")]
    MisalignedSize {
        /// Offset of the record.
        offset: usize,
        /// Record type.
        record_type: u32,
        /// Declared size.
        size: u32,
    },

    /// Bytes follow the end-of-file record.
    #[error("{count} trailing byte(s) after the end-of-file record at offset {offset}")]
    TrailingBytes {
        /// Offset just past the end-of-file record.
        offset: usize,
        /// Number of bytes found there.
        count: usize,
    },

    /// The record walk reached the end of the input without an EOF record.
    #[error("no end-of-file record before the input ended at offset {offset}")]
    MissingEof {
        /// Offset where the input ended.
        offset: usize,
    },

    /// A header field holds a value the format forbids.
    #[error("invalid {format} header: {reason}")]
    InvalidHeader {
        /// Format whose header was being read.
        format: Format,
        /// The violated requirement.
        reason: &'static str,
    },

    /// An embedded EMF+ record is framed incorrectly.
    #[error("invalid EMF+ record at offset {offset}: {reason}")]
    InvalidEmfPlus {
        /// Offset of the EMF+ record inside the EMF+ stream.
        offset: usize,
        /// The violated requirement.
        reason: &'static str,
    },

    /// The input is larger than the parser is willing to walk.
    #[error("input of {size} byte(s) exceeds the {limit} byte limit")]
    InputTooLarge {
        /// Size of the input.
        size: usize,
        /// Configured limit.
        limit: usize,
    },

    /// The metafile declares more records than the parser is willing to hold.
    #[error("record count {count} exceeds the {limit} record limit")]
    TooManyRecords {
        /// Record count reached.
        count: usize,
        /// Configured limit.
        limit: usize,
    },
}
