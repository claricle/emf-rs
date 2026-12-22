use std::fs;
use std::path::Path;

use eikogram_emf_core::coverage::{record_types, Coverage, RecordCoverage};
use eikogram_emf_core::{Format, Metafile};
use serde_json::{json, Value};

fn read(path: &str) -> Vec<u8> {
    fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(path),
    )
    .unwrap()
}

fn measure(bytes: &[u8]) -> Coverage {
    let mut coverage = Coverage::default();
    coverage.add(&eikogram_emf_core::parse(bytes).unwrap());
    coverage
}

fn row(coverage: &Coverage, format: Format, code: u32) -> &RecordCoverage {
    coverage
        .rows()
        .find(|row| row.format == format && row.code == code)
        .unwrap()
}

fn schema() -> Value {
    serde_json::from_str(include_str!("../../../docs/coverage-schema.json")).unwrap()
}

fn report(coverage: &Coverage) -> Value {
    let value = serde_json::from_str(&coverage.to_json().to_string()).unwrap();
    assert!(
        validates(&schema(), &value),
        "report must satisfy the shared schema"
    );
    value
}

// Evaluate the JSON Schema vocabulary used by this deliberately simple schema
// using the existing serde_json dev dependency. Fail closed if the schema gains
// a keyword this validator does not implement; never silently ignore a rule.
fn validates(schema: &Value, value: &Value) -> bool {
    schema
        .as_object()
        .unwrap()
        .iter()
        .all(|(keyword, rule)| match keyword.as_str() {
            "$schema" | "title" | "description" => true,
            "type" => match rule.as_str().unwrap() {
                "array" => value.is_array(),
                "object" => value.is_object(),
                "string" => value.is_string(),
                "integer" => value.as_f64().is_some_and(|n| n.fract() == 0.0),
                other => panic!("unsupported schema type: {other}"),
            },
            "items" => value
                .as_array()
                .is_none_or(|items| items.iter().all(|item| validates(rule, item))),
            "required" => value.as_object().is_none_or(|object| {
                rule.as_array()
                    .unwrap()
                    .iter()
                    .all(|key| object.contains_key(key.as_str().unwrap()))
            }),
            "properties" => value.as_object().is_none_or(|object| {
                rule.as_object()
                    .unwrap()
                    .iter()
                    .all(|(key, sub)| object.get(key).is_none_or(|item| validates(sub, item)))
            }),
            "additionalProperties" => {
                assert_eq!(rule, &Value::Bool(false));
                value.as_object().is_none_or(|object| {
                    object
                        .keys()
                        .all(|key| schema["properties"].get(key).is_some())
                })
            }
            "enum" => rule.as_array().unwrap().contains(value),
            "minimum" => value.as_f64().is_none_or(|n| n >= rule.as_f64().unwrap()),
            "maximum" => value.as_f64().is_none_or(|n| n <= rule.as_f64().unwrap()),
            "minLength" => value
                .as_str()
                .is_none_or(|s| s.chars().count() >= rule.as_u64().unwrap() as usize),
            other => panic!("unsupported schema keyword: {other}"),
        })
}

fn assert_fixture(path: &str, format: Format, expected: &[(u32, u64, u64)], total: u64) {
    let coverage = measure(&read(path));
    let actual: Vec<_> = coverage
        .rows()
        .filter(|row| row.total() > 0)
        .map(|row| {
            assert_eq!(row.format, format);
            (row.code, row.decoded, row.generic)
        })
        .collect();
    assert_eq!(actual, expected, "{path}: per-type decoded/generic counts");
    assert_eq!(
        coverage.rows().map(RecordCoverage::total).sum::<u64>(),
        total
    );
    report(&coverage);
}

#[test]
fn test_065_counts_and_json_match_the_shared_schema() {
    // Includes the EMR_HEADER as well as the sixteen records after it.
    assert_fixture(
        "emf/valid/test-065.emf",
        Format::Emf,
        &[
            (1, 1, 0),
            (9, 2, 0),
            (10, 1, 0),
            (11, 1, 0),
            (14, 1, 0),
            (17, 1, 0),
            (27, 2, 0),
            (37, 2, 0),
            (43, 1, 0),
            (48, 1, 0),
            (54, 2, 0),
            (70, 1, 0),
            (75, 1, 0),
        ],
        17,
    );
}

#[test]
fn ea_014_counts_and_json_match_the_shared_schema() {
    assert_fixture(
        "emf/valid/EA-test-file-014.emf",
        Format::Emf,
        &[
            (1, 1, 0),
            (9, 1, 0),
            (10, 2, 0),
            (14, 1, 0),
            (17, 1, 0),
            (18, 16, 0),
            (24, 98, 0),
            (25, 18, 0),
            (27, 25, 0),
            (37, 241, 0),
            (38, 55, 0),
            (39, 44, 0),
            (40, 107, 0),
            (43, 7, 0),
            (44, 2, 0),
            (54, 16, 0),
            (68, 13, 0),
            (82, 9, 0),
            (84, 24, 0),
            (86, 6, 0),
        ],
        687,
    );
}

#[test]
fn placeable_line_counts_and_json_match_the_shared_schema() {
    assert_fixture(
        "wmf/valid/placeable-line.wmf",
        Format::Wmf,
        &[(0, 1, 0), (0x0213, 1, 0), (0x0214, 1, 0), (0x7ffe, 0, 1)],
        4,
    );
    let coverage = measure(&read("wmf/valid/placeable-line.wmf"));
    assert_eq!(row(&coverage, Format::Wmf, 0x7ffe).name, "UNKNOWN");
    assert_eq!(row(&coverage, Format::Wmf, 0x0213).name, "META_LINETO");
}

#[test]
fn spec_tables_cover_all_types_and_use_the_decoder_capabilities() {
    for (format, count) in [(Format::Wmf, 70), (Format::Emf, 119), (Format::EmfPlus, 58)] {
        let table = record_types(format);
        assert_eq!(table.len(), count);
        assert!(table.windows(2).all(|pair| pair[0].code < pair[1].code));
        assert!(table.iter().all(|entry| !entry.name.is_empty()));
    }
    let wmf = record_types(Format::Wmf);
    assert_eq!(
        wmf.iter().filter(|entry| entry.decoded).count(),
        eikogram_emf_core::wmf::TYPED_RECORD_TYPES.len()
    );
    for entry in eikogram_emf_core::wmf::TYPED_RECORD_TYPES {
        assert!(wmf
            .iter()
            .any(|spec| spec.code & 0xff == u32::from(entry.code) & 0xff
                && spec.name == entry.name
                && spec.decoded));
    }
    let emf = record_types(Format::Emf);
    assert!(emf.iter().all(|entry| entry.decoded));
    for entry in eikogram_emf_core::emf::TYPED_RECORD_TYPES {
        assert!(emf
            .iter()
            .any(|spec| spec.code == entry.code && spec.name == entry.name));
    }
    assert_eq!(
        emf.len(),
        eikogram_emf_core::emf::TYPED_RECORD_TYPES.len() + 1
    );
    let plus = record_types(Format::EmfPlus);
    for entry in eikogram_emf_core::emf_plus::RECORD_TYPES {
        let spec = plus
            .iter()
            .find(|spec| spec.code == u32::from(entry.code))
            .unwrap();
        assert_eq!(spec.name, entry.name);
        assert_eq!(
            spec.decoded,
            entry.body != eikogram_emf_core::emf_plus::EmfPlusBodyKind::Undecoded
        );
    }
    assert!(
        !wmf.iter()
            .find(|entry| entry.code == 0x0521)
            .unwrap()
            .decoded
    );
    assert!(
        !plus
            .iter()
            .find(|entry| entry.code == 0x401c)
            .unwrap()
            .decoded
    );
}

#[test]
fn unseen_types_are_present_and_reports_are_stable() {
    let empty = Coverage::default();
    assert_eq!(empty.rows().count(), 247);
    assert!(empty.rows().all(|row| row.total() == 0));
    assert_eq!(report(&empty).as_array().unwrap().len(), 247);

    let first = eikogram_emf_core::parse(&read("emf/valid/test-065.emf")).unwrap();
    let second = eikogram_emf_core::parse(&read("wmf/valid/placeable-line.wmf")).unwrap();
    let mut forward = Coverage::default();
    forward.add(&first);
    forward.add(&second);
    let mut reverse = Coverage::default();
    reverse.add(&second);
    reverse.add(&first);
    assert_eq!(forward.to_json().to_string(), reverse.to_json().to_string());
    assert_eq!(row(&forward, Format::Emf, 84).total(), 0);
    assert_eq!(row(&forward, Format::EmfPlus, 0x401c).total(), 0);
    forward.add(&first);
    assert_eq!(row(&forward, Format::Emf, 9).decoded, 4);
    assert_eq!(row(&forward, Format::Wmf, 0).decoded, 1);
    report(&forward);
}

// Build small framed records to exercise counting independently of the tables.
fn emf_record(code: u32, payload: &[u8]) -> Vec<u8> {
    let mut bytes = code.to_le_bytes().to_vec();
    bytes.extend_from_slice(&(8 + payload.len() as u32).to_le_bytes());
    bytes.extend_from_slice(payload);
    bytes
}

fn emf_with_records(records: &[Vec<u8>]) -> Metafile {
    let minimal = read("synth/minimal.emf");
    let header_size = u32::from_le_bytes(minimal[4..8].try_into().unwrap()) as usize;
    let mut bytes = minimal[..header_size].to_vec();
    for record in records {
        bytes.extend_from_slice(record);
    }
    eikogram_emf_core::parse(&minimal)
        .unwrap()
        .as_emf()
        .unwrap()
        .records()
        .last()
        .unwrap()
        .write_to(&mut bytes)
        .unwrap();
    let size = bytes.len() as u32;
    bytes[48..52].copy_from_slice(&size.to_le_bytes());
    bytes[52..56].copy_from_slice(&(records.len() as u32 + 2).to_le_bytes());
    eikogram_emf_core::parse(&bytes).unwrap()
}

#[test]
fn a_supported_type_can_have_decoded_and_generic_occurrences() {
    let metafile = emf_with_records(&[
        emf_record(54, &[0; 8]), // LINETO with both coordinates.
        emf_record(54, &[]),     // A framed record without the required coordinates.
        emf_record(0xffff, &[]),
    ]);
    let mut coverage = Coverage::default();
    coverage.add(&metafile);
    let line = row(&coverage, Format::Emf, 54);
    assert_eq!((line.decoded, line.generic, line.total()), (1, 1, 2));
    assert_eq!(line.name, "EMR_LINETO");
    let unknown = row(&coverage, Format::Emf, 0xffff);
    assert_eq!(
        (unknown.decoded, unknown.generic, unknown.name),
        (0, 1, "UNKNOWN")
    );
    report(&coverage);
}

fn plus_record(code: u16, data: &[u8]) -> Vec<u8> {
    let mut bytes = code.to_le_bytes().to_vec();
    bytes.extend_from_slice(&0u16.to_le_bytes());
    bytes.extend_from_slice(&(12 + data.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
    bytes.extend_from_slice(data);
    bytes
}

#[test]
fn embedded_plus_records_count_separately_with_actual_decode_outcomes() {
    let mut data = b"EMF+".to_vec();
    data.extend(plus_record(0x400a, &[0; 8])); // Empty FillRects array.
    data.extend(plus_record(0x400a, &[])); // FillRects without its fields.
    data.extend(plus_record(0x401c, &[])); // DrawString: known, unimplemented.
    data.extend(plus_record(0x4fff, &[])); // Unknown type.
    let mut payload = (data.len() as u32).to_le_bytes().to_vec();
    payload.extend(data);
    let metafile = emf_with_records(&[emf_record(70, &payload)]);
    let mut coverage = measure(&read("synth/emfplus-dual.emf"));
    coverage.add(&metafile);
    assert_eq!(row(&coverage, Format::Emf, 70).decoded, 2);
    for code in [0x4001, 0x4002, 0x4004, 0x400d] {
        assert_eq!(row(&coverage, Format::EmfPlus, code).decoded, 1);
    }
    let rects = row(&coverage, Format::EmfPlus, 0x400a);
    assert_eq!((rects.decoded, rects.generic), (1, 1));
    let text = row(&coverage, Format::EmfPlus, 0x401c);
    assert_eq!(
        (text.decoded, text.generic, text.name),
        (0, 1, "EmfPlusDrawString")
    );
    assert_eq!(row(&coverage, Format::EmfPlus, 0x4fff).generic, 1);
    assert_eq!(
        coverage
            .rows()
            .filter(|r| r.format == Format::Emf)
            .map(RecordCoverage::total)
            .sum::<u64>(),
        6
    );
    assert_eq!(
        coverage
            .rows()
            .filter(|r| r.format == Format::EmfPlus)
            .map(RecordCoverage::total)
            .sum::<u64>(),
        8
    );
    report(&coverage);
}

#[test]
fn wmf_counts_retain_noncanonical_wire_codes() {
    let mut bytes = read("wmf/valid/placeable-line.wmf");
    // First record after the 22-byte placeable and 18-byte standard headers.
    bytes[44..46].copy_from_slice(&0x7f14u16.to_le_bytes());
    let coverage = measure(&bytes);
    assert_eq!(row(&coverage, Format::Wmf, 0x0214).total(), 0);
    let moved = row(&coverage, Format::Wmf, 0x7f14);
    assert_eq!(
        (moved.decoded, moved.generic, moved.name),
        (1, 0, "META_MOVETO")
    );
    report(&coverage);
}

#[test]
fn wmf_generic_records_keep_their_known_spec_names() {
    let mut bytes = read("wmf/valid/placeable-line.wmf");
    // RECTANGLE needs more coordinates than this record contains.
    bytes[44..46].copy_from_slice(&0x041bu16.to_le_bytes());
    // TEXTOUT has no typed WMF decoder.
    bytes[54..56].copy_from_slice(&0x0521u16.to_le_bytes());
    let coverage = measure(&bytes);
    for (code, name) in [(0x041b, "META_RECTANGLE"), (0x0521, "META_TEXTOUT")] {
        let generic = row(&coverage, Format::Wmf, code);
        assert_eq!(
            (generic.decoded, generic.generic, generic.name),
            (0, 1, name)
        );
    }
    assert_eq!(row(&coverage, Format::Wmf, 0x0213).decoded, 1);
    report(&coverage);
}

#[test]
fn the_schema_rejects_invalid_reports() {
    let schema = schema();
    let valid =
        json!([{"format": "emf", "type": 1, "name": "EMR_HEADER", "decoded": 1, "generic": 0}]);
    assert!(validates(&schema, &valid));
    assert!(!validates(&schema, &json!({})));
    for (key, bad) in [
        ("format", json!("EMF")),
        ("type", json!("1")),
        ("type", json!(-1)),
        ("type", json!(4294967296u64)),
        ("name", json!("")),
        ("name", Value::Null),
        ("decoded", json!(-1)),
        ("decoded", json!(0.5)),
        ("generic", json!(false)),
        ("total", json!(1)),
    ] {
        let mut invalid = valid.clone();
        invalid[0][key] = bad;
        assert!(
            !validates(&schema, &invalid),
            "accepted invalid {key}: {invalid}"
        );
    }
    for key in ["format", "type", "name", "decoded", "generic"] {
        let mut invalid = valid.clone();
        invalid[0].as_object_mut().unwrap().remove(key);
        assert!(!validates(&schema, &invalid), "accepted missing {key}");
    }
}
