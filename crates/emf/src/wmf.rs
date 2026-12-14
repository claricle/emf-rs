//! WMF documents: the optional placeable header, the standard metafile header
//! and the record walk.
//!
//! WMF records are `[size:u32][function:u16][params]`, where the size counts
//! 16-bit words and includes the six bytes of the size and function fields.
//! Record function codes are matched on their low byte, which is the only part
//! MS-WMF section 2.3.1 constrains for most records; the full code is kept so
//! serialization stays byte-exact.

use std::io::{self, Write};

use crate::error::ParseError;
use crate::geom::{ColorRef, LogBrush, LogPenWmf, PointS, RectS, SizeS};
use crate::reader::{peek_u16, peek_u32, Reader};
use crate::writer::WriteExt;

/// `META_PLACEABLE` key, which identifies a placeable metafile.
pub const PLACEABLE_KEY: u32 = 0x9AC6_CDD7;

/// Length of the 22-byte placeable header.
pub const PLACEABLE_SIZE: usize = 22;

/// Length of the 18-byte `META_HEADER` record.
pub const HEADER_SIZE: usize = 18;

/// Length of the size and function fields that open every WMF record.
pub const RECORD_HEADER_SIZE: usize = 6;

/// `META_HEADER.HeaderSize`, which the format fixes at nine words.
pub const HEADER_SIZE_WORDS: u16 = 9;

/// `META_EOF`, the function code of the last record of every WMF metafile.
pub const META_EOF: u16 = 0x0000;
/// `META_SETBKMODE`.
pub const META_SETBKMODE: u16 = 0x0102;
/// `META_SETMAPMODE`.
pub const META_SETMAPMODE: u16 = 0x0103;
/// `META_SETROP2`.
pub const META_SETROP2: u16 = 0x0104;
/// `META_SETRELABS`.
pub const META_SETRELABS: u16 = 0x0105;
/// `META_SETPOLYFILLMODE`.
pub const META_SETPOLYFILLMODE: u16 = 0x0106;
/// `META_SETSTRETCHBLTMODE`.
pub const META_SETSTRETCHBLTMODE: u16 = 0x0107;
/// `META_SETTEXTCHAREXTRA`.
pub const META_SETTEXTCHAREXTRA: u16 = 0x0108;
/// `META_SETBKCOLOR`.
pub const META_SETBKCOLOR: u16 = 0x0201;
/// `META_SETTEXTCOLOR`.
pub const META_SETTEXTCOLOR: u16 = 0x0209;
/// `META_SETTEXTJUSTIFICATION`.
pub const META_SETTEXTJUSTIFICATION: u16 = 0x020A;
/// `META_SETWINDOWORG`.
pub const META_SETWINDOWORG: u16 = 0x020B;
/// `META_SETWINDOWEXT`.
pub const META_SETWINDOWEXT: u16 = 0x020C;
/// `META_SETVIEWPORTORG`.
pub const META_SETVIEWPORTORG: u16 = 0x020D;
/// `META_SETVIEWPORTEXT`.
pub const META_SETVIEWPORTEXT: u16 = 0x020E;
/// `META_OFFSETWINDOWORG`.
pub const META_OFFSETWINDOWORG: u16 = 0x020F;
/// `META_OFFSETVIEWPORTORG`.
pub const META_OFFSETVIEWPORTORG: u16 = 0x0211;
/// `META_LINETO`.
pub const META_LINETO: u16 = 0x0213;
/// `META_MOVETO`.
pub const META_MOVETO: u16 = 0x0214;
/// `META_OFFSETCLIPRGN`.
pub const META_OFFSETCLIPRGN: u16 = 0x0220;
/// `META_TEXTOUT`.
pub const META_TEXTOUT: u16 = 0x0521;
/// `META_EXTTEXTOUT`.
pub const META_EXTTEXTOUT: u16 = 0x0A32;
/// `META_SAVEDC`.
pub const META_SAVEDC: u16 = 0x001E;
/// `META_RESTOREDC`.
pub const META_RESTOREDC: u16 = 0x0127;
/// `META_SELECTOBJECT`.
pub const META_SELECTOBJECT: u16 = 0x012D;
/// `META_SELECTCLIPREGION`.
pub const META_SELECTCLIPREGION: u16 = 0x012C;
/// `META_SELECTPALETTE`.
pub const META_SELECTPALETTE: u16 = 0x0234;
/// `META_RESIZEPALETTE`.
pub const META_RESIZEPALETTE: u16 = 0x0139;
/// `META_REALIZEPALETTE`.
pub const META_REALIZEPALETTE: u16 = 0x0035;
/// `META_INVERTREGION`.
pub const META_INVERTREGION: u16 = 0x012A;
/// `META_PAINTREGION`.
pub const META_PAINTREGION: u16 = 0x012B;
/// `META_FILLREGION`.
pub const META_FILLREGION: u16 = 0x0228;
/// `META_FRAMEREGION`.
pub const META_FRAMEREGION: u16 = 0x0429;
/// `META_POLYGON`.
pub const META_POLYGON: u16 = 0x0324;
/// `META_POLYLINE`.
pub const META_POLYLINE: u16 = 0x0325;
/// `META_EXCLUDECLIPRECT`.
pub const META_EXCLUDECLIPRECT: u16 = 0x0415;
/// `META_INTERSECTCLIPRECT`.
pub const META_INTERSECTCLIPRECT: u16 = 0x0416;
/// `META_ELLIPSE`.
pub const META_ELLIPSE: u16 = 0x0418;
/// `META_FLOODFILL`.
pub const META_FLOODFILL: u16 = 0x0419;
/// `META_RECTANGLE`.
pub const META_RECTANGLE: u16 = 0x041B;
/// `META_ROUNDRECT`.
///
/// The high byte of a WMF function code is the record's parameter count in
/// words, which MS-WMF section 2.3.1 requires to match the record's own size;
/// `META_ROUNDRECT` carries six.
pub const META_ROUNDRECT: u16 = 0x061C;
/// `META_SETPIXEL`.
pub const META_SETPIXEL: u16 = 0x041F;
/// `META_PATBLT`.
pub const META_PATBLT: u16 = 0x061D;
/// `META_POLYPOLYGON`.
pub const META_POLYPOLYGON: u16 = 0x0538;
/// `META_SCALEWINDOWEXT`.
pub const META_SCALEWINDOWEXT: u16 = 0x0410;
/// `META_SCALEVIEWPORTEXT`.
pub const META_SCALEVIEWPORTEXT: u16 = 0x0412;
/// `META_SETMAPPERFLAGS`.
pub const META_SETMAPPERFLAGS: u16 = 0x0231;
/// `META_SETTEXTALIGN`.
pub const META_SETTEXTALIGN: u16 = 0x012E;
/// `META_SETLAYOUT`.
pub const META_SETLAYOUT: u16 = 0x0149;
/// `META_ARC`.
pub const META_ARC: u16 = 0x0817;
/// `META_PIE`.
pub const META_PIE: u16 = 0x081A;
/// `META_CHORD`.
pub const META_CHORD: u16 = 0x0830;
/// `META_EXTFLOODFILL`.
pub const META_EXTFLOODFILL: u16 = 0x0548;
/// `META_ESCAPE`.
pub const META_ESCAPE: u16 = 0x0626;
/// `META_DELETEOBJECT`.
pub const META_DELETEOBJECT: u16 = 0x01F0;
/// `META_CREATEPALETTE`.
pub const META_CREATEPALETTE: u16 = 0x00F7;
/// `META_CREATEPENINDIRECT`.
pub const META_CREATEPENINDIRECT: u16 = 0x02FA;
/// `META_CREATEFONTINDIRECT`.
pub const META_CREATEFONTINDIRECT: u16 = 0x02FB;
/// `META_CREATEBRUSHINDIRECT`.
pub const META_CREATEBRUSHINDIRECT: u16 = 0x02FC;
/// `META_CREATEPATTERNBRUSH`.
pub const META_CREATEPATTERNBRUSH: u16 = 0x01F9;
/// `META_DIBCREATEPATTERNBRUSH`.
pub const META_DIBCREATEPATTERNBRUSH: u16 = 0x0142;
/// `META_BITBLT`.
pub const META_BITBLT: u16 = 0x0922;
/// `META_STRETCHBLT`.
pub const META_STRETCHBLT: u16 = 0x0B23;
/// `META_DIBBITBLT`.
pub const META_DIBBITBLT: u16 = 0x0940;
/// `META_DIBSTRETCHBLT`.
pub const META_DIBSTRETCHBLT: u16 = 0x0B41;
/// `META_SETDIBTODEV`.
pub const META_SETDIBTODEV: u16 = 0x0D33;
/// `META_STRETCHDIB`.
pub const META_STRETCHDIB: u16 = 0x0F43;

/// Largest input the parser walks, matching the Ruby backend's budget.
pub const MAX_INPUT_BYTES: usize = 200 * 1024 * 1024;
/// Largest record count the parser holds, matching the Ruby backend's budget.
pub const MAX_RECORDS: usize = 1_000_000;

/// The 22-byte APM header that may precede a WMF metafile, from MS-WMF
/// section 2.3.2.3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaceableHeader {
    key: u32,
    handle: u16,
    bounding_box: RectS,
    inch: u16,
    reserved: u32,
    checksum: u16,
}

impl PlaceableHeader {
    /// Reads the placeable header at the start of `data`.
    fn parse(data: &[u8]) -> Result<Self, ParseError> {
        let mut reader = Reader::new(data);
        let key = reader.read_u32()?;
        if key != PLACEABLE_KEY {
            return Err(ParseError::BadSignature {
                offset: 0,
                found: key,
            });
        }
        let handle = reader.read_u16()?;
        let bounding_box = RectS::read(&mut reader)?;
        let inch = reader.read_u16()?;
        let reserved = reader.read_u32()?;
        let checksum = reader.read_u16()?;
        if reserved != 0 {
            return Err(ParseError::InvalidHeader {
                format: crate::Format::Wmf,
                reason: "the placeable reserved field must be zero",
            });
        }
        Ok(Self {
            key,
            handle,
            bounding_box,
            inch,
            reserved,
            checksum,
        })
    }

    /// The identification key, always `0x9AC6CDD7` on a parsed header.
    pub fn key(&self) -> u32 {
        self.key
    }

    /// In-memory metafile handle, which is zero for a metafile on disk.
    pub fn handle(&self) -> u16 {
        self.handle
    }

    /// The rectangle the image is displayed in, in logical units.
    pub fn bounding_box(&self) -> RectS {
        self.bounding_box
    }

    /// Number of logical units per inch; 1440 means twips.
    pub fn inch(&self) -> u16 {
        self.inch
    }

    /// The checksum the header declares.
    pub fn checksum(&self) -> u16 {
        self.checksum
    }

    /// True when the declared checksum matches the XOR of the header's first
    /// ten words, which is how MS-WMF defines it.
    pub fn checksum_valid(&self) -> bool {
        let mut computed = 0u16;
        computed ^= (self.key & 0xFFFF) as u16;
        computed ^= (self.key >> 16) as u16;
        computed ^= self.handle;
        computed ^= self.bounding_box.left as u16;
        computed ^= self.bounding_box.top as u16;
        computed ^= self.bounding_box.right as u16;
        computed ^= self.bounding_box.bottom as u16;
        computed ^= self.inch;
        computed ^= (self.reserved & 0xFFFF) as u16;
        computed ^= (self.reserved >> 16) as u16;
        computed == self.checksum
    }

    /// Writes the placeable header.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.key)?;
        out.put_u16(self.handle)?;
        self.bounding_box.write_to(out)?;
        out.put_u16(self.inch)?;
        out.put_u32(self.reserved)?;
        out.put_u16(self.checksum)
    }
}

/// The 18-byte `META_HEADER` record that opens every WMF metafile, from MS-WMF
/// section 2.3.2.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WmfHeader {
    metafile_type: u16,
    header_size: u16,
    version: u16,
    size_words: u32,
    number_of_objects: u16,
    max_record_words: u32,
    number_of_members: u16,
}

impl WmfHeader {
    /// Reads the `META_HEADER` record at `offset` of `data`.
    fn parse(data: &[u8], offset: usize) -> Result<Self, ParseError> {
        let mut reader = Reader::at(data, offset)?;
        let metafile_type = reader.read_u16()?;
        let header_size = reader.read_u16()?;
        let version = reader.read_u16()?;
        let size_words = reader.read_u32()?;
        let number_of_objects = reader.read_u16()?;
        let max_record_words = reader.read_u32()?;
        let number_of_members = reader.read_u16()?;

        let reason = if !matches!(metafile_type, 1 | 2) {
            Some("the metafile type is neither memory nor disk")
        } else if header_size != HEADER_SIZE_WORDS {
            Some("the header size is not nine words")
        } else if !matches!(version, 0x0100 | 0x0300) {
            Some("the version is neither 0x0100 nor 0x0300")
        } else {
            None
        };
        if let Some(reason) = reason {
            return Err(ParseError::InvalidHeader {
                format: crate::Format::Wmf,
                reason,
            });
        }

        Ok(Self {
            metafile_type,
            header_size,
            version,
            size_words,
            number_of_objects,
            max_record_words,
            number_of_members,
        })
    }

    /// One for a memory metafile, two for a disk metafile.
    pub fn metafile_type(&self) -> u16 {
        self.metafile_type
    }

    /// Header size in words, always nine.
    pub fn header_size(&self) -> u16 {
        self.header_size
    }

    /// Metafile version, `0x0100` or `0x0300`.
    pub fn version(&self) -> u16 {
        self.version
    }

    /// Size of the whole metafile in words, as the header declares it.
    pub fn size_words(&self) -> u32 {
        self.size_words
    }

    /// Number of entries in the metafile object table.
    pub fn number_of_objects(&self) -> u16 {
        self.number_of_objects
    }

    /// Size of the largest record in the metafile, in words.
    pub fn max_record_words(&self) -> u32 {
        self.max_record_words
    }

    /// Number of members, which the format does not use.
    pub fn number_of_members(&self) -> u16 {
        self.number_of_members
    }

    /// Writes the `META_HEADER` record.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u16(self.metafile_type)?;
        out.put_u16(self.header_size)?;
        out.put_u16(self.version)?;
        out.put_u32(self.size_words)?;
        out.put_u16(self.number_of_objects)?;
        out.put_u32(self.max_record_words)?;
        out.put_u16(self.number_of_members)
    }
}

/// A WMF record the model has no typed layout for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenericRecord {
    function: u16,
    size_words: u32,
    params: Vec<u8>,
}

impl GenericRecord {
    /// The record's function code.
    pub fn function(&self) -> u16 {
        self.function
    }

    /// Total record size in words, as declared on the wire.
    pub fn size_words(&self) -> u32 {
        self.size_words
    }

    /// The parameter bytes that follow the size and function fields.
    pub fn params(&self) -> &[u8] {
        &self.params
    }

    fn write_params<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_bytes(&self.params)
    }
}

/// A record whose parameters are one 16-bit point, stored y first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PointRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The point the record names.
    pub point: PointS,
}

/// A record whose parameters are one 16-bit extent, stored height first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SizeRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The extent the record names.
    pub size: SizeS,
}

/// A record whose parameters are one 16-bit rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RectRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The rectangle, which WMF stores bottom-right-top-left.
    pub rect: RectS,
}

/// `META_ROUNDRECT`: a rectangle and the corner ellipse size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RoundRectRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The rectangle.
    pub rect: RectS,
    /// Width and height of the ellipse that draws the corners.
    pub corner: PointS,
}

/// A record whose parameters are a point count and a 16-bit point array.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PolyRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Number of points, which WMF declares as a 16-bit signed count.
    pub count: i16,
    /// The points, in logical units.
    pub points: Vec<PointS>,
    /// Bytes after the point array.
    pub tail: Vec<u8>,
}

/// `META_POLYPOLYGON`: per-polygon counts and one shared point array.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PolyPolygonRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Number of polygons.
    pub polygon_count: u16,
    /// Number of points in each polygon.
    pub counts: Vec<u16>,
    /// The points of every polygon, in logical units.
    pub points: Vec<PointS>,
    /// Bytes after the point array.
    pub tail: Vec<u8>,
}

/// `META_SETPIXEL`: one coordinate pair and one colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SetPixelRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The pixel position.
    pub point: PointS,
    /// The pixel colour.
    pub color: ColorRef,
}

/// `META_SETBKCOLOR`: one colour reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ColorRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The colour the record sets.
    pub color: ColorRef,
}

/// A record whose only parameter is one 16-bit mode value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModeRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Mode value, an enumeration value of the record's own type.
    pub value: u16,
}

/// A record whose only parameter is one 16-bit object-table index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ObjectRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Object-table index, or a stock-object index for select records.
    pub object_index: u16,
}

/// `META_CREATEPENINDIRECT`: a logical pen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CreatePenRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The pen definition.
    pub pen: LogPenWmf,
}

/// `META_CREATEBRUSHINDIRECT`: a logical brush.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CreateBrushRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The brush definition.
    pub brush: LogBrush,
}

/// `META_EOF`, which has no parameters of its own.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EofRecord {
    /// Size in words, which the format fixes at three.
    pub size_words: u32,
    /// Bytes after the size and function fields.
    pub tail: Vec<u8>,
}

/// A record whose parameters are one 16-bit mode value and a tail.
///
/// The tail holds the bytes after the mode value, so a record still decodes
/// when its size exceeds the one value the function names.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModeTailRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Mode value, an enumeration value of the record's own type.
    pub value: u16,
    /// Bytes after the mode value.
    pub tail: Vec<u8>,
}

/// A record whose params are one 32-bit value and a tail.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct U32Record {
    /// The full function code as it was read.
    pub function: u16,
    /// The value the record sets.
    pub value: u32,
    /// Bytes after the value.
    pub tail: Vec<u8>,
}

/// A record whose parameters are one colour reference and a tail.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ColorTailRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The colour the record sets.
    pub color: ColorRef,
    /// Bytes after the colour.
    pub tail: Vec<u8>,
}

/// A record whose parameters are one 16-bit object-table index and a tail.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ObjectTailRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Object-table index.
    pub object_index: u16,
    /// Bytes after the index.
    pub tail: Vec<u8>,
}

/// `META_FRAMEREGION`: a region, a brush and the border's extent.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FrameRegionRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Object-table index of the region.
    pub region_index: u16,
    /// Object-table index of the brush.
    pub brush_index: u16,
    /// Height of the border.
    pub height: i16,
    /// Width of the border.
    pub width: i16,
    /// Bytes after the four values.
    pub tail: Vec<u8>,
}

/// A record that carries no parameters beyond its size and function fields,
/// with a tail for bytes the record carries anyway.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EmptyRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Bytes after the size and function fields.
    pub tail: Vec<u8>,
}

/// A record whose parameters are two 16-bit values and a tail.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PairRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The first value.
    pub first: u16,
    /// The second value.
    pub second: u16,
    /// Bytes after the two values.
    pub tail: Vec<u8>,
}

/// A record whose parameters are one 16-bit point and a tail.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PointTailRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The point the record names.
    pub point: PointS,
    /// Bytes after the point.
    pub tail: Vec<u8>,
}

/// A record whose parameters are one 16-bit rectangle and a tail.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RectTailRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The rectangle, which WMF stores bottom-right-top-left.
    pub rect: RectS,
    /// Bytes after the rectangle.
    pub tail: Vec<u8>,
}

/// `META_SCALEWINDOWEXT` or `META_SCALEVIEWPORTEXT`: two signed numerators and
/// two signed denominators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScaleExtRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Horizontal numerator.
    pub x_num: i16,
    /// Horizontal denominator.
    pub x_denom: i16,
    /// Vertical numerator.
    pub y_num: i16,
    /// Vertical denominator.
    pub y_denom: i16,
}

/// `META_ARC`, `META_PIE` or `META_CHORD`: a bounding rectangle and two radial
/// end points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RadialRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The rectangle, which WMF stores bottom-right-top-left.
    pub rect: RectS,
    /// Horizontal coordinate of the first radial end point.
    pub x_radial1: i16,
    /// Vertical coordinate of the first radial end point.
    pub y_radial1: i16,
    /// Horizontal coordinate of the second radial end point.
    pub x_radial2: i16,
    /// Vertical coordinate of the second radial end point.
    pub y_radial2: i16,
}

/// `META_PATBLT`: a raster operation, an extent and an origin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PatBltRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Ternary raster operation.
    pub raster_operation: u32,
    /// Width of the area the brush fills.
    pub width: i16,
    /// Height of the area the brush fills.
    pub height: i16,
    /// Horizontal origin of the area.
    pub x_left: i16,
    /// Vertical origin of the area.
    pub y_left: i16,
}

/// `META_FLOODFILL`: a colour and a starting point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FloodFillRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The colour the fill stops at.
    pub color: ColorRef,
    /// Starting pixel.
    pub point: PointS,
}

/// `META_EXTFLOODFILL`: a fill mode, a colour and a starting point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ExtFloodFillRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Fill mode, zero for a surface fill and one for a border fill.
    pub mode: u16,
    /// The colour the fill compares against.
    pub color: ColorRef,
    /// Starting pixel.
    pub point: PointS,
}

/// `META_CREATEPATTERNBRUSH`: a brush definition and its bitmap bits.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PatternBrushRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Brush style, which the format fixes at `BS_PATTERN` (two).
    pub style: i16,
    /// Width of the pattern bitmap.
    pub width: i16,
    /// Height of the pattern bitmap.
    pub height: i16,
    /// Bytes per scan line of the pattern bitmap.
    pub width_bytes: i16,
    /// Number of colour planes, which the format fixes at one.
    pub planes: u8,
    /// Bits per pixel of the pattern bitmap.
    pub bits_pixel: u8,
    /// Four bytes of the bitmap header the format marks reserved.
    pub reserved: [u8; 4],
    /// Eighteen more reserved header bytes.
    pub reserved_tail: [u8; 18],
    /// The pattern bitmap bits.
    pub pattern: Vec<u8>,
    /// Bytes after the pattern bits.
    pub tail: Vec<u8>,
}

/// `META_DIBCREATEPATTERNBRUSH`: a brush style and a packed device-independent
/// bitmap.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DibBrushRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Brush style, which the format fixes at `BS_DIBPATTERN` (three).
    pub style: u16,
    /// Colour-usage value of the packed bitmap.
    pub color_usage: u16,
    /// The packed bitmap, from its header onwards.
    pub target: Vec<u8>,
}

/// `META_CREATEFONTINDIRECT`: a logical font.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FontRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Character height, in logical units.
    pub height: i16,
    /// Average character width.
    pub width: i16,
    /// Angle of escapement, in tenths of a degree.
    pub escapement: i16,
    /// Angle of the character baseline, in tenths of a degree.
    pub orientation: i16,
    /// Font weight.
    pub weight: i16,
    /// True when the font is italic.
    pub italic: u8,
    /// True when the font is underlined.
    pub underline: u8,
    /// True when the font is struck out.
    pub strike_out: u8,
    /// Character set of the font.
    pub char_set: u8,
    /// Output precision.
    pub out_precision: u8,
    /// Clipping precision.
    pub clip_precision: u8,
    /// Output quality.
    pub quality: u8,
    /// Pitch and family bits.
    pub pitch_and_family: u8,
    /// The face name as stored, a NUL-padded 32-byte array.
    pub face_name: Vec<u8>,
    /// Bytes after the face name.
    pub tail: Vec<u8>,
}

/// `META_ESCAPE`: a device-escape function and its byte data.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EscapeRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The escape function code.
    pub escape_function: u16,
    /// The escape data, `count` bytes of it.
    pub data: Vec<u8>,
    /// The padding byte that follows odd-length data, when the record has one.
    pub padding: Option<u8>,
    /// Bytes after the data and its padding.
    pub tail: Vec<u8>,
}

/// `META_TEXTOUT`: a string, its position and the counts that frame it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextOutRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// The string bytes.
    pub text: Vec<u8>,
    /// Bytes between the string and the y and x coordinates.
    pub padding: Vec<u8>,
    /// Horizontal position of the string.
    pub x: i16,
    /// Vertical position of the string.
    pub y: i16,
}

/// `META_EXTTEXTOUT`: a string, its position, optional rectangle and spacing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExtTextOutRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Horizontal position of the string.
    pub x: i16,
    /// Vertical position of the string.
    pub y: i16,
    /// Text options, which select whether a rectangle and spacing follow.
    pub options: u16,
    /// The rectangle that clips or opaques the text, when the options name one.
    pub rectangle: Option<RectS>,
    /// The string bytes.
    pub text: Vec<u8>,
    /// The padding byte that follows an odd-length string, when it has one.
    pub padding: Option<u8>,
    /// The per-character spacing array, when the record carries one.
    pub dx: Vec<i16>,
    /// Bytes after the spacing array.
    pub tail: Vec<u8>,
}

/// One of the bitmap-transfer records: a fixed prefix of coordinates and a
/// raster operation, followed by a device-dependent or device-independent
/// bitmap that the model keeps as bytes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BltRecord {
    /// The full function code as it was read.
    pub function: u16,
    /// Ternary raster operation.
    pub raster_operation: u32,
    /// Colour-usage value of a DIB source, when the record has one.
    pub color_usage: Option<u16>,
    /// Source y coordinate, or source height when the record stretches.
    pub source_y: i16,
    /// Source x coordinate, or source width when the record stretches.
    pub source_x: i16,
    /// Height of the source, when the record stretches.
    pub source_height: Option<i16>,
    /// Width of the source, when the record stretches.
    pub source_width: Option<i16>,
    /// Height of the destination.
    pub height: i16,
    /// Width of the destination.
    pub width: i16,
    /// Destination y coordinate.
    pub destination_y: i16,
    /// Destination x coordinate.
    pub destination_x: i16,
    /// Reserved word of `META_BITBLT` and `META_STRETCHBLT`, carried verbatim.
    pub reserved: u16,
    /// Scan count of a `META_SETDIBTODEV` record.
    pub scan_count: Option<u16>,
    /// First scan line of a `META_SETDIBTODEV` record.
    pub start_scan: Option<u16>,
    /// The bitmap bytes, including any optional source bitmap.
    pub bitmap: Vec<u8>,
}

/// One record of a WMF metafile.
///
/// Variants whose parameters the model decodes carry the decoded fields; every
/// other record type is kept as a [`GenericRecord`] with its function code,
/// size and parameter bytes intact.
#[derive(Debug, Clone, PartialEq)]
pub enum WmfRecord {
    /// `META_EOF`: the last record of the metafile.
    Eof(EofRecord),
    /// `META_MOVETO`: a new current position.
    MoveTo(PointRecord),
    /// `META_LINETO`: a line from the current position.
    LineTo(PointRecord),
    /// `META_SETWINDOWORG`: the window origin.
    SetWindowOrg(PointRecord),
    /// `META_SETVIEWPORTORG`: the viewport origin.
    SetViewportOrg(PointRecord),
    /// `META_SETWINDOWEXT`: the window extent.
    SetWindowExt(SizeRecord),
    /// `META_SETVIEWPORTEXT`: the viewport extent.
    SetViewportExt(SizeRecord),
    /// `META_ELLIPSE`: one ellipse.
    Ellipse(RectRecord),
    /// `META_RECTANGLE`: one rectangle.
    Rectangle(RectRecord),
    /// `META_ROUNDRECT`: one rectangle with rounded corners.
    RoundRect(RoundRectRecord),
    /// `META_INTERSECTCLIPRECT`: intersect the clipping region with a
    /// rectangle.
    IntersectClipRect(RectRecord),
    /// `META_POLYGON`: one closed polygon.
    Polygon(PolyRecord),
    /// `META_POLYLINE`: one series of connected lines.
    Polyline(PolyRecord),
    /// `META_POLYPOLYGON`: several closed polygons.
    PolyPolygon(PolyPolygonRecord),
    /// `META_SETPIXEL`: one pixel.
    SetPixel(SetPixelRecord),
    /// `META_SETBKCOLOR`: the background colour.
    SetBkColor(ColorRecord),
    /// `META_SETBKMODE`: the background mix mode.
    SetBkMode(ModeRecord),
    /// `META_SETMAPMODE`: the mapping mode.
    SetMapMode(ModeRecord),
    /// `META_SETROP2`: the binary raster operation.
    SetRop2(ModeRecord),
    /// `META_SETPOLYFILLMODE`: the polygon fill mode.
    SetPolyFillMode(ModeRecord),
    /// `META_SELECTOBJECT`: make an object current.
    SelectObject(ObjectRecord),
    /// `META_DELETEOBJECT`: free an object-table slot.
    DeleteObject(ObjectRecord),
    /// `META_CREATEPENINDIRECT`: create a logical pen.
    CreatePenIndirect(CreatePenRecord),
    /// `META_CREATEBRUSHINDIRECT`: create a logical brush.
    CreateBrushIndirect(CreateBrushRecord),
    /// `META_OFFSETWINDOWORG`: move the window origin.
    OffsetWindowOrg(PointTailRecord),
    /// `META_OFFSETVIEWPORTORG`: move the viewport origin.
    OffsetViewportOrg(PointTailRecord),
    /// `META_OFFSETCLIPRGN`: move the clipping region.
    OffsetClipRgn(PointTailRecord),
    /// `META_SCALEWINDOWEXT`: scale the window extent.
    ScaleWindowExt(ScaleExtRecord),
    /// `META_SCALEVIEWPORTEXT`: scale the viewport extent.
    ScaleViewportExt(ScaleExtRecord),
    /// `META_ARC`: one arc.
    Arc(RadialRecord),
    /// `META_PIE`: one pie wedge.
    Pie(RadialRecord),
    /// `META_CHORD`: one chord.
    Chord(RadialRecord),
    /// `META_FLOODFILL`: flood-fill from a point.
    FloodFill(FloodFillRecord),
    /// `META_EXTFLOODFILL`: flood-fill in a named mode.
    ExtFloodFill(ExtFloodFillRecord),
    /// `META_PATBLT`: pattern-blit a brush.
    PatBlt(PatBltRecord),
    /// `META_EXCLUDECLIPRECT`: exclude a rectangle from the clipping region.
    ExcludeClipRect(RectTailRecord),
    /// `META_SAVEDC`: save the device context.
    SaveDc(EmptyRecord),
    /// `META_RESTOREDC`: restore a saved device context.
    RestoreDc(ModeTailRecord),
    /// `META_SETRELABS`: the relative-absolute mode.
    SetRelAbs(EmptyRecord),
    /// `META_SETMAPPERFLAGS`: font-mapping flags.
    SetMapperFlags(U32Record),
    /// `META_SETSTRETCHBLTMODE`: the bitmap-stretching mode.
    SetStretchBltMode(ModeTailRecord),
    /// `META_SETTEXTALIGN`: the text-alignment mode.
    SetTextAlign(ModeTailRecord),
    /// `META_SETTEXTCHAREXTRA`: the inter-character spacing.
    SetTextCharExtra(ModeTailRecord),
    /// `META_SETTEXTCOLOR`: the text colour.
    SetTextColor(ColorTailRecord),
    /// `META_SETTEXTJUSTIFICATION`: the break character.
    SetTextJustification(PairRecord),
    /// `META_SETLAYOUT`: the layout direction.
    SetLayout(PairRecord),
    /// `META_INVERTREGION`: invert a region.
    InvertRegion(ObjectTailRecord),
    /// `META_PAINTREGION`: paint a region.
    PaintRegion(ObjectTailRecord),
    /// `META_SELECTCLIPREGION`: make a region the clipping region.
    SelectClipRegion(ObjectTailRecord),
    /// `META_FILLREGION`: fill a region with a brush.
    FillRegion(PairRecord),
    /// `META_FRAMEREGION`: draw a border around a region.
    FrameRegion(FrameRegionRecord),
    /// `META_SELECTPALETTE`: make a palette current.
    SelectPalette(ObjectTailRecord),
    /// `META_RESIZEPALETTE`: grow or shrink a palette.
    ResizePalette(U32Record),
    /// `META_REALIZEPALETTE`: map palette entries.
    RealizePalette(EmptyRecord),
    /// `META_CREATEPATTERNBRUSH`: create a pattern brush.
    CreatePatternBrush(PatternBrushRecord),
    /// `META_DIBCREATEPATTERNBRUSH`: create a DIB pattern brush.
    DibCreatePatternBrush(DibBrushRecord),
    /// `META_CREATEFONTINDIRECT`: create a logical font.
    CreateFontIndirect(FontRecord),
    /// `META_ESCAPE`: pass a device-escape call.
    Escape(EscapeRecord),
    /// `META_TEXTOUT`: draw a string.
    TextOut(TextOutRecord),
    /// `META_EXTTEXTOUT`: draw a string with spacing and options.
    ExtTextOut(ExtTextOutRecord),
    /// `META_BITBLT`: transfer a bitmap.
    BitBlt(BltRecord),
    /// `META_DIBBITBLT`: transfer a device-independent bitmap.
    DibBitBlt(BltRecord),
    /// `META_STRETCHBLT`: transfer and stretch a bitmap.
    StretchBlt(BltRecord),
    /// `META_DIBSTRETCHBLT`: transfer and stretch a device-independent bitmap.
    DibStretchBlt(BltRecord),
    /// `META_SETDIBTODEV`: copy DIB scan lines to a device.
    SetDibToDev(BltRecord),
    /// `META_STRETCHDIB`: copy and stretch a DIB to a device.
    StretchDib(BltRecord),
    /// A record type the model has no typed layout for.
    Generic(GenericRecord),
}

impl WmfRecord {
    /// Total record size in bytes, as it is written.
    pub fn size_bytes(&self) -> usize {
        RECORD_HEADER_SIZE + self.params_len()
    }

    /// Number of parameter bytes that follow the size and function fields.
    fn params_len(&self) -> usize {
        match self {
            Self::Eof(record) => record.tail.len(),
            Self::MoveTo(_) | Self::LineTo(_) | Self::SetWindowOrg(_) | Self::SetViewportOrg(_) => {
                PointS::SIZE
            }
            Self::SetWindowExt(_) | Self::SetViewportExt(_) => SizeS::SIZE,
            Self::Ellipse(_) | Self::Rectangle(_) | Self::IntersectClipRect(_) => RectS::SIZE,
            Self::RoundRect(_) => RectS::SIZE + SizeS::SIZE,
            Self::SetPixel(_) => ColorRef::SIZE + PointS::SIZE,
            Self::SetBkColor(_) => ColorRef::SIZE,
            Self::SetBkMode(_)
            | Self::SetMapMode(_)
            | Self::SetRop2(_)
            | Self::SetPolyFillMode(_) => 2,
            Self::SelectObject(_) | Self::DeleteObject(_) => 2,
            Self::CreatePenIndirect(_) => LogPenWmf::SIZE,
            Self::CreateBrushIndirect(_) => LogBrush::SIZE,
            Self::Polygon(record) | Self::Polyline(record) => {
                2 + record.points.len() * PointS::SIZE + record.tail.len()
            }
            Self::PolyPolygon(record) => {
                2 + record.counts.len() * 2 + record.points.len() * PointS::SIZE + record.tail.len()
            }
            Self::OffsetWindowOrg(record)
            | Self::OffsetViewportOrg(record)
            | Self::OffsetClipRgn(record) => PointS::SIZE + record.tail.len(),
            Self::ScaleWindowExt(_) | Self::ScaleViewportExt(_) => 8,
            Self::Arc(_) | Self::Pie(_) | Self::Chord(_) => RectS::SIZE + 8,
            Self::PatBlt(_) => 12,
            Self::FloodFill(_) => ColorRef::SIZE + PointS::SIZE,
            Self::ExtFloodFill(_) => 2 + ColorRef::SIZE + PointS::SIZE,
            Self::ExcludeClipRect(record) => RectS::SIZE + record.tail.len(),
            Self::SaveDc(record) | Self::SetRelAbs(record) | Self::RealizePalette(record) => {
                record.tail.len()
            }
            Self::RestoreDc(record)
            | Self::SetStretchBltMode(record)
            | Self::SetTextAlign(record)
            | Self::SetTextCharExtra(record) => 2 + record.tail.len(),
            Self::SetMapperFlags(record) | Self::ResizePalette(record) => 4 + record.tail.len(),
            Self::SetTextColor(record) => ColorRef::SIZE + record.tail.len(),
            Self::SetTextJustification(record) | Self::SetLayout(record) => {
                4 + record.tail.len()
            }
            Self::InvertRegion(record)
            | Self::PaintRegion(record)
            | Self::SelectClipRegion(record)
            | Self::SelectPalette(record) => 2 + record.tail.len(),
            Self::FillRegion(record) => 4 + record.tail.len(),
            Self::FrameRegion(record) => 8 + record.tail.len(),
            Self::CreatePatternBrush(record) => 38 + record.pattern.len() + record.tail.len(),
            Self::DibCreatePatternBrush(record) => 4 + record.target.len(),
            Self::CreateFontIndirect(record) => 50 + record.tail.len(),
            Self::Escape(record) => {
                4 + record.data.len() + record.padding.map_or(0, |_| 1) + record.tail.len()
            }
            Self::TextOut(record) => {
                2 + record.text.len() + record.padding.len() + 4
            }
            Self::ExtTextOut(record) => {
                8 + record.rectangle.map_or(0, |_| RectS::SIZE)
                    + record.text.len()
                    + record.padding.map_or(0, |_| 1)
                    + record.dx.len() * 2
                    + record.tail.len()
            }
            Self::BitBlt(record) | Self::DibBitBlt(record) => 18 + record.bitmap.len(),
            Self::StretchBlt(record) | Self::DibStretchBlt(record) => 22 + record.bitmap.len(),
            Self::SetDibToDev(record) => 18 + record.bitmap.len(),
            Self::StretchDib(record) => 22 + record.bitmap.len(),
            Self::Generic(record) => record.params.len(),
        }
    }

    /// Serializes the record into a byte vector.
    ///
    /// Writing into a `Vec<u8>` has no error path, and this method has no way
    /// to report one, so the sink's result is dropped deliberately.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        let _ = self.write_to(&mut bytes);
        bytes
    }

    /// Writes the record, including its size and function fields.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32((self.size_bytes() / 2) as u32)?;
        out.put_u16(self.function())?;
        match self {
            Self::Eof(record) => out.put_bytes(&record.tail),
            Self::MoveTo(record) => write_point(out, record),
            Self::LineTo(record) => write_point(out, record),
            Self::SetWindowOrg(record) => write_point(out, record),
            Self::SetViewportOrg(record) => write_point(out, record),
            Self::SetWindowExt(record) => write_size(out, record),
            Self::SetViewportExt(record) => write_size(out, record),
            Self::Ellipse(record) => write_rect(out, record),
            Self::Rectangle(record) => write_rect(out, record),
            Self::IntersectClipRect(record) => write_rect(out, record),
            Self::RoundRect(record) => {
                out.put_i16(record.corner.y)?;
                out.put_i16(record.corner.x)?;
                record.rect.write_params(out)
            }
            Self::SetPixel(record) => {
                record.color.write_to(out)?;
                // WMF stores the vertical coordinate first.
                out.put_i16(record.point.y)?;
                out.put_i16(record.point.x)
            }
            Self::SetBkColor(record) => record.color.write_to(out),
            Self::SetBkMode(record) => out.put_u16(record.value),
            Self::SetMapMode(record) => out.put_u16(record.value),
            Self::SetRop2(record) => out.put_u16(record.value),
            Self::SetPolyFillMode(record) => out.put_u16(record.value),
            Self::SelectObject(record) => out.put_u16(record.object_index),
            Self::DeleteObject(record) => out.put_u16(record.object_index),
            Self::CreatePenIndirect(record) => record.pen.write_to(out),
            Self::CreateBrushIndirect(record) => record.brush.write_to(out),
            Self::Polygon(record) => write_poly(out, record),
            Self::Polyline(record) => write_poly(out, record),
            Self::PolyPolygon(record) => write_poly_polygon(out, record),
            Self::OffsetWindowOrg(record)
            | Self::OffsetViewportOrg(record)
            | Self::OffsetClipRgn(record) => {
                // WMF stores the vertical coordinate first.
                out.put_i16(record.point.y)?;
                out.put_i16(record.point.x)?;
                out.put_bytes(&record.tail)
            }
            Self::ScaleWindowExt(record) | Self::ScaleViewportExt(record) => {
                out.put_i16(record.y_denom)?;
                out.put_i16(record.y_num)?;
                out.put_i16(record.x_denom)?;
                out.put_i16(record.x_num)
            }
            Self::Arc(record) | Self::Pie(record) | Self::Chord(record) => {
                out.put_i16(record.y_radial2)?;
                out.put_i16(record.x_radial2)?;
                out.put_i16(record.y_radial1)?;
                out.put_i16(record.x_radial1)?;
                record.rect.write_params(out)
            }
            Self::PatBlt(record) => {
                out.put_u32(record.raster_operation)?;
                out.put_i16(record.height)?;
                out.put_i16(record.width)?;
                out.put_i16(record.y_left)?;
                out.put_i16(record.x_left)
            }
            Self::FloodFill(record) => {
                record.color.write_to(out)?;
                // WMF stores the vertical coordinate first.
                out.put_i16(record.point.y)?;
                out.put_i16(record.point.x)
            }
            Self::ExtFloodFill(record) => {
                out.put_u16(record.mode)?;
                record.color.write_to(out)?;
                out.put_i16(record.point.y)?;
                out.put_i16(record.point.x)
            }
            Self::ExcludeClipRect(record) => {
                record.rect.write_params(out)?;
                out.put_bytes(&record.tail)
            }
            Self::SaveDc(record) | Self::SetRelAbs(record) | Self::RealizePalette(record) => {
                out.put_bytes(&record.tail)
            }
            Self::RestoreDc(record)
            | Self::SetStretchBltMode(record)
            | Self::SetTextAlign(record)
            | Self::SetTextCharExtra(record) => {
                out.put_u16(record.value)?;
                out.put_bytes(&record.tail)
            }
            Self::SetMapperFlags(record) | Self::ResizePalette(record) => {
                out.put_u32(record.value)?;
                out.put_bytes(&record.tail)
            }
            Self::SetTextColor(record) => {
                record.color.write_to(out)?;
                out.put_bytes(&record.tail)
            }
            Self::SetTextJustification(record) | Self::SetLayout(record) => {
                out.put_u16(record.first)?;
                out.put_u16(record.second)?;
                out.put_bytes(&record.tail)
            }
            Self::InvertRegion(record)
            | Self::PaintRegion(record)
            | Self::SelectClipRegion(record)
            | Self::SelectPalette(record) => {
                out.put_u16(record.object_index)?;
                out.put_bytes(&record.tail)
            }
            Self::FillRegion(record) => {
                out.put_u16(record.first)?;
                out.put_u16(record.second)?;
                out.put_bytes(&record.tail)
            }
            Self::FrameRegion(record) => {
                out.put_u16(record.region_index)?;
                out.put_u16(record.brush_index)?;
                out.put_i16(record.height)?;
                out.put_i16(record.width)?;
                out.put_bytes(&record.tail)
            }
            Self::CreatePatternBrush(record) => {
                out.put_i16(record.style)?;
                out.put_i16(record.width)?;
                out.put_i16(record.height)?;
                out.put_i16(record.width_bytes)?;
                out.put_u8(record.planes)?;
                out.put_u8(record.bits_pixel)?;
                out.put_bytes(&record.reserved)?;
                out.put_bytes(&record.reserved_tail)?;
                out.put_bytes(&record.pattern)?;
                out.put_bytes(&record.tail)
            }
            Self::DibCreatePatternBrush(record) => {
                out.put_u16(record.style)?;
                out.put_u16(record.color_usage)?;
                out.put_bytes(&record.target)
            }
            Self::CreateFontIndirect(record) => {
                out.put_i16(record.height)?;
                out.put_i16(record.width)?;
                out.put_i16(record.escapement)?;
                out.put_i16(record.orientation)?;
                out.put_i16(record.weight)?;
                out.put_u8(record.italic)?;
                out.put_u8(record.underline)?;
                out.put_u8(record.strike_out)?;
                out.put_u8(record.char_set)?;
                out.put_u8(record.out_precision)?;
                out.put_u8(record.clip_precision)?;
                out.put_u8(record.quality)?;
                out.put_u8(record.pitch_and_family)?;
                out.put_bytes(&record.face_name)?;
                out.put_bytes(&record.tail)
            }
            Self::Escape(record) => {
                out.put_u16(record.escape_function)?;
                out.put_u16(record.data.len() as u16)?;
                out.put_bytes(&record.data)?;
                if let Some(padding) = record.padding {
                    out.put_u8(padding)?;
                }
                out.put_bytes(&record.tail)
            }
            Self::TextOut(record) => {
                out.put_i16(record.text.len() as i16)?;
                out.put_bytes(&record.text)?;
                out.put_bytes(&record.padding)?;
                out.put_i16(record.y)?;
                out.put_i16(record.x)
            }
            Self::ExtTextOut(record) => {
                out.put_i16(record.y)?;
                out.put_i16(record.x)?;
                out.put_i16(record.text.len() as i16)?;
                out.put_u16(record.options)?;
                if let Some(rectangle) = record.rectangle {
                    rectangle.write_params(out)?;
                }
                out.put_bytes(&record.text)?;
                if let Some(padding) = record.padding {
                    out.put_u8(padding)?;
                }
                for spacing in &record.dx {
                    out.put_i16(*spacing)?;
                }
                out.put_bytes(&record.tail)
            }
            Self::BitBlt(record) | Self::DibBitBlt(record) => {
                write_blt_fixed(out, record)?;
                out.put_bytes(&record.bitmap)
            }
            Self::StretchBlt(record) | Self::DibStretchBlt(record) => {
                write_stretch_blt(out, record)
            }
            Self::SetDibToDev(record) => write_set_dib_to_dev(out, record),
            Self::StretchDib(record) => write_stretch_dib(out, record),
            Self::Generic(record) => record.write_params(out),
        }
    }

    /// Decodes one record, falling back to [`GenericRecord`] when the
    /// parameters do not match the layout the function code calls for.
    fn decode(function: u16, size_words: u32, params: &[u8]) -> Self {
        if function == META_EOF {
            return Self::Eof(EofRecord {
                size_words,
                tail: params.to_vec(),
            });
        }
        Self::decode_typed(function, params).unwrap_or_else(|| {
            Self::Generic(GenericRecord {
                function,
                size_words,
                params: params.to_vec(),
            })
        })
    }
}

/// One WMF record type the model has a typed layout for.
///
/// The values come from the same table the [`WmfRecord`] decoder is built from,
/// so the set of typed record types cannot be counted one way here and another
/// way in the decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WmfRecordType {
    /// The record's function code as it appears on the wire.
    pub code: u16,
    /// The record type name as spelled in MS-WMF.
    pub name: &'static str,
}

/// Builds the WMF record registry from one table of record types.
///
/// Each row names the variant, the MS-WMF function-code constant, the spec's
/// name for the record and the reader that decodes its parameters. The decode
/// dispatch, [`WmfRecord::function`], [`WmfRecord::record_type_name`] and
/// [`TYPED_RECORD_TYPES`] are all derived from the table, so a record type
/// cannot be added to one of them and forgotten in another.
///
/// The dispatch matches the low byte of the function code, which is the only
/// part MS-WMF section 2.3.1 constrains for most records; the full code is kept
/// on the record so serialization stays byte-exact.
macro_rules! wmf_records {
    (
        $(
            $variant:ident => $code:ident, $name:expr, $read:path;
        )*
    ) => {
        /// Every WMF record type the model has a typed layout for, `META_EOF`
        /// first and the rest in ascending function-code order.
        ///
        /// A record type outside this table is still walked and round-tripped,
        /// as a [`WmfRecord::Generic`] record.
        pub const TYPED_RECORD_TYPES: &[WmfRecordType] = &[
            WmfRecordType {
                code: META_EOF,
                name: "META_EOF",
            },
            $(
                WmfRecordType {
                    code: $code,
                    name: $name,
                },
            )*
        ];

        impl WmfRecord {
            /// The record's function code as declared on the wire.
            pub fn function(&self) -> u16 {
                match self {
                    Self::Eof(_) => META_EOF,
                    $( Self::$variant(record) => record.function, )*
                    Self::Generic(record) => record.function,
                }
            }

            /// The record type name as spelled in MS-WMF.
            pub fn record_type_name(&self) -> &'static str {
                match self {
                    Self::Eof(_) => "META_EOF",
                    $( Self::$variant(_) => $name, )*
                    Self::Generic(_) => "META_UNKNOWN",
                }
            }

            /// Decodes the parameters of one typed record type, leaving
            /// [`WmfRecord::Eof`] and [`WmfRecord::Generic`] to the caller.
            fn decode_typed(function: u16, params: &[u8]) -> Option<Self> {
                match function & 0x00FF {
                    $( low_byte::$code => $read(function, params).map(Self::$variant), )*
                    _ => None,
                }
            }
        }

        /// The low byte of each typed record type's function code, which is
        /// what the dispatch matches on.
        mod low_byte {
            $( pub(crate) const $code: u16 = super::$code & 0x00FF; )*
        }
    };
}

wmf_records! {
    SaveDc => META_SAVEDC, "META_SAVEDC", read_empty;
    RealizePalette => META_REALIZEPALETTE, "META_REALIZEPALETTE", read_empty;
    SetBkMode => META_SETBKMODE, "META_SETBKMODE", read_mode;
    SetMapMode => META_SETMAPMODE, "META_SETMAPMODE", read_mode;
    SetRop2 => META_SETROP2, "META_SETROP2", read_mode;
    SetRelAbs => META_SETRELABS, "META_SETRELABS", read_empty;
    SetPolyFillMode => META_SETPOLYFILLMODE, "META_SETPOLYFILLMODE", read_mode;
    SetStretchBltMode => META_SETSTRETCHBLTMODE, "META_SETSTRETCHBLTMODE", read_mode_tail;
    SetTextCharExtra => META_SETTEXTCHAREXTRA, "META_SETTEXTCHAREXTRA", read_mode_tail;
    RestoreDc => META_RESTOREDC, "META_RESTOREDC", read_mode_tail;
    InvertRegion => META_INVERTREGION, "META_INVERTREGION", read_object_tail;
    PaintRegion => META_PAINTREGION, "META_PAINTREGION", read_object_tail;
    SelectClipRegion => META_SELECTCLIPREGION, "META_SELECTCLIPREGION", read_object_tail;
    SelectObject => META_SELECTOBJECT, "META_SELECTOBJECT", read_object;
    SetTextAlign => META_SETTEXTALIGN, "META_SETTEXTALIGN", read_mode_tail;
    ResizePalette => META_RESIZEPALETTE, "META_RESIZEPALETTE", read_u32;
    DibCreatePatternBrush => META_DIBCREATEPATTERNBRUSH, "META_DIBCREATEPATTERNBRUSH", read_dib_brush;
    SetLayout => META_SETLAYOUT, "META_SETLAYOUT", read_pair;
    DeleteObject => META_DELETEOBJECT, "META_DELETEOBJECT", read_object;
    CreatePatternBrush => META_CREATEPATTERNBRUSH, "META_CREATEPATTERNBRUSH", read_pattern_brush;
    SetBkColor => META_SETBKCOLOR, "META_SETBKCOLOR", read_color;
    SetTextColor => META_SETTEXTCOLOR, "META_SETTEXTCOLOR", read_color_tail;
    SetTextJustification => META_SETTEXTJUSTIFICATION, "META_SETTEXTJUSTIFICATION", read_pair;
    SetWindowOrg => META_SETWINDOWORG, "META_SETWINDOWORG", read_point;
    SetWindowExt => META_SETWINDOWEXT, "META_SETWINDOWEXT", read_size;
    SetViewportOrg => META_SETVIEWPORTORG, "META_SETVIEWPORTORG", read_point;
    SetViewportExt => META_SETVIEWPORTEXT, "META_SETVIEWPORTEXT", read_size;
    OffsetWindowOrg => META_OFFSETWINDOWORG, "META_OFFSETWINDOWORG", read_point_tail;
    OffsetViewportOrg => META_OFFSETVIEWPORTORG, "META_OFFSETVIEWPORTORG", read_point_tail;
    LineTo => META_LINETO, "META_LINETO", read_point;
    MoveTo => META_MOVETO, "META_MOVETO", read_point;
    OffsetClipRgn => META_OFFSETCLIPRGN, "META_OFFSETCLIPRGN", read_point_tail;
    FillRegion => META_FILLREGION, "META_FILLREGION", read_pair;
    SetMapperFlags => META_SETMAPPERFLAGS, "META_SETMAPPERFLAGS", read_u32;
    SelectPalette => META_SELECTPALETTE, "META_SELECTPALETTE", read_object_tail;
    CreatePenIndirect => META_CREATEPENINDIRECT, "META_CREATEPENINDIRECT", read_pen;
    CreateFontIndirect => META_CREATEFONTINDIRECT, "META_CREATEFONTINDIRECT", read_font;
    CreateBrushIndirect => META_CREATEBRUSHINDIRECT, "META_CREATEBRUSHINDIRECT", read_brush;
    Polygon => META_POLYGON, "META_POLYGON", read_poly;
    Polyline => META_POLYLINE, "META_POLYLINE", read_poly;
    ScaleWindowExt => META_SCALEWINDOWEXT, "META_SCALEWINDOWEXT", read_scale_ext;
    ScaleViewportExt => META_SCALEVIEWPORTEXT, "META_SCALEVIEWPORTEXT", read_scale_ext;
    ExcludeClipRect => META_EXCLUDECLIPRECT, "META_EXCLUDECLIPRECT", read_rect_tail;
    IntersectClipRect => META_INTERSECTCLIPRECT, "META_INTERSECTCLIPRECT", read_rect;
    Ellipse => META_ELLIPSE, "META_ELLIPSE", read_rect;
    FloodFill => META_FLOODFILL, "META_FLOODFILL", read_flood_fill;
    Rectangle => META_RECTANGLE, "META_RECTANGLE", read_rect;
    SetPixel => META_SETPIXEL, "META_SETPIXEL", read_set_pixel;
    FrameRegion => META_FRAMEREGION, "META_FRAMEREGION", read_frame_region;
    TextOut => META_TEXTOUT, "META_TEXTOUT", read_text_out;
    PolyPolygon => META_POLYPOLYGON, "META_POLYPOLYGON", read_poly_polygon;
    ExtFloodFill => META_EXTFLOODFILL, "META_EXTFLOODFILL", read_ext_flood_fill;
    RoundRect => META_ROUNDRECT, "META_ROUNDRECT", read_round_rect;
    PatBlt => META_PATBLT, "META_PATBLT", read_pat_blt;
    Escape => META_ESCAPE, "META_ESCAPE", read_escape;
    Arc => META_ARC, "META_ARC", read_radial;
    Pie => META_PIE, "META_PIE", read_radial;
    Chord => META_CHORD, "META_CHORD", read_radial;
    BitBlt => META_BITBLT, "META_BITBLT", read_bit_blt;
    DibBitBlt => META_DIBBITBLT, "META_DIBBITBLT", read_bit_blt;
    ExtTextOut => META_EXTTEXTOUT, "META_EXTTEXTOUT", read_ext_text_out;
    StretchBlt => META_STRETCHBLT, "META_STRETCHBLT", read_stretch_blt;
    DibStretchBlt => META_DIBSTRETCHBLT, "META_DIBSTRETCHBLT", read_stretch_blt;
    SetDibToDev => META_SETDIBTODEV, "META_SETDIBTODEV", read_set_dib_to_dev;
    StretchDib => META_STRETCHDIB, "META_STRETCHDIB", read_stretch_dib;
}

fn write_point<W: Write>(out: &mut W, record: &PointRecord) -> io::Result<()> {
    // WMF stores the vertical coordinate first.
    out.put_i16(record.point.y)?;
    out.put_i16(record.point.x)
}

fn write_size<W: Write>(out: &mut W, record: &SizeRecord) -> io::Result<()> {
    out.put_i16(record.size.height)?;
    out.put_i16(record.size.width)
}

fn write_rect<W: Write>(out: &mut W, record: &RectRecord) -> io::Result<()> {
    record.rect.write_params(out)
}

fn write_poly<W: Write>(out: &mut W, record: &PolyRecord) -> io::Result<()> {
    out.put_i16(record.count)?;
    for point in &record.points {
        point.write_to(out)?;
    }
    out.put_bytes(&record.tail)
}

fn write_poly_polygon<W: Write>(out: &mut W, record: &PolyPolygonRecord) -> io::Result<()> {
    out.put_u16(record.polygon_count)?;
    for count in &record.counts {
        out.put_u16(*count)?;
    }
    for point in &record.points {
        point.write_to(out)?;
    }
    out.put_bytes(&record.tail)
}

/// Writes the fixed fields a `META_BITBLT` or `META_DIBBITBLT` record shares.
fn write_blt_fixed<W: Write>(out: &mut W, record: &BltRecord) -> io::Result<()> {
    out.put_u32(record.raster_operation)?;
    out.put_i16(record.source_y)?;
    out.put_i16(record.source_x)?;
    out.put_i16(record.height)?;
    out.put_i16(record.width)?;
    out.put_i16(record.destination_y)?;
    out.put_i16(record.destination_x)?;
    out.put_u16(record.reserved)
}

/// Writes a `META_STRETCHBLT` or `META_DIBSTRETCHBLT` record.
fn write_stretch_blt<W: Write>(out: &mut W, record: &BltRecord) -> io::Result<()> {
    out.put_u32(record.raster_operation)?;
    out.put_i16(record.source_height.unwrap_or_default())?;
    out.put_i16(record.source_width.unwrap_or_default())?;
    out.put_i16(record.source_y)?;
    out.put_i16(record.source_x)?;
    out.put_i16(record.height)?;
    out.put_i16(record.width)?;
    out.put_i16(record.destination_y)?;
    out.put_i16(record.destination_x)?;
    out.put_u16(record.reserved)?;
    out.put_bytes(&record.bitmap)
}

/// Writes a `META_SETDIBTODEV` record.
fn write_set_dib_to_dev<W: Write>(out: &mut W, record: &BltRecord) -> io::Result<()> {
    out.put_u16(record.color_usage.unwrap_or_default())?;
    out.put_u16(record.scan_count.unwrap_or_default())?;
    out.put_u16(record.start_scan.unwrap_or_default())?;
    out.put_i16(record.source_y)?;
    out.put_i16(record.source_x)?;
    out.put_i16(record.height)?;
    out.put_i16(record.width)?;
    out.put_i16(record.destination_y)?;
    out.put_i16(record.destination_x)?;
    out.put_bytes(&record.bitmap)
}
/// Writes a `META_STRETCHDIB` record.
fn write_stretch_dib<W: Write>(out: &mut W, record: &BltRecord) -> io::Result<()> {
    out.put_u32(record.raster_operation)?;
    out.put_u16(record.color_usage.unwrap_or_default())?;
    out.put_i16(record.source_height.unwrap_or_default())?;
    out.put_i16(record.source_width.unwrap_or_default())?;
    out.put_i16(record.source_y)?;
    out.put_i16(record.source_x)?;
    out.put_i16(record.height)?;
    out.put_i16(record.width)?;
    out.put_i16(record.destination_y)?;
    out.put_i16(record.destination_x)?;
    out.put_bytes(&record.bitmap)
}

/// Reads a record whose parameters are exactly one 16-bit point, y first.
fn read_point(function: u16, params: &[u8]) -> Option<PointRecord> {
    if params.len() != PointS::SIZE {
        return None;
    }
    let mut reader = Reader::new(params);
    let y = reader.read_i16().ok()?;
    let x = reader.read_i16().ok()?;
    Some(PointRecord {
        function,
        point: PointS { x, y },
    })
}

/// Reads a record whose parameters are exactly one 16-bit extent, height first.
fn read_size(function: u16, params: &[u8]) -> Option<SizeRecord> {
    if params.len() != PointS::SIZE {
        return None;
    }
    let mut reader = Reader::new(params);
    let height = reader.read_i16().ok()?;
    let width = reader.read_i16().ok()?;
    Some(SizeRecord {
        function,
        size: SizeS { width, height },
    })
}

/// Reads a record whose parameters are exactly one 16-bit rectangle.
fn read_rect(function: u16, params: &[u8]) -> Option<RectRecord> {
    if params.len() != RectS::SIZE {
        return None;
    }
    Some(RectRecord {
        function,
        rect: RectS::read_params(&mut Reader::new(params)).ok()?,
    })
}

/// Reads a `META_ROUNDRECT` record.
fn read_round_rect(function: u16, params: &[u8]) -> Option<RoundRectRecord> {
    if params.len() != RectS::SIZE + 4 {
        return None;
    }
    let mut reader = Reader::new(params);
    let height = reader.read_i16().ok()?;
    let width = reader.read_i16().ok()?;
    Some(RoundRectRecord {
        function,
        rect: RectS::read(&mut reader).ok()?,
        corner: PointS {
            x: width,
            y: height,
        },
    })
}

/// Reads a `META_POLYGON` or `META_POLYLINE` record.
fn read_poly(function: u16, params: &[u8]) -> Option<PolyRecord> {
    let (head, body) = params.split_at_checked(2)?;
    let count = Reader::new(head).read_i16().ok()?;
    let points = read_points(body, usize::try_from(count).ok()?)?;
    let tail = body[points.len() * PointS::SIZE..].to_vec();
    Some(PolyRecord {
        function,
        count,
        points,
        tail,
    })
}

/// Reads a `META_POLYPOLYGON` record.
fn read_poly_polygon(function: u16, params: &[u8]) -> Option<PolyPolygonRecord> {
    let (head, body) = params.split_at_checked(2)?;
    let polygon_count = Reader::new(head).read_u16().ok()?;
    let counts_len = usize::from(polygon_count).checked_mul(2)?;
    let (counts_bytes, rest) = body.split_at_checked(counts_len)?;
    let mut counts = Vec::with_capacity(usize::from(polygon_count));
    let mut reader = Reader::new(counts_bytes);
    for _ in 0..polygon_count {
        match reader.read_u16() {
            Ok(count) => counts.push(count),
            Err(_) => return None,
        }
    }
    let total: u32 = counts.iter().map(|count| u32::from(*count)).sum();
    let points = read_points(rest, usize::try_from(total).ok()?)?;
    let tail = rest[points.len() * PointS::SIZE..].to_vec();
    Some(PolyPolygonRecord {
        function,
        polygon_count,
        counts,
        points,
        tail,
    })
}

/// Reads `count` 16-bit points, bounding the allocation by the bytes present.
fn read_points(bytes: &[u8], count: usize) -> Option<Vec<PointS>> {
    let needed = count.checked_mul(PointS::SIZE)?;
    if needed > bytes.len() {
        return None;
    }
    let mut reader = Reader::new(&bytes[..needed]);
    let mut points = Vec::with_capacity(count);
    for _ in 0..count {
        points.push(PointS::read(&mut reader).ok()?);
    }
    Some(points)
}

/// Reads a `META_SETPIXEL` record.
fn read_set_pixel(function: u16, params: &[u8]) -> Option<SetPixelRecord> {
    if params.len() != 4 + PointS::SIZE {
        return None;
    }
    let mut reader = Reader::new(params);
    Some(SetPixelRecord {
        function,
        color: ColorRef::read(&mut reader).ok()?,
        point: read_point_s(&mut reader)?,
    })
}

/// Reads a 16-bit point whose vertical coordinate comes first.
fn read_point_s(reader: &mut Reader<'_>) -> Option<PointS> {
    let y = reader.read_i16().ok()?;
    let x = reader.read_i16().ok()?;
    Some(PointS { x, y })
}

/// Reads a `META_SETBKCOLOR` record.
fn read_color(function: u16, params: &[u8]) -> Option<ColorRecord> {
    if params.len() != ColorRef::SIZE {
        return None;
    }
    Some(ColorRecord {
        function,
        color: ColorRef::read(&mut Reader::new(params)).ok()?,
    })
}

/// Reads a record whose only parameter is one 16-bit mode value.
fn read_mode(function: u16, params: &[u8]) -> Option<ModeRecord> {
    if params.len() != 2 {
        return None;
    }
    Some(ModeRecord {
        function,
        value: Reader::new(params).read_u16().ok()?,
    })
}

/// Reads a record whose only parameter is one 16-bit object-table index.
fn read_object(function: u16, params: &[u8]) -> Option<ObjectRecord> {
    if params.len() != 2 {
        return None;
    }
    Some(ObjectRecord {
        function,
        object_index: Reader::new(params).read_u16().ok()?,
    })
}

/// Reads a `META_CREATEPENINDIRECT` record.
fn read_pen(function: u16, params: &[u8]) -> Option<CreatePenRecord> {
    if params.len() != LogPenWmf::SIZE {
        return None;
    }
    Some(CreatePenRecord {
        function,
        pen: LogPenWmf::read(&mut Reader::new(params)).ok()?,
    })
}

/// Reads a `META_CREATEBRUSHINDIRECT` record.
fn read_brush(function: u16, params: &[u8]) -> Option<CreateBrushRecord> {
    if params.len() != LogBrush::SIZE {
        return None;
    }
    Some(CreateBrushRecord {
        function,
        brush: LogBrush::read(&mut Reader::new(params)).ok()?,
    })
}

/// Reads a record whose only parameter is the tail itself.
fn read_empty(function: u16, params: &[u8]) -> Option<EmptyRecord> {
    Some(EmptyRecord {
        function,
        tail: params.to_vec(),
    })
}

/// Reads a record whose parameter is one 16-bit mode value and a tail.
fn read_mode_tail(function: u16, params: &[u8]) -> Option<ModeTailRecord> {
    let (head, tail) = params.split_at_checked(2)?;
    Some(ModeTailRecord {
        function,
        value: Reader::new(head).read_u16().ok()?,
        tail: tail.to_vec(),
    })
}

/// Reads a record whose parameters are one 16-bit object index and a tail.
fn read_object_tail(function: u16, params: &[u8]) -> Option<ObjectTailRecord> {
    let (head, tail) = params.split_at_checked(2)?;
    Some(ObjectTailRecord {
        function,
        object_index: Reader::new(head).read_u16().ok()?,
        tail: tail.to_vec(),
    })
}

/// Reads a record whose parameter is one 32-bit value and a tail.
fn read_u32(function: u16, params: &[u8]) -> Option<U32Record> {
    let (head, tail) = params.split_at_checked(4)?;
    Some(U32Record {
        function,
        value: Reader::new(head).read_u32().ok()?,
        tail: tail.to_vec(),
    })
}

/// Reads a record whose parameters are one colour reference and a tail.
fn read_color_tail(function: u16, params: &[u8]) -> Option<ColorTailRecord> {
    let (head, tail) = params.split_at_checked(ColorRef::SIZE)?;
    Some(ColorTailRecord {
        function,
        color: ColorRef::read(&mut Reader::new(head)).ok()?,
        tail: tail.to_vec(),
    })
}

/// Reads a record whose parameters are two 16-bit values and a tail.
fn read_pair(function: u16, params: &[u8]) -> Option<PairRecord> {
    let (head, tail) = params.split_at_checked(4)?;
    let mut reader = Reader::new(head);
    Some(PairRecord {
        function,
        first: reader.read_u16().ok()?,
        second: reader.read_u16().ok()?,
        tail: tail.to_vec(),
    })
}

/// Reads a record whose parameters are one 16-bit point and a tail.
fn read_point_tail(function: u16, params: &[u8]) -> Option<PointTailRecord> {
    let (head, tail) = params.split_at_checked(PointS::SIZE)?;
    Some(PointTailRecord {
        function,
        point: read_point_s(&mut Reader::new(head))?,
        tail: tail.to_vec(),
    })
}

/// Reads a record whose parameters are one 16-bit rectangle and a tail.
fn read_rect_tail(function: u16, params: &[u8]) -> Option<RectTailRecord> {
    let (head, tail) = params.split_at_checked(RectS::SIZE)?;
    Some(RectTailRecord {
        function,
        rect: RectS::read_params(&mut Reader::new(head)).ok()?,
        tail: tail.to_vec(),
    })
}

/// Reads a `META_SCALEWINDOWEXT` or `META_SCALEVIEWPORTEXT` record.
fn read_scale_ext(function: u16, params: &[u8]) -> Option<ScaleExtRecord> {
    if params.len() != 8 {
        return None;
    }
    let mut reader = Reader::new(params);
    Some(ScaleExtRecord {
        function,
        y_denom: reader.read_i16().ok()?,
        y_num: reader.read_i16().ok()?,
        x_denom: reader.read_i16().ok()?,
        x_num: reader.read_i16().ok()?,
    })
}

/// Reads a `META_ARC`, `META_PIE` or `META_CHORD` record.
fn read_radial(function: u16, params: &[u8]) -> Option<RadialRecord> {
    if params.len() != RectS::SIZE + 8 {
        return None;
    }
    let mut reader = Reader::new(params);
    Some(RadialRecord {
        function,
        y_radial2: reader.read_i16().ok()?,
        x_radial2: reader.read_i16().ok()?,
        y_radial1: reader.read_i16().ok()?,
        x_radial1: reader.read_i16().ok()?,
        rect: RectS::read_params(&mut reader).ok()?,
    })
}

/// Reads a `META_PATBLT` record.
fn read_pat_blt(function: u16, params: &[u8]) -> Option<PatBltRecord> {
    if params.len() != 12 {
        return None;
    }
    let mut reader = Reader::new(params);
    Some(PatBltRecord {
        function,
        raster_operation: reader.read_u32().ok()?,
        height: reader.read_i16().ok()?,
        width: reader.read_i16().ok()?,
        y_left: reader.read_i16().ok()?,
        x_left: reader.read_i16().ok()?,
    })
}

/// Reads a `META_FLOODFILL` record.
fn read_flood_fill(function: u16, params: &[u8]) -> Option<FloodFillRecord> {
    if params.len() != ColorRef::SIZE + PointS::SIZE {
        return None;
    }
    let mut reader = Reader::new(params);
    Some(FloodFillRecord {
        function,
        color: ColorRef::read(&mut reader).ok()?,
        point: read_point_s(&mut reader)?,
    })
}

/// Reads a `META_EXTFLOODFILL` record.
fn read_ext_flood_fill(function: u16, params: &[u8]) -> Option<ExtFloodFillRecord> {
    if params.len() != 2 + ColorRef::SIZE + PointS::SIZE {
        return None;
    }
    let mut reader = Reader::new(params);
    Some(ExtFloodFillRecord {
        function,
        mode: reader.read_u16().ok()?,
        color: ColorRef::read(&mut reader).ok()?,
        point: read_point_s(&mut reader)?,
    })
}

/// Reads a `META_FRAMEREGION` record.
fn read_frame_region(function: u16, params: &[u8]) -> Option<FrameRegionRecord> {
    let (head, tail) = params.split_at_checked(8)?;
    let mut reader = Reader::new(head);
    Some(FrameRegionRecord {
        function,
        region_index: reader.read_u16().ok()?,
        brush_index: reader.read_u16().ok()?,
        height: reader.read_i16().ok()?,
        width: reader.read_i16().ok()?,
        tail: tail.to_vec(),
    })
}

/// Reads a `META_CREATEPATTERNBRUSH` record.
///
/// The pattern's length follows from its declared width, height, planes and
/// bits-per-pixel, so a record whose length disagrees is left generic.
fn read_pattern_brush(function: u16, params: &[u8]) -> Option<PatternBrushRecord> {
    if params.len() < 38 {
        return None;
    }
    let mut reader = Reader::new(params);
    let style = reader.read_i16().ok()?;
    let width = reader.read_i16().ok()?;
    let height = reader.read_i16().ok()?;
    let width_bytes = reader.read_i16().ok()?;
    let planes = reader.read_u8().ok()?;
    let bits_pixel = reader.read_u8().ok()?;
    let mut reserved = [0; 4];
    reserved.copy_from_slice(reader.take(4).ok()?);
    let mut reserved_tail = [0; 18];
    reserved_tail.copy_from_slice(reader.take(18).ok()?);
    let length = pattern_length(width, height, planes, bits_pixel)?;
    let needed = usize::try_from(length).ok()?;
    if needed > params.len() - 38 {
        return None;
    }
    let mut pattern_reader = Reader::new(&params[38..]);
    let pattern = pattern_reader.take(needed).ok()?.to_vec();
    Some(PatternBrushRecord {
        function,
        style,
        width,
        height,
        width_bytes,
        planes,
        bits_pixel,
        reserved,
        reserved_tail,
        pattern,
        tail: params[38 + needed..].to_vec(),
    })
}

/// Length in bytes of a `META_CREATEPATTERNBRUSH` pattern bitmap.
fn pattern_length(width: i16, height: i16, planes: u8, bits_pixel: u8) -> Option<u32> {
    if width <= 0 || height <= 0 || planes != 1 || bits_pixel == 0 {
        return None;
    }
    let width = u32::from(width.unsigned_abs());
    let height = u32::from(height.unsigned_abs());
    let bits_pixel = u32::from(bits_pixel);
    let stride = (width.checked_mul(bits_pixel)?.checked_add(15)? / 16) * 2;
    stride.checked_mul(height)
}

/// Reads a `META_DIBCREATEPATTERNBRUSH` record.
fn read_dib_brush(function: u16, params: &[u8]) -> Option<DibBrushRecord> {
    let (head, target) = params.split_at_checked(4)?;
    let mut reader = Reader::new(head);
    let style = reader.read_u16().ok()?;
    let color_usage = reader.read_u16().ok()?;
    if style != 3 && color_usage > 2 {
        return None;
    }
    Some(DibBrushRecord {
        function,
        style,
        color_usage,
        target: target.to_vec(),
    })
}

/// Reads a `META_CREATEFONTINDIRECT` record.
fn read_font(function: u16, params: &[u8]) -> Option<FontRecord> {
    if params.len() < 50 {
        return None;
    }
    let mut reader = Reader::new(params);
    let record = FontRecord {
        function,
        height: reader.read_i16().ok()?,
        width: reader.read_i16().ok()?,
        escapement: reader.read_i16().ok()?,
        orientation: reader.read_i16().ok()?,
        weight: reader.read_i16().ok()?,
        italic: reader.read_u8().ok()?,
        underline: reader.read_u8().ok()?,
        strike_out: reader.read_u8().ok()?,
        char_set: reader.read_u8().ok()?,
        out_precision: reader.read_u8().ok()?,
        clip_precision: reader.read_u8().ok()?,
        quality: reader.read_u8().ok()?,
        pitch_and_family: reader.read_u8().ok()?,
        face_name: reader.take(32).ok()?.to_vec(),
        tail: params[50..].to_vec(),
    };
    Some(record)
}

/// Reads a `META_ESCAPE` record.
fn read_escape(function: u16, params: &[u8]) -> Option<EscapeRecord> {
    let (head, _) = params.split_at_checked(4)?;
    let mut reader = Reader::new(head);
    let escape_function = reader.read_u16().ok()?;
    let count = usize::from(reader.read_u16().ok()?);
    let data_len = count.checked_add(count % 2)?;
    let data_end = 4usize.checked_add(data_len)?;
    if data_end > params.len() {
        return None;
    }
    let mut record = EscapeRecord {
        function,
        escape_function,
        data: params[4..4 + count].to_vec(),
        padding: None,
        tail: params[data_end..].to_vec(),
    };
    if count % 2 == 1 {
        record.padding = params.get(4 + count).copied();
    }
    Some(record)
}

/// Reads a `META_TEXTOUT` record.
///
/// MS-WMF section 2.3.3.22 stores the y and x coordinates after the string and
/// its word-alignment padding, so they are the record's last four bytes.
fn read_text_out(function: u16, params: &[u8]) -> Option<TextOutRecord> {
    let (head, _) = params.split_at_checked(2)?;
    let count = usize::try_from(Reader::new(head).read_i16().ok()?).ok()?;
    let minimum = 2usize
        .checked_add(count)?
        .checked_add(count % 2)?
        .checked_add(4)?;
    if minimum > params.len() {
        return None;
    }
    let position = params.len() - 4;
    let mut tail = Reader::new(&params[position..]);
    Some(TextOutRecord {
        function,
        text: params[2..2 + count].to_vec(),
        padding: params[2 + count..position].to_vec(),
        y: tail.read_i16().ok()?,
        x: tail.read_i16().ok()?,
    })
}

/// Reads a `META_EXTTEXTOUT` record.
fn read_ext_text_out(function: u16, params: &[u8]) -> Option<ExtTextOutRecord> {
    if params.len() < 8 {
        return None;
    }
    let mut head = Reader::new(params);
    let y = head.read_i16().ok()?;
    let x = head.read_i16().ok()?;
    let count = usize::try_from(head.read_i16().ok()?).ok()?;
    let options = head.read_u16().ok()?;
    let mut start = 8usize;
    let rectangle = if options & 0x0006 != 0 {
        let end = start.checked_add(RectS::SIZE)?;
        let rect = RectS::read_params(&mut Reader::new(params.get(start..end)?)).ok()?;
        start = end;
        Some(rect)
    } else {
        None
    };
    let text_end = start.checked_add(count)?;
    if text_end > params.len() {
        return None;
    }
    let pad_len = count % 2;
    let after = text_end.checked_add(pad_len)?;
    let mut record = ExtTextOutRecord {
        function,
        x,
        y,
        options,
        rectangle,
        text: params[start..text_end].to_vec(),
        padding: params.get(text_end).filter(|_| pad_len == 1).copied(),
        dx: Vec::new(),
        tail: params[after.min(params.len())..].to_vec(),
    };
    let remaining = params.len().checked_sub(after)?;
    if remaining > 0 && count > 0 {
        let needed = count.checked_mul(2)?;
        if needed > remaining {
            return None;
        }
        let mut spacing = Reader::new(&params[after..after + needed]);
        record.dx = (0..count)
            .map(|_| spacing.read_i16().ok())
            .collect::<Option<Vec<_>>>()?;
        record.tail = params[after + needed..].to_vec();
    }
    Some(record)
}

/// Reads a `META_BITBLT` or `META_DIBBITBLT` record.
fn read_bit_blt(function: u16, params: &[u8]) -> Option<BltRecord> {
    if params.len() < 18 {
        return None;
    }
    let mut reader = Reader::new(params);
    Some(BltRecord {
        function,
        raster_operation: reader.read_u32().ok()?,
        color_usage: None,
        source_y: reader.read_i16().ok()?,
        source_x: reader.read_i16().ok()?,
        source_height: None,
        source_width: None,
        height: reader.read_i16().ok()?,
        width: reader.read_i16().ok()?,
        destination_y: reader.read_i16().ok()?,
        destination_x: reader.read_i16().ok()?,
        reserved: reader.read_u16().ok()?,
        scan_count: None,
        start_scan: None,
        bitmap: params[18..].to_vec(),
    })
}

/// Reads a `META_STRETCHBLT` or `META_DIBSTRETCHBLT` record.
fn read_stretch_blt(function: u16, params: &[u8]) -> Option<BltRecord> {
    if params.len() < 22 {
        return None;
    }
    let mut reader = Reader::new(params);
    Some(BltRecord {
        function,
        raster_operation: reader.read_u32().ok()?,
        color_usage: None,
        source_height: Some(reader.read_i16().ok()?),
        source_width: Some(reader.read_i16().ok()?),
        source_y: reader.read_i16().ok()?,
        source_x: reader.read_i16().ok()?,
        height: reader.read_i16().ok()?,
        width: reader.read_i16().ok()?,
        destination_y: reader.read_i16().ok()?,
        destination_x: reader.read_i16().ok()?,
        reserved: reader.read_u16().ok()?,
        scan_count: None,
        start_scan: None,
        bitmap: params[22..].to_vec(),
    })
}

/// Reads a `META_SETDIBTODEV` record.
fn read_set_dib_to_dev(function: u16, params: &[u8]) -> Option<BltRecord> {
    if params.len() < 18 {
        return None;
    }
    let mut reader = Reader::new(params);
    Some(BltRecord {
        function,
        raster_operation: 0,
        color_usage: Some(reader.read_u16().ok()?),
        scan_count: Some(reader.read_u16().ok()?),
        start_scan: Some(reader.read_u16().ok()?),
        source_y: reader.read_i16().ok()?,
        source_x: reader.read_i16().ok()?,
        source_height: None,
        source_width: None,
        height: reader.read_i16().ok()?,
        width: reader.read_i16().ok()?,
        destination_y: reader.read_i16().ok()?,
        destination_x: reader.read_i16().ok()?,
        reserved: 0,
        bitmap: params[18..].to_vec(),
    })
}

/// Reads a `META_STRETCHDIB` record.
fn read_stretch_dib(function: u16, params: &[u8]) -> Option<BltRecord> {
    if params.len() < 22 {
        return None;
    }
    let mut reader = Reader::new(params);
    Some(BltRecord {
        function,
        raster_operation: reader.read_u32().ok()?,
        color_usage: Some(reader.read_u16().ok()?),
        source_height: Some(reader.read_i16().ok()?),
        source_width: Some(reader.read_i16().ok()?),
        source_y: reader.read_i16().ok()?,
        source_x: reader.read_i16().ok()?,
        height: reader.read_i16().ok()?,
        width: reader.read_i16().ok()?,
        destination_y: reader.read_i16().ok()?,
        destination_x: reader.read_i16().ok()?,
        reserved: 0,
        scan_count: None,
        start_scan: None,
        bitmap: params[22..].to_vec(),
    })
}

/// A parsed WMF metafile: its optional placeable header, its standard header
/// and its records.
#[derive(Debug, Clone, PartialEq)]
pub struct WmfDocument {
    placeable: Option<PlaceableHeader>,
    header: WmfHeader,
    records: Vec<WmfRecord>,
    trailing: Vec<u8>,
}

impl WmfDocument {
    /// Parses a WMF metafile from `data`, which may begin with a placeable
    /// header.
    ///
    /// Bytes that follow the `META_EOF` record are kept in
    /// [`WmfDocument::trailing`] rather than rejected; [`WmfDocument::parse_exact`]
    /// rejects them instead.
    pub fn parse(data: &[u8]) -> Result<Self, ParseError> {
        Self::parse_with(data, false)
    }

    /// Parses a WMF metafile and requires the input to end at `META_EOF`.
    pub fn parse_exact(data: &[u8]) -> Result<Self, ParseError> {
        Self::parse_with(data, true)
    }

    /// Walks the records, keeping or rejecting the bytes after `META_EOF`.
    fn parse_with(data: &[u8], exact: bool) -> Result<Self, ParseError> {
        if data.len() > MAX_INPUT_BYTES {
            return Err(ParseError::InputTooLarge {
                size: data.len(),
                limit: MAX_INPUT_BYTES,
            });
        }
        let (placeable, header_offset) = if data.len() >= 4 && peek_u32(data, 0)? == PLACEABLE_KEY {
            if data.len() < PLACEABLE_SIZE {
                return Err(ParseError::UnexpectedEof {
                    offset: 0,
                    needed: PLACEABLE_SIZE,
                    remaining: data.len(),
                });
            }
            (
                Some(PlaceableHeader::parse(&data[..PLACEABLE_SIZE])?),
                PLACEABLE_SIZE,
            )
        } else {
            (None, 0)
        };

        let header = WmfHeader::parse(data, header_offset)?;

        let mut records: Vec<WmfRecord> = Vec::new();
        let mut offset = header_offset + HEADER_SIZE;
        let mut ended = false;

        while offset < data.len() {
            if data.len() - offset < RECORD_HEADER_SIZE {
                return Err(ParseError::UnexpectedEof {
                    offset,
                    needed: RECORD_HEADER_SIZE,
                    remaining: data.len() - offset,
                });
            }
            let size_words = peek_u32(data, offset)?;
            let function = peek_u16(data, offset + 4)?;
            if size_words < 3 {
                return Err(ParseError::InvalidRecordSize {
                    offset,
                    record_type: u32::from(function),
                    size: size_words,
                });
            }
            let size_bytes = size_words
                .checked_mul(2)
                .ok_or(ParseError::InvalidRecordSize {
                    offset,
                    record_type: u32::from(function),
                    size: size_words,
                })?;
            let size_bytes =
                usize::try_from(size_bytes).map_err(|_| ParseError::InvalidRecordSize {
                    offset,
                    record_type: u32::from(function),
                    size: size_words,
                })?;
            let end = offset
                .checked_add(size_bytes)
                .ok_or(ParseError::UnexpectedEof {
                    offset,
                    needed: size_bytes,
                    remaining: data.len() - offset,
                })?;
            let params =
                data.get(offset + RECORD_HEADER_SIZE..end)
                    .ok_or(ParseError::UnexpectedEof {
                        offset,
                        needed: size_bytes,
                        remaining: data.len() - offset,
                    })?;

            let record = WmfRecord::decode(function, size_words, params);
            ended = matches!(record, WmfRecord::Eof(_));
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
            placeable,
            header,
            records,
            trailing: data[offset..].to_vec(),
        })
    }

    /// Bytes that follow the `META_EOF` record, usually padding.
    ///
    /// They are written back after the records, so a metafile that carries them
    /// still serializes to the bytes it was parsed from.
    pub fn trailing(&self) -> &[u8] {
        &self.trailing
    }

    /// The placeable header, when the metafile has one.
    pub fn placeable(&self) -> Option<&PlaceableHeader> {
        self.placeable.as_ref()
    }

    /// The standard `META_HEADER` record.
    pub fn header(&self) -> &WmfHeader {
        &self.header
    }

    /// Every record, including the closing `META_EOF`.
    pub fn records(&self) -> &[WmfRecord] {
        &self.records
    }

    /// Every record, mutably.
    pub fn records_mut(&mut self) -> &mut [WmfRecord] {
        &mut self.records
    }

    /// Number of records, including the closing `META_EOF`.
    pub fn record_count(&self) -> usize {
        self.records.len()
    }

    /// Writes the whole metafile: the headers it has, every record and any bytes
    /// that followed `META_EOF`.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        if let Some(placeable) = &self.placeable {
            placeable.write_to(out)?;
        }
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
