use crate::error::ParseError;
use byteorder::{ByteOrder, LittleEndian};

/// Bounds-checked little-endian reader over a byte slice.
///
/// Every read goes through [`Reader::take`], which returns a slice of exactly
/// the requested length or an error. Because that invariant is the only way a
/// payload reaches `byteorder`, no read can panic on short input and no
/// arithmetic on offsets can overflow.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    /// Creates a reader positioned at the start of `data`.
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    /// Creates a reader positioned at `offset` of `data`.
    ///
    /// Returns an error when `offset` is past the end of `data`.
    pub(crate) fn at(data: &'a [u8], offset: usize) -> Result<Self, ParseError> {
        if offset > data.len() {
            return Err(ParseError::UnexpectedEof {
                offset: data.len(),
                needed: offset - data.len(),
                remaining: 0,
            });
        }
        Ok(Self {
            data,
            position: offset,
        })
    }

    /// Number of bytes left before the end of the slice.
    pub(crate) fn remaining(&self) -> usize {
        self.data.len() - self.position
    }

    /// Borrows the next `count` bytes and advances past them.
    pub(crate) fn take(&mut self, count: usize) -> Result<&'a [u8], ParseError> {
        let end = self
            .position
            .checked_add(count)
            .ok_or(ParseError::UnexpectedEof {
                offset: self.position,
                needed: count,
                remaining: self.remaining(),
            })?;
        match self.data.get(self.position..end) {
            Some(bytes) => {
                self.position = end;
                Ok(bytes)
            }
            None => Err(ParseError::UnexpectedEof {
                offset: self.position,
                needed: count,
                remaining: self.remaining(),
            }),
        }
    }

    /// Reads an unsigned 8-bit field.
    pub(crate) fn read_u8(&mut self) -> Result<u8, ParseError> {
        Ok(self.take(1)?[0])
    }

    /// Reads a signed 8-bit field.
    pub(crate) fn read_i8(&mut self) -> Result<i8, ParseError> {
        Ok(self.take(1)?[0] as i8)
    }

    /// Reads an unsigned 16-bit little-endian field.
    pub(crate) fn read_u16(&mut self) -> Result<u16, ParseError> {
        Ok(LittleEndian::read_u16(self.take(2)?))
    }

    /// Reads a signed 16-bit little-endian field.
    pub(crate) fn read_i16(&mut self) -> Result<i16, ParseError> {
        Ok(LittleEndian::read_i16(self.take(2)?))
    }

    /// Reads an unsigned 32-bit little-endian field.
    pub(crate) fn read_u32(&mut self) -> Result<u32, ParseError> {
        Ok(LittleEndian::read_u32(self.take(4)?))
    }

    /// Reads a signed 32-bit little-endian field.
    pub(crate) fn read_i32(&mut self) -> Result<i32, ParseError> {
        Ok(LittleEndian::read_i32(self.take(4)?))
    }

    /// Reads a 32-bit IEEE 754 little-endian field.
    pub(crate) fn read_f32(&mut self) -> Result<f32, ParseError> {
        Ok(LittleEndian::read_f32(self.take(4)?))
    }
}

/// Reads a 32-bit little-endian value at `offset` without consuming input.
pub(crate) fn peek_u32(data: &[u8], offset: usize) -> Result<u32, ParseError> {
    let end = offset.checked_add(4).ok_or(ParseError::UnexpectedEof {
        offset,
        needed: 4,
        remaining: data.len().saturating_sub(offset),
    })?;
    match data.get(offset..end) {
        Some(bytes) => Ok(LittleEndian::read_u32(bytes)),
        None => Err(ParseError::UnexpectedEof {
            offset,
            needed: 4,
            remaining: data.len().saturating_sub(offset),
        }),
    }
}

/// Reads a 16-bit little-endian value at `offset` without consuming input.
pub(crate) fn peek_u16(data: &[u8], offset: usize) -> Result<u16, ParseError> {
    let end = offset.checked_add(2).ok_or(ParseError::UnexpectedEof {
        offset,
        needed: 2,
        remaining: data.len().saturating_sub(offset),
    })?;
    match data.get(offset..end) {
        Some(bytes) => Ok(LittleEndian::read_u16(bytes)),
        None => Err(ParseError::UnexpectedEof {
            offset,
            needed: 2,
            remaining: data.len().saturating_sub(offset),
        }),
    }
}
