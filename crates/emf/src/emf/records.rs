use std::io::{self, Write};

use crate::geom::{
    ColorRef, LogBrushEx, LogPaletteEntry, LogPen, PointL, PointS, RectL, SizeL, XForm,
};
use crate::reader::Reader;
use crate::record::Record;
use crate::writer::WriteExt;

/// Payload of an EMF record the model decodes.
///
/// Implement this trait and add one row to the `emf_records!` table to teach the model
/// a new record type; everything else about decoding, naming and serializing
/// the record follows from the table.
pub trait EmfPayload: Sized {
    /// Decodes the payload from the bytes that follow the record header.
    ///
    /// Returning `None` keeps the record as a [`Record`] instead, so a payload
    /// that does not match its layout never fails the parse.
    fn decode(payload: &[u8]) -> Option<Self>;

    /// Encodes the payload.
    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()>;

    /// Encoded length, which the record size field is derived from.
    fn encoded_len(&self) -> usize;
}

/// Reads `count` values of `element_size` bytes each, bounded by `payload`.
///
/// The bound is checked before any allocation, so a corrupt count cannot make
/// the decoder reserve memory it cannot fill.
fn read_array<T>(
    reader: &mut Reader<'_>,
    count: u32,
    element_size: usize,
    mut read_one: impl FnMut(&mut Reader<'_>) -> Result<T, crate::error::ParseError>,
) -> Option<Vec<T>> {
    let count = usize::try_from(count).ok()?;
    let needed = count.checked_mul(element_size)?;
    if needed > reader.remaining() {
        return None;
    }
    let mut values = Vec::with_capacity(count);
    for _ in 0..count {
        match read_one(reader) {
            Ok(value) => values.push(value),
            Err(_) => return None,
        }
    }
    Some(values)
}

/// An empty record: the type and size fields carry all of its meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EmptyRecord;

/// A record whose only payload field is one 32-bit point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PointRecord {
    /// The point the record names.
    pub point: PointL,
}

/// A record whose only payload field is one 32-bit extent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SizeRecord {
    /// The extent the record names.
    pub size: SizeL,
}

/// A record whose only payload field is one 32-bit rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RectRecord {
    /// The rectangle the record names: a bounding box for drawing records, a
    /// clip rectangle for clipping records.
    pub rect: RectL,
}

/// A rounded rectangle: a bounding box plus the corner ellipse size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RoundRectRecord {
    /// Bounding rectangle.
    pub rect: RectL,
    /// Width and height of the ellipse that draws the corners.
    pub corner: SizeL,
}

/// An arc-like record: a bounding box plus the segment endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ArcRecord {
    /// Bounding rectangle of the ellipse.
    pub rect: RectL,
    /// First endpoint, in logical units.
    pub start: PointL,
    /// Second endpoint, in logical units.
    pub end: PointL,
}

/// EMR_ANGLEARC: a centre, a radius and two angles in degrees.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AngleArcRecord {
    /// Centre of the circle.
    pub center: PointL,
    /// Radius, in logical units.
    pub radius: u32,
    /// Start angle, in degrees.
    pub start_angle: f32,
    /// Sweep angle, in degrees.
    pub sweep_angle: f32,
}

/// EMR_SETPIXELV: one pixel position and its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SetPixelRecord {
    /// Pixel position, in logical units.
    pub point: PointL,
    /// Pixel colour.
    pub color: ColorRef,
}

/// A record whose only payload field is one colour reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ColorRecord {
    /// The colour the record sets.
    pub color: ColorRef,
}

/// A record whose only payload field is one 32-bit mode or flag value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModeRecord {
    /// Mode or flag value, an enumeration value of the record's own type.
    pub value: u32,
}

/// A record whose only payload field is one 32-bit floating-point value.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FloatRecord {
    /// The floating-point value the record sets.
    pub value: f32,
}

/// A record whose only payload field is one unsigned object-table handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HandleRecord {
    /// Object-table index, or a stock-object index for select records.
    pub handle: u32,
}

/// A record whose only payload field is one signed 32-bit value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IntRecord {
    /// The signed value the record carries.
    pub value: i32,
}

/// A record with a bounding box and an array of 32-bit points.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PointsRecord {
    /// Smallest rectangle that encloses the points.
    pub bounds: RectL,
    /// Points, in logical units.
    pub points: Vec<PointL>,
    /// Bytes after the point array, usually alignment padding.
    pub tail: Vec<u8>,
}

/// A record with a bounding box and an array of 16-bit points.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Points16Record {
    /// Smallest rectangle that encloses the points.
    pub bounds: RectL,
    /// Points, in logical units.
    pub points: Vec<PointS>,
    /// Bytes after the point array, usually alignment padding.
    pub tail: Vec<u8>,
}

/// A record with a bounding box, per-polygon point counts and 32-bit points.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PolyPolygonRecord {
    /// Smallest rectangle that encloses every polygon.
    pub bounds: RectL,
    /// Number of points in each polygon.
    pub counts: Vec<u32>,
    /// Points of all polygons, in logical units.
    pub points: Vec<PointL>,
    /// Bytes after the point array, usually alignment padding.
    pub tail: Vec<u8>,
}

/// A record with a bounding box, per-polygon point counts and 16-bit points.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PolyPolygon16Record {
    /// Smallest rectangle that encloses every polygon.
    pub bounds: RectL,
    /// Number of points in each polygon.
    pub counts: Vec<u32>,
    /// Points of all polygons, in logical units.
    pub points: Vec<PointS>,
    /// Bytes after the point array, usually alignment padding.
    pub tail: Vec<u8>,
}

/// A record that scales one axis pair by a numerator and a denominator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScaleRecord {
    /// Horizontal multiplicand.
    pub x_num: i32,
    /// Horizontal divisor.
    pub x_denom: i32,
    /// Vertical multiplicand.
    pub y_num: i32,
    /// Vertical divisor.
    pub y_denom: i32,
}

/// EMR_SETWORLDTRANSFORM: a whole world-space to page-space transform.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TransformRecord {
    /// The transform to set.
    pub transform: XForm,
}

/// EMR_MODIFYWORLDTRANSFORM: a transform and how to combine it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ModifyTransformRecord {
    /// The transform to combine with the current one.
    pub transform: XForm,
    /// A value of the `ModifyWorldTransformMode` enumeration.
    pub mode: u32,
}

/// EMR_CREATEPEN: an object-table index and a logical pen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CreatePenRecord {
    /// Object-table index the pen occupies.
    pub pen_handle: u32,
    /// The pen definition.
    pub pen: LogPen,
}

/// EMR_CREATEBRUSHINDIRECT: an object-table index and a logical brush.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CreateBrushRecord {
    /// Object-table index the brush occupies.
    pub brush_handle: u32,
    /// The brush definition.
    pub brush: LogBrushEx,
}

/// EMR_CREATEPALETTE: an object-table index and a logical palette.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CreatePaletteRecord {
    /// Object-table index the palette occupies.
    pub palette_handle: u32,
    /// Palette version, `0x0300`.
    pub version: u16,
    /// Palette entries.
    pub entries: Vec<LogPaletteEntry>,
    /// Bytes after the entry array.
    pub tail: Vec<u8>,
}

/// EMR_SETPALETTEENTRIES: a run of entries to write into a palette.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SetPaletteEntriesRecord {
    /// Object-table index of the palette.
    pub palette_handle: u32,
    /// Index of the first entry to replace.
    pub start: u32,
    /// Entries to write.
    pub entries: Vec<LogPaletteEntry>,
    /// Bytes after the entry array.
    pub tail: Vec<u8>,
}

/// EMR_RESIZEPALETTE: a palette and its new entry count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResizePaletteRecord {
    /// Object-table index of the palette.
    pub palette_handle: u32,
    /// Number of entries after the resize.
    pub count: u32,
}

/// EMR_FILLRGN and EMR_PAINTRGN: a region plus the brush to apply to it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BrushedRegionRecord {
    /// Bounding rectangle of the region.
    pub bounds: RectL,
    /// Length of `data`, in bytes.
    pub data_size: u32,
    /// Object-table index of the brush.
    pub brush_handle: u32,
    /// Region data, a `RegionData` object kept verbatim.
    pub data: Vec<u8>,
    /// Bytes after the region data.
    pub tail: Vec<u8>,
}

/// EMR_FRAMERGN: a region, a brush and the frame stroke sizes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FrameRegionRecord {
    /// Bounding rectangle of the region.
    pub bounds: RectL,
    /// Length of `data`, in bytes.
    pub data_size: u32,
    /// Object-table index of the brush.
    pub brush_handle: u32,
    /// Width of the vertical strokes, in logical units.
    pub width: i32,
    /// Height of the horizontal strokes, in logical units.
    pub height: i32,
    /// Region data, a `RegionData` object kept verbatim.
    pub data: Vec<u8>,
    /// Bytes after the region data.
    pub tail: Vec<u8>,
}

/// EMR_INVERTRGN: a region to invert.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InvertRegionRecord {
    /// Bounding rectangle of the region.
    pub bounds: RectL,
    /// Length of `data`, in bytes.
    pub data_size: u32,
    /// Region data, a `RegionData` object kept verbatim.
    pub data: Vec<u8>,
    /// Bytes after the region data.
    pub tail: Vec<u8>,
}

/// EMR_SELECTCLIPPATH: how to combine the clipping region with the current
/// path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SelectClipPathRecord {
    /// A value of the `RegionMode` enumeration.
    pub region_mode: u32,
}

/// EMR_COMMENT: an arbitrary private or public comment payload.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommentRecord {
    /// Length of `data`, in bytes, as declared by `DataSize`.
    pub data_size: u32,
    /// Comment data, which begins with a comment identifier for the public
    /// comment kinds.
    pub data: Vec<u8>,
    /// Alignment padding after the comment data.
    pub tail: Vec<u8>,
}

impl CommentRecord {
    /// Comment identifier, when at least four bytes of data are present.
    ///
    /// `EMF_PLUS_IDENTIFIER` marks an `EMR_COMMENT_EMFPLUS` record, whose data
    /// after the identifier is a run of EMF+ records.
    pub fn identifier(&self) -> Option<u32> {
        let bytes = self.data.get(..4)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// The embedded EMF+ records, when this is an `EMR_COMMENT_EMFPLUS`.
    pub fn emf_plus_data(&self) -> Option<&[u8]> {
        if self.identifier()? == crate::emf::EMF_PLUS_IDENTIFIER {
            self.data.get(4..)
        } else {
            None
        }
    }
}

/// EMR_BITBLT: a block transfer, without the source bitmap interpretation.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BitBltRecord {
    /// Destination bounding rectangle, in logical coordinates.
    pub bounds: RectL,
    /// Left edge of the destination, in logical units.
    pub x_dest: i32,
    /// Top edge of the destination, in logical units.
    pub y_dest: i32,
    /// Width of the destination, in logical units.
    pub cx_dest: i32,
    /// Height of the destination, in logical units.
    pub cy_dest: i32,
    /// Raster operation code.
    pub raster_operation: u32,
    /// Left edge of the source, in logical units.
    pub x_src: i32,
    /// Top edge of the source, in logical units.
    pub y_src: i32,
    /// World-space to page-space transform for the source.
    pub source_transform: XForm,
    /// Background colour of the source.
    pub background_color: ColorRef,
    /// How to interpret the source colour table, a `DIBColors` value.
    pub usage_src: u32,
    /// Offset of the source bitmap header from the record start.
    pub off_bmi_src: u32,
    /// Size of the source bitmap header, in bytes.
    pub cb_bmi_src: u32,
    /// Offset of the source bitmap bits from the record start.
    pub off_bits_src: u32,
    /// Size of the source bitmap bits, in bytes.
    pub cb_bits_src: u32,
    /// Everything after the fixed fields: the bitmap buffer and padding.
    pub tail: Vec<u8>,
}

/// EMR_STRETCHBLT: a block transfer that scales, with the same fixed fields as
/// [`BitBltRecord`] plus the source extent.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StretchBltRecord {
    /// Destination bounding rectangle, in logical coordinates.
    pub bounds: RectL,
    /// Left edge of the destination, in logical units.
    pub x_dest: i32,
    /// Top edge of the destination, in logical units.
    pub y_dest: i32,
    /// Width of the destination, in logical units.
    pub cx_dest: i32,
    /// Height of the destination, in logical units.
    pub cy_dest: i32,
    /// Raster operation code.
    pub raster_operation: u32,
    /// Left edge of the source, in logical units.
    pub x_src: i32,
    /// Top edge of the source, in logical units.
    pub y_src: i32,
    /// World-space to page-space transform for the source.
    pub source_transform: XForm,
    /// Background colour of the source.
    pub background_color: ColorRef,
    /// How to interpret the source colour table, a `DIBColors` value.
    pub usage_src: u32,
    /// Offset of the source bitmap header from the record start.
    pub off_bmi_src: u32,
    /// Size of the source bitmap header, in bytes.
    pub cb_bmi_src: u32,
    /// Offset of the source bitmap bits from the record start.
    pub off_bits_src: u32,
    /// Size of the source bitmap bits, in bytes.
    pub cb_bits_src: u32,
    /// Width of the source, in logical units.
    pub cx_src: i32,
    /// Height of the source, in logical units.
    pub cy_src: i32,
    /// Everything after the fixed fields: the bitmap buffer and padding.
    pub tail: Vec<u8>,
}

/// EMR_CREATEMONOBRUSH and EMR_CREATEDIBPATTERNBRUSHPT: a pattern brush whose
/// packed DIB follows the fixed fields.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DibBrushRecord {
    /// Object-table index the brush occupies.
    pub brush_handle: u32,
    /// How to interpret the colour table, a `DIBColors` value.
    pub usage: u32,
    /// Offset of the DIB header from the record start.
    pub off_bmi: u32,
    /// Size of the DIB header, in bytes.
    pub cb_bmi: u32,
    /// Offset of the DIB bits from the record start.
    pub off_bits: u32,
    /// Size of the DIB bits, in bytes.
    pub cb_bits: u32,
    /// Everything after the fixed fields: the DIB and padding.
    pub tail: Vec<u8>,
}

/// EMR_EXTCREATEPEN: an extended pen whose optional line-style array and DIB
/// follow the fixed fields.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExtCreatePenRecord {
    /// Object-table index the pen occupies.
    pub pen_handle: u32,
    /// Offset of the DIB header from the record start.
    pub off_bmi: u32,
    /// Size of the DIB header, in bytes.
    pub cb_bmi: u32,
    /// Offset of the DIB bits from the record start.
    pub off_bits: u32,
    /// Size of the DIB bits, in bytes.
    pub cb_bits: u32,
    /// Everything after the fixed fields: the extended pen and any DIB.
    pub tail: Vec<u8>,
}

/// EMR_EOF: the palette the metafile leaves selected, and its own size again.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EofRecord {
    /// Number of palette entries the record carries.
    pub palette_entry_count: u32,
    /// Offset of the palette entries from the record start.
    pub off_palette_entries: u32,
    /// Bytes between the fixed fields and `size_last`, which hold the palette.
    pub palette_buffer: Vec<u8>,
    /// The record size, repeated as the last field of the metafile.
    pub size_last: u32,
}

impl EofRecord {
    /// Decodes the palette entries named by `palette_entry_count`.
    ///
    /// Entries that fall outside the record are omitted, so a corrupt count
    /// yields a short list instead of an error.
    pub fn palette_entries(&self) -> Vec<LogPaletteEntry> {
        let offset = usize::try_from(self.off_palette_entries)
            .ok()
            .map(|value| value.saturating_sub(8))
            .unwrap_or(0);
        let Some(body) = self.palette_buffer.get(offset..) else {
            return Vec::new();
        };
        let count = usize::try_from(self.palette_entry_count)
            .ok()
            .unwrap_or(0)
            .min(body.len() / LogPaletteEntry::SIZE);
        let mut reader = Reader::new(body);
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            match LogPaletteEntry::read(&mut reader) {
                Ok(entry) => entries.push(entry),
                Err(_) => break,
            }
        }
        entries
    }
}

/// Splits a payload into `head` bytes and the rest.
fn split_head(payload: &[u8], head: usize) -> Option<(&[u8], &[u8])> {
    if payload.len() < head {
        return None;
    }
    payload.split_at_checked(head)
}

impl EmfPayload for EmptyRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.is_empty() {
            Some(Self)
        } else {
            None
        }
    }

    fn encode<W: Write>(&self, _out: &mut W) -> io::Result<()> {
        Ok(())
    }

    fn encoded_len(&self) -> usize {
        0
    }
}

impl EmfPayload for PointRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != PointL::SIZE {
            return None;
        }
        Some(Self {
            point: PointL::read(&mut Reader::new(payload)).ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.point.write_to(out)
    }

    fn encoded_len(&self) -> usize {
        PointL::SIZE
    }
}

impl EmfPayload for SizeRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != SizeL::SIZE {
            return None;
        }
        Some(Self {
            size: SizeL::read(&mut Reader::new(payload)).ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.size.write_to(out)
    }

    fn encoded_len(&self) -> usize {
        SizeL::SIZE
    }
}

impl EmfPayload for RectRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != RectL::SIZE {
            return None;
        }
        Some(Self {
            rect: RectL::read(&mut Reader::new(payload)).ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.rect.write_to(out)
    }

    fn encoded_len(&self) -> usize {
        RectL::SIZE
    }
}

impl EmfPayload for RoundRectRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        let mut reader = Reader::new(payload);
        if payload.len() != RectL::SIZE + SizeL::SIZE {
            return None;
        }
        Some(Self {
            rect: RectL::read(&mut reader).ok()?,
            corner: SizeL::read(&mut reader).ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.rect.write_to(out)?;
        self.corner.write_to(out)
    }

    fn encoded_len(&self) -> usize {
        RectL::SIZE + SizeL::SIZE
    }
}

impl EmfPayload for ArcRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        const SIZE: usize = RectL::SIZE + 2 * PointL::SIZE;
        if payload.len() != SIZE {
            return None;
        }
        let mut reader = Reader::new(payload);
        Some(Self {
            rect: RectL::read(&mut reader).ok()?,
            start: PointL::read(&mut reader).ok()?,
            end: PointL::read(&mut reader).ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.rect.write_to(out)?;
        self.start.write_to(out)?;
        self.end.write_to(out)
    }

    fn encoded_len(&self) -> usize {
        RectL::SIZE + 2 * PointL::SIZE
    }
}

impl EmfPayload for AngleArcRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != PointL::SIZE + 12 {
            return None;
        }
        let mut reader = Reader::new(payload);
        Some(Self {
            center: PointL::read(&mut reader).ok()?,
            radius: reader.read_u32().ok()?,
            start_angle: reader.read_f32().ok()?,
            sweep_angle: reader.read_f32().ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.center.write_to(out)?;
        out.put_u32(self.radius)?;
        out.put_f32(self.start_angle)?;
        out.put_f32(self.sweep_angle)
    }

    fn encoded_len(&self) -> usize {
        PointL::SIZE + 12
    }
}

impl EmfPayload for SetPixelRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != PointL::SIZE + ColorRef::SIZE {
            return None;
        }
        let mut reader = Reader::new(payload);
        Some(Self {
            point: PointL::read(&mut reader).ok()?,
            color: ColorRef::read(&mut reader).ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.point.write_to(out)?;
        self.color.write_to(out)
    }

    fn encoded_len(&self) -> usize {
        PointL::SIZE + ColorRef::SIZE
    }
}

impl EmfPayload for ColorRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != ColorRef::SIZE {
            return None;
        }
        Some(Self {
            color: ColorRef::read(&mut Reader::new(payload)).ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.color.write_to(out)
    }

    fn encoded_len(&self) -> usize {
        ColorRef::SIZE
    }
}

impl EmfPayload for ModeRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != 4 {
            return None;
        }
        Some(Self {
            value: Reader::new(payload).read_u32().ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.value)
    }

    fn encoded_len(&self) -> usize {
        4
    }
}

impl EmfPayload for FloatRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != 4 {
            return None;
        }
        Some(Self {
            value: Reader::new(payload).read_f32().ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_f32(self.value)
    }

    fn encoded_len(&self) -> usize {
        4
    }
}

impl EmfPayload for HandleRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != 4 {
            return None;
        }
        Some(Self {
            handle: Reader::new(payload).read_u32().ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.handle)
    }

    fn encoded_len(&self) -> usize {
        4
    }
}

impl EmfPayload for IntRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != 4 {
            return None;
        }
        Some(Self {
            value: Reader::new(payload).read_i32().ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_i32(self.value)
    }

    fn encoded_len(&self) -> usize {
        4
    }
}

impl EmfPayload for PointsRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        const HEAD: usize = RectL::SIZE + 4;
        let (head, _) = split_head(payload, HEAD)?;
        let mut reader = Reader::new(head);
        let bounds = RectL::read(&mut reader).ok()?;
        let count = reader.read_u32().ok()?;
        let mut reader = Reader::new(&payload[HEAD..]);
        let points = read_array(&mut reader, count, PointL::SIZE, PointL::read)?;
        let tail = payload[HEAD + points.len() * PointL::SIZE..].to_vec();
        Some(Self {
            bounds,
            points,
            tail,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.bounds.write_to(out)?;
        out.put_u32(self.points.len() as u32)?;
        for point in &self.points {
            point.write_to(out)?;
        }
        out.put_bytes(&self.tail)
    }

    fn encoded_len(&self) -> usize {
        RectL::SIZE + 4 + self.points.len() * PointL::SIZE + self.tail.len()
    }
}

impl EmfPayload for Points16Record {
    fn decode(payload: &[u8]) -> Option<Self> {
        const HEAD: usize = RectL::SIZE + 4;
        let (head, _) = split_head(payload, HEAD)?;
        let mut reader = Reader::new(head);
        let bounds = RectL::read(&mut reader).ok()?;
        let count = reader.read_u32().ok()?;
        let mut reader = Reader::new(&payload[HEAD..]);
        let points = read_array(&mut reader, count, PointS::SIZE, PointS::read)?;
        let tail = payload[HEAD + points.len() * PointS::SIZE..].to_vec();
        Some(Self {
            bounds,
            points,
            tail,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.bounds.write_to(out)?;
        out.put_u32(self.points.len() as u32)?;
        for point in &self.points {
            point.write_to(out)?;
        }
        out.put_bytes(&self.tail)
    }

    fn encoded_len(&self) -> usize {
        RectL::SIZE + 4 + self.points.len() * PointS::SIZE + self.tail.len()
    }
}

macro_rules! poly_polygon_payload {
    ($record:ident, $point:ty) => {
        impl EmfPayload for $record {
            fn decode(payload: &[u8]) -> Option<Self> {
                const HEAD: usize = RectL::SIZE + 8;
                let (head, _) = split_head(payload, HEAD)?;
                let mut reader = Reader::new(head);
                let bounds = RectL::read(&mut reader).ok()?;
                let polygon_count = reader.read_u32().ok()?;
                let total_count = reader.read_u32().ok()?;
                let mut reader = Reader::new(&payload[HEAD..]);
                let counts = read_array(&mut reader, polygon_count, 4, |r| r.read_u32())?;
                let points = read_array(&mut reader, total_count, <$point>::SIZE, |r| {
                    <$point>::read(r)
                })?;
                let used = counts.len() * 4 + points.len() * <$point>::SIZE;
                let tail = payload[HEAD + used..].to_vec();
                Some(Self {
                    bounds,
                    counts,
                    points,
                    tail,
                })
            }

            fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
                self.bounds.write_to(out)?;
                out.put_u32(self.counts.len() as u32)?;
                out.put_u32(self.points.len() as u32)?;
                for count in &self.counts {
                    out.put_u32(*count)?;
                }
                for point in &self.points {
                    point.write_to(out)?;
                }
                out.put_bytes(&self.tail)
            }

            fn encoded_len(&self) -> usize {
                RectL::SIZE
                    + 8
                    + self.counts.len() * 4
                    + self.points.len() * <$point>::SIZE
                    + self.tail.len()
            }
        }
    };
}

poly_polygon_payload!(PolyPolygonRecord, PointL);
poly_polygon_payload!(PolyPolygon16Record, PointS);

impl EmfPayload for ScaleRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != 16 {
            return None;
        }
        let mut reader = Reader::new(payload);
        Some(Self {
            x_num: reader.read_i32().ok()?,
            x_denom: reader.read_i32().ok()?,
            y_num: reader.read_i32().ok()?,
            y_denom: reader.read_i32().ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_i32(self.x_num)?;
        out.put_i32(self.x_denom)?;
        out.put_i32(self.y_num)?;
        out.put_i32(self.y_denom)
    }

    fn encoded_len(&self) -> usize {
        16
    }
}

impl EmfPayload for TransformRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != XForm::SIZE {
            return None;
        }
        Some(Self {
            transform: XForm::read(&mut Reader::new(payload)).ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.transform.write_to(out)
    }

    fn encoded_len(&self) -> usize {
        XForm::SIZE
    }
}

impl EmfPayload for ModifyTransformRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != XForm::SIZE + 4 {
            return None;
        }
        let mut reader = Reader::new(payload);
        Some(Self {
            transform: XForm::read(&mut reader).ok()?,
            mode: reader.read_u32().ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.transform.write_to(out)?;
        out.put_u32(self.mode)
    }

    fn encoded_len(&self) -> usize {
        XForm::SIZE + 4
    }
}

impl EmfPayload for CreatePenRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != 4 + LogPen::SIZE {
            return None;
        }
        let mut reader = Reader::new(payload);
        Some(Self {
            pen_handle: reader.read_u32().ok()?,
            pen: LogPen::read(&mut reader).ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.pen_handle)?;
        self.pen.write_to(out)
    }

    fn encoded_len(&self) -> usize {
        4 + LogPen::SIZE
    }
}

impl EmfPayload for CreateBrushRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != 4 + LogBrushEx::SIZE {
            return None;
        }
        let mut reader = Reader::new(payload);
        Some(Self {
            brush_handle: reader.read_u32().ok()?,
            brush: LogBrushEx::read(&mut reader).ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.brush_handle)?;
        self.brush.write_to(out)
    }

    fn encoded_len(&self) -> usize {
        4 + LogBrushEx::SIZE
    }
}

impl EmfPayload for CreatePaletteRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        const HEAD: usize = 8;
        let (head, _) = split_head(payload, HEAD)?;
        let mut reader = Reader::new(head);
        let palette_handle = reader.read_u32().ok()?;
        let version = reader.read_u16().ok()?;
        let count = reader.read_u16().ok()?;
        let mut reader = Reader::new(&payload[HEAD..]);
        let entries = read_array(
            &mut reader,
            u32::from(count),
            LogPaletteEntry::SIZE,
            LogPaletteEntry::read,
        )?;
        let tail = payload[HEAD + entries.len() * LogPaletteEntry::SIZE..].to_vec();
        Some(Self {
            palette_handle,
            version,
            entries,
            tail,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.palette_handle)?;
        out.put_u16(self.version)?;
        out.put_u16(self.entries.len() as u16)?;
        for entry in &self.entries {
            entry.write_to(out)?;
        }
        out.put_bytes(&self.tail)
    }

    fn encoded_len(&self) -> usize {
        8 + self.entries.len() * LogPaletteEntry::SIZE + self.tail.len()
    }
}

impl EmfPayload for SetPaletteEntriesRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        const HEAD: usize = 12;
        let (head, _) = split_head(payload, HEAD)?;
        let mut reader = Reader::new(head);
        let palette_handle = reader.read_u32().ok()?;
        let start = reader.read_u32().ok()?;
        let count = reader.read_u32().ok()?;
        let mut reader = Reader::new(&payload[HEAD..]);
        let entries = read_array(
            &mut reader,
            count,
            LogPaletteEntry::SIZE,
            LogPaletteEntry::read,
        )?;
        let tail = payload[HEAD + entries.len() * LogPaletteEntry::SIZE..].to_vec();
        Some(Self {
            palette_handle,
            start,
            entries,
            tail,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.palette_handle)?;
        out.put_u32(self.start)?;
        out.put_u32(self.entries.len() as u32)?;
        for entry in &self.entries {
            entry.write_to(out)?;
        }
        out.put_bytes(&self.tail)
    }

    fn encoded_len(&self) -> usize {
        12 + self.entries.len() * LogPaletteEntry::SIZE + self.tail.len()
    }
}

impl EmfPayload for ResizePaletteRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != 8 {
            return None;
        }
        let mut reader = Reader::new(payload);
        Some(Self {
            palette_handle: reader.read_u32().ok()?,
            count: reader.read_u32().ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.palette_handle)?;
        out.put_u32(self.count)
    }

    fn encoded_len(&self) -> usize {
        8
    }
}

/// Splits a region payload at its declared data size, keeping any bytes that
/// follow the region data.
fn split_region_data(data: &[u8], data_size: u32) -> Option<(&[u8], &[u8])> {
    let end = usize::try_from(data_size).ok()?.min(data.len());
    data.split_at_checked(end)
}

impl EmfPayload for BrushedRegionRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        const HEAD: usize = RectL::SIZE + 8;
        let (head, body) = split_head(payload, HEAD)?;
        let mut reader = Reader::new(head);
        let bounds = RectL::read(&mut reader).ok()?;
        let data_size = reader.read_u32().ok()?;
        let brush_handle = reader.read_u32().ok()?;
        let (data, tail) = split_region_data(body, data_size)?;
        Some(Self {
            bounds,
            data_size,
            brush_handle,
            data: data.to_vec(),
            tail: tail.to_vec(),
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.bounds.write_to(out)?;
        out.put_u32(self.data_size)?;
        out.put_u32(self.brush_handle)?;
        out.put_bytes(&self.data)?;
        out.put_bytes(&self.tail)
    }

    fn encoded_len(&self) -> usize {
        RectL::SIZE + 8 + self.data.len() + self.tail.len()
    }
}

impl EmfPayload for FrameRegionRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        const HEAD: usize = RectL::SIZE + 16;
        let (head, body) = split_head(payload, HEAD)?;
        let mut reader = Reader::new(head);
        let bounds = RectL::read(&mut reader).ok()?;
        let data_size = reader.read_u32().ok()?;
        let brush_handle = reader.read_u32().ok()?;
        let width = reader.read_i32().ok()?;
        let height = reader.read_i32().ok()?;
        let (data, tail) = split_region_data(body, data_size)?;
        Some(Self {
            bounds,
            data_size,
            brush_handle,
            width,
            height,
            data: data.to_vec(),
            tail: tail.to_vec(),
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.bounds.write_to(out)?;
        out.put_u32(self.data_size)?;
        out.put_u32(self.brush_handle)?;
        out.put_i32(self.width)?;
        out.put_i32(self.height)?;
        out.put_bytes(&self.data)?;
        out.put_bytes(&self.tail)
    }

    fn encoded_len(&self) -> usize {
        RectL::SIZE + 16 + self.data.len() + self.tail.len()
    }
}

impl EmfPayload for InvertRegionRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        const HEAD: usize = RectL::SIZE + 4;
        let (head, body) = split_head(payload, HEAD)?;
        let mut reader = Reader::new(head);
        let bounds = RectL::read(&mut reader).ok()?;
        let data_size = reader.read_u32().ok()?;
        let (data, tail) = split_region_data(body, data_size)?;
        Some(Self {
            bounds,
            data_size,
            data: data.to_vec(),
            tail: tail.to_vec(),
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.bounds.write_to(out)?;
        out.put_u32(self.data_size)?;
        out.put_bytes(&self.data)?;
        out.put_bytes(&self.tail)
    }

    fn encoded_len(&self) -> usize {
        RectL::SIZE + 4 + self.data.len() + self.tail.len()
    }
}

impl EmfPayload for SelectClipPathRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        if payload.len() != 4 {
            return None;
        }
        Some(Self {
            region_mode: Reader::new(payload).read_u32().ok()?,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.region_mode)
    }

    fn encoded_len(&self) -> usize {
        4
    }
}

impl EmfPayload for CommentRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        let (head, body) = split_head(payload, 4)?;
        let data_size = Reader::new(head).read_u32().ok()?;
        let data_end = usize::try_from(data_size).ok()?.min(body.len());
        Some(Self {
            data_size,
            data: body[..data_end].to_vec(),
            tail: body[data_end..].to_vec(),
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.data_size)?;
        out.put_bytes(&self.data)?;
        out.put_bytes(&self.tail)
    }

    fn encoded_len(&self) -> usize {
        4 + self.data.len() + self.tail.len()
    }
}

/// Reads the fixed fields shared by the block-transfer records.
fn decode_blt_fields(reader: &mut Reader<'_>) -> Option<BitBltRecord> {
    Some(BitBltRecord {
        bounds: RectL::read(reader).ok()?,
        x_dest: reader.read_i32().ok()?,
        y_dest: reader.read_i32().ok()?,
        cx_dest: reader.read_i32().ok()?,
        cy_dest: reader.read_i32().ok()?,
        raster_operation: reader.read_u32().ok()?,
        x_src: reader.read_i32().ok()?,
        y_src: reader.read_i32().ok()?,
        source_transform: XForm::read(reader).ok()?,
        background_color: ColorRef::read(reader).ok()?,
        usage_src: reader.read_u32().ok()?,
        off_bmi_src: reader.read_u32().ok()?,
        cb_bmi_src: reader.read_u32().ok()?,
        off_bits_src: reader.read_u32().ok()?,
        cb_bits_src: reader.read_u32().ok()?,
        tail: Vec::new(),
    })
}

/// Fixed payload length of the EMR_BITBLT fields.
const BITBLT_HEAD: usize = RectL::SIZE + 7 * 4 + XForm::SIZE + 6 * 4;

impl EmfPayload for BitBltRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        let (head, tail) = split_head(payload, BITBLT_HEAD)?;
        let mut record = decode_blt_fields(&mut Reader::new(head))?;
        record.tail = tail.to_vec();
        Some(record)
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.bounds.write_to(out)?;
        out.put_i32(self.x_dest)?;
        out.put_i32(self.y_dest)?;
        out.put_i32(self.cx_dest)?;
        out.put_i32(self.cy_dest)?;
        out.put_u32(self.raster_operation)?;
        out.put_i32(self.x_src)?;
        out.put_i32(self.y_src)?;
        self.source_transform.write_to(out)?;
        self.background_color.write_to(out)?;
        out.put_u32(self.usage_src)?;
        out.put_u32(self.off_bmi_src)?;
        out.put_u32(self.cb_bmi_src)?;
        out.put_u32(self.off_bits_src)?;
        out.put_u32(self.cb_bits_src)?;
        out.put_bytes(&self.tail)
    }

    fn encoded_len(&self) -> usize {
        BITBLT_HEAD + self.tail.len()
    }
}

impl EmfPayload for StretchBltRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        const HEAD: usize = BITBLT_HEAD + 8;
        let (head, tail) = split_head(payload, HEAD)?;
        let mut reader = Reader::new(head);
        let bit_blt = decode_blt_fields(&mut reader)?;
        Some(Self {
            bounds: bit_blt.bounds,
            x_dest: bit_blt.x_dest,
            y_dest: bit_blt.y_dest,
            cx_dest: bit_blt.cx_dest,
            cy_dest: bit_blt.cy_dest,
            raster_operation: bit_blt.raster_operation,
            x_src: bit_blt.x_src,
            y_src: bit_blt.y_src,
            source_transform: bit_blt.source_transform,
            background_color: bit_blt.background_color,
            usage_src: bit_blt.usage_src,
            off_bmi_src: bit_blt.off_bmi_src,
            cb_bmi_src: bit_blt.cb_bmi_src,
            off_bits_src: bit_blt.off_bits_src,
            cb_bits_src: bit_blt.cb_bits_src,
            cx_src: reader.read_i32().ok()?,
            cy_src: reader.read_i32().ok()?,
            tail: tail.to_vec(),
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        self.bounds.write_to(out)?;
        out.put_i32(self.x_dest)?;
        out.put_i32(self.y_dest)?;
        out.put_i32(self.cx_dest)?;
        out.put_i32(self.cy_dest)?;
        out.put_u32(self.raster_operation)?;
        out.put_i32(self.x_src)?;
        out.put_i32(self.y_src)?;
        self.source_transform.write_to(out)?;
        self.background_color.write_to(out)?;
        out.put_u32(self.usage_src)?;
        out.put_u32(self.off_bmi_src)?;
        out.put_u32(self.cb_bmi_src)?;
        out.put_u32(self.off_bits_src)?;
        out.put_u32(self.cb_bits_src)?;
        out.put_i32(self.cx_src)?;
        out.put_i32(self.cy_src)?;
        out.put_bytes(&self.tail)
    }

    fn encoded_len(&self) -> usize {
        BITBLT_HEAD + 8 + self.tail.len()
    }
}

impl EmfPayload for DibBrushRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        const HEAD: usize = 24;
        let (head, tail) = split_head(payload, HEAD)?;
        let mut reader = Reader::new(head);
        Some(Self {
            brush_handle: reader.read_u32().ok()?,
            usage: reader.read_u32().ok()?,
            off_bmi: reader.read_u32().ok()?,
            cb_bmi: reader.read_u32().ok()?,
            off_bits: reader.read_u32().ok()?,
            cb_bits: reader.read_u32().ok()?,
            tail: tail.to_vec(),
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.brush_handle)?;
        out.put_u32(self.usage)?;
        out.put_u32(self.off_bmi)?;
        out.put_u32(self.cb_bmi)?;
        out.put_u32(self.off_bits)?;
        out.put_u32(self.cb_bits)?;
        out.put_bytes(&self.tail)
    }

    fn encoded_len(&self) -> usize {
        24 + self.tail.len()
    }
}

impl EmfPayload for ExtCreatePenRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        const HEAD: usize = 20;
        let (head, tail) = split_head(payload, HEAD)?;
        let mut reader = Reader::new(head);
        Some(Self {
            pen_handle: reader.read_u32().ok()?,
            off_bmi: reader.read_u32().ok()?,
            cb_bmi: reader.read_u32().ok()?,
            off_bits: reader.read_u32().ok()?,
            cb_bits: reader.read_u32().ok()?,
            tail: tail.to_vec(),
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.pen_handle)?;
        out.put_u32(self.off_bmi)?;
        out.put_u32(self.cb_bmi)?;
        out.put_u32(self.off_bits)?;
        out.put_u32(self.cb_bits)?;
        out.put_bytes(&self.tail)
    }

    fn encoded_len(&self) -> usize {
        20 + self.tail.len()
    }
}

impl EmfPayload for EofRecord {
    fn decode(payload: &[u8]) -> Option<Self> {
        const HEAD: usize = 8;
        let (head, body) = split_head(payload, HEAD)?;
        let mut reader = Reader::new(head);
        let palette_entry_count = reader.read_u32().ok()?;
        let off_palette_entries = reader.read_u32().ok()?;
        let (palette_buffer, size_last) = body.split_at_checked(body.len().checked_sub(4)?)?;
        let size_last =
            u32::from_le_bytes([size_last[0], size_last[1], size_last[2], size_last[3]]);
        Some(Self {
            palette_entry_count,
            off_palette_entries,
            palette_buffer: palette_buffer.to_vec(),
            size_last,
        })
    }

    fn encode<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.palette_entry_count)?;
        out.put_u32(self.off_palette_entries)?;
        out.put_bytes(&self.palette_buffer)?;
        out.put_u32(self.size_last)
    }

    fn encoded_len(&self) -> usize {
        8 + self.palette_buffer.len() + 4
    }
}

/// One EMF record type the model has a typed layout for.
///
/// The values come from the same table the [`EmfRecord`] enum is built from, so
/// the set of typed record types cannot be counted one way here and another way
/// in the decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmfRecordType {
    /// The record type code as it appears on the wire.
    pub code: u32,
    /// The record type name as spelled in MS-EMF.
    pub name: &'static str,
}

/// Builds [`EmfRecord`] from one table of record types.
///
/// Each row names the variant, its payload type, the MS-EMF record type code
/// and the spec's name for the record. Decoding, encoding, `record_type`,
/// `record_type_name` and [`TYPED_RECORD_TYPES`] are all derived from the
/// table, so a new record type cannot be added to one of them and forgotten in
/// another.
macro_rules! emf_records {
    (
        $(
            $(#[$variant_doc:meta])*
            $variant:ident ($payload:ty) => $code:path, $name:expr;
        )*
    ) => {
        /// Every EMF record type the model has a typed layout for, in the order
        /// the table declares them.
        ///
        /// A record type outside this table is still walked and round-tripped,
        /// as an [`EmfRecord::Generic`] record.
        pub const TYPED_RECORD_TYPES: &[EmfRecordType] = &[
            $(
                EmfRecordType { code: $code, name: $name },
            )*
        ];

        /// One record of an EMF metafile.
        ///
        /// Variants whose payload the model decodes carry the decoded fields;
        /// every other record type is kept as a [`Record`] with its type, size
        /// and payload bytes intact.
        #[derive(Debug, Clone, PartialEq)]
        pub enum EmfRecord {
            /// A record type the model has no typed layout for.
            Generic(Record),
            $(
                $(#[$variant_doc])*
                $variant($payload),
            )*
        }

        impl EmfRecord {
            /// Record type code as declared on the wire.
            pub fn record_type(&self) -> u32 {
                match self {
                    Self::Generic(record) => record.record_type(),
                    $( Self::$variant(_) => $code, )*
                }
            }

            /// Record type name as spelled in MS-EMF.
            pub fn record_type_name(&self) -> &'static str {
                match self {
                    Self::Generic(_) => "EMR_UNKNOWN",
                    $( Self::$variant(_) => $name, )*
                }
            }

            /// Total record size in bytes, as it is written.
            pub fn size(&self) -> u32 {
                match self {
                    Self::Generic(record) => record.size(),
                    $( Self::$variant(payload) => 8 + payload.encoded_len() as u32, )*
                }
            }

            /// Decodes one record, falling back to [`Record`] when the payload
            /// does not match the layout the record type calls for.
            pub(crate) fn decode(record_type: u32, size: u32, payload: &[u8]) -> Self {
                match record_type {
                    $( $code => <$payload>::decode(payload).map(Self::$variant), )*
                    _ => None,
                }
                .unwrap_or_else(|| Self::Generic(Record::new(record_type, size, payload)))
            }

            /// Serializes the record into a byte vector.
            ///
            /// Writing into a `Vec<u8>` has no error path, and this method has
            /// no way to report one, so the sink's result is dropped
            /// deliberately.
            pub fn to_bytes(&self) -> Vec<u8> {
                let mut bytes = Vec::new();
                let _ = self.write_to(&mut bytes);
                bytes
            }

            /// Writes the record, including its type and size fields.
            pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
                match self {
                    Self::Generic(record) => record.write_to(out),
                    $( Self::$variant(payload) => {
                        out.put_u32($code)?;
                        out.put_u32(8 + payload.encoded_len() as u32)?;
                        payload.encode(out)
                    }, )*
                }
            }
        }
    };
}

emf_records! {
    /// EMR_POLYBEZIER: one or more Bezier curves.
    PolyBezier(PointsRecord) => crate::emf::EMR_POLYBEZIER, "EMR_POLYBEZIER";
    /// EMR_POLYGON: one closed polygon.
    Polygon(PointsRecord) => crate::emf::EMR_POLYGON, "EMR_POLYGON";
    /// EMR_POLYLINE: one series of connected lines.
    Polyline(PointsRecord) => crate::emf::EMR_POLYLINE, "EMR_POLYLINE";
    /// EMR_POLYBEZIERTO: Bezier curves from the current position.
    PolyBezierTo(PointsRecord) => crate::emf::EMR_POLYBEZIERTO, "EMR_POLYBEZIERTO";
    /// EMR_POLYLINETO: lines from the current position.
    PolyLineTo(PointsRecord) => crate::emf::EMR_POLYLINETO, "EMR_POLYLINETO";
    /// EMR_POLYPOLYLINE: several series of connected lines.
    PolyPolyline(PolyPolygonRecord) => crate::emf::EMR_POLYPOLYLINE, "EMR_POLYPOLYLINE";
    /// EMR_POLYPOLYGON: several closed polygons.
    PolyPolygon(PolyPolygonRecord) => crate::emf::EMR_POLYPOLYGON, "EMR_POLYPOLYGON";
    /// EMR_SETWINDOWEXTEX: the horizontal and vertical window extents.
    SetWindowExtEx(SizeRecord) => crate::emf::EMR_SETWINDOWEXTEX, "EMR_SETWINDOWEXTEX";
    /// EMR_SETWINDOWORGEX: the window origin.
    SetWindowOrgEx(PointRecord) => crate::emf::EMR_SETWINDOWORGEX, "EMR_SETWINDOWORGEX";
    /// EMR_SETVIEWPORTEXTEX: the horizontal and vertical viewport extents.
    SetViewportExtEx(SizeRecord) => crate::emf::EMR_SETVIEWPORTEXTEX, "EMR_SETVIEWPORTEXTEX";
    /// EMR_SETVIEWPORTORGEX: the viewport origin.
    SetViewportOrgEx(PointRecord) => crate::emf::EMR_SETVIEWPORTORGEX, "EMR_SETVIEWPORTORGEX";
    /// EMR_SETBRUSHORGEX: the brush origin.
    SetBrushOrgEx(PointRecord) => crate::emf::EMR_SETBRUSHORGEX, "EMR_SETBRUSHORGEX";
    /// EMR_EOF: the last record of the metafile.
    Eof(EofRecord) => crate::emf::EMR_EOF, "EMR_EOF";
    /// EMR_SETPIXELV: one pixel.
    SetPixelV(SetPixelRecord) => crate::emf::EMR_SETPIXELV, "EMR_SETPIXELV";
    /// EMR_SETMAPPERFLAGS: font-matching flags.
    SetMapperFlags(ModeRecord) => crate::emf::EMR_SETMAPPERFLAGS, "EMR_SETMAPPERFLAGS";
    /// EMR_SETMAPMODE: the mapping mode.
    SetMapMode(ModeRecord) => crate::emf::EMR_SETMAPMODE, "EMR_SETMAPMODE";
    /// EMR_SETBKMODE: the background mix mode.
    SetBkMode(ModeRecord) => crate::emf::EMR_SETBKMODE, "EMR_SETBKMODE";
    /// EMR_SETPOLYFILLMODE: the polygon fill mode.
    SetPolyFillMode(ModeRecord) => crate::emf::EMR_SETPOLYFILLMODE, "EMR_SETPOLYFILLMODE";
    /// EMR_SETROP2: the binary raster operation.
    SetRop2(ModeRecord) => crate::emf::EMR_SETROP2, "EMR_SETROP2";
    /// EMR_SETSTRETCHBLTMODE: the bitmap stretching mode.
    SetStretchBltMode(ModeRecord) => crate::emf::EMR_SETSTRETCHBLTMODE, "EMR_SETSTRETCHBLTMODE";
    /// EMR_SETTEXTALIGN: the text alignment flags.
    SetTextAlign(ModeRecord) => crate::emf::EMR_SETTEXTALIGN, "EMR_SETTEXTALIGN";
    /// EMR_SETTEXTCOLOR: the text foreground colour.
    SetTextColor(ColorRecord) => crate::emf::EMR_SETTEXTCOLOR, "EMR_SETTEXTCOLOR";
    /// EMR_SETBKCOLOR: the background colour.
    SetBkColor(ColorRecord) => crate::emf::EMR_SETBKCOLOR, "EMR_SETBKCOLOR";
    /// EMR_OFFSETCLIPRGN: how far to move the clipping region.
    OffsetClipRgn(PointRecord) => crate::emf::EMR_OFFSETCLIPRGN, "EMR_OFFSETCLIPRGN";
    /// EMR_MOVETOEX: a new current position.
    MoveToEx(PointRecord) => crate::emf::EMR_MOVETOEX, "EMR_MOVETOEX";
    /// EMR_SETMETARGN: the clipping region becomes the metafile region.
    SetMetaRgn(EmptyRecord) => crate::emf::EMR_SETMETARGN, "EMR_SETMETARGN";
    /// EMR_EXCLUDECLIPRECT: subtract a rectangle from the clipping region.
    ExcludeClipRect(RectRecord) => crate::emf::EMR_EXCLUDECLIPRECT, "EMR_EXCLUDECLIPRECT";
    /// EMR_INTERSECTCLIPRECT: intersect the clipping region with a rectangle.
    IntersectClipRect(RectRecord) => crate::emf::EMR_INTERSECTCLIPRECT, "EMR_INTERSECTCLIPRECT";
    /// EMR_SCALEVIEWPORTEXTEX: scale the viewport extents.
    ScaleViewportExtEx(ScaleRecord) => crate::emf::EMR_SCALEVIEWPORTEXTEX, "EMR_SCALEVIEWPORTEXTEX";
    /// EMR_SCALEWINDOWEXTEX: scale the window extents.
    ScaleWindowExtEx(ScaleRecord) => crate::emf::EMR_SCALEWINDOWEXTEX, "EMR_SCALEWINDOWEXTEX";
    /// EMR_SAVEDC: push the playback device context.
    SaveDc(EmptyRecord) => crate::emf::EMR_SAVEDC, "EMR_SAVEDC";
    /// EMR_RESTOREDC: pop the playback device context.
    RestoreDc(IntRecord) => crate::emf::EMR_RESTOREDC, "EMR_RESTOREDC";
    /// EMR_SETWORLDTRANSFORM: a whole world-space transform.
    SetWorldTransform(TransformRecord) => crate::emf::EMR_SETWORLDTRANSFORM, "EMR_SETWORLDTRANSFORM";
    /// EMR_MODIFYWORLDTRANSFORM: combine a transform with the current one.
    ModifyWorldTransform(ModifyTransformRecord) => crate::emf::EMR_MODIFYWORLDTRANSFORM, "EMR_MODIFYWORLDTRANSFORM";
    /// EMR_SELECTOBJECT: make an object current.
    SelectObject(HandleRecord) => crate::emf::EMR_SELECTOBJECT, "EMR_SELECTOBJECT";
    /// EMR_CREATEPEN: create a logical pen.
    CreatePen(CreatePenRecord) => crate::emf::EMR_CREATEPEN, "EMR_CREATEPEN";
    /// EMR_CREATEBRUSHINDIRECT: create a logical brush.
    CreateBrushIndirect(CreateBrushRecord) => crate::emf::EMR_CREATEBRUSHINDIRECT, "EMR_CREATEBRUSHINDIRECT";
    /// EMR_DELETEOBJECT: free an object-table slot.
    DeleteObject(HandleRecord) => crate::emf::EMR_DELETEOBJECT, "EMR_DELETEOBJECT";
    /// EMR_ANGLEARC: a circular arc given as a centre, radius and angles.
    AngleArc(AngleArcRecord) => crate::emf::EMR_ANGLEARC, "EMR_ANGLEARC";
    /// EMR_ELLIPSE: one ellipse.
    Ellipse(RectRecord) => crate::emf::EMR_ELLIPSE, "EMR_ELLIPSE";
    /// EMR_RECTANGLE: one rectangle.
    Rectangle(RectRecord) => crate::emf::EMR_RECTANGLE, "EMR_RECTANGLE";
    /// EMR_ROUNDRECT: one rectangle with rounded corners.
    RoundRect(RoundRectRecord) => crate::emf::EMR_ROUNDRECT, "EMR_ROUNDRECT";
    /// EMR_ARC: an elliptical arc.
    Arc(ArcRecord) => crate::emf::EMR_ARC, "EMR_ARC";
    /// EMR_CHORD: a chord, an arc closed by a line.
    Chord(ArcRecord) => crate::emf::EMR_CHORD, "EMR_CHORD";
    /// EMR_PIE: a pie wedge.
    Pie(ArcRecord) => crate::emf::EMR_PIE, "EMR_PIE";
    /// EMR_SELECTPALETTE: make a palette current.
    SelectPalette(HandleRecord) => crate::emf::EMR_SELECTPALETTE, "EMR_SELECTPALETTE";
    /// EMR_CREATEPALETTE: create a logical palette.
    CreatePalette(CreatePaletteRecord) => crate::emf::EMR_CREATEPALETTE, "EMR_CREATEPALETTE";
    /// EMR_SETPALETTEENTRIES: replace a run of palette entries.
    SetPaletteEntries(SetPaletteEntriesRecord) => crate::emf::EMR_SETPALETTEENTRIES, "EMR_SETPALETTEENTRIES";
    /// EMR_RESIZEPALETTE: change the entry count of a palette.
    ResizePalette(ResizePaletteRecord) => crate::emf::EMR_RESIZEPALETTE, "EMR_RESIZEPALETTE";
    /// EMR_REALIZEPALETTE: map palette entries to the device palette.
    RealizePalette(EmptyRecord) => crate::emf::EMR_REALIZEPALETTE, "EMR_REALIZEPALETTE";
    /// EMR_LINETO: a line from the current position.
    LineTo(PointRecord) => crate::emf::EMR_LINETO, "EMR_LINETO";
    /// EMR_ARCTO: an elliptical arc that moves the current position.
    ArcTo(ArcRecord) => crate::emf::EMR_ARCTO, "EMR_ARCTO";
    /// EMR_SETARCDIRECTION: the direction arcs and rectangles are drawn in.
    SetArcDirection(ModeRecord) => crate::emf::EMR_SETARCDIRECTION, "EMR_SETARCDIRECTION";
    /// EMR_SETMITERLIMIT: the miter length limit, a float that MS-EMF
    /// documents as an integer.
    SetMiterLimit(FloatRecord) => crate::emf::EMR_SETMITERLIMIT, "EMR_SETMITERLIMIT";
    /// EMR_BEGINPATH: open a path bracket.
    BeginPath(EmptyRecord) => crate::emf::EMR_BEGINPATH, "EMR_BEGINPATH";
    /// EMR_ENDPATH: close a path bracket.
    EndPath(EmptyRecord) => crate::emf::EMR_ENDPATH, "EMR_ENDPATH";
    /// EMR_CLOSEFIGURE: close a figure in an open path.
    CloseFigure(EmptyRecord) => crate::emf::EMR_CLOSEFIGURE, "EMR_CLOSEFIGURE";
    /// EMR_FILLPATH: fill an open path.
    FillPath(RectRecord) => crate::emf::EMR_FILLPATH, "EMR_FILLPATH";
    /// EMR_STROKEANDFILLPATH: outline and fill an open path.
    StrokeAndFillPath(RectRecord) => crate::emf::EMR_STROKEANDFILLPATH, "EMR_STROKEANDFILLPATH";
    /// EMR_STROKEPATH: outline an open path.
    StrokePath(RectRecord) => crate::emf::EMR_STROKEPATH, "EMR_STROKEPATH";
    /// EMR_FLATTENPATH: replace curves in a path with lines.
    FlattenPath(RectRecord) => crate::emf::EMR_FLATTENPATH, "EMR_FLATTENPATH";
    /// EMR_WIDENPATH: widen a path to a region.
    WidenPath(RectRecord) => crate::emf::EMR_WIDENPATH, "EMR_WIDENPATH";
    /// EMR_SELECTCLIPPATH: combine the clipping region with a path.
    SelectClipPath(SelectClipPathRecord) => crate::emf::EMR_SELECTCLIPPATH, "EMR_SELECTCLIPPATH";
    /// EMR_ABORTPATH: discard an open path.
    AbortPath(EmptyRecord) => crate::emf::EMR_ABORTPATH, "EMR_ABORTPATH";
    /// EMR_COMMENT: private or public comment data.
    Comment(CommentRecord) => crate::emf::EMR_COMMENT, "EMR_COMMENT";
    /// EMR_FILLRGN: fill a region with a brush.
    FillRgn(BrushedRegionRecord) => crate::emf::EMR_FILLRGN, "EMR_FILLRGN";
    /// EMR_FRAMERGN: draw a border around a region.
    FrameRgn(FrameRegionRecord) => crate::emf::EMR_FRAMERGN, "EMR_FRAMERGN";
    /// EMR_INVERTRGN: invert a region.
    InvertRgn(InvertRegionRecord) => crate::emf::EMR_INVERTRGN, "EMR_INVERTRGN";
    /// EMR_PAINTRGN: paint a region with a brush.
    PaintRgn(BrushedRegionRecord) => crate::emf::EMR_PAINTRGN, "EMR_PAINTRGN";
    /// EMR_BITBLT: a block transfer of pixels.
    BitBlt(BitBltRecord) => crate::emf::EMR_BITBLT, "EMR_BITBLT";
    /// EMR_STRETCHBLT: a block transfer that scales the source.
    StretchBlt(StretchBltRecord) => crate::emf::EMR_STRETCHBLT, "EMR_STRETCHBLT";
    /// EMR_POLYBEZIER16: Bezier curves with 16-bit points.
    PolyBezier16(Points16Record) => crate::emf::EMR_POLYBEZIER16, "EMR_POLYBEZIER16";
    /// EMR_POLYGON16: one closed polygon with 16-bit points.
    Polygon16(Points16Record) => crate::emf::EMR_POLYGON16, "EMR_POLYGON16";
    /// EMR_POLYLINE16: one series of connected lines with 16-bit points.
    Polyline16(Points16Record) => crate::emf::EMR_POLYLINE16, "EMR_POLYLINE16";
    /// EMR_POLYBEZIERTO16: Bezier curves with 16-bit points.
    PolyBezierTo16(Points16Record) => crate::emf::EMR_POLYBEZIERTO16, "EMR_POLYBEZIERTO16";
    /// EMR_POLYLINETO16: lines from the current position with 16-bit points.
    PolyLineTo16(Points16Record) => crate::emf::EMR_POLYLINETO16, "EMR_POLYLINETO16";
    /// EMR_POLYPOLYLINE16: several line series with 16-bit points.
    PolyPolyline16(PolyPolygon16Record) => crate::emf::EMR_POLYPOLYLINE16, "EMR_POLYPOLYLINE16";
    /// EMR_POLYPOLYGON16: several closed polygons with 16-bit points.
    PolyPolygon16(PolyPolygon16Record) => crate::emf::EMR_POLYPOLYGON16, "EMR_POLYPOLYGON16";
    /// EMR_CREATEMONOBRUSH: a monochrome pattern brush.
    CreateMonoBrush(DibBrushRecord) => crate::emf::EMR_CREATEMONOBRUSH, "EMR_CREATEMONOBRUSH";
    /// EMR_CREATEDIBPATTERNBRUSHPT: a pattern brush built from a DIB.
    CreateDibPatternBrushPt(DibBrushRecord) => crate::emf::EMR_CREATEDIBPATTERNBRUSHPT, "EMR_CREATEDIBPATTERNBRUSHPT";
    /// EMR_EXTCREATEPEN: an extended logical pen.
    ExtCreatePen(ExtCreatePenRecord) => crate::emf::EMR_EXTCREATEPEN, "EMR_EXTCREATEPEN";
    /// EMR_SETICMMODE: the image colour management mode.
    SetIcmMode(ModeRecord) => crate::emf::EMR_SETICMMODE, "EMR_SETICMMODE";
    /// EMR_SETLAYOUT: the layout direction.
    SetLayout(ModeRecord) => crate::emf::EMR_SETLAYOUT, "EMR_SETLAYOUT";
}
