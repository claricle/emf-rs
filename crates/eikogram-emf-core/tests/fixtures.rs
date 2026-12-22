//! Corpus tests: every fixture parses, round-trips byte for byte, and decodes
//! into typed records where the model has a layout for the record type.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use eikogram_emf_core::emf::records::{CommentRecord, EmfRecord};
use eikogram_emf_core::{Format, Metafile, WmfRecord};

/// Fixtures that parse: real files from the emf gem plus generated ones.
const VALID: &[&str] = &[
    "emf/valid/test-023.emf",
    "emf/valid/test-027.emf",
    "emf/valid/test-028.emf",
    "emf/valid/test-029.emf",
    "emf/valid/test-030.emf",
    "emf/valid/test-065.emf",
    "emf/valid/test-092.emf",
    "emf/valid/test-124.emf",
    "emf/valid/test-152.emf",
    "emf/valid/test-153.emf",
    "emf/valid/test-154.emf",
    "emf/valid/test-184.emf",
    "emf/valid/EA-test-file-014.emf",
    "wmf/valid/placeable-line.wmf",
    "wmf/valid/standard-line.wmf",
    "synth/minimal.emf",
    "synth/emfplus-dual.emf",
    "synth/placeable-polygon.wmf",
    "synth/standard-polygon.wmf",
    "synth/placeable-bad-checksum.wmf",
];

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn read(relative: &str) -> Vec<u8> {
    let path = fixture_dir().join(relative);
    fs::read(&path).unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn parse(bytes: &[u8]) -> Metafile {
    eikogram_emf_core::parse(bytes).unwrap_or_else(|error| panic!("parse failed: {error}"))
}

fn every_fixture(kind: &str, extension: &str) -> Vec<String> {
    let mut paths: Vec<String> = fs::read_dir(fixture_dir().join(kind))
        .expect("fixture directory")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(extension))
        .collect();
    paths.sort();
    paths
}

#[test]
#[cfg_attr(miri, ignore)] // Bulk corpus traversal is too slow in the interpreter.
fn every_valid_fixture_parses() {
    for path in VALID {
        let bytes = read(path);
        let metafile = parse(&bytes);
        assert!(metafile.record_count() > 0, "{path} parsed with no records");
        let expected = if path.ends_with(".wmf") {
            Format::Wmf
        } else if *path == "synth/emfplus-dual.emf" || *path == "emf/valid/test-184.emf" {
            Format::EmfPlus
        } else {
            Format::Emf
        };
        assert_eq!(metafile.format(), expected, "format of {path}");
    }
}

#[test]
#[cfg_attr(miri, ignore)] // Bulk corpus serialization is too slow in the interpreter.
fn every_valid_fixture_round_trips_byte_for_byte() {
    for path in VALID {
        let bytes = read(path);
        let metafile = parse(&bytes);
        assert_eq!(metafile.to_bytes(), bytes, "to_bytes of {path}");

        let mut written = Vec::new();
        metafile
            .write_to(&mut written)
            .unwrap_or_else(|error| panic!("write_to of {path}: {error}"));
        assert_eq!(written, bytes, "write_to of {path}");
    }
}

#[test]
fn every_synth_fixture_parses_or_reports_a_typed_error() {
    // Generated fixtures either name a defect in their file name or are valid
    // input. Padding after the EOF record is the one defect `parse` tolerates,
    // so those two files belong to the valid side here and to the strict test in
    // `corrupt.rs`.
    for name in every_fixture("synth", ".emf") {
        let bytes = read(&format!("synth/{name}"));
        let result = eikogram_emf_core::parse(&bytes);
        let padded = name.contains("trailing");
        let corrupt = !padded
            && (name.starts_with("bad-")
                || name.starts_with("header-")
                || name.starts_with("description-")
                || name.starts_with("record-")
                || name.starts_with("truncated-")
                || name.starts_with("missing-"));
        assert_eq!(
            result.is_err(),
            corrupt,
            "synth/{name} parsed as {}",
            match &result {
                Ok(_) => "Ok".to_string(),
                Err(error) => format!("Err({error})"),
            }
        );
    }

    for name in every_fixture("synth", ".wmf") {
        let bytes = read(&format!("synth/{name}"));
        let result = eikogram_emf_core::parse(&bytes);
        // Only the corrupt WMF variants carry the `wmf-` prefix, and one of
        // them is padded rather than malformed.
        let corrupt = name.starts_with("wmf-") && !name.contains("trailing");
        assert_eq!(
            result.is_err(),
            corrupt,
            "synth/{name} parsed as {}",
            match &result {
                Ok(_) => "Ok".to_string(),
                Err(error) => format!("Err({error})"),
            }
        );
    }
}

/// Counts how many records of each type the corpus holds, and how many of them
/// the model decoded into a typed record.
#[test]
#[cfg_attr(miri, ignore)] // Bulk corpus traversal is too slow in the interpreter.
fn the_corpus_decodes_into_typed_records() {
    let mut seen: BTreeMap<u32, usize> = BTreeMap::new();
    let mut generic: BTreeMap<u32, usize> = BTreeMap::new();
    let mut emf_records = 0usize;
    let mut wmf_generic = 0usize;
    let mut wmf_records = 0usize;

    for path in VALID {
        let metafile = parse(&read(path));
        if let Some(document) = metafile.as_emf() {
            for record in document.records() {
                emf_records += 1;
                *seen.entry(record.record_type()).or_default() += 1;
                if matches!(record, EmfRecord::Generic(_)) {
                    *generic.entry(record.record_type()).or_default() += 1;
                }
            }
        }
        if let Some(document) = metafile.as_wmf() {
            for record in document.records() {
                wmf_records += 1;
                if matches!(record, WmfRecord::Generic(_)) {
                    wmf_generic += 1;
                }
            }
        }
    }

    assert!(
        emf_records > 1_000,
        "corpus holds {emf_records} EMF records"
    );
    assert!(
        seen.len() >= 40,
        "corpus covers {} distinct record types",
        seen.len()
    );

    // Every record type the model has a layout for must decode: a record that
    // stays generic here is a decoder that no longer matches its record type.
    // (A record whose payload is truncated below its layout is the one case
    // that may stay generic, and only the deliberately corrupt fixtures hold
    // one; they are covered by `the_receipt_...` in receipts.rs.)
    let untyped: Vec<(u32, usize)> = generic.into_iter().collect();
    assert!(
        untyped.is_empty(),
        "record types that have a layout but stayed generic: {untyped:?}"
    );

    // Each real WMF fixture carries one deliberately undefined function code,
    // 0x7FFE, which no WMF record type defines.
    assert_eq!(
        wmf_generic, 2,
        "only the undefined 0x7FFE records stay generic"
    );
    assert!(wmf_records > 10, "corpus holds {wmf_records} WMF records");
}

#[test]
fn the_emf_plus_streams_of_the_corpus_frame_exactly() {
    for path in ["emf/valid/test-184.emf", "synth/emfplus-dual.emf"] {
        let metafile = parse(&read(path));
        let stream = metafile
            .as_emf()
            .and_then(|document| document.emf_plus())
            .unwrap_or_else(|| panic!("{path} carries an EMF+ stream"));
        assert!(stream.header().is_some(), "{path} opens with EmfPlusHeader");
        for record in stream.records() {
            assert_eq!(
                record.data().len() as u32,
                record.size() - eikogram_emf_core::emf_plus::RECORD_HEADER_SIZE as u32,
                "frame of {:?} in {path}",
                record.record_type_name()
            );
            assert!(
                record.data_size()
                    <= record.size() - eikogram_emf_core::emf_plus::RECORD_HEADER_SIZE as u32,
                "data size of {:?} in {path}",
                record.record_type_name()
            );
        }
    }
}

#[test]
fn only_the_emf_plus_comments_expose_a_stream() {
    let metafile = parse(&read("emf/valid/test-184.emf"));
    let document = metafile.as_emf().expect("fixture is an EMF");
    let comments: Vec<&CommentRecord> = document
        .records()
        .iter()
        .filter_map(|record| match record {
            EmfRecord::Comment(comment) => Some(comment),
            _ => None,
        })
        .collect();
    assert!(
        !comments.is_empty(),
        "the fixture holds EMR_COMMENT records"
    );

    let mut emf_plus_comments = 0usize;
    for comment in comments {
        let is_emf_plus = comment.identifier() == Some(eikogram_emf_core::emf::EMF_PLUS_IDENTIFIER);
        assert_eq!(
            comment.emf_plus_data().is_some(),
            is_emf_plus,
            "only an EMR_COMMENT_EMFPLUS exposes a stream"
        );
        if is_emf_plus {
            emf_plus_comments += 1;
        }
    }
    assert!(emf_plus_comments > 0, "the fixture carries EMF+ comments");
}

#[test]
fn the_placeable_checksum_of_the_real_fixture_is_valid() {
    let metafile = parse(&read("wmf/valid/placeable-line.wmf"));
    let placeable = metafile
        .as_wmf()
        .and_then(|document| document.placeable())
        .expect("the fixture is placeable");
    assert!(placeable.checksum_valid());
}

#[test]
fn declared_header_totals_are_reported_but_not_enforced() {
    // MS-EMF makes the header's byte and record counts informational; several
    // real files disagree with their own records, so the model exposes the
    // declared values without trusting them.
    let metafile = parse(&read("emf/valid/test-065.emf"));
    let document = metafile.as_emf().expect("fixture is an EMF");
    assert_eq!(
        document.header().records() as usize,
        document.record_count() + 1,
        "test-065.emf declares its record count exactly"
    );
}
