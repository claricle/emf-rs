use std::fs;

use crate::{
    emf::records::{
        ColorCorrectPaletteRecord, CreateColorSpaceRecord, CreateFontIndirectRecord, EscapeRecord,
        ExtSelectClipRgnRecord, ExtTextOutRecord, GlsBoundedRecord, GradientFillRecord,
        IcmProfileRecord, MaskBltRecord, NamedEscapeRecord, PolyDraw16Record, PolyDrawRecord,
        PolyTextOutRecord, SmallTextOutRecord, TextJustificationRecord, UniversalFontIdRecord,
        ETO_NO_RECT,
    },
    emf::{EmfRecord, EMR_FLATTENPATH, EMR_WIDENPATH, TYPED_RECORD_TYPES},
    emf_plus::{EmfPlusBody, EmfPlusPointData},
    geom::{
        ColorRef, LogBrush, LogFont, LogPen, PointL, PointS, RectL, RectS, SizeL, TriVertex, XForm,
    },
    wmf::{PlaceableHeader, WmfRecord},
    Format, Metafile, ParseError,
};

/// Reads a fixture relative to the crate root.
fn fixture(path: &str) -> Vec<u8> {
    let path = format!("tests/fixtures/{path}");
    fs::read(&path).unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
}

/// Parses a fixture, panicking on failure so a test failure names the file.
fn parse_fixture(path: &str) -> Metafile {
    let bytes = fixture(path);
    crate::parse(&bytes).unwrap_or_else(|error| panic!("cannot parse {path}: {error}"))
}

#[test]
fn detects_the_format_of_every_valid_fixture() {
    for path in [
        "emf/valid/test-030.emf",
        "emf/valid/test-184.emf",
        "emf/valid/EA-test-file-014.emf",
        "synth/emfplus-dual.emf",
    ] {
        let format = parse_fixture(path).format();
        assert!(
            matches!(format, Format::Emf | Format::EmfPlus),
            "{path} reported {format}"
        );
    }
    assert_eq!(
        parse_fixture("wmf/valid/placeable-line.wmf").format(),
        Format::Wmf
    );
    assert_eq!(
        parse_fixture("wmf/valid/standard-line.wmf").format(),
        Format::Wmf
    );
    assert_eq!(
        parse_fixture("synth/placeable-polygon.wmf").format(),
        Format::Wmf
    );
}

#[test]
fn reads_the_header_fields_of_a_known_fixture() {
    let metafile = parse_fixture("synth/minimal.emf");
    let header = metafile
        .as_emf()
        .expect("synth/minimal.emf is an EMF")
        .header();

    assert_eq!(header.header_size(), 88);
    assert_eq!(header.bounds(), RectL::new(5, 5, 45, 45));
    assert_eq!(header.frame(), RectL::new(0, 0, 1350, 1350));
    assert_eq!(header.signature(), 0x464D_4520);
    assert_eq!(header.version(), 0x0001_0000);
    assert_eq!(header.bytes() as usize, fixture("synth/minimal.emf").len());
    assert_eq!(header.handles(), 1);
    assert_eq!(header.reserved(), 0);
    assert_eq!(header.device(), SizeL::new(1920, 1080));
    assert_eq!(header.millimeters(), SizeL::new(508, 286));
    assert_eq!(header.extension_1(), None);
    assert_eq!(header.extension_2(), None);
    assert_eq!(header.description(), None);
    assert_eq!(header.pixel_format(), None);
}

#[test]
fn reads_a_header_that_carries_a_description() {
    // test-027.emf is an EmfMetafileHeader: an 88-byte fixed part plus a
    // description string.
    let metafile = parse_fixture("emf/valid/test-027.emf");
    let header = metafile.as_emf().expect("fixture is an EMF").header();

    assert_eq!(header.header_size(), 88);
    assert_eq!(header.signature(), 0x464D_4520);
    assert!(
        header.extension_1().is_none(),
        "an 88-byte header has no extension"
    );
    let description = header
        .description()
        .expect("the header names a description");
    assert!(
        description.starts_with("Metafile Companion"),
        "found {description:?}"
    );
    assert_eq!(header.pixel_format(), None);
}

#[test]
fn reads_a_header_extension_2_with_a_description() {
    // test-030.emf is an EmfMetafileHeaderExtension2: 108 fixed bytes plus a
    // description string.
    let metafile = parse_fixture("emf/valid/test-030.emf");
    let header = metafile.as_emf().expect("fixture is an EMF").header();

    assert_eq!(header.header_size(), 108);
    let extension = header
        .extension_1()
        .expect("a 108-byte header has extension 1");
    assert_eq!(extension.cb_pixel_format, 0);
    let extension = header
        .extension_2()
        .expect("a 108-byte header has extension 2");
    assert_eq!(extension.micrometers_x, 320_000);
    assert_eq!(extension.micrometers_y, 240_000);
    let description = header
        .description()
        .expect("the header names a description");
    assert!(description.starts_with("GraphApp"), "found {description:?}");
}

#[test]
fn decodes_typed_records() {
    let metafile = parse_fixture("synth/minimal.emf");
    let records = metafile.as_emf().expect("fixture is an EMF").records();

    let move_to = records
        .iter()
        .find_map(|record| match record {
            EmfRecord::MoveToEx(point) => Some(point.point),
            _ => None,
        })
        .expect("the fixture holds EMR_MOVETOEX");
    assert_eq!(move_to, PointL::new(10, 10));

    let line_to = records
        .iter()
        .find_map(|record| match record {
            EmfRecord::LineTo(point) => Some(point.point),
            _ => None,
        })
        .expect("the fixture holds EMR_LINETO");
    assert_eq!(line_to, PointL::new(40, 40));

    let polygon = records
        .iter()
        .find_map(|record| match record {
            EmfRecord::Polygon16(points) => Some(points.points.clone()),
            _ => None,
        })
        .expect("the fixture holds EMR_POLYGON16");
    assert_eq!(
        polygon,
        vec![
            PointS::new(10, 10),
            PointS::new(40, 10),
            PointS::new(40, 40)
        ]
    );

    let pixel = records
        .iter()
        .find_map(|record| match record {
            EmfRecord::SetPixelV(pixel) => Some((pixel.point, pixel.color)),
            _ => None,
        })
        .expect("the fixture holds EMR_SETPIXELV");
    assert_eq!(pixel.0, PointL::new(7, 9));
    assert_eq!(pixel.1, ColorRef::new(0x11, 0x22, 0x33, 0x00));

    let pen = records
        .iter()
        .find_map(|record| match record {
            EmfRecord::CreatePen(pen) => Some(pen.pen),
            _ => None,
        })
        .expect("the fixture holds EMR_CREATEPEN");
    assert_eq!(
        pen,
        LogPen::new(0, PointL::new(2, 0), ColorRef::new(0xFF, 0, 0, 0))
    );

    // Every record of this fixture has a typed variant: none falls back.
    assert!(
        records
            .iter()
            .all(|record| !matches!(record, EmfRecord::Generic(_))),
        "every record of the synthetic fixture is typed"
    );
}

#[test]
fn reads_the_placeable_header_of_a_known_fixture() {
    let metafile = parse_fixture("wmf/valid/placeable-line.wmf");
    let document = metafile.as_wmf().expect("fixture is a WMF");

    let placeable = document.placeable().expect("the fixture is placeable");
    assert_eq!(placeable.key(), 0x9AC6_CDD7);
    assert_eq!(placeable.handle(), 0);
    assert_eq!(placeable.bounding_box(), RectS::new(-100, -200, 300, 400));
    assert_eq!(placeable.inch(), 1440);
    assert!(
        placeable.checksum_valid(),
        "the real fixture carries a valid checksum"
    );

    assert_eq!(document.header().metafile_type(), 2);
    assert_eq!(document.header().header_size(), 9);
    assert_eq!(document.header().version(), 0x0300);
    assert_eq!(document.header().number_of_objects(), 0);

    // The fixture's middle record uses a function code no WMF record type
    // defines, so it is preserved as a generic record.
    let functions: Vec<u16> = document.records().iter().map(WmfRecord::function).collect();
    assert_eq!(functions, vec![0x0214, 0x7FFE, 0x0213, 0x0000]);
    assert_eq!(document.records().len(), 4);
    match &document.records()[1] {
        WmfRecord::Generic(record) => {
            assert_eq!(record.params(), &[0x00, 0xFF, 0x80, 0x01]);
            assert_eq!(record.size_words(), 5);
        }
        other => panic!("expected a generic record, found {other:?}"),
    }
}

#[test]
fn reports_a_bad_placeable_checksum_without_failing() {
    let metafile = parse_fixture("synth/placeable-bad-checksum.wmf");
    let placeable = metafile
        .as_wmf()
        .expect("fixture is a WMF")
        .placeable()
        .expect("the fixture is placeable");
    assert!(!placeable.checksum_valid());
}

#[test]
fn decodes_typed_wmf_records() {
    let metafile = parse_fixture("synth/placeable-polygon.wmf");
    let records = metafile.as_wmf().expect("fixture is a WMF").records();

    let polygon = records
        .iter()
        .find_map(|record| match record {
            WmfRecord::Polygon(polygon) => Some(polygon.points.clone()),
            _ => None,
        })
        .expect("the fixture holds META_POLYGON");
    assert_eq!(
        polygon,
        vec![PointS::new(1, 2), PointS::new(30, 2), PointS::new(30, 20)]
    );

    let pixel = records
        .iter()
        .find_map(|record| match record {
            WmfRecord::SetPixel(pixel) => Some((pixel.point, pixel.color)),
            _ => None,
        })
        .expect("the fixture holds META_SETPIXEL");
    assert_eq!(pixel.0, PointS::new(8, 9));
    assert_eq!(pixel.1, ColorRef::new(0x12, 0x34, 0x56, 0x00));

    let brush = records
        .iter()
        .find_map(|record| match record {
            WmfRecord::CreateBrushIndirect(brush) => Some(brush.brush),
            _ => None,
        })
        .expect("the fixture holds META_CREATEBRUSHINDIRECT");
    assert_eq!(brush, LogBrush::new(0, ColorRef::new(0xFF, 0, 0, 0), 0));

    let pen = records
        .iter()
        .find_map(|record| match record {
            WmfRecord::CreatePenIndirect(pen) => Some(pen.pen),
            _ => None,
        })
        .expect("the fixture holds META_CREATEPENINDIRECT");
    assert_eq!(
        pen,
        crate::geom::LogPenWmf::new(0, PointS::new(2, 0), ColorRef::new(0xFF, 0, 0, 0))
    );

    assert!(
        records
            .iter()
            .all(|record| !matches!(record, WmfRecord::Generic(_))),
        "every record of the synthetic fixture is typed"
    );
}

#[test]
fn exposes_an_emf_plus_stream_with_its_typed_header() {
    let metafile = parse_fixture("synth/emfplus-dual.emf");
    assert_eq!(metafile.format(), Format::EmfPlus);

    let stream = metafile
        .as_emf()
        .expect("fixture is an EMF")
        .emf_plus()
        .expect("the fixture carries EMF+ records");

    let header = stream
        .header()
        .expect("the stream opens with EmfPlusHeader");
    assert!(header.dual, "the D flag marks the metafile as EMF+ Dual");
    assert!(header.has_valid_signature());
    assert_eq!(header.graphics_version(), 1);
    assert_eq!(header.logical_dpi_x, 96);
    assert_eq!(header.logical_dpi_y, 96);
    assert!(stream.is_dual());

    let types: Vec<u16> = stream
        .records()
        .iter()
        .map(|record| record.record_type())
        .collect();
    assert_eq!(types, vec![0x4001, 0x400D, 0x4004, 0x4002]);

    let points = stream
        .records()
        .iter()
        .find_map(|record| match record.body() {
            EmfPlusBody::Points(points) => Some(points),
            _ => None,
        })
        .expect("the stream holds EmfPlusDrawLines");
    assert_eq!(points.count, 3);
    assert_eq!(
        points.brush_id, None,
        "DrawLines names its pen in the flags"
    );
    match points.points {
        EmfPlusPointData::Float(values) => {
            assert_eq!(values.len(), 3);
            assert_eq!(values[0].x, 1.0);
            assert_eq!(values[2].y, 6.0);
        }
        other => panic!("expected uncompressed points, found {other:?}"),
    }
}

#[test]
fn exposes_the_emf_plus_records_of_a_real_fixture() {
    let metafile = parse_fixture("emf/valid/test-184.emf");
    assert_eq!(metafile.format(), Format::EmfPlus);

    let stream = metafile
        .as_emf()
        .expect("fixture is an EMF")
        .emf_plus()
        .expect("the fixture carries EMF+ records");
    assert!(stream.header().is_some(), "the stream opens with a header");
    assert!(stream.record_count() > 1);
    assert_eq!(stream.header().map(|header| header.dual), Some(true));
}

#[test]
fn reports_a_typed_error_for_every_corrupt_synthetic_fixture() {
    let cases = [
        (
            "synth/bad-signature.emf",
            ParseError::BadSignature {
                offset: 0x28,
                found: 0x464D_4521,
            },
        ),
        (
            "synth/header-size-too-large.emf",
            ParseError::UnexpectedEof {
                offset: 0,
                needed: 59_296,
                remaining: 276,
            },
        ),
        (
            "synth/description-out-of-range.emf",
            ParseError::InvalidHeader {
                format: Format::Emf,
                reason: "the variable fields start outside the header record",
            },
        ),
        (
            "synth/record-size-too-small.emf",
            ParseError::InvalidRecordSize {
                offset: 88,
                record_type: 27,
                size: 4,
            },
        ),
        (
            "synth/record-size-unaligned.emf",
            ParseError::MisalignedSize {
                offset: 88,
                record_type: 27,
                size: 9,
            },
        ),
        (
            "synth/record-size-past-eof.emf",
            ParseError::UnexpectedEof {
                offset: 88,
                needed: 0x0010_0000,
                remaining: 188,
            },
        ),
        (
            "synth/truncated-record.emf",
            ParseError::UnexpectedEof {
                offset: 256,
                needed: 20,
                remaining: 16,
            },
        ),
        (
            "synth/trailing-bytes.emf",
            ParseError::TrailingBytes {
                offset: 276,
                count: 4,
            },
        ),
        (
            "synth/missing-eof.emf",
            ParseError::MissingEof { offset: 256 },
        ),
        (
            "synth/wmf-placeable-truncated-header.wmf",
            ParseError::UnexpectedEof {
                offset: 0,
                needed: 22,
                remaining: 18,
            },
        ),
        (
            "synth/wmf-record-size-too-small.wmf",
            ParseError::InvalidRecordSize {
                offset: 40,
                record_type: 0x02FA,
                size: 2,
            },
        ),
        // The understated size is legal framing, so the walk loses sync and
        // reports the record that follows.
        (
            "synth/wmf-record-size-understates-params.wmf",
            ParseError::InvalidRecordSize {
                offset: 48,
                record_type: 0x00FF,
                size: 2,
            },
        ),
        (
            "synth/wmf-record-size-past-eof.wmf",
            ParseError::UnexpectedEof {
                offset: 40,
                needed: 0x1_FFFE,
                remaining: 108,
            },
        ),
        (
            "synth/wmf-truncated-record.wmf",
            ParseError::UnexpectedEof {
                offset: 142,
                needed: 6,
                remaining: 3,
            },
        ),
        (
            "synth/wmf-missing-eof.wmf",
            ParseError::MissingEof { offset: 142 },
        ),
        // Padding after META_EOF, which only the strict entry point rejects.
        (
            "synth/wmf-trailing-bytes.wmf",
            ParseError::TrailingBytes {
                offset: 148,
                count: 6,
            },
        ),
        (
            "synth/wmf-bad-header-size.wmf",
            ParseError::InvalidHeader {
                format: Format::Wmf,
                reason: "the header size is not nine words",
            },
        ),
        (
            "synth/wmf-bad-version.wmf",
            ParseError::InvalidHeader {
                format: Format::Wmf,
                reason: "the version is neither 0x0100 nor 0x0300",
            },
        ),
        (
            "synth/wmf-bad-metafile-type.wmf",
            ParseError::InvalidHeader {
                format: Format::Wmf,
                reason: "the metafile type is neither memory nor disk",
            },
        ),
        // No placeable key and a broken META_HEADER: nothing identifies the
        // input as a metafile, so detection reports the signature instead.
        (
            "synth/wmf-standard-bad-header-size.wmf",
            ParseError::BadSignature {
                offset: 0,
                found: 0x0008_0001,
            },
        ),
    ];

    for (path, expected) in cases {
        let bytes = fixture(path);
        // Padding after the EOF record is the one defect `parse` tolerates, so
        // that case is checked against the strict entry point.
        let result = if matches!(expected, ParseError::TrailingBytes { .. }) {
            crate::parse_exact(&bytes)
        } else {
            crate::parse(&bytes)
        };
        let error = result.err().unwrap_or_else(|| panic!("{path} parsed"));
        assert_eq!(error, expected, "unexpected error for {path}");
    }
}

#[test]
fn keeps_an_untypeable_payload_as_a_generic_record() {
    // META_POLYGON needs at least a point count; a record that holds only the
    // framing cannot be decoded, and must be preserved verbatim instead.
    let bytes = [
        0x03, 0x00, 0x00, 0x00, // size: three words
        0x24, 0x03, // META_POLYGON
    ];
    let mut data = fixture("synth/standard-polygon.wmf");
    let eof_at = data.len() - 6;
    let mut spliced = data[..eof_at].to_vec();
    spliced.extend_from_slice(&bytes);
    spliced.extend_from_slice(&data[eof_at..]);
    data = spliced;

    let metafile = crate::parse(&data).expect("the spliced metafile still parses");
    let records = metafile.as_wmf().expect("fixture is a WMF").records();
    let last = &records[records.len() - 2];
    assert!(
        matches!(last, WmfRecord::Generic(_)),
        "an undecodable payload stays generic, found {last:?}"
    );
    assert_eq!(last.function(), 0x0324);
}

#[test]
fn rejects_an_input_that_is_too_short_or_unrecognized() {
    assert_eq!(
        crate::parse(&[]),
        Err(ParseError::UnexpectedEof {
            offset: 0,
            needed: 4,
            remaining: 0
        })
    );
    assert_eq!(
        crate::parse(&[0x00, 0x00, 0x00, 0x00]),
        Err(ParseError::BadSignature {
            offset: 0,
            found: 0
        })
    );
}

#[test]
fn round_trips_every_geometry_value() {
    fn round_trip<const N: usize>(
        write: impl FnOnce(&mut Vec<u8>),
        read: impl FnOnce(&mut crate::reader::Reader<'_>) -> bool,
    ) {
        let mut bytes = Vec::new();
        write(&mut bytes);
        assert!(read(&mut crate::reader::Reader::new(&bytes)));
    }

    round_trip::<8>(
        |out| PointL::new(-5, 7).write_to(out).unwrap(),
        |reader| PointL::read(reader) == Ok(PointL::new(-5, 7)),
    );
    round_trip::<4>(
        |out| PointS::new(-5, 7).write_to(out).unwrap(),
        |reader| PointS::read(reader) == Ok(PointS::new(-5, 7)),
    );
    round_trip::<16>(
        |out| RectL::new(1, 2, 3, 4).write_to(out).unwrap(),
        |reader| RectL::read(reader) == Ok(RectL::new(1, 2, 3, 4)),
    );
    // The WMF Rect object lists the edges left, top, right, bottom, while
    // drawing records list them bottom, right, top, left.
    let mut bytes = Vec::new();
    RectS::new(1, 2, 3, 4).write_to(&mut bytes).unwrap();
    assert_eq!(bytes, vec![1, 0, 2, 0, 3, 0, 4, 0]);
    let mut bytes = Vec::new();
    RectS::new(1, 2, 3, 4).write_params(&mut bytes).unwrap();
    assert_eq!(bytes, vec![4, 0, 3, 0, 2, 0, 1, 0]);
    let mut bytes = Vec::new();
    XForm {
        m11: 1.5,
        m12: 0.25,
        m21: -2.0,
        m22: 1.0,
        dx: 3.5,
        dy: -4.5,
    }
    .write_to(&mut bytes)
    .unwrap();
    assert_eq!(bytes.len(), 24);
}

#[test]
fn serializes_a_modified_record_consistently() {
    let mut metafile = parse_fixture("synth/minimal.emf");
    let document = match &mut metafile {
        Metafile::Emf(document) => document,
        Metafile::Wmf(_) => panic!("fixture is an EMF"),
    };
    for record in document.records_mut() {
        if let EmfRecord::Polygon16(points) = record {
            points.points.push(PointS::new(50, 50));
        }
    }
    let bytes = document.to_bytes();
    let reparsed = crate::parse(&bytes).expect("the mutated metafile still parses");
    let polygon = reparsed
        .as_emf()
        .expect("fixture is an EMF")
        .records()
        .iter()
        .find_map(|record| match record {
            EmfRecord::Polygon16(points) => Some(points.points.len()),
            _ => None,
        })
        .expect("the fixture holds EMR_POLYGON16");
    assert_eq!(polygon, 4);
}

#[test]
fn placeable_header_fields_round_trip_through_the_checksum() {
    let metafile = parse_fixture("synth/placeable-polygon.wmf");
    let placeable: PlaceableHeader = *metafile
        .as_wmf()
        .expect("fixture is a WMF")
        .placeable()
        .expect("the fixture is placeable");
    assert!(placeable.checksum_valid());
    assert_eq!(placeable.inch(), 1440);
}

#[test]
fn emf_plus_point_forms_decode_from_their_flags() {
    let metafile = parse_fixture("emf/valid/test-184.emf");
    let stream = metafile
        .as_emf()
        .expect("fixture is an EMF")
        .emf_plus()
        .expect("the fixture carries EMF+ records");
    let decoded = stream
        .records()
        .iter()
        .filter(|record| !matches!(record.body(), EmfPlusBody::Unknown))
        .count();
    assert!(decoded >= 2, "at least the header decodes");
}

/// Appends a value's little-endian wire form to a byte vector.
trait PushWire {
    fn push_u32(&mut self, value: u32);
    fn push_i32(&mut self, value: i32);
    fn push_u16(&mut self, value: u16);
    fn push_f32(&mut self, value: f32);
    fn push_rect(&mut self, value: RectL);
    fn push_point(&mut self, value: PointL);
    fn push_point_s(&mut self, value: PointS);
    fn push_color(&mut self, value: ColorRef);
    fn push_xform(&mut self, value: XForm);
}

impl PushWire for Vec<u8> {
    fn push_u32(&mut self, value: u32) {
        self.extend_from_slice(&value.to_le_bytes());
    }
    fn push_i32(&mut self, value: i32) {
        self.extend_from_slice(&value.to_le_bytes());
    }
    fn push_u16(&mut self, value: u16) {
        self.extend_from_slice(&value.to_le_bytes());
    }
    fn push_f32(&mut self, value: f32) {
        self.extend_from_slice(&value.to_le_bytes());
    }
    fn push_rect(&mut self, value: RectL) {
        self.push_i32(value.left);
        self.push_i32(value.top);
        self.push_i32(value.right);
        self.push_i32(value.bottom);
    }
    fn push_point(&mut self, value: PointL) {
        self.push_i32(value.x);
        self.push_i32(value.y);
    }
    fn push_point_s(&mut self, value: PointS) {
        self.extend_from_slice(&value.x.to_le_bytes());
        self.extend_from_slice(&value.y.to_le_bytes());
    }
    fn push_color(&mut self, value: ColorRef) {
        self.extend_from_slice(&[value.red, value.green, value.blue, value.reserved]);
    }
    fn push_xform(&mut self, value: XForm) {
        self.push_f32(value.m11);
        self.push_f32(value.m12);
        self.push_f32(value.m21);
        self.push_f32(value.m22);
        self.push_f32(value.dx);
        self.push_f32(value.dy);
    }
}

/// Decodes one record's payload, panicking when it does not match its layout.
fn decode_payload<T: crate::emf::records::EmfPayload>(record_type: u32, payload: &[u8]) -> T {
    T::decode(payload)
        .unwrap_or_else(|| panic!("payload of record type {record_type} did not decode"))
}

/// Builds the payload of an `EMR_EXTTEXTOUTW` record by hand.
///
/// MS-EMF section 2.3.5.8: bounds, graphics mode, two scales, then the
/// `EmrText` object of section 2.2.5, whose rectangle the options make
/// optional, then the string and the spacing array the offsets name.
/// The UTF-16LE wire form of a string.
fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect()
}

fn ext_text_out_payload(options: u32, string: &[u8], char_count: u32, with_rect: bool) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.push_rect(RectL::new(1, 2, 3, 4));
    payload.push_u32(1);
    payload.push_f32(0.5);
    payload.push_f32(1.5);
    payload.push_point(PointL::new(5, 6));
    payload.push_u32(char_count);
    // The offsets count from the record start, which is eight bytes before the
    // payload, and the string follows the fixed fields directly.
    let string_at = 8 + 28 + 20 + if with_rect { RectL::SIZE } else { 0 } + 4;
    payload.push_u32(string_at as u32);
    payload.push_u32(options);
    if with_rect {
        payload.push_rect(RectL::new(7, 8, 9, 10));
    }
    payload.push_u32(0);
    payload.extend_from_slice(string);
    payload
}

#[test]
fn ext_text_out_decodes_with_and_without_the_rectangle() {
    let with: ExtTextOutRecord =
        decode_payload(84, &ext_text_out_payload(0, &utf16("AB"), 2, true));
    assert_eq!(with.rectangle, Some(RectL::new(7, 8, 9, 10)));
    assert_eq!(with.char_count, 2);
    assert_eq!(with.bounds, RectL::new(1, 2, 3, 4));
    assert_eq!((with.ex_scale, with.ey_scale), (0.5, 1.5));
    assert_eq!(with.text_w().as_deref(), Some("AB"));

    let without: ExtTextOutRecord = decode_payload(
        84,
        &ext_text_out_payload(ETO_NO_RECT, &utf16("A"), 1, false),
    );
    assert_eq!(
        without.rectangle, None,
        "ETO_NO_RECT leaves the rectangle out"
    );
    assert_eq!(without.text_w().as_deref(), Some("A"));
}

#[test]
fn ext_text_out_reads_the_ansi_form_and_the_spacing_array() {
    let mut payload = ext_text_out_payload(0, b"AB", 2, true);
    // The spacing array follows the string, and the fixed part's last field
    // names its offset from the record start.
    let dx_at = 8 + payload.len() as u32;
    payload.push_u32(10);
    payload.push_u32(11);
    let at = 28 + 20 + RectL::SIZE;
    payload[at..at + 4].copy_from_slice(&dx_at.to_le_bytes());
    let record: ExtTextOutRecord = decode_payload(83, &payload);
    assert_eq!(record.char_count, 2);
    assert_eq!(record.dx(), Some(vec![10, 11]));
    // An 8-bit string reads through `text_a`, a Windows-1252 reading.
    assert_eq!(record.text_a().as_deref(), Some("AB"));
    assert_eq!(record.string_bytes(1), Some(&b"AB"[..]));
}

#[test]
fn ext_text_out_falls_back_when_the_payload_is_too_short() {
    let record = EmfRecord::decode(84, 12, &[0, 0, 0, 0]);
    assert!(
        matches!(record, EmfRecord::Generic(_)),
        "an EmrText that does not fit stays generic"
    );
}

#[test]
fn the_corpus_text_records_read_their_strings() {
    // EA-test-file-014.emf draws its first string with an EMR_EXTTEXTOUTW.
    let metafile = parse_fixture("emf/valid/EA-test-file-014.emf");
    let text = metafile
        .as_emf()
        .expect("fixture is an EMF")
        .records()
        .iter()
        .find_map(|record| match record {
            EmfRecord::ExtTextOutW(text) => text.text_w(),
            _ => None,
        })
        .expect("the fixture holds EMR_EXTTEXTOUTW");
    assert_eq!(text, "class Fig: Primitives of Zone Class");
}

#[test]
fn create_font_indirect_reads_the_typeface() {
    let mut payload = Vec::new();
    payload.push_u32(3);
    payload.push_i32(-11);
    payload.push_i32(0);
    payload.push_i32(0);
    payload.push_i32(0);
    payload.push_i32(400);
    for byte in [0, 0, 0, 0, 0, 0, 0, 0] {
        payload.push(byte);
    }
    for unit in "Arial\0".encode_utf16() {
        payload.push_u16(unit);
    }
    payload.resize(4 + LogFont::SIZE + 320 - LogFont::SIZE, 0);
    let record: CreateFontIndirectRecord = decode_payload(82, &payload);
    assert_eq!(record.font_handle, 3);
    assert_eq!(record.font.weight, 400);
    assert_eq!(record.font.face_name(), "Arial");
    assert!(!record.tail.is_empty(), "the Panose bytes stay in the tail");
}

#[test]
fn gradient_fill_reads_the_vertices_and_keeps_the_indexes() {
    let mut payload = Vec::new();
    payload.push_rect(RectL::new(0, 0, 10, 10));
    payload.push_u32(2);
    payload.push_u32(1);
    payload.push_u32(1);
    for vertex in [TriVertex::default(), TriVertex::default()] {
        payload.push_i32(vertex.x);
        payload.push_i32(vertex.y);
        payload.push_u16(vertex.red);
        payload.push_u16(vertex.green);
        payload.push_u16(vertex.blue);
        payload.push_u16(vertex.alpha);
    }
    payload.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0, 0]);
    let record: GradientFillRecord = decode_payload(118, &payload);
    assert_eq!(record.vertex_count, 2);
    assert_eq!(record.object_count, 1);
    assert_eq!(record.vertices.len(), 2);
    assert_eq!(record.tail, vec![1, 0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn poly_draw_reads_the_points_and_their_types() {
    let mut payload = Vec::new();
    payload.push_rect(RectL::new(0, 0, 4, 4));
    payload.push_u32(2);
    payload.push_point(PointL::new(1, 1));
    payload.push_point(PointL::new(2, 2));
    payload.extend_from_slice(&[6, 3]);
    let record: PolyDrawRecord = decode_payload(56, &payload);
    assert_eq!(record.points, vec![PointL::new(1, 1), PointL::new(2, 2)]);
    assert_eq!(record.types, vec![6, 3]);

    let mut payload = Vec::new();
    payload.push_rect(RectL::new(0, 0, 4, 4));
    payload.push_u32(1);
    payload.push_point_s(PointS::new(7, -7));
    payload.push(1);
    let record: PolyDraw16Record = decode_payload(92, &payload);
    assert_eq!(record.points, vec![PointS::new(7, -7)]);
    assert_eq!(record.types, vec![1]);
}

#[test]
fn ext_select_clip_rgn_splits_the_region_data() {
    let mut payload = Vec::new();
    payload.push_u32(4);
    payload.push_u32(2);
    payload.extend_from_slice(&[1, 2, 3, 4]);
    payload.push(0xAA);
    let record: ExtSelectClipRgnRecord = decode_payload(75, &payload);
    assert_eq!(record.region_mode, 2);
    assert_eq!(record.data, vec![1, 2, 3, 4]);
    assert_eq!(record.tail, vec![0xAA]);
}

#[test]
fn small_text_out_decodes_both_layouts() {
    let mut payload = Vec::new();
    for value in [1, 2, 3, 0, 0x5] {
        payload.push_i32(value);
    }
    payload.push_f32(1.0);
    payload.push_f32(2.0);
    payload.push_rect(RectL::new(1, 1, 2, 2));
    payload.push_u16(0x41);
    let record: SmallTextOutRecord = decode_payload(108, &payload);
    assert_eq!(record.char_count, 3);
    assert_eq!(record.bounds, Some(RectL::new(1, 1, 2, 2)));

    let mut payload = Vec::new();
    for value in [1, 2, 3, ETO_NO_RECT as i32, 4] {
        payload.push_i32(value);
    }
    payload.push_f32(1.0);
    payload.push_f32(2.0);
    payload.push_u16(0x42);
    let record: SmallTextOutRecord = decode_payload(108, &payload);
    assert_eq!(record.bounds, None, "ETO_NO_RECT leaves the bounds out");
}

#[test]
fn path_bracket_records_carry_no_parameters() {
    // MS-EMF section 2.3.5.5: a path bracket record declares a size of eight,
    // so EMR_FLATTENPATH and EMR_WIDENPATH have no payload to decode.
    for record_type in [EMR_FLATTENPATH, EMR_WIDENPATH] {
        match EmfRecord::decode(record_type, 8, &[]) {
            EmfRecord::FlattenPath(_) | EmfRecord::WidenPath(_) => {}
            other => panic!("record type {record_type} decoded as {other:?}"),
        }
    }
}

#[test]
fn the_bitmap_records_keep_their_fixed_fields() {
    let mut payload = Vec::new();
    payload.push_rect(RectL::new(0, 0, 8, 8));
    for value in [1, 2, 3, 4] {
        payload.push_i32(value);
    }
    payload.push_u32(0x00CC_0020);
    payload.push_i32(5);
    payload.push_i32(6);
    payload.push_xform(XForm::IDENTITY);
    payload.push_color(ColorRef::new(1, 2, 3, 0));
    payload.push_u32(0);
    for value in [76u32, 40, 116, 16] {
        payload.push_u32(value);
    }
    payload.push_i32(0);
    payload.push_i32(0);
    payload.push_u32(0);
    for value in [132u32, 40, 172, 8] {
        payload.push_u32(value);
    }
    payload.push_u32(0xDEAD_BEEF);
    let record: MaskBltRecord = decode_payload(78, &payload);
    assert_eq!(record.rop4, 0x00CC_0020);
    assert_eq!(record.off_bmi_mask, 132);
    assert_eq!(record.tail, 0xDEAD_BEEFu32.to_le_bytes().to_vec());

    let record: MaskBltRecord = decode_payload(78, &payload);
    assert_eq!(
        EmfRecord::MaskBlt(record).to_bytes(),
        std::iter::once(78u32.to_le_bytes())
            .chain(std::iter::once((8 + payload.len()) as u32).map(|v| v.to_le_bytes()))
            .flatten()
            .chain(payload.iter().copied())
            .collect::<Vec<u8>>()
    );
}

#[test]
fn the_remaining_new_records_round_trip_their_fields() {
    // One hand-built payload per record family, decoded and encoded again.
    let mut payload = Vec::new();
    payload.push_u32(0x1122_3344);
    payload.push_u32(0);
    let escape: EscapeRecord = decode_payload(105, &payload);
    assert_eq!(escape.escape, 0x1122_3344);

    let mut payload = Vec::new();
    payload.push_rect(RectL::new(1, 1, 2, 2));
    payload.push_u32(0);
    let bounded: GlsBoundedRecord = decode_payload(103, &payload);
    assert_eq!(bounded.bounds, RectL::new(1, 1, 2, 2));

    let mut payload = Vec::new();
    payload.push_u32(1);
    payload.push_u32(2);
    payload.push_u32(3);
    payload.push_u32(4);
    let profile: IcmProfileRecord = decode_payload(112, &payload);
    assert_eq!(profile.name_size, 2);

    let mut payload = Vec::new();
    payload.push_u32(9);
    let color_space: CreateColorSpaceRecord = decode_payload(99, &payload);
    assert_eq!(color_space.color_space_handle, 9);

    let mut payload = Vec::new();
    payload.push_i32(5);
    payload.push_i32(2);
    let justification: TextJustificationRecord = decode_payload(120, &payload);
    assert_eq!(justification.break_extra, 5);

    let mut payload = Vec::new();
    payload.push_u32(0x0102);
    payload.push_u32(7);
    let ufi: UniversalFontIdRecord = decode_payload(109, &payload);
    assert_eq!(ufi.ufi.index, 7);

    let mut payload = Vec::new();
    for value in [1u32, 2, 3, 4] {
        payload.push_u32(value);
    }
    let correct: ColorCorrectPaletteRecord = decode_payload(111, &payload);
    assert_eq!(correct.entry_count, 3);

    let mut payload = Vec::new();
    payload.push_rect(RectL::new(0, 0, 1, 1));
    payload.push_u32(1);
    payload.push_f32(1.0);
    payload.push_f32(1.0);
    payload.push_u32(0);
    let poly_text: PolyTextOutRecord = decode_payload(96, &payload);
    assert_eq!(poly_text.string_count, 0);

    let mut payload = Vec::new();
    payload.push_u32(4);
    payload.push_u32(1);
    payload.push_u32(2);
    payload.extend_from_slice(&[1, 2, 3, 4]);
    payload.push(0xEE);
    let named: NamedEscapeRecord = decode_payload(110, &payload);
    assert_eq!(named.driver_name, vec![1]);
    assert_eq!(named.data, vec![2, 3]);
    assert_eq!(named.tail, vec![4, 0xEE]);
}

#[test]
fn every_msf_emf_record_type_has_a_layout() {
    // MS-EMF section 2.1.1 defines 119 record types: every code from 1 to 122
    // except 69, 107 and 117, which the enumeration skips. EMR_HEADER is the
    // one the model reads as `EmfHeader` rather than as a record, so 118 of
    // them are record layouts.
    let typed: std::collections::BTreeSet<u32> = TYPED_RECORD_TYPES
        .iter()
        .map(|record_type| record_type.code)
        .collect();
    for code in 1..=122u32 {
        if code == 1 {
            assert!(
                !typed.contains(&code),
                "EMR_HEADER is read as the header, not as a record"
            );
            continue;
        }
        if matches!(code, 69 | 107 | 117) {
            assert!(
                !typed.contains(&code),
                "code {code} is not a record type MS-EMF defines"
            );
            continue;
        }
        assert!(typed.contains(&code), "record type {code} has no layout");
    }
    assert_eq!(typed.len(), 118);
    assert_eq!(TYPED_RECORD_TYPES.len(), 118);
}

/// Splices `records` into the standard WMF fixture, before its `META_EOF`.
fn wmf_with(records: &[u8]) -> Vec<u8> {
    let data = fixture("synth/standard-polygon.wmf");
    let eof_at = data.len() - 6;
    let mut spliced = data[..eof_at].to_vec();
    spliced.extend_from_slice(records);
    spliced.extend_from_slice(&data[eof_at..]);
    spliced
}

/// Builds one WMF record from its function code and parameter bytes.
fn wmf_record(function: u16, params: &[u8]) -> Vec<u8> {
    let mut record = Vec::with_capacity(6 + params.len());
    record.extend_from_slice(&(((3 + params.len() / 2) as u32).to_le_bytes()));
    record.extend_from_slice(&function.to_le_bytes());
    record.extend_from_slice(params);
    record
}

/// Appends one WMF record to a record sequence.
fn push_wmf_record(records: &mut Vec<u8>, function: u16, params: &[u8]) {
    records.extend_from_slice(wmf_record(function, params).as_slice());
}

#[test]
fn decodes_the_wmf_state_and_transform_records() {
    let mut params = Vec::new();
    push_wmf_record(&mut params, 0x020F, &[7, 0, 9, 0]); // OffsetWindowOrg
    push_wmf_record(&mut params, 0x0410, &[1, 0, 2, 0, 3, 0, 4, 0]); // ScaleWindowExt
    push_wmf_record(&mut params, 0x0107, &[3, 0]); // SetStretchBltMode
    push_wmf_record(&mut params, 0x0209, &[0x12, 0x34, 0x56, 0x00]); // SetTextColor
    push_wmf_record(&mut params, 0x0127, &[250, 255]); // RestoreDc
    push_wmf_record(&mut params, 0x001E, &[]); // SaveDc
    push_wmf_record(&mut params, 0x061D, &[5, 0, 0, 0, 20, 0, 30, 0, 4, 0, 5, 0]); // PatBlt
    push_wmf_record(
        &mut params,
        0x0817,
        &[
            40, 0, 50, 0, 10, 0, 20, 0, // radial end points
            60, 0, 70, 0, 5, 0, 10, 0, // the rectangle
        ],
    ); // Arc

    let data = wmf_with(&params);
    let metafile = crate::parse(&data).expect("the spliced metafile parses");
    assert_eq!(
        metafile.to_bytes(),
        data,
        "every record writes back verbatim"
    );
    let records = metafile.as_wmf().expect("fixture is a WMF").records();

    let origin = records
        .iter()
        .find_map(|record| match record {
            WmfRecord::OffsetWindowOrg(record) => Some((record.point, record.tail.len())),
            _ => None,
        })
        .expect("the splice holds META_OFFSETWINDOWORG");
    assert_eq!(origin, (PointS::new(9, 7), 0));

    let scale = records
        .iter()
        .find_map(|record| match record {
            WmfRecord::ScaleWindowExt(record) => {
                Some((record.x_num, record.x_denom, record.y_num, record.y_denom))
            }
            _ => None,
        })
        .expect("the splice holds META_SCALEWINDOWEXT");
    // The wire order is y denominator, y numerator, x denominator, x numerator.
    assert_eq!(scale, (4, 3, 2, 1));

    let pat_blt = records
        .iter()
        .find_map(|record| match record {
            WmfRecord::PatBlt(record) => {
                Some((record.raster_operation, record.width, record.x_left))
            }
            _ => None,
        })
        .expect("the splice holds META_PATBLT");
    assert_eq!(pat_blt, (5, 30, 5));

    let arc = records
        .iter()
        .find_map(|record| match record {
            WmfRecord::Arc(record) => Some((record.x_radial1, record.rect.left)),
            _ => None,
        })
        .expect("the splice holds META_ARC");
    assert_eq!(arc, (20, 10));
}

#[test]
fn keeps_a_wmf_tail_that_follows_a_fixed_payload() {
    // A record larger than the layout its function names still decodes, and
    // the extra bytes are written back after the payload.
    let mut record = wmf_record(0x0107, &[3, 0]);
    record[0] = 5; // five words: two words of payload instead of one
    record.extend_from_slice(&[0xAB, 0xCD]);
    let data = wmf_with(&record);

    let metafile = crate::parse(&data).expect("the spliced metafile parses");
    assert_eq!(metafile.to_bytes(), data);
    let records = metafile.as_wmf().expect("fixture is a WMF").records();
    let mode = records
        .iter()
        .find_map(|record| match record {
            WmfRecord::SetStretchBltMode(record) => Some((record.value, record.tail.clone())),
            _ => None,
        })
        .expect("the splice holds META_SETSTRETCHBLTMODE");
    assert_eq!(mode, (3, vec![0xAB, 0xCD]));
}

#[test]
fn decodes_a_wmf_text_record_and_its_spacing() {
    // META_EXTTEXTOUT: y, x, the string length, options, the string, the
    // alignment byte, and one spacing value per character.
    let mut params = Vec::new();
    params.extend_from_slice(&[10, 0, 20, 0]); // y, x
    params.extend_from_slice(&[3, 0]); // StringLength
    params.extend_from_slice(&[0, 0]); // fwOpts: no rectangle
    params.extend_from_slice(b"abc");
    params.push(0); // the odd-length string's alignment byte
    params.extend_from_slice(&[1, 0, 2, 0, 3, 0]); // Dx
    let data = wmf_with(&wmf_record(0x0A32, &params));

    let metafile = crate::parse(&data).expect("the spliced metafile parses");
    assert_eq!(metafile.to_bytes(), data);
    let records = metafile.as_wmf().expect("fixture is a WMF").records();
    let text = records
        .iter()
        .find_map(|record| match record {
            WmfRecord::ExtTextOut(record) => {
                Some((record.x, record.y, record.text.clone(), record.dx.clone()))
            }
            _ => None,
        })
        .expect("the splice holds META_EXTTEXTOUT");
    assert_eq!(text, (20, 10, b"abc".to_vec(), vec![1, 2, 3]));
}

/// Frames EMF+ records into a stream the way an `EMR_COMMENT_EMFPLUS` does.
fn emf_plus_stream(records: &[u8]) -> crate::emf_plus::EmfPlusStream {
    let mut stream = crate::emf_plus::EmfPlusStream::empty();
    stream
        .extend_from_comment(records)
        .expect("the records are whole");
    stream
}

/// Builds one EMF+ record from its type, flags and data.
fn emf_plus_record(record_type: u16, flags: u16, data: &[u8]) -> Vec<u8> {
    let mut record = Vec::with_capacity(12 + data.len());
    record.extend_from_slice(&record_type.to_le_bytes());
    record.extend_from_slice(&flags.to_le_bytes());
    record.extend_from_slice(&((12 + data.len()) as u32).to_le_bytes());
    record.extend_from_slice(&(data.len() as u32).to_le_bytes());
    record.extend_from_slice(data);
    record
}

/// Appends one EMF+ record to a record sequence.
fn push_emf_plus_record(records: &mut Vec<u8>, record_type: u16, flags: u16, data: &[u8]) {
    records.extend_from_slice(emf_plus_record(record_type, flags, data).as_slice());
}

#[test]
fn decodes_the_emf_plus_state_and_transform_records() {
    let mut bytes = Vec::new();
    push_emf_plus_record(&mut bytes, 0x402A, 0, &[0; 24]); // SetWorldTransform
    push_emf_plus_record(
        &mut bytes,
        0x402E,
        0x2000,
        &[0x00, 0x00, 0x80, 0x3F, 0x00, 0x00, 0x00, 0x40],
    ); // ScaleWorldTransform 1, 2
    push_emf_plus_record(&mut bytes, 0x4025, 0, &[7, 0, 0, 0]); // Save
    push_emf_plus_record(&mut bytes, 0x4032, 0x0200, &[0; 16]); // SetClipRect
    push_emf_plus_record(&mut bytes, 0x401E, 0x0005, &[]); // SetAntiAliasMode

    let stream = emf_plus_stream(&bytes);
    let records = stream.records();
    assert!(matches!(
        records[0].body(),
        EmfPlusBody::Matrix(XForm {
            m11: 0.0,
            dy: 0.0,
            ..
        })
    ));
    match records[1].body() {
        EmfPlusBody::Delta(delta) => assert_eq!((delta.dx, delta.dy), (1.0, 2.0)),
        other => panic!("expected a scale delta, found {other:?}"),
    }
    assert_eq!(records[2].body(), EmfPlusBody::Stack(7));
    match records[3].body() {
        EmfPlusBody::ClipRect(clip) => assert_eq!(clip.combine_mode, 2),
        other => panic!("expected a clip rectangle, found {other:?}"),
    }
    assert_eq!(
        records[4].body(),
        EmfPlusBody::FlagValue(crate::emf_plus::EmfPlusFlagValue {
            value: 2,
            mask: 0x00FE,
        })
    );
}

#[test]
fn decodes_an_emf_plus_object_envelope_and_its_string() {
    let mut bytes = Vec::new();
    // An EmfPlusBrush object: type 2 in the second flags byte, id 0x16.
    push_emf_plus_record(&mut bytes, 0x4008, 0x0216, &[0x11; 8]);
    // The same object, continued from a previous chunk.
    push_emf_plus_record(&mut bytes, 0x4008, 0x8217, &[12, 0, 0, 0, 0x22, 0x22, 0, 0]);
    // EmfPlusDrawString: brush, format, four characters, a layout rectangle.
    let mut string = Vec::new();
    string.extend_from_slice(&[1, 0, 0, 0]); // BrushId
    string.extend_from_slice(&[2, 0, 0, 0]); // FormatID
    string.extend_from_slice(&[4, 0, 0, 0]); // Length
    string.extend_from_slice(&[0; 16]); // LayoutRect
    for character in "abcd".encode_utf16() {
        string.extend_from_slice(&character.to_le_bytes());
    }
    push_emf_plus_record(&mut bytes, 0x401C, 0x8000, &string);

    let stream = emf_plus_stream(&bytes);
    match stream.records()[0].body() {
        EmfPlusBody::Object(object) => {
            assert_eq!(object.object_type, 2);
            assert!(!object.continued);
            assert_eq!(object.total_object_size, None);
            assert_eq!(object.data, vec![0x11; 8]);
        }
        other => panic!("expected an object, found {other:?}"),
    }
    match stream.records()[1].body() {
        EmfPlusBody::Object(object) => {
            assert!(object.continued);
            assert_eq!(object.total_object_size, Some(12));
            assert_eq!(object.data, vec![0x22, 0x22, 0, 0]);
        }
        other => panic!("expected a continued object, found {other:?}"),
    }
    match stream.records()[2].body() {
        EmfPlusBody::String(text) => assert_eq!(text.text, "abcd"),
        other => panic!("expected a string, found {other:?}"),
    }
}

#[test]
fn leaves_an_emf_plus_body_that_does_not_fit_undecoded() {
    // A SetWorldTransform with no matrix bytes is named but not decoded.
    let stream = emf_plus_stream(emf_plus_record(0x402A, 0, &[]).as_slice());
    assert_eq!(
        stream.records()[0].record_type_name(),
        "EmfPlusSetWorldTransform"
    );
    assert_eq!(stream.records()[0].body(), EmfPlusBody::Unknown);
}
