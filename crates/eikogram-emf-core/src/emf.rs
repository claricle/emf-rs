//! EMF documents: the `EMR_HEADER` record and the record walk.
//!
//! The walk is strict about framing — every record must declare a size that is
//! at least eight bytes, a multiple of four and inside the input, and the last
//! record must be `EMR_EOF` — and permissive about payloads: a record whose
//! payload does not match its typed layout is kept as a
//! [`Record`](crate::record::Record) rather than failing the parse.

use std::io::{self, Write};

use crate::emf_plus::EmfPlusStream;
use crate::error::ParseError;
use crate::error::ParseError::{BadSignature, InvalidHeader, MisalignedSize, UnexpectedEof};
use crate::geom::{RectL, SizeL};
use crate::reader::{peek_u32, Reader};
use crate::writer::WriteExt;

pub mod records;

pub use records::{CommentRecord, EmfPayload, EmfRecord, EmfRecordType, TYPED_RECORD_TYPES};

/// `EMR_HEADER`: the first record of every EMF metafile.
pub const EMR_HEADER: u32 = 1;
/// `EMR_POLYBEZIER`.
pub const EMR_POLYBEZIER: u32 = 2;
/// `EMR_POLYGON`.
pub const EMR_POLYGON: u32 = 3;
/// `EMR_POLYLINE`.
pub const EMR_POLYLINE: u32 = 4;
/// `EMR_POLYBEZIERTO`.
pub const EMR_POLYBEZIERTO: u32 = 5;
/// `EMR_POLYLINETO`.
pub const EMR_POLYLINETO: u32 = 6;
/// `EMR_POLYPOLYLINE`.
pub const EMR_POLYPOLYLINE: u32 = 7;
/// `EMR_POLYPOLYGON`.
pub const EMR_POLYPOLYGON: u32 = 8;
/// `EMR_SETWINDOWEXTEX`.
pub const EMR_SETWINDOWEXTEX: u32 = 9;
/// `EMR_SETWINDOWORGEX`.
pub const EMR_SETWINDOWORGEX: u32 = 10;
/// `EMR_SETVIEWPORTEXTEX`.
pub const EMR_SETVIEWPORTEXTEX: u32 = 11;
/// `EMR_SETVIEWPORTORGEX`.
pub const EMR_SETVIEWPORTORGEX: u32 = 12;
/// `EMR_SETBRUSHORGEX`.
pub const EMR_SETBRUSHORGEX: u32 = 13;
/// `EMR_EOF`: the last record of every EMF metafile.
pub const EMR_EOF: u32 = 14;
/// `EMR_SETPIXELV`.
pub const EMR_SETPIXELV: u32 = 15;
/// `EMR_SETMAPPERFLAGS`.
pub const EMR_SETMAPPERFLAGS: u32 = 16;
/// `EMR_SETMAPMODE`.
pub const EMR_SETMAPMODE: u32 = 17;
/// `EMR_SETBKMODE`.
pub const EMR_SETBKMODE: u32 = 18;
/// `EMR_SETPOLYFILLMODE`.
pub const EMR_SETPOLYFILLMODE: u32 = 19;
/// `EMR_SETROP2`.
pub const EMR_SETROP2: u32 = 20;
/// `EMR_SETSTRETCHBLTMODE`.
pub const EMR_SETSTRETCHBLTMODE: u32 = 21;
/// `EMR_SETTEXTALIGN`.
pub const EMR_SETTEXTALIGN: u32 = 22;
/// `EMR_SETCOLORADJUSTMENT`.
pub const EMR_SETCOLORADJUSTMENT: u32 = 23;
/// `EMR_SETTEXTCOLOR`.
pub const EMR_SETTEXTCOLOR: u32 = 24;
/// `EMR_SETBKCOLOR`.
pub const EMR_SETBKCOLOR: u32 = 25;
/// `EMR_OFFSETCLIPRGN`.
pub const EMR_OFFSETCLIPRGN: u32 = 26;
/// `EMR_MOVETOEX`.
pub const EMR_MOVETOEX: u32 = 27;
/// `EMR_SETMETARGN`.
pub const EMR_SETMETARGN: u32 = 28;
/// `EMR_EXCLUDECLIPRECT`.
pub const EMR_EXCLUDECLIPRECT: u32 = 29;
/// `EMR_INTERSECTCLIPRECT`.
pub const EMR_INTERSECTCLIPRECT: u32 = 30;
/// `EMR_SCALEVIEWPORTEXTEX`.
pub const EMR_SCALEVIEWPORTEXTEX: u32 = 31;
/// `EMR_SCALEWINDOWEXTEX`.
pub const EMR_SCALEWINDOWEXTEX: u32 = 32;
/// `EMR_SAVEDC`.
pub const EMR_SAVEDC: u32 = 33;
/// `EMR_RESTOREDC`.
pub const EMR_RESTOREDC: u32 = 34;
/// `EMR_SETWORLDTRANSFORM`.
pub const EMR_SETWORLDTRANSFORM: u32 = 35;
/// `EMR_MODIFYWORLDTRANSFORM`.
pub const EMR_MODIFYWORLDTRANSFORM: u32 = 36;
/// `EMR_SELECTOBJECT`.
pub const EMR_SELECTOBJECT: u32 = 37;
/// `EMR_CREATEPEN`.
pub const EMR_CREATEPEN: u32 = 38;
/// `EMR_CREATEBRUSHINDIRECT`.
pub const EMR_CREATEBRUSHINDIRECT: u32 = 39;
/// `EMR_DELETEOBJECT`.
pub const EMR_DELETEOBJECT: u32 = 40;
/// `EMR_ANGLEARC`.
pub const EMR_ANGLEARC: u32 = 41;
/// `EMR_ELLIPSE`.
pub const EMR_ELLIPSE: u32 = 42;
/// `EMR_RECTANGLE`.
pub const EMR_RECTANGLE: u32 = 43;
/// `EMR_ROUNDRECT`.
pub const EMR_ROUNDRECT: u32 = 44;
/// `EMR_ARC`.
pub const EMR_ARC: u32 = 45;
/// `EMR_CHORD`.
pub const EMR_CHORD: u32 = 46;
/// `EMR_PIE`.
pub const EMR_PIE: u32 = 47;
/// `EMR_SELECTPALETTE`.
pub const EMR_SELECTPALETTE: u32 = 48;
/// `EMR_CREATEPALETTE`.
pub const EMR_CREATEPALETTE: u32 = 49;
/// `EMR_SETPALETTEENTRIES`.
pub const EMR_SETPALETTEENTRIES: u32 = 50;
/// `EMR_RESIZEPALETTE`.
pub const EMR_RESIZEPALETTE: u32 = 51;
/// `EMR_REALIZEPALETTE`.
pub const EMR_REALIZEPALETTE: u32 = 52;
/// `EMR_EXTFLOODFILL`.
pub const EMR_EXTFLOODFILL: u32 = 53;
/// `EMR_LINETO`.
pub const EMR_LINETO: u32 = 54;
/// `EMR_ARCTO`.
pub const EMR_ARCTO: u32 = 55;
/// `EMR_POLYDRAW`.
pub const EMR_POLYDRAW: u32 = 56;
/// `EMR_SETARCDIRECTION`.
pub const EMR_SETARCDIRECTION: u32 = 57;
/// `EMR_SETMITERLIMIT`.
pub const EMR_SETMITERLIMIT: u32 = 58;
/// `EMR_BEGINPATH`.
pub const EMR_BEGINPATH: u32 = 59;
/// `EMR_ENDPATH`.
pub const EMR_ENDPATH: u32 = 60;
/// `EMR_CLOSEFIGURE`.
pub const EMR_CLOSEFIGURE: u32 = 61;
/// `EMR_FILLPATH`.
pub const EMR_FILLPATH: u32 = 62;
/// `EMR_STROKEANDFILLPATH`.
pub const EMR_STROKEANDFILLPATH: u32 = 63;
/// `EMR_STROKEPATH`.
pub const EMR_STROKEPATH: u32 = 64;
/// `EMR_FLATTENPATH`.
pub const EMR_FLATTENPATH: u32 = 65;
/// `EMR_WIDENPATH`.
pub const EMR_WIDENPATH: u32 = 66;
/// `EMR_SELECTCLIPPATH`.
pub const EMR_SELECTCLIPPATH: u32 = 67;
/// `EMR_ABORTPATH`.
pub const EMR_ABORTPATH: u32 = 68;
/// `EMR_COMMENT`: private data, and the carrier of an EMF+ stream.
pub const EMR_COMMENT: u32 = 70;
/// `EMR_FILLRGN`.
pub const EMR_FILLRGN: u32 = 71;
/// `EMR_FRAMERGN`.
pub const EMR_FRAMERGN: u32 = 72;
/// `EMR_INVERTRGN`.
pub const EMR_INVERTRGN: u32 = 73;
/// `EMR_PAINTRGN`.
pub const EMR_PAINTRGN: u32 = 74;
/// `EMR_EXTSELECTCLIPRGN`.
pub const EMR_EXTSELECTCLIPRGN: u32 = 75;
/// `EMR_BITBLT`.
pub const EMR_BITBLT: u32 = 76;
/// `EMR_STRETCHBLT`.
pub const EMR_STRETCHBLT: u32 = 77;
/// `EMR_MASKBLT`.
pub const EMR_MASKBLT: u32 = 78;
/// `EMR_PLGBLT`.
pub const EMR_PLGBLT: u32 = 79;
/// `EMR_SETDIBITSTODEVICE`.
pub const EMR_SETDIBITSTODEVICE: u32 = 80;
/// `EMR_STRETCHDIBITS`.
pub const EMR_STRETCHDIBITS: u32 = 81;
/// `EMR_EXTCREATEFONTINDIRECTW`.
pub const EMR_EXTCREATEFONTINDIRECTW: u32 = 82;
/// `EMR_EXTTEXTOUTA`.
pub const EMR_EXTTEXTOUTA: u32 = 83;
/// `EMR_EXTTEXTOUTW`.
pub const EMR_EXTTEXTOUTW: u32 = 84;
/// `EMR_POLYBEZIER16`.
pub const EMR_POLYBEZIER16: u32 = 85;
/// `EMR_POLYGON16`.
pub const EMR_POLYGON16: u32 = 86;
/// `EMR_POLYLINE16`.
pub const EMR_POLYLINE16: u32 = 87;
/// `EMR_POLYBEZIERTO16`.
pub const EMR_POLYBEZIERTO16: u32 = 88;
/// `EMR_POLYLINETO16`.
pub const EMR_POLYLINETO16: u32 = 89;
/// `EMR_POLYPOLYLINE16`.
pub const EMR_POLYPOLYLINE16: u32 = 90;
/// `EMR_POLYPOLYGON16`.
pub const EMR_POLYPOLYGON16: u32 = 91;
/// `EMR_POLYDRAW16`.
pub const EMR_POLYDRAW16: u32 = 92;
/// `EMR_CREATEMONOBRUSH`.
pub const EMR_CREATEMONOBRUSH: u32 = 93;
/// `EMR_CREATEDIBPATTERNBRUSHPT`.
pub const EMR_CREATEDIBPATTERNBRUSHPT: u32 = 94;
/// `EMR_EXTCREATEPEN`.
pub const EMR_EXTCREATEPEN: u32 = 95;
/// `EMR_POLYTEXTOUTA`.
pub const EMR_POLYTEXTOUTA: u32 = 96;
/// `EMR_POLYTEXTOUTW`.
pub const EMR_POLYTEXTOUTW: u32 = 97;
/// `EMR_SETICMMODE`.
pub const EMR_SETICMMODE: u32 = 98;
/// `EMR_CREATECOLORSPACE`.
pub const EMR_CREATECOLORSPACE: u32 = 99;
/// `EMR_SETCOLORSPACE`.
pub const EMR_SETCOLORSPACE: u32 = 100;
/// `EMR_DELETECOLORSPACE`.
pub const EMR_DELETECOLORSPACE: u32 = 101;
/// `EMR_GLSRECORD`.
pub const EMR_GLSRECORD: u32 = 102;
/// `EMR_GLSBOUNDEDRECORD`.
pub const EMR_GLSBOUNDEDRECORD: u32 = 103;
/// `EMR_PIXELFORMAT`.
pub const EMR_PIXELFORMAT: u32 = 104;
/// `EMR_DRAWESCAPE`.
pub const EMR_DRAWESCAPE: u32 = 105;
/// `EMR_EXTESCAPE`.
pub const EMR_EXTESCAPE: u32 = 106;
/// `EMR_SMALLTEXTOUT`.
pub const EMR_SMALLTEXTOUT: u32 = 108;
/// `EMR_FORCEUFIMAPPING`.
pub const EMR_FORCEUFIMAPPING: u32 = 109;
/// `EMR_NAMEDESCAPE`.
pub const EMR_NAMEDESCAPE: u32 = 110;
/// `EMR_COLORCORRECTPALETTE`.
pub const EMR_COLORCORRECTPALETTE: u32 = 111;
/// `EMR_SETICMPROFILEA`.
pub const EMR_SETICMPROFILEA: u32 = 112;
/// `EMR_SETICMPROFILEW`.
pub const EMR_SETICMPROFILEW: u32 = 113;
/// `EMR_ALPHABLEND`.
pub const EMR_ALPHABLEND: u32 = 114;
/// `EMR_SETLAYOUT`.
pub const EMR_SETLAYOUT: u32 = 115;
/// `EMR_TRANSPARENTBLT`.
pub const EMR_TRANSPARENTBLT: u32 = 116;
/// `EMR_GRADIENTFILL`.
pub const EMR_GRADIENTFILL: u32 = 118;
/// `EMR_SETLINKEDUFIS`.
pub const EMR_SETLINKEDUFIS: u32 = 119;
/// `EMR_SETTEXTJUSTIFICATION`.
pub const EMR_SETTEXTJUSTIFICATION: u32 = 120;
/// `EMR_COLORMATCHTOTARGETW`.
pub const EMR_COLORMATCHTOTARGETW: u32 = 121;
/// `EMR_CREATECOLORSPACEW`.
pub const EMR_CREATECOLORSPACEW: u32 = 122;

/// `ENHMETA_SIGNATURE`, the bytes `" EMF"` at offset 0x28 of the metafile.
pub const EMF_SIGNATURE: u32 = 0x464D_4520;

/// Comment identifier of an `EMR_COMMENT_EMFPLUS` record, the bytes `"EMF+"`.
pub const EMF_PLUS_IDENTIFIER: u32 = 0x2B46_4D45;

/// Length of the type and size fields that open every EMF record.
pub const RECORD_HEADER_SIZE: usize = 8;

/// Length of the fixed part of an `EmfMetafileHeader` record.
pub const HEADER_FIXED_SIZE: usize = 88;
/// Length of the fixed part of an `EmfMetafileHeaderExtension1` record.
pub const HEADER_EXTENSION1_SIZE: usize = 100;
/// Length of the fixed part of an `EmfMetafileHeaderExtension2` record.
pub const HEADER_EXTENSION2_SIZE: usize = 108;

/// Largest input the parser walks, matching the Ruby backend's budget.
pub const MAX_INPUT_BYTES: usize = 200 * 1024 * 1024;
/// Largest record count the parser holds, matching the Ruby backend's budget.
pub const MAX_RECORDS: usize = 1_000_000;

/// The `HeaderExtension1` object of MS-EMF section 2.2.10.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HeaderExtension1 {
    /// Size of the pixel format descriptor, or zero when none is set.
    pub cb_pixel_format: u32,
    /// Offset of the pixel format descriptor from the record start.
    pub off_pixel_format: u32,
    /// Non-zero when the metafile contains OpenGL records.
    pub b_open_gl: u32,
}

/// The `HeaderExtension2` object of MS-EMF section 2.2.11.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HeaderExtension2 {
    /// Horizontal size of the reference display, in micrometers.
    pub micrometers_x: u32,
    /// Vertical size of the reference display, in micrometers.
    pub micrometers_y: u32,
}

/// The `EMR_HEADER` record: the metafile's device reference and shape.
///
/// Which of the three header lengths a metafile uses is derived, as MS-EMF
/// section 2.3.4.2 prescribes, from the offset of the first variable field
/// rather than from the record size alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmfHeader {
    header_size: usize,
    bounds: RectL,
    frame: RectL,
    signature: u32,
    version: u32,
    bytes: u32,
    records: u32,
    handles: u16,
    reserved: u16,
    n_description: u32,
    off_description: u32,
    n_pal_entries: u32,
    device: SizeL,
    millimeters: SizeL,
    extension_1: HeaderExtension1,
    extension_2: HeaderExtension2,
    variable: Vec<u8>,
}

impl EmfHeader {
    /// Reads the `EMR_HEADER` record at the start of `data`.
    pub(crate) fn parse(data: &[u8]) -> Result<Self, ParseError> {
        let record_type = peek_u32(data, 0)?;
        if record_type != EMR_HEADER {
            return Err(InvalidHeader {
                format: crate::Format::Emf,
                reason: "the first record is not EMR_HEADER",
            });
        }
        let record_size = peek_u32(data, 4)?;
        if record_size < HEADER_FIXED_SIZE as u32 {
            return Err(InvalidHeader {
                format: crate::Format::Emf,
                reason: "the record size is below the 88-byte fixed part",
            });
        }
        if record_size % 4 != 0 {
            return Err(MisalignedSize {
                offset: 0,
                record_type,
                size: record_size,
            });
        }
        let record_size = record_size as usize;
        if record_size > data.len() {
            return Err(UnexpectedEof {
                offset: 0,
                needed: record_size,
                remaining: data.len(),
            });
        }

        let mut reader = Reader::new(&data[..record_size]);
        reader.take(RECORD_HEADER_SIZE)?;
        let bounds = RectL::read(&mut reader)?;
        let frame = RectL::read(&mut reader)?;
        let signature = reader.read_u32()?;
        if signature != EMF_SIGNATURE {
            return Err(BadSignature {
                offset: 0x28,
                found: signature,
            });
        }
        let version = reader.read_u32()?;
        let bytes = reader.read_u32()?;
        let records = reader.read_u32()?;
        let handles = reader.read_u16()?;
        let reserved = reader.read_u16()?;
        let n_description = reader.read_u32()?;
        let off_description = reader.read_u32()?;
        let n_pal_entries = reader.read_u32()?;
        let device = SizeL::read(&mut reader)?;
        let millimeters = SizeL::read(&mut reader)?;

        let off_pixel_format = if record_size >= HEADER_EXTENSION1_SIZE {
            peek_u32(data, HEADER_FIXED_SIZE + 4)?
        } else {
            0
        };
        let header_size = if off_description != 0 {
            off_description as usize
        } else if off_pixel_format != 0 {
            off_pixel_format as usize
        } else {
            record_size
        };
        if !(HEADER_FIXED_SIZE..=record_size).contains(&header_size) {
            return Err(InvalidHeader {
                format: crate::Format::Emf,
                reason: "the variable fields start outside the header record",
            });
        }

        // The fixed part is one of three lengths. A variable field that starts
        // later (for example a description at offset 90) leaves the bytes in
        // between in the variable part, so the header writes back as read.
        let header_size = if header_size >= HEADER_EXTENSION2_SIZE {
            HEADER_EXTENSION2_SIZE
        } else if header_size >= HEADER_EXTENSION1_SIZE {
            HEADER_EXTENSION1_SIZE
        } else {
            HEADER_FIXED_SIZE
        };

        let mut extension_1 = HeaderExtension1::default();
        let mut extension_2 = HeaderExtension2::default();
        if header_size >= HEADER_EXTENSION1_SIZE {
            let mut reader = Reader::at(data, HEADER_FIXED_SIZE)?;
            extension_1.cb_pixel_format = reader.read_u32()?;
            extension_1.off_pixel_format = reader.read_u32()?;
            extension_1.b_open_gl = reader.read_u32()?;
        }
        if header_size >= HEADER_EXTENSION2_SIZE {
            let mut reader = Reader::at(data, HEADER_EXTENSION1_SIZE)?;
            extension_2.micrometers_x = reader.read_u32()?;
            extension_2.micrometers_y = reader.read_u32()?;
        }

        let description_bytes = usize::try_from(n_description)
            .ok()
            .and_then(|count| count.checked_mul(2));
        if n_description != 0 {
            match description_bytes {
                Some(len) if fits_inside(off_description, len, record_size) => {}
                _ => {
                    return Err(InvalidHeader {
                        format: crate::Format::Emf,
                        reason: "the description string lies outside the header record",
                    });
                }
            }
        }
        if extension_1.cb_pixel_format != 0
            && !fits_inside(
                extension_1.off_pixel_format,
                extension_1.cb_pixel_format as usize,
                record_size,
            )
        {
            return Err(InvalidHeader {
                format: crate::Format::Emf,
                reason: "the pixel format descriptor lies outside the header record",
            });
        }

        Ok(Self {
            header_size,
            bounds,
            frame,
            signature,
            version,
            bytes,
            records,
            handles,
            reserved,
            n_description,
            off_description,
            n_pal_entries,
            device,
            millimeters,
            extension_1,
            extension_2,
            variable: data[header_size..record_size].to_vec(),
        })
    }

    /// Length of the fixed part: 88, 100 or 108 bytes.
    pub fn header_size(&self) -> usize {
        self.header_size
    }

    /// Total record size in bytes, as it is written.
    ///
    /// [`EmfHeader::header_size`] already counts the eight bytes of type and
    /// size fields, because MS-EMF measures the fixed part that way.
    pub fn record_size(&self) -> usize {
        self.header_size + self.variable.len()
    }

    /// Smallest rectangle that encloses the image, in logical units.
    pub fn bounds(&self) -> RectL {
        self.bounds
    }

    /// Rectangle that encloses the image, in 0.01 millimeter units.
    pub fn frame(&self) -> RectL {
        self.frame
    }

    /// The format signature, always `0x464D4520` on a parsed header.
    pub fn signature(&self) -> u32 {
        self.signature
    }

    /// EMF version; `0x00010000` is the value in use.
    pub fn version(&self) -> u32 {
        self.version
    }

    /// Size of the whole metafile in bytes, as the header declares it.
    pub fn bytes(&self) -> u32 {
        self.bytes
    }

    /// Number of records in the metafile, as the header declares it.
    pub fn records(&self) -> u32 {
        self.records
    }

    /// Number of entries in the metafile object table.
    pub fn handles(&self) -> u16 {
        self.handles
    }

    /// Reserved field, which the format requires to be zero.
    pub fn reserved(&self) -> u16 {
        self.reserved
    }

    /// Number of palette entries the metafile's `EMR_EOF` record carries.
    pub fn n_pal_entries(&self) -> u32 {
        self.n_pal_entries
    }

    /// Size of the reference device, in pixels.
    pub fn device(&self) -> SizeL {
        self.device
    }

    /// Size of the reference device, in millimeters.
    pub fn millimeters(&self) -> SizeL {
        self.millimeters
    }

    /// The first header extension, present when the fixed part is at least 100
    /// bytes long.
    pub fn extension_1(&self) -> Option<HeaderExtension1> {
        (self.header_size >= HEADER_EXTENSION1_SIZE).then_some(self.extension_1)
    }

    /// The second header extension, present when the fixed part is at least 108
    /// bytes long.
    pub fn extension_2(&self) -> Option<HeaderExtension2> {
        (self.header_size >= HEADER_EXTENSION2_SIZE).then_some(self.extension_2)
    }

    /// The description string, decoded from UTF-16LE.
    ///
    /// Returns `None` when the header names no description. Unpaired surrogates
    /// are replaced with the Unicode replacement character instead of failing.
    pub fn description(&self) -> Option<String> {
        if self.n_description == 0 {
            return None;
        }
        let start = usize::try_from(self.off_description)
            .ok()?
            .checked_sub(self.header_size)?;
        let len = usize::try_from(self.n_description).ok()?.checked_mul(2)?;
        let bytes = self.variable.get(start..start.checked_add(len)?)?;
        let (pairs, remainder) = bytes.as_chunks::<2>();
        debug_assert!(
            remainder.is_empty(),
            "the length is a whole number of units"
        );
        let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
        Some(String::from_utf16_lossy(&units))
    }

    /// The `PixelFormatDescriptor` bytes, when the header carries one.
    pub fn pixel_format(&self) -> Option<&[u8]> {
        if self.extension_1.cb_pixel_format == 0 {
            return None;
        }
        let start = usize::try_from(self.extension_1.off_pixel_format)
            .ok()?
            .checked_sub(self.header_size)?;
        let end = start.checked_add(self.extension_1.cb_pixel_format as usize)?;
        self.variable.get(start..end)
    }

    /// Writes the `EMR_HEADER` record, including its type and size fields.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(EMR_HEADER)?;
        out.put_u32(self.record_size() as u32)?;
        self.bounds.write_to(out)?;
        self.frame.write_to(out)?;
        out.put_u32(self.signature)?;
        out.put_u32(self.version)?;
        out.put_u32(self.bytes)?;
        out.put_u32(self.records)?;
        out.put_u16(self.handles)?;
        out.put_u16(self.reserved)?;
        out.put_u32(self.n_description)?;
        out.put_u32(self.off_description)?;
        out.put_u32(self.n_pal_entries)?;
        self.device.write_to(out)?;
        self.millimeters.write_to(out)?;
        if self.header_size >= HEADER_EXTENSION1_SIZE {
            let ext = self.extension_1;
            out.put_u32(ext.cb_pixel_format)?;
            out.put_u32(ext.off_pixel_format)?;
            out.put_u32(ext.b_open_gl)?;
        }
        if self.header_size >= HEADER_EXTENSION2_SIZE {
            let ext = self.extension_2;
            out.put_u32(ext.micrometers_x)?;
            out.put_u32(ext.micrometers_y)?;
        }
        out.put_bytes(&self.variable)
    }
}

/// True when `[offset, offset + len)` lies inside `[0, limit)`.
fn fits_inside(offset: u32, len: usize, limit: usize) -> bool {
    match usize::try_from(offset) {
        Ok(offset) => offset.checked_add(len).is_some_and(|end| end <= limit),
        Err(_) => false,
    }
}

/// A parsed EMF metafile: its header record, its remaining records and, when
/// the metafile carries one, the embedded EMF+ stream.
#[derive(Debug, Clone, PartialEq)]
pub struct EmfDocument {
    header: EmfHeader,
    records: Vec<EmfRecord>,
    emf_plus: Option<EmfPlusStream>,
    trailing: Vec<u8>,
}

impl EmfDocument {
    /// Parses an EMF metafile from `data`, which must start at the
    /// `EMR_HEADER` record.
    ///
    /// Bytes that follow the `EMR_EOF` record are kept in
    /// [`EmfDocument::trailing`] rather than rejected, because real metafiles
    /// carry padding there; [`EmfDocument::parse_exact`] rejects them instead.
    pub fn parse(data: &[u8]) -> Result<Self, ParseError> {
        Self::parse_with(data, false)
    }

    /// Parses an EMF metafile and requires the input to end at `EMR_EOF`.
    pub fn parse_exact(data: &[u8]) -> Result<Self, ParseError> {
        Self::parse_with(data, true)
    }

    /// Walks the records, keeping or rejecting the bytes after `EMR_EOF`.
    fn parse_with(data: &[u8], exact: bool) -> Result<Self, ParseError> {
        if data.len() > MAX_INPUT_BYTES {
            return Err(ParseError::InputTooLarge {
                size: data.len(),
                limit: MAX_INPUT_BYTES,
            });
        }
        let header = EmfHeader::parse(data)?;

        let mut records: Vec<EmfRecord> = Vec::new();
        let mut emf_plus: Option<EmfPlusStream> = None;
        let mut offset = header.record_size();
        let mut ended = false;

        while offset < data.len() {
            if data.len() - offset < RECORD_HEADER_SIZE {
                return Err(UnexpectedEof {
                    offset,
                    needed: RECORD_HEADER_SIZE,
                    remaining: data.len() - offset,
                });
            }
            let record_type = peek_u32(data, offset)?;
            let size = peek_u32(data, offset + 4)?;
            if size < RECORD_HEADER_SIZE as u32 {
                return Err(ParseError::InvalidRecordSize {
                    offset,
                    record_type,
                    size,
                });
            }
            if size % 4 != 0 {
                return Err(MisalignedSize {
                    offset,
                    record_type,
                    size,
                });
            }
            let end = offset
                .checked_add(size as usize)
                .ok_or(ParseError::InvalidRecordSize {
                    offset,
                    record_type,
                    size,
                })?;
            let payload = data
                .get(offset + RECORD_HEADER_SIZE..end)
                .ok_or(UnexpectedEof {
                    offset,
                    needed: size as usize,
                    remaining: data.len() - offset,
                })?;

            let record = EmfRecord::decode(record_type, size, payload);
            if let EmfRecord::Comment(comment) = &record {
                if let Some(stream_bytes) = comment.emf_plus_data() {
                    let stream = emf_plus.get_or_insert_with(EmfPlusStream::empty);
                    stream.extend_from_comment(stream_bytes)?;
                }
            }
            ended = matches!(record, EmfRecord::Eof(_));
            records.push(record);
            offset = end;

            if ended {
                break;
            }
            if records.len() > MAX_RECORDS {
                return Err(ParseError::TooManyRecords {
                    count: records.len(),
                    limit: MAX_RECORDS,
                });
            }
        }

        if !ended {
            return Err(ParseError::MissingEof { offset });
        }
        if exact && offset < data.len() {
            return Err(ParseError::TrailingBytes {
                offset,
                count: data.len() - offset,
            });
        }

        Ok(Self {
            header,
            records,
            emf_plus,
            trailing: data[offset..].to_vec(),
        })
    }

    /// Bytes that follow the `EMR_EOF` record, usually padding.
    ///
    /// They are written back after the records, so a metafile that carries them
    /// still serializes to the bytes it was parsed from.
    pub fn trailing(&self) -> &[u8] {
        &self.trailing
    }

    /// The `EMR_HEADER` record.
    pub fn header(&self) -> &EmfHeader {
        &self.header
    }

    /// Every record after the header, including the closing `EMR_EOF`.
    pub fn records(&self) -> &[EmfRecord] {
        &self.records
    }

    /// Every record after the header, mutably.
    ///
    /// The size of each record is derived from its fields when it is written,
    /// so a changed point array or tail serializes consistently.
    pub fn records_mut(&mut self) -> &mut [EmfRecord] {
        &mut self.records
    }

    /// Number of records after the header.
    pub fn record_count(&self) -> usize {
        self.records.len()
    }

    /// The EMF+ stream the metafile carries in its `EMR_COMMENT_EMFPLUS`
    /// records, when it has one.
    ///
    /// The stream is a view over those comment records: writing the document
    /// writes it as part of them, so it is never serialized twice.
    pub fn emf_plus(&self) -> Option<&EmfPlusStream> {
        self.emf_plus.as_ref()
    }

    /// Writes the whole metafile: the header record, every record and any bytes
    /// that followed `EMR_EOF`.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.header.write_to(out)?;
        for record in &self.records {
            record.write_to(out)?;
        }
        out.put_bytes(&self.trailing)
    }

    /// Serializes the metafile into a byte vector.
    ///
    /// Writing into a `Vec<u8>` has no error path, and this method has no way
    /// to report one, so the sink's result is dropped deliberately.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        let _ = self.write_to(&mut bytes);
        bytes
    }
}
