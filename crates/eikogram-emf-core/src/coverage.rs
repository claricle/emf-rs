//! Per-record coverage, including spec types never seen in the input.
//!
//! [`Coverage::add`] counts actual decoded payloads, not just the availability
//! of a decoder. EMF headers and all EOF records count; WMF's headers have no
//! record type code and do not. Embedded EMF+ records count in their own format,
//! in addition to their containing EMF comments.
//!
//! [`Coverage::to_json`] implements `docs/coverage-schema.json`: an array of
//! rows with `format`, `type`, `name`, `decoded` and `generic`. Rows include all
//! three spec vocabularies, even with no input, in WMF/EMF/EMF+ then numeric
//! code order. Unknown codes are retained as `UNKNOWN`. WMF counts keep the
//! full wire code, including noncanonical high bytes; names use its low byte.

use std::collections::BTreeMap;

use crate::emf_plus::EmfPlusBodyKind;
use crate::receipts::Json;
use crate::{EmfPlusBody, EmfRecord, Format, Metafile, WmfRecord};

/// One spec-defined record type and the parser's support for its payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordType {
    /// Canonical type code from the specification.
    pub code: u32,
    /// Name from the specification's RecordType enumeration.
    pub name: &'static str,
    /// Whether a well-formed payload can be decoded into fields.
    pub decoded: bool,
}

/// The complete spec table for a format, with support read from the decoders.
///
/// A supported type may still yield a generic record when its payload does not
/// match the layout. Use [`Coverage`] to measure those actual outcomes.
pub fn record_types(format: Format) -> Vec<RecordType> {
    let table = match format {
        Format::Wmf => WMF_TYPES,
        Format::Emf => EMF_TYPES,
        Format::EmfPlus => EMF_PLUS_TYPES,
    };
    table
        .iter()
        .map(|&(code, name)| RecordType {
            code,
            name,
            decoded: match format {
                Format::Wmf => crate::wmf::TYPED_RECORD_TYPES
                    .iter()
                    .any(|entry| u32::from(entry.code) & 0xff == code & 0xff),
                Format::Emf => {
                    code == crate::emf::EMR_HEADER
                        || crate::emf::TYPED_RECORD_TYPES
                            .iter()
                            .any(|entry| entry.code == code)
                }
                Format::EmfPlus => crate::emf_plus::RECORD_TYPES.iter().any(|entry| {
                    u32::from(entry.code) == code && entry.body != EmfPlusBodyKind::Undecoded
                }),
            },
        })
        .collect()
}

/// Counts for one format and wire type code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordCoverage {
    /// The record vocabulary, independent of the enclosing file's format.
    pub format: Format,
    /// The complete type code found on the wire.
    pub code: u32,
    /// The spec name, or `UNKNOWN` for an unrecognized type.
    pub name: &'static str,
    /// Records decoded into fields.
    pub decoded: u64,
    /// Records whose payload stayed generic.
    pub generic: u64,
}

impl RecordCoverage {
    /// All occurrences of this type, including undecoded payloads.
    pub fn total(&self) -> u64 {
        self.decoded + self.generic
    }
}

/// Accumulated coverage for any number of parsed metafiles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coverage {
    rows: [BTreeMap<u32, RecordCoverage>; 3],
}

impl Default for Coverage {
    fn default() -> Self {
        Self {
            rows: [Format::Wmf, Format::Emf, Format::EmfPlus].map(|format| {
                record_types(format)
                    .into_iter()
                    .map(|entry| {
                        (
                            entry.code,
                            RecordCoverage {
                                format,
                                code: entry.code,
                                name: entry.name,
                                decoded: 0,
                                generic: 0,
                            },
                        )
                    })
                    .collect()
            }),
        }
    }
}

impl Coverage {
    /// Counts one metafile, adding to any previously accumulated counts.
    pub fn add(&mut self, metafile: &Metafile) {
        match metafile {
            Metafile::Wmf(document) => {
                for record in document.records() {
                    self.tally(
                        Format::Wmf,
                        u32::from(record.function()),
                        !matches!(record, WmfRecord::Generic(_)),
                    );
                }
            }
            Metafile::Emf(document) => {
                self.tally(Format::Emf, crate::emf::EMR_HEADER, true);
                for record in document.records() {
                    self.tally(
                        Format::Emf,
                        record.record_type(),
                        !matches!(record, EmfRecord::Generic(_)),
                    );
                }
                if let Some(stream) = document.emf_plus() {
                    for record in stream.records() {
                        self.tally(
                            Format::EmfPlus,
                            u32::from(record.record_type()),
                            !matches!(record.body(), EmfPlusBody::Unknown),
                        );
                    }
                }
            }
        }
    }

    /// All spec rows, including unseen types, plus any non-spec wire codes.
    pub fn rows(&self) -> impl Iterator<Item = &RecordCoverage> {
        self.rows.iter().flat_map(|rows| rows.values())
    }

    /// The shared JSON report. A row's total is `decoded + generic`.
    pub fn to_json(&self) -> Json {
        Json::array(
            self.rows()
                .map(|row| {
                    Json::object(vec![
                        ("format", Json::String(format_name(row.format).to_owned())),
                        ("type", Json::Number(u64::from(row.code))),
                        ("name", Json::String(row.name.to_owned())),
                        ("decoded", Json::Number(row.decoded)),
                        ("generic", Json::Number(row.generic)),
                    ])
                })
                .collect(),
        )
    }

    fn tally(&mut self, format: Format, code: u32, decoded: bool) {
        let index = match format {
            Format::Wmf => 0,
            Format::Emf => 1,
            Format::EmfPlus => 2,
        };
        let row = self.rows[index].entry(code).or_insert_with(|| {
            // The WMF decoder accepts alternate high bytes, except for EOF.
            let name = if format == Format::Wmf && code & 0xff != 0 {
                WMF_TYPES
                    .iter()
                    .find(|(canonical, _)| canonical & 0xff == code & 0xff)
                    .map_or("UNKNOWN", |(_, name)| *name)
            } else {
                "UNKNOWN"
            };
            RecordCoverage {
                format,
                code,
                name,
                decoded: 0,
                generic: 0,
            }
        });
        if decoded {
            row.decoded += 1;
        } else {
            row.generic += 1;
        }
    }
}

fn format_name(format: Format) -> &'static str {
    match format {
        Format::Wmf => "wmf",
        Format::Emf => "emf",
        Format::EmfPlus => "emfplus",
    }
}

// RecordType enumeration (reserved gaps are not record types).
// https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-wmf/77db8158-96df-4656-a36c-3066de3d5f59
const WMF_TYPES: &[(u32, &str)] = &[
    (0x0000, "META_EOF"),
    (0x001E, "META_SAVEDC"),
    (0x0035, "META_REALIZEPALETTE"),
    (0x0037, "META_SETPALENTRIES"),
    (0x00F7, "META_CREATEPALETTE"),
    (0x0102, "META_SETBKMODE"),
    (0x0103, "META_SETMAPMODE"),
    (0x0104, "META_SETROP2"),
    (0x0105, "META_SETRELABS"),
    (0x0106, "META_SETPOLYFILLMODE"),
    (0x0107, "META_SETSTRETCHBLTMODE"),
    (0x0108, "META_SETTEXTCHAREXTRA"),
    (0x0127, "META_RESTOREDC"),
    (0x012A, "META_INVERTREGION"),
    (0x012B, "META_PAINTREGION"),
    (0x012C, "META_SELECTCLIPREGION"),
    (0x012D, "META_SELECTOBJECT"),
    (0x012E, "META_SETTEXTALIGN"),
    (0x0139, "META_RESIZEPALETTE"),
    (0x0142, "META_DIBCREATEPATTERNBRUSH"),
    (0x0149, "META_SETLAYOUT"),
    (0x01F0, "META_DELETEOBJECT"),
    (0x01F9, "META_CREATEPATTERNBRUSH"),
    (0x0201, "META_SETBKCOLOR"),
    (0x0209, "META_SETTEXTCOLOR"),
    (0x020A, "META_SETTEXTJUSTIFICATION"),
    (0x020B, "META_SETWINDOWORG"),
    (0x020C, "META_SETWINDOWEXT"),
    (0x020D, "META_SETVIEWPORTORG"),
    (0x020E, "META_SETVIEWPORTEXT"),
    (0x020F, "META_OFFSETWINDOWORG"),
    (0x0211, "META_OFFSETVIEWPORTORG"),
    (0x0213, "META_LINETO"),
    (0x0214, "META_MOVETO"),
    (0x0220, "META_OFFSETCLIPRGN"),
    (0x0228, "META_FILLREGION"),
    (0x0231, "META_SETMAPPERFLAGS"),
    (0x0234, "META_SELECTPALETTE"),
    (0x02FA, "META_CREATEPENINDIRECT"),
    (0x02FB, "META_CREATEFONTINDIRECT"),
    (0x02FC, "META_CREATEBRUSHINDIRECT"),
    (0x0324, "META_POLYGON"),
    (0x0325, "META_POLYLINE"),
    (0x0410, "META_SCALEWINDOWEXT"),
    (0x0412, "META_SCALEVIEWPORTEXT"),
    (0x0415, "META_EXCLUDECLIPRECT"),
    (0x0416, "META_INTERSECTCLIPRECT"),
    (0x0418, "META_ELLIPSE"),
    (0x0419, "META_FLOODFILL"),
    (0x041B, "META_RECTANGLE"),
    (0x041F, "META_SETPIXEL"),
    (0x0429, "META_FRAMEREGION"),
    (0x0436, "META_ANIMATEPALETTE"),
    (0x0521, "META_TEXTOUT"),
    (0x0538, "META_POLYPOLYGON"),
    (0x0548, "META_EXTFLOODFILL"),
    (0x061C, "META_ROUNDRECT"),
    (0x061D, "META_PATBLT"),
    (0x0626, "META_ESCAPE"),
    (0x06FF, "META_CREATEREGION"),
    (0x0817, "META_ARC"),
    (0x081A, "META_PIE"),
    (0x0830, "META_CHORD"),
    (0x0922, "META_BITBLT"),
    (0x0940, "META_DIBBITBLT"),
    (0x0A32, "META_EXTTEXTOUT"),
    (0x0B23, "META_STRETCHBLT"),
    (0x0B41, "META_DIBSTRETCHBLT"),
    (0x0D33, "META_SETDIBTODEV"),
    (0x0F43, "META_STRETCHDIB"),
];

// RecordType enumeration (reserved gaps are not record types).
// https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-emf/1eec80ba-799b-4784-a9ac-91597d590ae1
const EMF_TYPES: &[(u32, &str)] = &[
    (0x0001, "EMR_HEADER"),
    (0x0002, "EMR_POLYBEZIER"),
    (0x0003, "EMR_POLYGON"),
    (0x0004, "EMR_POLYLINE"),
    (0x0005, "EMR_POLYBEZIERTO"),
    (0x0006, "EMR_POLYLINETO"),
    (0x0007, "EMR_POLYPOLYLINE"),
    (0x0008, "EMR_POLYPOLYGON"),
    (0x0009, "EMR_SETWINDOWEXTEX"),
    (0x000A, "EMR_SETWINDOWORGEX"),
    (0x000B, "EMR_SETVIEWPORTEXTEX"),
    (0x000C, "EMR_SETVIEWPORTORGEX"),
    (0x000D, "EMR_SETBRUSHORGEX"),
    (0x000E, "EMR_EOF"),
    (0x000F, "EMR_SETPIXELV"),
    (0x0010, "EMR_SETMAPPERFLAGS"),
    (0x0011, "EMR_SETMAPMODE"),
    (0x0012, "EMR_SETBKMODE"),
    (0x0013, "EMR_SETPOLYFILLMODE"),
    (0x0014, "EMR_SETROP2"),
    (0x0015, "EMR_SETSTRETCHBLTMODE"),
    (0x0016, "EMR_SETTEXTALIGN"),
    (0x0017, "EMR_SETCOLORADJUSTMENT"),
    (0x0018, "EMR_SETTEXTCOLOR"),
    (0x0019, "EMR_SETBKCOLOR"),
    (0x001A, "EMR_OFFSETCLIPRGN"),
    (0x001B, "EMR_MOVETOEX"),
    (0x001C, "EMR_SETMETARGN"),
    (0x001D, "EMR_EXCLUDECLIPRECT"),
    (0x001E, "EMR_INTERSECTCLIPRECT"),
    (0x001F, "EMR_SCALEVIEWPORTEXTEX"),
    (0x0020, "EMR_SCALEWINDOWEXTEX"),
    (0x0021, "EMR_SAVEDC"),
    (0x0022, "EMR_RESTOREDC"),
    (0x0023, "EMR_SETWORLDTRANSFORM"),
    (0x0024, "EMR_MODIFYWORLDTRANSFORM"),
    (0x0025, "EMR_SELECTOBJECT"),
    (0x0026, "EMR_CREATEPEN"),
    (0x0027, "EMR_CREATEBRUSHINDIRECT"),
    (0x0028, "EMR_DELETEOBJECT"),
    (0x0029, "EMR_ANGLEARC"),
    (0x002A, "EMR_ELLIPSE"),
    (0x002B, "EMR_RECTANGLE"),
    (0x002C, "EMR_ROUNDRECT"),
    (0x002D, "EMR_ARC"),
    (0x002E, "EMR_CHORD"),
    (0x002F, "EMR_PIE"),
    (0x0030, "EMR_SELECTPALETTE"),
    (0x0031, "EMR_CREATEPALETTE"),
    (0x0032, "EMR_SETPALETTEENTRIES"),
    (0x0033, "EMR_RESIZEPALETTE"),
    (0x0034, "EMR_REALIZEPALETTE"),
    (0x0035, "EMR_EXTFLOODFILL"),
    (0x0036, "EMR_LINETO"),
    (0x0037, "EMR_ARCTO"),
    (0x0038, "EMR_POLYDRAW"),
    (0x0039, "EMR_SETARCDIRECTION"),
    (0x003A, "EMR_SETMITERLIMIT"),
    (0x003B, "EMR_BEGINPATH"),
    (0x003C, "EMR_ENDPATH"),
    (0x003D, "EMR_CLOSEFIGURE"),
    (0x003E, "EMR_FILLPATH"),
    (0x003F, "EMR_STROKEANDFILLPATH"),
    (0x0040, "EMR_STROKEPATH"),
    (0x0041, "EMR_FLATTENPATH"),
    (0x0042, "EMR_WIDENPATH"),
    (0x0043, "EMR_SELECTCLIPPATH"),
    (0x0044, "EMR_ABORTPATH"),
    (0x0046, "EMR_COMMENT"),
    (0x0047, "EMR_FILLRGN"),
    (0x0048, "EMR_FRAMERGN"),
    (0x0049, "EMR_INVERTRGN"),
    (0x004A, "EMR_PAINTRGN"),
    (0x004B, "EMR_EXTSELECTCLIPRGN"),
    (0x004C, "EMR_BITBLT"),
    (0x004D, "EMR_STRETCHBLT"),
    (0x004E, "EMR_MASKBLT"),
    (0x004F, "EMR_PLGBLT"),
    (0x0050, "EMR_SETDIBITSTODEVICE"),
    (0x0051, "EMR_STRETCHDIBITS"),
    (0x0052, "EMR_EXTCREATEFONTINDIRECTW"),
    (0x0053, "EMR_EXTTEXTOUTA"),
    (0x0054, "EMR_EXTTEXTOUTW"),
    (0x0055, "EMR_POLYBEZIER16"),
    (0x0056, "EMR_POLYGON16"),
    (0x0057, "EMR_POLYLINE16"),
    (0x0058, "EMR_POLYBEZIERTO16"),
    (0x0059, "EMR_POLYLINETO16"),
    (0x005A, "EMR_POLYPOLYLINE16"),
    (0x005B, "EMR_POLYPOLYGON16"),
    (0x005C, "EMR_POLYDRAW16"),
    (0x005D, "EMR_CREATEMONOBRUSH"),
    (0x005E, "EMR_CREATEDIBPATTERNBRUSHPT"),
    (0x005F, "EMR_EXTCREATEPEN"),
    (0x0060, "EMR_POLYTEXTOUTA"),
    (0x0061, "EMR_POLYTEXTOUTW"),
    (0x0062, "EMR_SETICMMODE"),
    (0x0063, "EMR_CREATECOLORSPACE"),
    (0x0064, "EMR_SETCOLORSPACE"),
    (0x0065, "EMR_DELETECOLORSPACE"),
    (0x0066, "EMR_GLSRECORD"),
    (0x0067, "EMR_GLSBOUNDEDRECORD"),
    (0x0068, "EMR_PIXELFORMAT"),
    (0x0069, "EMR_DRAWESCAPE"),
    (0x006A, "EMR_EXTESCAPE"),
    (0x006C, "EMR_SMALLTEXTOUT"),
    (0x006D, "EMR_FORCEUFIMAPPING"),
    (0x006E, "EMR_NAMEDESCAPE"),
    (0x006F, "EMR_COLORCORRECTPALETTE"),
    (0x0070, "EMR_SETICMPROFILEA"),
    (0x0071, "EMR_SETICMPROFILEW"),
    (0x0072, "EMR_ALPHABLEND"),
    (0x0073, "EMR_SETLAYOUT"),
    (0x0074, "EMR_TRANSPARENTBLT"),
    (0x0076, "EMR_GRADIENTFILL"),
    (0x0077, "EMR_SETLINKEDUFIS"),
    (0x0078, "EMR_SETTEXTJUSTIFICATION"),
    (0x0079, "EMR_COLORMATCHTOTARGETW"),
    (0x007A, "EMR_CREATECOLORSPACEW"),
];

// RecordType enumeration (reserved gaps are not record types).
// https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-emfplus/abffcb71-1b31-414f-b032-f1e00c57a48a
const EMF_PLUS_TYPES: &[(u32, &str)] = &[
    (0x4001, "EmfPlusHeader"),
    (0x4002, "EmfPlusEndOfFile"),
    (0x4003, "EmfPlusComment"),
    (0x4004, "EmfPlusGetDC"),
    (0x4005, "EmfPlusMultiFormatStart"),
    (0x4006, "EmfPlusMultiFormatSection"),
    (0x4007, "EmfPlusMultiFormatEnd"),
    (0x4008, "EmfPlusObject"),
    (0x4009, "EmfPlusClear"),
    (0x400A, "EmfPlusFillRects"),
    (0x400B, "EmfPlusDrawRects"),
    (0x400C, "EmfPlusFillPolygon"),
    (0x400D, "EmfPlusDrawLines"),
    (0x400E, "EmfPlusFillEllipse"),
    (0x400F, "EmfPlusDrawEllipse"),
    (0x4010, "EmfPlusFillPie"),
    (0x4011, "EmfPlusDrawPie"),
    (0x4012, "EmfPlusDrawArc"),
    (0x4013, "EmfPlusFillRegion"),
    (0x4014, "EmfPlusFillPath"),
    (0x4015, "EmfPlusDrawPath"),
    (0x4016, "EmfPlusFillClosedCurve"),
    (0x4017, "EmfPlusDrawClosedCurve"),
    (0x4018, "EmfPlusDrawCurve"),
    (0x4019, "EmfPlusDrawBeziers"),
    (0x401A, "EmfPlusDrawImage"),
    (0x401B, "EmfPlusDrawImagePoints"),
    (0x401C, "EmfPlusDrawString"),
    (0x401D, "EmfPlusSetRenderingOrigin"),
    (0x401E, "EmfPlusSetAntiAliasMode"),
    (0x401F, "EmfPlusSetTextRenderingHint"),
    (0x4020, "EmfPlusSetTextContrast"),
    (0x4021, "EmfPlusSetInterpolationMode"),
    (0x4022, "EmfPlusSetPixelOffsetMode"),
    (0x4023, "EmfPlusSetCompositingMode"),
    (0x4024, "EmfPlusSetCompositingQuality"),
    (0x4025, "EmfPlusSave"),
    (0x4026, "EmfPlusRestore"),
    (0x4027, "EmfPlusBeginContainer"),
    (0x4028, "EmfPlusBeginContainerNoParams"),
    (0x4029, "EmfPlusEndContainer"),
    (0x402A, "EmfPlusSetWorldTransform"),
    (0x402B, "EmfPlusResetWorldTransform"),
    (0x402C, "EmfPlusMultiplyWorldTransform"),
    (0x402D, "EmfPlusTranslateWorldTransform"),
    (0x402E, "EmfPlusScaleWorldTransform"),
    (0x402F, "EmfPlusRotateWorldTransform"),
    (0x4030, "EmfPlusSetPageTransform"),
    (0x4031, "EmfPlusResetClip"),
    (0x4032, "EmfPlusSetClipRect"),
    (0x4033, "EmfPlusSetClipPath"),
    (0x4034, "EmfPlusSetClipRegion"),
    (0x4035, "EmfPlusOffsetClip"),
    (0x4036, "EmfPlusDrawDriverstring"),
    (0x4037, "EmfPlusStrokeFillPath"),
    (0x4038, "EmfPlusSerializableObject"),
    (0x4039, "EmfPlusSetTSGraphics"),
    (0x403A, "EmfPlusSetTSClip"),
];
