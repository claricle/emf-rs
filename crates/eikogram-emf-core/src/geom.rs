use std::io::{self, Write};

use crate::error::ParseError;
use crate::reader::Reader;
use crate::writer::WriteExt;
/// A 32-bit signed point, the `PointL` object of MS-WMF section 2.2.2.15.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PointL {
    /// Horizontal coordinate in logical units.
    pub x: i32,
    /// Vertical coordinate in logical units.
    pub y: i32,
}

impl PointL {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 8;
    /// Builds a point from its coordinates.
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// Reads a `PointL` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let x = reader.read_i32()?;
        let y = reader.read_i32()?;
        Ok(Self { x, y })
    }

    /// Writes a `PointL` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_i32(self.x)?;
        out.put_i32(self.y)
    }
}
/// A 16-bit signed point, the `PointS` object of MS-WMF section 2.2.2.16.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PointS {
    /// Horizontal coordinate in logical units.
    pub x: i16,
    /// Vertical coordinate in logical units.
    pub y: i16,
}

impl PointS {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 4;
    /// Builds a point from its coordinates.
    pub const fn new(x: i16, y: i16) -> Self {
        Self { x, y }
    }

    /// Reads a `PointS` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let x = reader.read_i16()?;
        let y = reader.read_i16()?;
        Ok(Self { x, y })
    }

    /// Writes a `PointS` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_i16(self.x)?;
        out.put_i16(self.y)
    }
}
/// An 8-bit signed point, the `EmfPlusPointR` relative coordinate of
/// MS-EMFPLUS section 2.2.2.37.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PointR {
    /// Horizontal displacement.
    pub x: i8,
    /// Vertical displacement.
    pub y: i8,
}

impl PointR {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 2;
    /// Builds a point from its displacements.
    pub const fn new(x: i8, y: i8) -> Self {
        Self { x, y }
    }
    /// Reads an `EmfPlusPointR` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let x = reader.read_i8()?;
        let y = reader.read_i8()?;
        Ok(Self { x, y })
    }
    /// Writes an `EmfPlusPointR` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u8(self.x as u8)?;
        out.put_u8(self.y as u8)
    }
}
/// A single-precision point, the `EmfPlusPointF` object of MS-EMFPLUS
/// section 2.2.2.36.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PointF {
    /// Horizontal coordinate.
    pub x: f32,
    /// Vertical coordinate.
    pub y: f32,
}

impl PointF {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 8;
    /// Builds a point from its coordinates.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    /// Reads an `EmfPlusPointF` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let x = reader.read_f32()?;
        let y = reader.read_f32()?;
        Ok(Self { x, y })
    }
    /// Writes an `EmfPlusPointF` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_f32(self.x)?;
        out.put_f32(self.y)
    }
}
/// A 32-bit signed extent, the `SizeL` object of MS-WMF section 2.2.2.22.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SizeL {
    /// Horizontal extent in logical units.
    pub width: i32,
    /// Vertical extent in logical units.
    pub height: i32,
}

impl SizeL {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 8;
    /// Builds a size from its extents.
    pub const fn new(width: i32, height: i32) -> Self {
        Self { width, height }
    }

    /// Reads a `SizeL` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let width = reader.read_i32()?;
        let height = reader.read_i32()?;
        Ok(Self { width, height })
    }

    /// Writes a `SizeL` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_i32(self.width)?;
        out.put_i32(self.height)
    }
}
/// A 16-bit signed extent, the form WMF uses for window and viewport extents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SizeS {
    /// Horizontal extent in logical units.
    pub width: i16,
    /// Vertical extent in logical units.
    pub height: i16,
}

impl SizeS {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 4;
    /// Builds a size from its extents.
    pub const fn new(width: i16, height: i16) -> Self {
        Self { width, height }
    }

    /// Writes a `SizeS` field. WMF stores the vertical extent first.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_i16(self.height)?;
        out.put_i16(self.width)
    }
}
/// A 32-bit signed rectangle, the `RectL` object of MS-WMF section 2.2.2.19.
/// EMF rectangles are inclusive-inclusive: `right` and `bottom` name the last
/// coordinate inside the rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RectL {
    /// Left edge.
    pub left: i32,
    /// Top edge.
    pub top: i32,
    /// Right edge.
    pub right: i32,
    /// Bottom edge.
    pub bottom: i32,
}

impl RectL {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 16;
    /// Builds a rectangle from its edges.
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// Reads a `RectL` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let left = reader.read_i32()?;
        let top = reader.read_i32()?;
        let right = reader.read_i32()?;
        let bottom = reader.read_i32()?;
        Ok(Self {
            left,
            top,
            right,
            bottom,
        })
    }

    /// Writes a `RectL` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_i32(self.left)?;
        out.put_i32(self.top)?;
        out.put_i32(self.right)?;
        out.put_i32(self.bottom)
    }
}

/// A 16-bit signed rectangle, the `Rect` object of MS-WMF section 2.2.2.18.
///
/// WMF records disagree with the object about edge order: the `Rect` object
/// lists left, top, right, bottom, while drawing records such as
/// `META_RECTANGLE` list bottom, right, top, left. `RectS::write_to` uses the
/// object order and `RectS::write_params` uses the record order, so callers keep
/// a natural field order either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RectS {
    /// Left edge.
    pub left: i16,
    /// Top edge.
    pub top: i16,
    /// Right edge.
    pub right: i16,
    /// Bottom edge.
    pub bottom: i16,
}

impl RectS {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 8;

    /// Builds a rectangle from its edges.
    pub const fn new(left: i16, top: i16, right: i16, bottom: i16) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// Reads a WMF `Rect` object, which lists the edges left, top, right,
    /// bottom.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let left = reader.read_i16()?;
        let top = reader.read_i16()?;
        let right = reader.read_i16()?;
        let bottom = reader.read_i16()?;
        Ok(Self {
            left,
            top,
            right,
            bottom,
        })
    }

    /// Writes a WMF `Rect` object: left, top, right, bottom.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_i16(self.left)?;
        out.put_i16(self.top)?;
        out.put_i16(self.right)?;
        out.put_i16(self.bottom)
    }

    /// Reads the rectangle parameters of a WMF drawing record, which list the
    /// edges bottom, right, top, left.
    pub(crate) fn read_params(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let bottom = reader.read_i16()?;
        let right = reader.read_i16()?;
        let top = reader.read_i16()?;
        let left = reader.read_i16()?;
        Ok(Self {
            left,
            top,
            right,
            bottom,
        })
    }

    /// Writes the rectangle parameters of a WMF drawing record: bottom, right,
    /// top, left.
    pub fn write_params<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_i16(self.bottom)?;
        out.put_i16(self.right)?;
        out.put_i16(self.top)?;
        out.put_i16(self.left)
    }
}

/// A 16-bit signed rectangle, the `EmfPlusRect` object of MS-EMFPLUS
/// section 2.2.2.38, which stores an origin and a size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RectC {
    /// Left edge.
    pub x: i16,
    /// Top edge.
    pub y: i16,
    /// Width.
    pub width: i16,
    /// Height.
    pub height: i16,
}

impl RectC {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 8;

    /// Builds a rectangle from its origin and size.
    pub const fn new(x: i16, y: i16, width: i16, height: i16) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
    /// Reads an `EmfPlusRect` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let x = reader.read_i16()?;
        let y = reader.read_i16()?;
        let width = reader.read_i16()?;
        let height = reader.read_i16()?;
        Ok(Self {
            x,
            y,
            width,
            height,
        })
    }
    /// Writes an `EmfPlusRect` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_i16(self.x)?;
        out.put_i16(self.y)?;
        out.put_i16(self.width)?;
        out.put_i16(self.height)
    }
}
/// A single-precision rectangle, the `EmfPlusRectF` object of MS-EMFPLUS
/// section 2.2.2.39, which stores an origin and a size.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RectF {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

impl RectF {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 16;
    /// Builds a rectangle from its origin and size.
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
    /// Reads an `EmfPlusRectF` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let x = reader.read_f32()?;
        let y = reader.read_f32()?;
        let width = reader.read_f32()?;
        let height = reader.read_f32()?;
        Ok(Self {
            x,
            y,
            width,
            height,
        })
    }
    /// Writes an `EmfPlusRectF` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_f32(self.x)?;
        out.put_f32(self.y)?;
        out.put_f32(self.width)?;
        out.put_f32(self.height)
    }
}
/// An RGB colour with a reserved byte, the `ColorRef` object of MS-WMF
/// section 2.2.2.8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ColorRef {
    /// Red intensity.
    pub red: u8,
    /// Green intensity.
    pub green: u8,
    /// Blue intensity.
    pub blue: u8,
    /// Reserved, must be ignored.
    pub reserved: u8,
}

impl ColorRef {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 4;
    /// Builds a colour reference from its components.
    pub const fn new(red: u8, green: u8, blue: u8, reserved: u8) -> Self {
        Self {
            red,
            green,
            blue,
            reserved,
        }
    }

    /// Reads a `ColorRef` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let red = reader.read_u8()?;
        let green = reader.read_u8()?;
        let blue = reader.read_u8()?;
        let reserved = reader.read_u8()?;
        Ok(Self {
            red,
            green,
            blue,
            reserved,
        })
    }

    /// Writes a `ColorRef` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u8(self.red)?;
        out.put_u8(self.green)?;
        out.put_u8(self.blue)?;
        out.put_u8(self.reserved)
    }
}
/// A two-dimensional affine transform, the `XForm` object of MS-EMF
/// section 2.2.28.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct XForm {
    /// Horizontal scaling component.
    pub m11: f32,
    /// Vertical shear component.
    pub m12: f32,
    /// Horizontal shear component.
    pub m21: f32,
    /// Vertical scaling component.
    pub m22: f32,
    /// Horizontal translation, in logical units.
    pub dx: f32,
    /// Vertical translation, in logical units.
    pub dy: f32,
}

impl XForm {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 24;
    /// The identity transform.
    pub const IDENTITY: Self = Self {
        m11: 1.0,
        m12: 0.0,
        m21: 0.0,
        m22: 1.0,
        dx: 0.0,
        dy: 0.0,
    };
    /// Reads an `XForm` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let m11 = reader.read_f32()?;
        let m12 = reader.read_f32()?;
        let m21 = reader.read_f32()?;
        let m22 = reader.read_f32()?;
        let dx = reader.read_f32()?;
        let dy = reader.read_f32()?;
        Ok(Self {
            m11,
            m12,
            m21,
            m22,
            dx,
            dy,
        })
    }
    /// Writes an `XForm` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_f32(self.m11)?;
        out.put_f32(self.m12)?;
        out.put_f32(self.m21)?;
        out.put_f32(self.m22)?;
        out.put_f32(self.dx)?;
        out.put_f32(self.dy)
    }
}
/// A logical palette entry, the `LogPaletteEntry` object of MS-EMF
/// section 2.2.18.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LogPaletteEntry {
    /// Reserved, must be ignored.
    pub reserved: u8,
    /// Blue intensity.
    pub blue: u8,
    /// Green intensity.
    pub green: u8,
    /// Red intensity.
    pub red: u8,
}

impl LogPaletteEntry {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 4;
    /// Builds a palette entry from its components.
    pub const fn new(reserved: u8, blue: u8, green: u8, red: u8) -> Self {
        Self {
            reserved,
            blue,
            green,
            red,
        }
    }

    /// Reads a `LogPaletteEntry` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let reserved = reader.read_u8()?;
        let blue = reader.read_u8()?;
        let green = reader.read_u8()?;
        let red = reader.read_u8()?;
        Ok(Self {
            reserved,
            blue,
            green,
            red,
        })
    }

    /// Writes a `LogPaletteEntry` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u8(self.reserved)?;
        out.put_u8(self.blue)?;
        out.put_u8(self.green)?;
        out.put_u8(self.red)
    }
}
/// A logical pen, the `LogPen` object of MS-EMF section 2.2.19.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LogPen {
    /// Pen style, a value of the `PenStyle` enumeration.
    pub style: u32,
    /// Width; only `x` carries the pen width.
    pub width: PointL,
    /// Pen colour.
    pub color: ColorRef,
}

impl LogPen {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 16;
    /// Builds a logical pen from its parts.
    pub const fn new(style: u32, width: PointL, color: ColorRef) -> Self {
        Self {
            style,
            width,
            color,
        }
    }

    /// Reads a `LogPen` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let style = reader.read_u32()?;
        let width = PointL::read(reader)?;
        let color = ColorRef::read(reader)?;
        Ok(Self {
            style,
            width,
            color,
        })
    }

    /// Writes a `LogPen` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.style)?;
        self.width.write_to(out)?;
        self.color.write_to(out)
    }
}
/// A logical brush, the `LogBrushEx` object of MS-EMF section 2.2.12.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LogBrushEx {
    /// Brush style, a value of the `BrushStyle` enumeration.
    pub style: u32,
    /// Brush colour; its meaning depends on `style`.
    pub color: ColorRef,
    /// Hatch style when `style` is `BS_HATCHED`.
    pub hatch: u32,
}

impl LogBrushEx {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 12;
    /// Builds a logical brush from its parts.
    pub const fn new(style: u32, color: ColorRef, hatch: u32) -> Self {
        Self {
            style,
            color,
            hatch,
        }
    }

    /// Reads a `LogBrushEx` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let style = reader.read_u32()?;
        let color = ColorRef::read(reader)?;
        let hatch = reader.read_u32()?;
        Ok(Self {
            style,
            color,
            hatch,
        })
    }

    /// Writes a `LogBrushEx` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.style)?;
        self.color.write_to(out)?;
        out.put_u32(self.hatch)
    }
}
/// A logical brush, the `LogBrush` object of MS-WMF section 2.2.2.10, whose
/// style and hatch fields are 16-bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LogBrush {
    /// Brush style, a value of the `BrushStyle` enumeration.
    pub style: u16,
    /// Brush colour; its meaning depends on `style`.
    pub color: ColorRef,
    /// Hatch style when `style` is `BS_HATCHED`.
    pub hatch: u16,
}

impl LogBrush {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 8;
    /// Builds a WMF logical brush from its parts.
    pub const fn new(style: u16, color: ColorRef, hatch: u16) -> Self {
        Self {
            style,
            color,
            hatch,
        }
    }

    /// Reads a `LogBrush` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let style = reader.read_u16()?;
        let color = ColorRef::read(reader)?;
        let hatch = reader.read_u16()?;
        Ok(Self {
            style,
            color,
            hatch,
        })
    }

    /// Writes a `LogBrush` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u16(self.style)?;
        self.color.write_to(out)?;
        out.put_u16(self.hatch)
    }
}
/// A logical pen, the `Pen` object of MS-WMF section 2.2.2.24, whose style is
/// 16-bit and whose width is a `PointS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LogPenWmf {
    /// Pen style, a value of the `PenStyle` enumeration.
    pub style: u16,
    /// Width; only `x` carries the pen width.
    pub width: PointS,
    /// Pen colour.
    pub color: ColorRef,
}

impl LogPenWmf {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 10;
    /// Builds a WMF logical pen from its parts.
    pub const fn new(style: u16, width: PointS, color: ColorRef) -> Self {
        Self {
            style,
            width,
            color,
        }
    }
    /// Reads a WMF `Pen` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let style = reader.read_u16()?;
        let width = PointS::read(reader)?;
        let color = ColorRef::read(reader)?;
        Ok(Self {
            style,
            width,
            color,
        })
    }
    /// Writes a WMF `Pen` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u16(self.style)?;
        self.width.write_to(out)?;
        self.color.write_to(out)
    }
}
/// The twelve colour-adjustment values of the `ColorAdjustment` object of
/// MS-EMF section 2.2.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ColorAdjustment {
    /// Size of the object, which the format fixes at `0x0018`.
    pub size: u16,
    /// How to prepare the output image, a value of the `ColorAdjustment`
    /// enumeration.
    pub values: u16,
    /// Standard light source, a value of the `Illuminant` enumeration.
    pub illuminant_index: u16,
    /// Gamma correction for the red primary.
    pub red_gamma: u16,
    /// Gamma correction for the green primary.
    pub green_gamma: u16,
    /// Gamma correction for the blue primary.
    pub blue_gamma: u16,
    /// Black reference for the source colours.
    pub reference_black: u16,
    /// White reference for the source colours.
    pub reference_white: u16,
    /// Amount of contrast to apply.
    pub contrast: i16,
    /// Amount of brightness to apply.
    pub brightness: i16,
    /// Amount of colourfulness to apply.
    pub colorfulness: i16,
    /// Amount of red or green tint to apply.
    pub red_green_tint: i16,
}

impl ColorAdjustment {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 24;
    /// Reads a `ColorAdjustment` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        Ok(Self {
            size: reader.read_u16()?,
            values: reader.read_u16()?,
            illuminant_index: reader.read_u16()?,
            red_gamma: reader.read_u16()?,
            green_gamma: reader.read_u16()?,
            blue_gamma: reader.read_u16()?,
            reference_black: reader.read_u16()?,
            reference_white: reader.read_u16()?,
            contrast: reader.read_i16()?,
            brightness: reader.read_i16()?,
            colorfulness: reader.read_i16()?,
            red_green_tint: reader.read_i16()?,
        })
    }
    /// Writes a `ColorAdjustment` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u16(self.size)?;
        out.put_u16(self.values)?;
        out.put_u16(self.illuminant_index)?;
        out.put_u16(self.red_gamma)?;
        out.put_u16(self.green_gamma)?;
        out.put_u16(self.blue_gamma)?;
        out.put_u16(self.reference_black)?;
        out.put_u16(self.reference_white)?;
        out.put_i16(self.contrast)?;
        out.put_i16(self.brightness)?;
        out.put_i16(self.colorfulness)?;
        out.put_i16(self.red_green_tint)
    }
}
/// One vertex of an `EMR_GRADIENTFILL`, the `TriVertex` object of MS-EMF
/// section 2.2.26: a position and a four-channel colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TriVertex {
    /// Horizontal position, in logical units.
    pub x: i32,
    /// Vertical position, in logical units.
    pub y: i32,
    /// Red channel.
    pub red: u16,
    /// Green channel.
    pub green: u16,
    /// Blue channel.
    pub blue: u16,
    /// Alpha transparency channel.
    pub alpha: u16,
}

impl TriVertex {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 16;
    /// Reads a `TriVertex` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        Ok(Self {
            x: reader.read_i32()?,
            y: reader.read_i32()?,
            red: reader.read_u16()?,
            green: reader.read_u16()?,
            blue: reader.read_u16()?,
            alpha: reader.read_u16()?,
        })
    }
    /// Writes a `TriVertex` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_i32(self.x)?;
        out.put_i32(self.y)?;
        out.put_u16(self.red)?;
        out.put_u16(self.green)?;
        out.put_u16(self.blue)?;
        out.put_u16(self.alpha)
    }
}
/// The `BLENDFUNCTION` object of an `EMR_ALPHABLEND` record, MS-EMF section
/// 2.3.1.1: four one-byte channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BlendFunction {
    /// Blend operation code; only `0x00` is defined.
    pub blend_operation: u8,
    /// Reserved, which the format requires to be zero.
    pub blend_flags: u8,
    /// Alpha transparency applied to the whole source bitmap.
    pub source_constant_alpha: u8,
    /// Whether the source pixels carry per-pixel alpha, `0x01` when they do.
    pub alpha_format: u8,
}

impl BlendFunction {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 4;
    /// Reads a `BLENDFUNCTION` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        Ok(Self {
            blend_operation: reader.read_u8()?,
            blend_flags: reader.read_u8()?,
            source_constant_alpha: reader.read_u8()?,
            alpha_format: reader.read_u8()?,
        })
    }
    /// Writes a `BLENDFUNCTION` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u8(self.blend_operation)?;
        out.put_u8(self.blend_flags)?;
        out.put_u8(self.source_constant_alpha)?;
        out.put_u8(self.alpha_format)
    }
}
/// A font identifier, the `UniversalFontId` object of MS-EMF section 2.2.27.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UniversalFontId {
    /// Checksum of the font, whose value also says what kind of font it names.
    pub checksum: u32,
    /// Index associated with the font object, whose meaning depends on the
    /// font type.
    pub index: u32,
}

impl UniversalFontId {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 8;
    /// Reads a `UniversalFontId` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        Ok(Self {
            checksum: reader.read_u32()?,
            index: reader.read_u32()?,
        })
    }
    /// Writes a `UniversalFontId` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_u32(self.checksum)?;
        out.put_u32(self.index)
    }
}
/// The fixed part of a logical font, the `LogFont` object of MS-EMF section
/// 2.2.13.
///
/// The `elw` field of `EMR_EXTCREATEFONTINDIRECTW` holds a `LogFontExDv` or a
/// `LogFontPanose` object, and both open with this object, so the typeface and
/// the metrics are readable whichever one the record carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LogFont {
    /// Height of the font's character cell, in logical units.
    pub height: i32,
    /// Average width of the font's characters, in logical units.
    pub width: i32,
    /// Angle between the escapement vector and the x-axis, in tenths of a
    /// degree.
    pub escapement: i32,
    /// Angle between each character's baseline and the x-axis, in tenths of a
    /// degree.
    pub orientation: i32,
    /// Weight of the font, in the range zero through 1000.
    pub weight: i32,
    /// Non-zero for an italic font.
    pub italic: u8,
    /// Non-zero for an underlined font.
    pub underline: u8,
    /// Non-zero for a struck-out font.
    pub strike_out: u8,
    /// Character set, a value of the `CharacterSet` enumeration.
    pub char_set: u8,
    /// Output precision, a value of the `OutPrecision` enumeration.
    pub out_precision: u8,
    /// Clipping precision, a combination of the `ClipPrecision` flags.
    pub clip_precision: u8,
    /// Output quality, a value of the `FontQuality` enumeration.
    pub quality: u8,
    /// Pitch and family of the font.
    pub pitch_and_family: u8,
    /// Type name, as the 32 UTF-16 units the field holds.
    pub face_name: [u16; 32],
}

impl LogFont {
    /// Size of the wire form, in bytes.
    pub const SIZE: usize = 92;
    /// Reads a `LogFont` field.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, ParseError> {
        let mut font = Self {
            height: reader.read_i32()?,
            width: reader.read_i32()?,
            escapement: reader.read_i32()?,
            orientation: reader.read_i32()?,
            weight: reader.read_i32()?,
            italic: reader.read_u8()?,
            underline: reader.read_u8()?,
            strike_out: reader.read_u8()?,
            char_set: reader.read_u8()?,
            out_precision: reader.read_u8()?,
            clip_precision: reader.read_u8()?,
            quality: reader.read_u8()?,
            pitch_and_family: reader.read_u8()?,
            face_name: [0; 32],
        };
        for unit in &mut font.face_name {
            *unit = reader.read_u16()?;
        }
        Ok(font)
    }
    /// Writes a `LogFont` field.
    pub fn write_to<W: Write>(&self, out: &mut W) -> io::Result<()> {
        out.put_i32(self.height)?;
        out.put_i32(self.width)?;
        out.put_i32(self.escapement)?;
        out.put_i32(self.orientation)?;
        out.put_i32(self.weight)?;
        out.put_u8(self.italic)?;
        out.put_u8(self.underline)?;
        out.put_u8(self.strike_out)?;
        out.put_u8(self.char_set)?;
        out.put_u8(self.out_precision)?;
        out.put_u8(self.clip_precision)?;
        out.put_u8(self.quality)?;
        out.put_u8(self.pitch_and_family)?;
        for unit in &self.face_name {
            out.put_u16(*unit)?;
        }
        Ok(())
    }
    /// The typeface name, decoded from UTF-16LE up to its terminating null.
    ///
    /// Unpaired surrogates are replaced with the Unicode replacement character
    /// instead of failing.
    pub fn face_name(&self) -> String {
        let units: Vec<u16> = self
            .face_name
            .iter()
            .copied()
            .take_while(|unit| *unit != 0)
            .collect();
        String::from_utf16_lossy(&units)
    }
}
