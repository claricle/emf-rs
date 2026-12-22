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
/// `META_SETPOLYFILLMODE`.
pub const META_SETPOLYFILLMODE: u16 = 0x0106;
/// `META_SETBKCOLOR`.
pub const META_SETBKCOLOR: u16 = 0x0201;
/// `META_SETWINDOWORG`.
pub const META_SETWINDOWORG: u16 = 0x020B;
/// `META_SETWINDOWEXT`.
pub const META_SETWINDOWEXT: u16 = 0x020C;
/// `META_SETVIEWPORTORG`.
pub const META_SETVIEWPORTORG: u16 = 0x020D;
/// `META_SETVIEWPORTEXT`.
pub const META_SETVIEWPORTEXT: u16 = 0x020E;
/// `META_LINETO`.
pub const META_LINETO: u16 = 0x0213;
/// `META_MOVETO`.
pub const META_MOVETO: u16 = 0x0214;
/// `META_SELECTOBJECT`.
pub const META_SELECTOBJECT: u16 = 0x012D;
/// `META_POLYGON`.
pub const META_POLYGON: u16 = 0x0324;
/// `META_POLYLINE`.
pub const META_POLYLINE: u16 = 0x0325;
/// `META_INTERSECTCLIPRECT`.
pub const META_INTERSECTCLIPRECT: u16 = 0x0416;
/// `META_ELLIPSE`.
pub const META_ELLIPSE: u16 = 0x0418;
/// `META_RECTANGLE`.
pub const META_RECTANGLE: u16 = 0x041B;
/// `META_ROUNDRECT`.
pub const META_ROUNDRECT: u16 = 0x041C;
/// `META_SETPIXEL`.
pub const META_SETPIXEL: u16 = 0x041F;
/// `META_POLYPOLYGON`.
pub const META_POLYPOLYGON: u16 = 0x0538;
/// `META_DELETEOBJECT`.
pub const META_DELETEOBJECT: u16 = 0x01F0;
/// `META_CREATEPENINDIRECT`.
pub const META_CREATEPENINDIRECT: u16 = 0x01FA;
/// `META_CREATEBRUSHINDIRECT`.
pub const META_CREATEBRUSHINDIRECT: u16 = 0x02FC;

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
    SetBkMode => META_SETBKMODE, "META_SETBKMODE", read_mode;
    SetMapMode => META_SETMAPMODE, "META_SETMAPMODE", read_mode;
    SetRop2 => META_SETROP2, "META_SETROP2", read_mode;
    SetPolyFillMode => META_SETPOLYFILLMODE, "META_SETPOLYFILLMODE", read_mode;
    SelectObject => META_SELECTOBJECT, "META_SELECTOBJECT", read_object;
    DeleteObject => META_DELETEOBJECT, "META_DELETEOBJECT", read_object;
    CreatePenIndirect => META_CREATEPENINDIRECT, "META_CREATEPENINDIRECT", read_pen;
    SetBkColor => META_SETBKCOLOR, "META_SETBKCOLOR", read_color;
    SetWindowOrg => META_SETWINDOWORG, "META_SETWINDOWORG", read_point;
    SetWindowExt => META_SETWINDOWEXT, "META_SETWINDOWEXT", read_size;
    SetViewportOrg => META_SETVIEWPORTORG, "META_SETVIEWPORTORG", read_point;
    SetViewportExt => META_SETVIEWPORTEXT, "META_SETVIEWPORTEXT", read_size;
    LineTo => META_LINETO, "META_LINETO", read_point;
    MoveTo => META_MOVETO, "META_MOVETO", read_point;
    CreateBrushIndirect => META_CREATEBRUSHINDIRECT, "META_CREATEBRUSHINDIRECT", read_brush;
    Polygon => META_POLYGON, "META_POLYGON", read_poly;
    Polyline => META_POLYLINE, "META_POLYLINE", read_poly;
    IntersectClipRect => META_INTERSECTCLIPRECT, "META_INTERSECTCLIPRECT", read_rect;
    Ellipse => META_ELLIPSE, "META_ELLIPSE", read_rect;
    Rectangle => META_RECTANGLE, "META_RECTANGLE", read_rect;
    RoundRect => META_ROUNDRECT, "META_ROUNDRECT", read_round_rect;
    SetPixel => META_SETPIXEL, "META_SETPIXEL", read_set_pixel;
    PolyPolygon => META_POLYPOLYGON, "META_POLYPOLYGON", read_poly_polygon;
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
