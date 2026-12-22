use std::io::{self, Write};

use crate::writer::WriteExt;

/// An EMF record the model keeps in its raw form.
///
/// It holds the type code, the declared size and the payload bytes exactly as
/// they were read, so a record type the model has no typed layout for still
/// round-trips. [`Record::write_to`] writes the EMF record framing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    record_type: u32,
    size: u32,
    payload: Vec<u8>,
}

impl Record {
    /// Builds a record from its type code, declared size and payload bytes.
    ///
    /// `size` counts the whole record, including the eight bytes of type and
    /// size fields.
    pub fn new(record_type: u32, size: u32, payload: impl Into<Vec<u8>>) -> Self {
        Self {
            record_type,
            size,
            payload: payload.into(),
        }
    }

    /// The record type code, as declared on the wire.
    pub fn record_type(&self) -> u32 {
        self.record_type
    }

    /// The declared record size in bytes, including the record header.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// The payload bytes that follow the type and size fields.
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    /// Writes the record, including its type and size fields.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.record_type)?;
        out.put_u32(self.size)?;
        out.put_bytes(&self.payload)
    }
}
