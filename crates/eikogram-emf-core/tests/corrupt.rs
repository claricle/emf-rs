//! Corrupt input: every defect is reported as a typed error and no input path
//! panics.

use std::fs;
use std::path::{Path, PathBuf};

use eikogram_emf_core::{Format, ParseError};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn read(relative: &str) -> Vec<u8> {
    let path = fixture_dir().join(relative);
    fs::read(&path).unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

/// Parses inside `catch_unwind`, so a panic fails the test instead of
/// unwinding the harness.
fn parse_quietly(bytes: &[u8]) -> Result<eikogram_emf_core::Metafile, ParseError> {
    std::panic::catch_unwind(|| eikogram_emf_core::parse(bytes))
        .expect("the parser must not panic on corrupt input")
}

/// Parses strictly inside `catch_unwind`, rejecting bytes after the EOF record.
fn parse_exactly(bytes: &[u8]) -> Result<eikogram_emf_core::Metafile, ParseError> {
    std::panic::catch_unwind(|| eikogram_emf_core::parse_exact(bytes))
        .expect("the parser must not panic")
}

#[test]
fn every_real_corrupt_fixture_reports_a_typed_error() {
    let cases = [
        (
            "emf/corrupt/bad_corrupted_2014-12-02-215338.emf",
            // "corrupted EMR_HEADER": the record claims far more bytes than the
            // file holds.
            ParseError::UnexpectedEof {
                offset: 0,
                needed: 59_296,
                remaining: 1_444,
            },
        ),
        (
            "emf/corrupt/bad_corrupted_2014-12-02-215400.emf",
            // "bad offDescription": the description starts outside the header.
            ParseError::InvalidHeader {
                format: Format::Emf,
                reason: "the variable fields start outside the header record",
            },
        ),
        (
            "emf/corrupt/bad_corrupted_2014-12-02-215428.emf",
            // "corrupted EMR_HEADER": the record type itself was overwritten, so
            // nothing identifies the input as a metafile any more.
            ParseError::BadSignature {
                offset: 0,
                found: 115,
            },
        ),
        (
            "emf/corrupt/bad_corrupted_2014-12-14-080539.emf",
            // "bad nDescription".
            ParseError::InvalidHeader {
                format: Format::Emf,
                reason: "the description string lies outside the header record",
            },
        ),
    ];

    for (path, expected) in cases {
        let bytes = read(path);
        let error = parse_quietly(&bytes)
            .err()
            .unwrap_or_else(|| panic!("{path} parsed"));
        assert_eq!(error, expected, "unexpected error for {path}");
    }
}

#[test]
fn a_corrupt_record_payload_is_preserved_instead_of_failing() {
    // "corrupted EMR_POLYLINE16 (bad cpts)": the point count overruns its
    // record, so the record is kept as a generic one and the file still parses
    // and round-trips.
    let bytes = read("emf/corrupt/bad_corrupted_2014-12-02-215425.emf");
    let metafile = parse_quietly(&bytes).expect("the metafile still parses");
    assert_eq!(metafile.to_bytes(), bytes);
    let document = metafile.as_emf().expect("fixture is an EMF");
    let overruns = document
        .records()
        .iter()
        .filter(|record| {
            matches!(record, eikogram_emf_core::EmfRecord::Generic(generic) if generic.record_type() == 87)
        })
        .count();
    assert_eq!(overruns, 1, "the overrunning EMR_POLYLINE16 stays generic");
}

#[test]
fn every_synth_corrupt_fixture_reports_a_typed_error_without_panicking() {
    let names = [
        "bad-signature.emf",
        "description-out-of-range.emf",
        "header-size-too-large.emf",
        "missing-eof.emf",
        "record-size-past-eof.emf",
        "record-size-too-small.emf",
        "record-size-unaligned.emf",
        "truncated-record.emf",
        "truncated-record-header.emf",
    ];
    for name in names {
        let bytes = read(&format!("synth/{name}"));
        let error = parse_quietly(&bytes)
            .err()
            .unwrap_or_else(|| panic!("synth/{name} parsed"));
        assert!(
            matches!(
                error,
                ParseError::BadSignature { .. }
                    | ParseError::InvalidHeader { .. }
                    | ParseError::InvalidRecordSize { .. }
                    | ParseError::MisalignedSize { .. }
                    | ParseError::MissingEof { .. }
                    | ParseError::TrailingBytes { .. }
                    | ParseError::UnexpectedEof { .. }
            ),
            "synth/{name} reported {error:?}"
        );
    }

    let wmf_names = [
        "wmf-bad-header-size.wmf",
        "wmf-bad-metafile-type.wmf",
        "wmf-bad-version.wmf",
        "wmf-missing-eof.wmf",
        "wmf-placeable-truncated-header.wmf",
        "wmf-record-size-past-eof.wmf",
        "wmf-record-size-too-small.wmf",
        "wmf-record-size-understates-params.wmf",
        "wmf-standard-bad-header-size.wmf",
        "wmf-truncated-record.wmf",
    ];
    for name in wmf_names {
        let bytes = read(&format!("synth/{name}"));
        let error = parse_quietly(&bytes)
            .err()
            .unwrap_or_else(|| panic!("synth/{name} parsed"));
        assert!(
            matches!(
                error,
                ParseError::BadSignature { .. }
                    | ParseError::InvalidHeader { .. }
                    | ParseError::InvalidRecordSize { .. }
                    | ParseError::MissingEof { .. }
                    | ParseError::TrailingBytes { .. }
                    | ParseError::UnexpectedEof { .. }
            ),
            "synth/{name} reported {error:?}"
        );
    }
}

#[test]
fn every_error_message_names_its_cause() {
    let bytes = read("synth/record-size-unaligned.emf");
    let error = parse_quietly(&bytes).expect_err("the fixture is corrupt");
    let message = error.to_string();
    assert!(
        message.contains("not a multiple of 4"),
        "message was {message:?}"
    );
    assert!(message.contains("offset"), "message was {message:?}");
}

#[test]
fn an_empty_and_a_tiny_input_report_typed_errors() {
    assert_eq!(
        parse_quietly(&[]),
        Err(ParseError::UnexpectedEof {
            offset: 0,
            needed: 4,
            remaining: 0
        })
    );
    assert_eq!(
        parse_quietly(&[0x01]),
        Err(ParseError::UnexpectedEof {
            offset: 0,
            needed: 4,
            remaining: 1
        })
    );
    assert_eq!(
        parse_quietly(&[0x00, 0x00, 0x00, 0x00]),
        Err(ParseError::BadSignature {
            offset: 0,
            found: 0
        })
    );
}

#[test]
fn trailing_bytes_are_kept_by_parse_and_rejected_by_parse_exact() {
    // Real metafiles are sometimes padded past their EOF record, so the
    // tolerant entry point keeps those bytes and the strict one refuses them.
    let bytes = read("emf/valid/test-182.emf");
    let metafile = parse_quietly(&bytes).expect("a padded metafile still parses");
    assert_eq!(metafile.trailing_bytes().len(), 11_240);
    assert_eq!(metafile.to_bytes(), bytes, "the padding round-trips");
    assert_eq!(
        parse_exactly(&bytes),
        Err(ParseError::TrailingBytes {
            offset: 33_716,
            count: 11_240
        })
    );

    for (path, offset, count) in [
        ("synth/trailing-bytes.emf", 276, 4),
        ("synth/wmf-trailing-bytes.wmf", 148, 6),
    ] {
        let bytes = read(path);
        let metafile = parse_quietly(&bytes).expect("a padded metafile still parses");
        assert_eq!(
            metafile.trailing_bytes().len(),
            count,
            "trailing bytes of {path}"
        );
        assert_eq!(
            metafile.to_bytes(),
            bytes,
            "the padding of {path} round-trips"
        );
        assert_eq!(
            parse_exactly(&bytes),
            Err(ParseError::TrailingBytes { offset, count }),
            "strict parse of {path}"
        );
    }
}

#[test]
fn a_placeable_header_that_ends_early_reports_the_placeable_length() {
    let bytes = read("synth/wmf-placeable-truncated-header.wmf");
    assert_eq!(bytes.len(), 18);
    assert_eq!(
        parse_quietly(&bytes),
        Err(ParseError::UnexpectedEof {
            offset: 0,
            needed: 22,
            remaining: 18
        })
    );
}
