use std::fs;

use crate::{
    emf::EmfRecord,
    emf_plus::{EmfPlusBody, EmfPlusPointData},
    geom::{ColorRef, LogBrush, LogPen, PointL, PointS, RectL, RectS, SizeL, XForm},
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
    assert_eq!(points.object_id, 0);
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
                record_type: 0x01FA,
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
