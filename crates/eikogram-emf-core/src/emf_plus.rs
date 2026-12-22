//! The EMF+ stream an EMF metafile carries in its `EMR_COMMENT_EMFPLUS`
//! records.
//!
//! EMF+ records are framed strictly, exactly as MS-EMFPLUS section 2.3
//! requires, but their bodies are decoded on demand: [`EmfPlusRecord`] keeps
//! the frame and its bytes, and [`EmfPlusRecord::body`] lends a typed view of
//! the drawing records whose payloads the model knows.

use std::io::{self, Write};

use crate::error::ParseError;
use crate::geom::{PointF, PointR, PointS, RectC, RectF};
use crate::reader::Reader;
use crate::writer::WriteExt;

/// `EmfPlusHeader`, the first record of an EMF+ stream.
pub const EMF_PLUS_HEADER: u16 = 0x4001;
/// `EmfPlusEndOfFile`, the last record of an EMF+ stream.
pub const EMF_PLUS_END_OF_FILE: u16 = 0x4002;
/// `EmfPlusComment`.
pub const EMF_PLUS_COMMENT: u16 = 0x4003;
/// `EmfPlusGetDC`, which hands playback back to the EMF records.
pub const EMF_PLUS_GET_DC: u16 = 0x4004;
/// `EmfPlusObject`.
pub const EMF_PLUS_OBJECT: u16 = 0x4008;
/// `EmfPlusClear`.
pub const EMF_PLUS_CLEAR: u16 = 0x4009;
/// `EmfPlusFillRects`.
pub const EMF_PLUS_FILL_RECTS: u16 = 0x400A;
/// `EmfPlusDrawRects`.
pub const EMF_PLUS_DRAW_RECTS: u16 = 0x400B;
/// `EmfPlusFillPolygon`.
pub const EMF_PLUS_FILL_POLYGON: u16 = 0x400C;
/// `EmfPlusDrawLines`.
pub const EMF_PLUS_DRAW_LINES: u16 = 0x400D;
/// `EmfPlusFillEllipse`.
pub const EMF_PLUS_FILL_ELLIPSE: u16 = 0x400E;
/// `EmfPlusDrawEllipse`.
pub const EMF_PLUS_DRAW_ELLIPSE: u16 = 0x400F;
/// `EmfPlusFillPie`.
pub const EMF_PLUS_FILL_PIE: u16 = 0x4010;
/// `EmfPlusDrawPie`.
pub const EMF_PLUS_DRAW_PIE: u16 = 0x4011;
/// `EmfPlusDrawArc`.
pub const EMF_PLUS_DRAW_ARC: u16 = 0x4012;
/// `EmfPlusFillPath`.
pub const EMF_PLUS_FILL_PATH: u16 = 0x4014;
/// `EmfPlusDrawPath`.
pub const EMF_PLUS_DRAW_PATH: u16 = 0x4015;
/// `EmfPlusFillClosedCurve`.
pub const EMF_PLUS_FILL_CLOSED_CURVE: u16 = 0x4016;
/// `EmfPlusDrawClosedCurve`.
pub const EMF_PLUS_DRAW_CLOSED_CURVE: u16 = 0x4017;
/// `EmfPlusDrawCurve`.
pub const EMF_PLUS_DRAW_CURVE: u16 = 0x4018;
/// `EmfPlusDrawBeziers`.
pub const EMF_PLUS_DRAW_BEZIERS: u16 = 0x4019;

/// Length of the type, flags, size and data-size fields of every EMF+ record.
pub const RECORD_HEADER_SIZE: usize = 12;

/// `EMF_PLUS_FLAGS_DUAL`: the header's D flag, which marks an EMF+ Dual
/// metafile.
pub const FLAG_DUAL: u16 = 0x0001;
/// The C flag, which selects the compressed point and rectangle forms.
pub const FLAG_COMPRESSED: u16 = 0x4000;
/// The P flag, which selects relative point coordinates.
pub const FLAG_RELATIVE: u16 = 0x0800;
/// The low byte of the flags, which holds an object-table index.
pub const FLAG_OBJECT_ID: u16 = 0x00FF;

/// Graphics signature an `EmfPlusHeader` version field must carry.
pub const GRAPHICS_SIGNATURE: u32 = 0x0DBC01;

/// The body an EMF+ record type decodes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmfPlusBodyKind {
    /// An `EmfPlusHeader` record body.
    Header,
    /// An `EmfPlusGetDC` record, which has no body.
    GetDc,
    /// An `EmfPlusEndOfFile` record, which has no body.
    EndOfFile,
    /// A point-array drawing record body.
    Points,
    /// A rectangle-array drawing record body.
    Rects,
    /// An `EmfPlusDrawCurve` record body.
    Curve,
    /// An ellipse record body, drawn or filled.
    Ellipse,
    /// An arc or pie record body, drawn or filled.
    Arc,
    /// A record type the model frames and names but does not decode.
    Undecoded,
}

/// One EMF+ record type the model knows by name, and the body it decodes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmfPlusRecordType {
    /// The record type code as it appears on the wire.
    pub code: u16,
    /// The record type name as spelled in MS-EMFPLUS.
    pub name: &'static str,
    /// The body the model decodes the record's data into.
    pub body: EmfPlusBodyKind,
}

/// Every EMF+ record type the model knows by name, in ascending type-code
/// order.
///
/// The table is the single description of what the stream decodes:
/// [`EmfPlusRecord::record_type_name`] and [`EmfPlusRecord::body`] both read it,
/// so a record type cannot be named here and forgotten in the decoder, or the
/// other way round.
pub const RECORD_TYPES: &[EmfPlusRecordType] = &[
    EmfPlusRecordType {
        code: EMF_PLUS_HEADER,
        name: "EmfPlusHeader",
        body: EmfPlusBodyKind::Header,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_END_OF_FILE,
        name: "EmfPlusEndOfFile",
        body: EmfPlusBodyKind::EndOfFile,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_COMMENT,
        name: "EmfPlusComment",
        body: EmfPlusBodyKind::Undecoded,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_GET_DC,
        name: "EmfPlusGetDC",
        body: EmfPlusBodyKind::GetDc,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_OBJECT,
        name: "EmfPlusObject",
        body: EmfPlusBodyKind::Undecoded,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_CLEAR,
        name: "EmfPlusClear",
        body: EmfPlusBodyKind::Undecoded,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_FILL_RECTS,
        name: "EmfPlusFillRects",
        body: EmfPlusBodyKind::Rects,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_DRAW_RECTS,
        name: "EmfPlusDrawRects",
        body: EmfPlusBodyKind::Rects,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_FILL_POLYGON,
        name: "EmfPlusFillPolygon",
        body: EmfPlusBodyKind::Points,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_DRAW_LINES,
        name: "EmfPlusDrawLines",
        body: EmfPlusBodyKind::Points,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_FILL_ELLIPSE,
        name: "EmfPlusFillEllipse",
        body: EmfPlusBodyKind::Ellipse,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_DRAW_ELLIPSE,
        name: "EmfPlusDrawEllipse",
        body: EmfPlusBodyKind::Ellipse,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_FILL_PIE,
        name: "EmfPlusFillPie",
        body: EmfPlusBodyKind::Arc,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_DRAW_PIE,
        name: "EmfPlusDrawPie",
        body: EmfPlusBodyKind::Arc,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_DRAW_ARC,
        name: "EmfPlusDrawArc",
        body: EmfPlusBodyKind::Arc,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_FILL_PATH,
        name: "EmfPlusFillPath",
        body: EmfPlusBodyKind::Undecoded,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_DRAW_PATH,
        name: "EmfPlusDrawPath",
        body: EmfPlusBodyKind::Undecoded,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_FILL_CLOSED_CURVE,
        name: "EmfPlusFillClosedCurve",
        body: EmfPlusBodyKind::Points,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_DRAW_CLOSED_CURVE,
        name: "EmfPlusDrawClosedCurve",
        body: EmfPlusBodyKind::Points,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_DRAW_CURVE,
        name: "EmfPlusDrawCurve",
        body: EmfPlusBodyKind::Curve,
    },
    EmfPlusRecordType {
        code: EMF_PLUS_DRAW_BEZIERS,
        name: "EmfPlusDrawBeziers",
        body: EmfPlusBodyKind::Points,
    },
];

impl EmfPlusRecordType {
    /// The record type with the given code, when the model knows it.
    pub fn with_code(code: u16) -> Option<Self> {
        RECORD_TYPES
            .iter()
            .copied()
            .find(|record_type| record_type.code == code)
    }
}

/// The `EmfPlusHeader` record body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EmfPlusHeader {
    /// Version field, whose high 20 bits hold the graphics signature.
    pub version: u32,
    /// Recording flags; bit 0 marks a video reference device.
    pub emf_plus_flags: u32,
    /// Horizontal resolution the metafile was recorded for, in pixels per inch.
    pub logical_dpi_x: u32,
    /// Vertical resolution the metafile was recorded for, in lines per inch.
    pub logical_dpi_y: u32,
    /// True when the header's D flag marks the metafile as EMF+ Dual.
    pub dual: bool,
}

impl EmfPlusHeader {
    /// The graphics version, from the low 12 bits of the version field.
    pub fn graphics_version(&self) -> u32 {
        self.version & 0x0FFF
    }

    /// The graphics signature, from the high 20 bits of the version field.
    pub fn graphics_signature(&self) -> u32 {
        self.version >> 12
    }

    /// True when the version field carries the signature the format requires.
    pub fn has_valid_signature(&self) -> bool {
        self.graphics_signature() == GRAPHICS_SIGNATURE
    }

    /// True when the metafile was recorded for a video display rather than a
    /// printer.
    pub fn video_display(&self) -> bool {
        self.emf_plus_flags & 0x0000_0001 != 0
    }
}

/// One EMF+ record: its 12-byte frame and the bytes that follow it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmfPlusRecord {
    record_type: u16,
    flags: u16,
    size: u32,
    data_size: u32,
    data: Vec<u8>,
}

impl EmfPlusRecord {
    /// Record type, which includes the record's category in its high bits.
    pub fn record_type(&self) -> u16 {
        self.record_type
    }

    /// Record type name as spelled in MS-EMFPLUS.
    ///
    /// A record type [`RECORD_TYPES`] does not name is reported as
    /// `EmfPlusUnknown`.
    pub fn record_type_name(&self) -> &'static str {
        EmfPlusRecordType::with_code(self.record_type).map_or("EmfPlusUnknown", |t| t.name)
    }

    /// The record's flags field.
    pub fn flags(&self) -> u16 {
        self.flags
    }

    /// Total record size in bytes, including the frame.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// Number of bytes of record-specific data.
    pub fn data_size(&self) -> u32 {
        self.data_size
    }

    /// The record-specific data.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// The object-table index in the low byte of the flags field.
    pub fn object_id(&self) -> u16 {
        self.flags & FLAG_OBJECT_ID
    }

    /// True when the record's C flag selects the compressed coordinate form.
    pub fn compressed(&self) -> bool {
        self.flags & FLAG_COMPRESSED != 0
    }

    /// True when the record's P flag selects relative point coordinates.
    pub fn relative(&self) -> bool {
        self.flags & FLAG_RELATIVE != 0
    }

    /// A typed view of the record's body.
    ///
    /// The body kinds come from [`RECORD_TYPES`]: a record type the table marks
    /// [`EmfPlusBodyKind::Undecoded`], and a record whose frame does not leave
    /// room for the fields its type calls for, both yield
    /// [`EmfPlusBody::Unknown`].
    pub fn body(&self) -> EmfPlusBody {
        let mut reader = Reader::new(&self.data);
        let kind = EmfPlusRecordType::with_code(self.record_type)
            .map_or(EmfPlusBodyKind::Undecoded, |record_type| record_type.body);
        let body = match kind {
            EmfPlusBodyKind::Header => read_header(self, &mut reader).map(EmfPlusBody::Header),
            EmfPlusBodyKind::GetDc => Some(EmfPlusBody::GetDc),
            EmfPlusBodyKind::EndOfFile => Some(EmfPlusBody::EndOfFile),
            EmfPlusBodyKind::Points => read_points(self, &mut reader).map(EmfPlusBody::Points),
            EmfPlusBodyKind::Rects => read_rects(self, &mut reader).map(EmfPlusBody::Rects),
            EmfPlusBodyKind::Curve => read_curve(self, &mut reader).map(EmfPlusBody::Curve),
            EmfPlusBodyKind::Ellipse => read_ellipse(self, &mut reader).map(EmfPlusBody::Ellipse),
            EmfPlusBodyKind::Arc => read_arc(self, &mut reader).map(EmfPlusBody::Arc),
            EmfPlusBodyKind::Undecoded => None,
        };
        body.unwrap_or(EmfPlusBody::Unknown)
    }

    /// Writes the record, including its 12-byte frame.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u16(self.record_type)?;
        out.put_u16(self.flags)?;
        out.put_u32(self.size)?;
        out.put_u32(self.data_size)?;
        out.put_bytes(&self.data)
    }
}

/// The decoded body of an EMF+ record.
#[derive(Debug, Clone, PartialEq)]
pub enum EmfPlusBody {
    /// An `EmfPlusHeader` record.
    Header(EmfPlusHeader),
    /// An `EmfPlusGetDC` record, which has no body.
    GetDc,
    /// An `EmfPlusEndOfFile` record, which has no body.
    EndOfFile,
    /// A point-array drawing record.
    Points(EmfPlusPoints),
    /// A rectangle-array drawing record.
    Rects(EmfPlusRects),
    /// An `EmfPlusDrawCurve` record.
    Curve(EmfPlusCurve),
    /// An ellipse record, drawn or filled.
    Ellipse(EmfPlusEllipse),
    /// An arc or pie record, drawn or filled.
    Arc(EmfPlusArc),
    /// A record whose body the model does not decode.
    Unknown,
}

/// A record that names an object and a run of points.
#[derive(Debug, Clone, PartialEq)]
pub struct EmfPlusPoints {
    /// Object-table index or colour, depending on the record's flags.
    pub object_id: u32,
    /// Number of points the record declares.
    pub count: u32,
    /// The points, in whichever of the three wire forms the flags select.
    pub points: EmfPlusPointData,
}

/// A record that names an object and a run of rectangles.
#[derive(Debug, Clone, PartialEq)]
pub struct EmfPlusRects {
    /// Object-table index or colour, depending on the record's flags.
    pub object_id: u32,
    /// Number of rectangles the record declares.
    pub count: u32,
    /// The rectangles, in whichever of the two wire forms the flags select.
    pub rects: EmfPlusRectData,
}

/// An `EmfPlusDrawCurve` record: spline parameters and their points.
#[derive(Debug, Clone, PartialEq)]
pub struct EmfPlusCurve {
    /// Object-table index of the pen.
    pub object_id: u32,
    /// How tightly the spline bends.
    pub tension: f32,
    /// Index of the point the spline starts at.
    pub offset: u32,
    /// Number of line segments in the spline.
    pub num_segments: u32,
    /// The points that remain after the fixed fields.
    pub points: EmfPlusPointData,
}

/// An ellipse record: an object and one bounding rectangle.
#[derive(Debug, Clone, PartialEq)]
pub struct EmfPlusEllipse {
    /// Object-table index or colour, depending on the record's flags.
    pub object_id: u32,
    /// The bounding box.
    pub rect: EmfPlusRect,
}

/// An arc or pie record: an object, two angles and one bounding rectangle.
#[derive(Debug, Clone, PartialEq)]
pub struct EmfPlusArc {
    /// Object-table index or colour, depending on the record's flags.
    pub object_id: u32,
    /// Angle between the x-axis and the starting point, in degrees.
    pub start_angle: f32,
    /// Extent of the arc, in degrees.
    pub sweep_angle: f32,
    /// The bounding box.
    pub rect: EmfPlusRect,
}

/// A point array in one of the three forms an EMF+ record can use.
#[derive(Debug, Clone, PartialEq)]
pub enum EmfPlusPointData {
    /// `EmfPlusPointR` pairs, selected by the P flag.
    Relative(Vec<PointR>),
    /// `EmfPlusPoint` pairs, selected by the C flag.
    Compressed(Vec<PointS>),
    /// `EmfPlusPointF` pairs, the uncompressed absolute form.
    Float(Vec<PointF>),
}

/// A rectangle array in one of the two forms an EMF+ record can use.
#[derive(Debug, Clone, PartialEq)]
pub enum EmfPlusRectData {
    /// `EmfPlusRect` values, selected by the C flag.
    Compressed(Vec<RectC>),
    /// `EmfPlusRectF` values, the uncompressed form.
    Float(Vec<RectF>),
}

/// One bounding rectangle in either of the two forms an EMF+ record can use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EmfPlusRect {
    /// An `EmfPlusRect`, selected by the C flag.
    Compressed(RectC),
    /// An `EmfPlusRectF`, the uncompressed form.
    Float(RectF),
}

impl EmfPlusRect {
    /// The rectangle as single-precision bounds.
    pub fn to_rect_f(&self) -> RectF {
        match *self {
            Self::Compressed(rect) => RectF {
                x: f32::from(rect.x),
                y: f32::from(rect.y),
                width: f32::from(rect.width),
                height: f32::from(rect.height),
            },
            Self::Float(rect) => rect,
        }
    }
}

/// Reads the four bytes that name an object before a record's variable data.
fn read_object_id(record: &EmfPlusRecord, reader: &mut Reader<'_>) -> Option<u32> {
    if record.data.len() < 4 {
        return None;
    }
    reader.read_u32().ok()
}

/// Reads an `EmfPlusHeader` body.
fn read_header(record: &EmfPlusRecord, reader: &mut Reader<'_>) -> Option<EmfPlusHeader> {
    if record.data.len() < 16 {
        return None;
    }
    Some(EmfPlusHeader {
        version: reader.read_u32().ok()?,
        emf_plus_flags: reader.read_u32().ok()?,
        logical_dpi_x: reader.read_u32().ok()?,
        logical_dpi_y: reader.read_u32().ok()?,
        dual: record.flags & FLAG_DUAL != 0,
    })
}

/// Reads the fixed part shared by the point-array records.
fn read_points(record: &EmfPlusRecord, reader: &mut Reader<'_>) -> Option<EmfPlusPoints> {
    let object_id = read_object_id(record, reader)?;
    let count = reader.read_u32().ok()?;
    let points = read_point_data(record, reader, count)?;
    Some(EmfPlusPoints {
        object_id,
        count,
        points,
    })
}

/// Reads a point array in the form the record's flags select.
fn read_point_data(
    record: &EmfPlusRecord,
    reader: &mut Reader<'_>,
    count: u32,
) -> Option<EmfPlusPointData> {
    let count = usize::try_from(count).ok()?;
    if record.relative() {
        read_values(reader, count, PointR::SIZE, PointR::read).map(EmfPlusPointData::Relative)
    } else if record.compressed() {
        read_values(reader, count, PointS::SIZE, PointS::read).map(EmfPlusPointData::Compressed)
    } else {
        read_values(reader, count, PointF::SIZE, PointF::read).map(EmfPlusPointData::Float)
    }
}

/// Reads the fixed part shared by the rectangle-array records.
fn read_rects(record: &EmfPlusRecord, reader: &mut Reader<'_>) -> Option<EmfPlusRects> {
    let object_id = read_object_id(record, reader)?;
    let count = reader.read_u32().ok()?;
    let count_usize = usize::try_from(count).ok()?;
    let rects = if record.compressed() {
        read_values(reader, count_usize, RectC::SIZE, RectC::read)
            .map(EmfPlusRectData::Compressed)?
    } else {
        read_values(reader, count_usize, RectF::SIZE, RectF::read).map(EmfPlusRectData::Float)?
    };
    Some(EmfPlusRects {
        object_id,
        count,
        rects,
    })
}

/// Reads an `EmfPlusDrawCurve` body.
///
/// The record states its segment count rather than its point count, so the
/// points are the whole multiples of one point that follow the fixed fields.
fn read_curve(record: &EmfPlusRecord, reader: &mut Reader<'_>) -> Option<EmfPlusCurve> {
    let object_id = read_object_id(record, reader)?;
    let tension = reader.read_f32().ok()?;
    let offset = reader.read_u32().ok()?;
    let num_segments = reader.read_u32().ok()?;
    let count = u32::try_from(reader.remaining() / point_size(record)).ok()?;
    let points = read_point_data(record, reader, count)?;
    Some(EmfPlusCurve {
        object_id,
        tension,
        offset,
        num_segments,
        points,
    })
}

/// Size of one point in the form the record's flags select.
fn point_size(record: &EmfPlusRecord) -> usize {
    if record.relative() {
        PointR::SIZE
    } else if record.compressed() {
        PointS::SIZE
    } else {
        PointF::SIZE
    }
}

/// Reads a rectangle in the form the record's flags select.
fn read_rect(record: &EmfPlusRecord, reader: &mut Reader<'_>) -> Option<EmfPlusRect> {
    if record.compressed() {
        RectC::read(reader).ok().map(EmfPlusRect::Compressed)
    } else {
        RectF::read(reader).ok().map(EmfPlusRect::Float)
    }
}

/// Reads an `EmfPlusDrawEllipse` or `EmfPlusFillEllipse` body.
fn read_ellipse(record: &EmfPlusRecord, reader: &mut Reader<'_>) -> Option<EmfPlusEllipse> {
    let object_id = read_object_id(record, reader)?;
    Some(EmfPlusEllipse {
        object_id,
        rect: read_rect(record, reader)?,
    })
}

/// Reads an arc or pie body.
fn read_arc(record: &EmfPlusRecord, reader: &mut Reader<'_>) -> Option<EmfPlusArc> {
    let object_id = read_object_id(record, reader)?;
    let start_angle = reader.read_f32().ok()?;
    let sweep_angle = reader.read_f32().ok()?;
    Some(EmfPlusArc {
        object_id,
        start_angle,
        sweep_angle,
        rect: read_rect(record, reader)?,
    })
}

/// Reads `count` values of `element_size` bytes, bounding the allocation by
/// the bytes that are actually left.
fn read_values<T>(
    reader: &mut Reader<'_>,
    count: usize,
    element_size: usize,
    mut read_one: impl FnMut(&mut Reader<'_>) -> Result<T, ParseError>,
) -> Option<Vec<T>> {
    let needed = count.checked_mul(element_size)?;
    if needed > reader.remaining() {
        return None;
    }
    let mut values = Vec::with_capacity(count);
    for _ in 0..count {
        values.push(read_one(reader).ok()?);
    }
    Some(values)
}

/// The EMF+ records carried by one EMF metafile, in the order the comments
/// that hold them appear.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EmfPlusStream {
    records: Vec<EmfPlusRecord>,
    framed_bytes: usize,
}

impl EmfPlusStream {
    /// An empty stream, used while the first comment is being read.
    pub(crate) fn empty() -> Self {
        Self::default()
    }

    /// Frames the EMF+ records of one `EMR_COMMENT_EMFPLUS` payload.
    ///
    /// A record that runs past the end of its comment is malformed rather than
    /// split, because MS-EMF section 2.3.3.2 requires whole EMF+ records inside
    /// each comment.
    pub(crate) fn extend_from_comment(&mut self, payload: &[u8]) -> Result<(), ParseError> {
        let base = self.framed_bytes;
        let mut offset = 0;
        while offset < payload.len() {
            let remaining = payload.len() - offset;
            if remaining < RECORD_HEADER_SIZE {
                return Err(ParseError::InvalidEmfPlus {
                    offset: base + offset,
                    reason: "the record header needs 12 bytes",
                });
            }
            let record_type = crate::reader::peek_u16(payload, offset)?;
            let flags = crate::reader::peek_u16(payload, offset + 2)?;
            let size = crate::reader::peek_u32(payload, offset + 4)?;
            let data_size = crate::reader::peek_u32(payload, offset + 8)?;
            if size < RECORD_HEADER_SIZE as u32 {
                return Err(ParseError::InvalidEmfPlus {
                    offset: base + offset,
                    reason: "the record size is below 12 bytes",
                });
            }
            if size % 4 != 0 {
                return Err(ParseError::InvalidEmfPlus {
                    offset: base + offset,
                    reason: "the record size is not a multiple of 4",
                });
            }
            if data_size > size - RECORD_HEADER_SIZE as u32 {
                return Err(ParseError::InvalidEmfPlus {
                    offset: base + offset,
                    reason: "the data size exceeds the record size",
                });
            }
            let size = size as usize;
            if size > remaining {
                return Err(ParseError::InvalidEmfPlus {
                    offset: base + offset,
                    reason: "the record runs past the end of its comment",
                });
            }
            let data = payload[offset + RECORD_HEADER_SIZE..offset + size].to_vec();
            self.records.push(EmfPlusRecord {
                record_type,
                flags,
                size: size as u32,
                data_size,
                data,
            });
            offset += size;
        }
        self.framed_bytes += offset;
        Ok(())
    }

    /// Every framed record, in stream order.
    pub fn records(&self) -> &[EmfPlusRecord] {
        &self.records
    }

    /// Number of framed records.
    pub fn record_count(&self) -> usize {
        self.records.len()
    }

    /// The stream's `EmfPlusHeader`, when the first record is one.
    pub fn header(&self) -> Option<EmfPlusHeader> {
        let first = self.records.first()?;
        if first.record_type != EMF_PLUS_HEADER {
            return None;
        }
        match first.body() {
            EmfPlusBody::Header(header) => Some(header),
            _ => None,
        }
    }

    /// True when the stream's header marks the metafile as EMF+ Dual, which
    /// means the EMF records alone also describe the graphics content.
    pub fn is_dual(&self) -> bool {
        self.header().is_some_and(|header| header.dual)
    }

    /// Concatenates the framed records back into an EMF+ byte stream.
    ///
    /// Writing into a `Vec<u8>` has no error path, and this method has no way
    /// to report one, so the sink's result is dropped deliberately.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        for record in &self.records {
            let _ = record.write_to(&mut bytes);
        }
        bytes
    }
}
