use std::io::{self, Write};

use byteorder::{ByteOrder, LittleEndian};

/// Little-endian field writers for any `std::io::Write` sink.
///
/// The blanket implementation keeps serialization call sites terse while
/// writing through `write_all`, so a short write is reported instead of
/// silently truncating the output.
pub(crate) trait WriteExt: Write {
    /// Writes an unsigned 8-bit field.
    fn put_u8(&mut self, value: u8) -> io::Result<()> {
        self.write_all(&[value])
    }

    /// Writes an unsigned 16-bit field.
    fn put_u16(&mut self, value: u16) -> io::Result<()> {
        let mut bytes = [0u8; 2];
        LittleEndian::write_u16(&mut bytes, value);
        self.write_all(&bytes)
    }

    /// Writes a signed 16-bit field.
    fn put_i16(&mut self, value: i16) -> io::Result<()> {
        let mut bytes = [0u8; 2];
        LittleEndian::write_i16(&mut bytes, value);
        self.write_all(&bytes)
    }

    /// Writes an unsigned 32-bit field.
    fn put_u32(&mut self, value: u32) -> io::Result<()> {
        let mut bytes = [0u8; 4];
        LittleEndian::write_u32(&mut bytes, value);
        self.write_all(&bytes)
    }

    /// Writes a signed 32-bit field.
    fn put_i32(&mut self, value: i32) -> io::Result<()> {
        let mut bytes = [0u8; 4];
        LittleEndian::write_i32(&mut bytes, value);
        self.write_all(&bytes)
    }

    /// Writes a 32-bit IEEE 754 field.
    fn put_f32(&mut self, value: f32) -> io::Result<()> {
        let mut bytes = [0u8; 4];
        LittleEndian::write_f32(&mut bytes, value);
        self.write_all(&bytes)
    }

    /// Writes a byte string verbatim.
    fn put_bytes(&mut self, value: &[u8]) -> io::Result<()> {
        self.write_all(value)
    }
}

impl<W: Write> WriteExt for W {}
