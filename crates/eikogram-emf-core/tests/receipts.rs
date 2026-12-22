//! The receipt is a document the public receipts page is built from, so it is
//! tested as one: it must be valid JSON, its shape must be the shape its schema
//! number promises, and every count in it must equal what the code it describes
//! reports when asked directly.

use std::fs;
use std::path::{Path, PathBuf};

use eikogram_emf_core::emf_plus::EmfPlusBodyKind;
use eikogram_emf_core::receipts::SCHEMA;
use eikogram_emf_core::{receipts, TYPED_RECORD_TYPES as EMF_RECORD_TYPES};

use Json::{Array, Bool, Number, Object, String as Text};

/// The committed fixture corpus.
fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// The fuzz targets the repository carries.
fn fuzz_target_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("fuzz")
        .join("fuzz_targets")
}

fn receipt() -> Json {
    let text = receipts::document(&corpus_dir(), &fuzz_target_dir())
        .unwrap_or_else(|error| panic!("cannot measure the receipt: {error}"))
        .to_string();
    parse(&text).unwrap_or_else(|error| panic!("the receipt is not valid JSON: {error}"))
}

#[test]
fn a_small_wmf_corpus_produces_a_receipt() {
    // Keep an end-to-end receipt check small enough for Miri.
    let text = receipts::document(&corpus_dir().join("wmf/valid"), &fuzz_target_dir())
        .expect("measure the valid WMF fixtures")
        .to_string();
    let report = parse(&text).expect("the receipt is valid JSON");

    assert_eq!(count(&report, "corpus", "files"), 2);
    assert_eq!(count(&report, "corpus", "parsed_ok"), 2);
    assert_eq!(count(&report, "corpus", "round_trip_byte_identical"), 2);
}

#[test]
#[cfg_attr(miri, ignore = "measures the full fixture corpus")]
fn the_receipt_is_valid_json() {
    // A document that parses only up to a point is not JSON, so the parser is
    // required to consume all of it.
    let text = receipts::document(&corpus_dir(), &fuzz_target_dir())
        .unwrap_or_else(|error| panic!("cannot measure the receipt: {error}"))
        .to_string();
    assert_eq!(
        parse(&text),
        Ok(receipt()),
        "the receipt parses, and parses the same way twice"
    );
}

#[test]
#[cfg_attr(miri, ignore = "measures the full fixture corpus")]
fn the_receipt_is_deterministic() {
    // Two measurements of the same code and corpus produce the same bytes, so
    // an artifact can be compared with the one built before it.
    let first = receipts::document(&corpus_dir(), &fuzz_target_dir())
        .unwrap_or_else(|error| panic!("cannot measure the receipt: {error}"))
        .to_string();
    let second = receipts::document(&corpus_dir(), &fuzz_target_dir())
        .unwrap_or_else(|error| panic!("cannot measure the receipt: {error}"))
        .to_string();
    assert_eq!(first, second);
}

#[test]
#[cfg_attr(miri, ignore = "measures the full fixture corpus")]
fn the_receipt_declares_the_schema_it_is_written_for() {
    let receipt = receipt();
    assert_eq!(
        keys(&receipt),
        ["schema", "engine", "version", "coverage", "corpus", "fuzz"]
    );
    assert_eq!(get(&receipt, &["schema"]), Some(&Number(u64::from(SCHEMA))));
    assert_eq!(
        get(&receipt, &["engine"]),
        Some(&Text(String::from("eikogram-emf-core")))
    );
    assert_eq!(
        get(&receipt, &["version"]),
        Some(&Text(String::from(env!("CARGO_PKG_VERSION"))))
    );
}

#[test]
#[cfg_attr(miri, ignore = "measures the full fixture corpus")]
fn the_coverage_counts_equal_what_the_registries_report() {
    let receipt = receipt();

    // EMF: one row per registry entry, and the count is the registry's own.
    let emf_rows = rows(&receipt, "emf");
    assert_eq!(count(&receipt, "emf", "typed"), EMF_RECORD_TYPES.len());
    assert_eq!(emf_rows.len(), EMF_RECORD_TYPES.len());
    for (row, record_type) in emf_rows.iter().zip(EMF_RECORD_TYPES.iter()) {
        assert_eq!(
            member(row, "code"),
            Some(&Number(u64::from(record_type.code)))
        );
        assert_eq!(
            member(row, "name"),
            Some(&Text(String::from(record_type.name))),
            "the name of record type {}",
            record_type.code
        );
        assert_eq!(
            keys(row),
            ["code", "name", "corpus_records", "corpus_undecoded"]
        );
    }

    // WMF: the same, against the table its decoder is built from.
    let wmf_rows = rows(&receipt, "wmf");
    assert_eq!(
        count(&receipt, "wmf", "typed"),
        eikogram_emf_core::wmf::TYPED_RECORD_TYPES.len()
    );
    assert_eq!(
        wmf_rows.len(),
        eikogram_emf_core::wmf::TYPED_RECORD_TYPES.len()
    );
    for (row, record_type) in wmf_rows
        .iter()
        .zip(eikogram_emf_core::wmf::TYPED_RECORD_TYPES.iter())
    {
        assert_eq!(
            member(row, "code"),
            Some(&Number(u64::from(record_type.code)))
        );
        assert_eq!(
            member(row, "name"),
            Some(&Text(String::from(record_type.name))),
            "the name of record type {}",
            record_type.code
        );
    }

    // EMF+: the model names more record types than it decodes the bodies of,
    // and the receipt counts the ones it decodes.
    let emf_plus_rows = rows(&receipt, "emfplus");
    let decodable = eikogram_emf_core::emf_plus::RECORD_TYPES
        .iter()
        .filter(|record_type| record_type.body != EmfPlusBodyKind::Undecoded)
        .count();
    assert_eq!(count(&receipt, "emfplus", "typed"), decodable);
    assert_eq!(
        emf_plus_rows.len(),
        eikogram_emf_core::emf_plus::RECORD_TYPES.len()
    );
    for (row, record_type) in emf_plus_rows
        .iter()
        .zip(eikogram_emf_core::emf_plus::RECORD_TYPES.iter())
    {
        assert_eq!(
            member(row, "decodes_body"),
            Some(&Bool(record_type.body != EmfPlusBodyKind::Undecoded)),
            "whether the body of record type {} is decoded",
            record_type.code
        );
    }
}

#[test]
#[cfg_attr(miri, ignore = "measures the full fixture corpus")]
fn the_coverage_matrix_is_ordered_and_complete() {
    let receipt = receipt();
    for vocabulary in ["emf", "wmf", "emfplus"] {
        let rows = rows(&receipt, vocabulary);
        let codes: Vec<u64> = rows
            .iter()
            .filter_map(|row| match member(row, "code") {
                Some(Number(code)) => Some(*code),
                _ => None,
            })
            .collect();
        let mut sorted = codes.clone();
        sorted.sort_unstable();
        assert_eq!(codes, sorted, "{vocabulary} rows are in code order");
        sorted.dedup();
        assert_eq!(codes.len(), sorted.len(), "{vocabulary} codes are distinct");

        // A record type the model has a layout for is never also reported as a
        // record type it has no layout for.
        let without_a_layout = get(
            &receipt,
            &[
                "coverage",
                "record_types",
                vocabulary,
                "corpus_types_without_a_layout",
            ],
        );
        let Some(Array(untyped)) = without_a_layout else {
            panic!("{vocabulary} reports the record types it has no layout for");
        };
        for row in untyped {
            let Some(Number(code)) = member(row, "code") else {
                panic!("a record type without a layout has a code");
            };
            assert!(
                !codes.contains(code),
                "{vocabulary} record type {code} has a layout and is reported without one"
            );
        }
    }
}

#[test]
#[cfg_attr(miri, ignore = "measures the full fixture corpus")]
fn the_corpus_counts_add_up() {
    let receipt = receipt();
    let files = count(&receipt, "corpus", "files");
    let parsed = count(&receipt, "corpus", "parsed_ok");
    let rejected = count(&receipt, "corpus", "rejected_typed_error");
    let identical = count(&receipt, "corpus", "round_trip_byte_identical");
    let differs = count(&receipt, "corpus", "round_trip_different");

    assert_eq!(files, parsed + rejected, "every file parses or is rejected");
    assert_eq!(
        parsed,
        identical + differs,
        "every parsed file round-trips or does not"
    );
    assert_eq!(rejected, fixtures_of(&receipt, false).len());
    assert_eq!(parsed, fixtures_of(&receipt, true).len());

    // The corpus is every metafile in the tree, counted here independently of
    // the code that measured it.
    let mut expected = Vec::new();
    collect_metafiles(&corpus_dir(), &mut expected);
    assert_eq!(files, expected.len(), "the receipt counts every fixture");

    // Every rejection is attributed to one error kind, and the kinds add up.
    let Some(Object(kinds)) = get(&receipt, &["corpus", "rejected_by_error"]) else {
        panic!("the receipt reports why each file was rejected");
    };
    let attributed: u64 = kinds
        .iter()
        .map(|(_, value)| match value {
            Number(count) => *count,
            _ => 0,
        })
        .sum();
    assert_eq!(attributed, rejected as u64, "every rejection has a kind");
    assert_eq!(
        kinds.len(),
        kinds
            .iter()
            .map(|(key, _)| key)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    );

    // The fixture list is the corpus, in path order, and each entry is
    // consistent with the totals.
    let Some(Array(fixtures)) = get(&receipt, &["corpus", "fixtures"]) else {
        panic!("the receipt lists the fixtures");
    };
    assert_eq!(fixtures.len(), files);
    let paths: Vec<&String> = fixtures
        .iter()
        .filter_map(|fixture| member(fixture, "path"))
        .filter_map(|path| match path {
            Text(path) => Some(path),
            _ => None,
        })
        .collect();
    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(paths, sorted, "the fixtures are listed in path order");
    for fixture in fixtures {
        match member(fixture, "parsed") {
            Some(Bool(true)) => {
                assert!(member(fixture, "error").is_none());
                assert!(member(fixture, "round_trip_byte_identical").is_some());
                assert!(member(fixture, "records").is_some());
            }
            Some(Bool(false)) => {
                assert!(member(fixture, "error").is_some());
                assert!(member(fixture, "round_trip_byte_identical").is_none());
            }
            _ => panic!("a fixture either parses or is rejected"),
        }
    }
}

#[test]
#[cfg_attr(miri, ignore = "measures the full fixture corpus")]
fn the_record_totals_equal_the_matrix() {
    let receipt = receipt();
    for vocabulary in ["emf", "wmf", "emfplus"] {
        let from_matrix: u64 = rows(&receipt, vocabulary)
            .iter()
            .chain(untyped_rows_of(&receipt, vocabulary).iter())
            .filter_map(|row| match member(row, "corpus_records") {
                Some(Number(count)) => Some(*count),
                _ => None,
            })
            .sum();
        assert_eq!(
            from_matrix,
            records_total(&receipt, vocabulary, "total"),
            "{vocabulary}: the matrix accounts for every record"
        );

        let decoded = records_total(&receipt, vocabulary, "decoded");
        let undecoded = records_total(&receipt, vocabulary, "undecoded");
        assert_eq!(
            decoded + undecoded,
            records_total(&receipt, vocabulary, "total"),
            "{vocabulary}: decoded and undecoded records are all the records"
        );
    }
}

#[test]
#[cfg_attr(miri, ignore = "measures the full fixture corpus")]
fn the_fuzz_section_is_the_target_inventory() {
    let receipt = receipt();
    let Some(Array(targets)) = get(&receipt, &["fuzz", "targets"]) else {
        panic!("the receipt inventories the fuzz targets");
    };
    let mut expected: Vec<String> = fs::read_dir(fuzz_target_dir())
        .unwrap_or_else(|error| panic!("cannot read the fuzz target directory: {error}"))
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("rs"))
        .filter_map(|path| {
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .map(String::from)
        })
        .collect();
    expected.sort();
    let inventoried: Vec<String> = targets
        .iter()
        .filter_map(|target| match target {
            Text(name) => Some(name.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(inventoried, expected);
    // Run counts are the fuzzing workflow's to report, not something this crate
    // can measure.
    let fuzz = get(&receipt, &["fuzz"]).expect("the receipt holds a fuzz section");
    assert_eq!(keys(fuzz), ["targets"]);
}

/// The keys of an object, in the order the document holds them.
fn keys(value: &Json) -> Vec<&str> {
    match value {
        Object(entries) => entries.iter().map(|(key, _)| key.as_str()).collect(),
        _ => Vec::new(),
    }
}

/// Follows a path of object keys into a document.
fn get<'a>(value: &'a Json, path: &[&str]) -> Option<&'a Json> {
    let mut current = value;
    for key in path {
        current = member(current, key)?;
    }
    Some(current)
}

/// The value of one key of an object.
fn member<'a>(value: &'a Json, key: &str) -> Option<&'a Json> {
    match value {
        Object(entries) => entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value),
        _ => None,
    }
}

/// The rows of one vocabulary's coverage matrix.
fn rows(receipt: &Json, vocabulary: &str) -> Vec<Json> {
    match get(receipt, &["coverage", "record_types", vocabulary, "types"]) {
        Some(Array(rows)) => rows.clone(),
        _ => panic!("the receipt holds a {vocabulary} coverage matrix"),
    }
}

/// The record types of one vocabulary that the corpus holds and the registry
/// does not.
fn untyped_rows_of(receipt: &Json, vocabulary: &str) -> Vec<Json> {
    match get(
        receipt,
        &[
            "coverage",
            "record_types",
            vocabulary,
            "corpus_types_without_a_layout",
        ],
    ) {
        Some(Array(rows)) => rows.clone(),
        _ => panic!("the receipt holds the {vocabulary} record types without a layout"),
    }
}

/// One count of the receipt.
fn count(receipt: &Json, section: &str, key: &str) -> usize {
    let paths: &[&str] = match section {
        "corpus" => &["corpus", key],
        "fuzz" => &["fuzz", key],
        vocabulary => &["coverage", "record_types", vocabulary, key],
    };
    match get(receipt, paths) {
        Some(Number(count)) => *count as usize,
        _ => panic!("the receipt reports {section}.{key} as a count"),
    }
}

/// One of the per-vocabulary record totals.
fn records_total(receipt: &Json, vocabulary: &str, key: &str) -> u64 {
    match get(receipt, &["corpus", "records", vocabulary, key]) {
        Some(Number(count)) => *count,
        _ => panic!("the receipt reports the {vocabulary} record {key}"),
    }
}

/// The fixtures that parsed, or the ones that were rejected.
fn fixtures_of(receipt: &Json, parsed: bool) -> Vec<&Json> {
    match get(receipt, &["corpus", "fixtures"]) {
        Some(Array(fixtures)) => fixtures
            .iter()
            .filter(|fixture| member(fixture, "parsed") == Some(&Bool(parsed)))
            .collect(),
        _ => panic!("the receipt lists the fixtures"),
    }
}

/// Collects the metafiles under `dir`, counted independently of the receipt.
fn collect_metafiles(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            collect_metafiles(&path, out);
        } else if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension == "emf" || extension == "wmf")
        {
            out.push(path);
        }
    }
}

// ---------------------------------------------------------------------------
// A JSON reader, so that "the receipt is valid JSON" is checked against the
// grammar rather than against the writer that produced it.

/// A parsed JSON value.
#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(u64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

/// Parses a JSON document, requiring the whole text to be one value.
fn parse(text: &str) -> Result<Json, String> {
    let mut parser = Parser {
        text: text.as_bytes(),
        position: 0,
    };
    let value = parser.value()?;
    parser.whitespace();
    if parser.position == parser.text.len() {
        Ok(value)
    } else {
        Err(format!("trailing byte at offset {}", parser.position))
    }
}

/// A recursive-descent reader of the JSON grammar.
struct Parser<'a> {
    text: &'a [u8],
    position: usize,
}

impl Parser<'_> {
    fn value(&mut self) -> Result<Json, String> {
        self.whitespace();
        match self.peek() {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => self.string().map(Json::String),
            Some(b't') => self.literal("true", Json::Bool(true)),
            Some(b'f') => self.literal("false", Json::Bool(false)),
            Some(b'n') => self.literal("null", Json::Null),
            Some(byte) if byte == b'-' || byte.is_ascii_digit() => self.number(),
            _ => Err(format!("expected a value at offset {}", self.position)),
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.expect(b'{')?;
        let mut entries: Vec<(String, Json)> = Vec::new();
        loop {
            self.whitespace();
            if self.peek() == Some(b'}') {
                self.position += 1;
                return Ok(Json::Object(entries));
            }
            if !entries.is_empty() {
                self.expect(b',')?;
                self.whitespace();
            }
            let key = self.string()?;
            self.whitespace();
            self.expect(b':')?;
            let value = self.value()?;
            entries.push((key, value));
        }
    }

    fn array(&mut self) -> Result<Json, String> {
        self.expect(b'[')?;
        let mut values: Vec<Json> = Vec::new();
        loop {
            self.whitespace();
            if self.peek() == Some(b']') {
                self.position += 1;
                return Ok(Json::Array(values));
            }
            if !values.is_empty() {
                self.expect(b',')?;
                self.whitespace();
            }
            values.push(self.value()?);
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut text = String::new();
        loop {
            let byte = self
                .take()
                .ok_or_else(|| format!("unterminated string at offset {}", self.position))?;
            match byte {
                b'"' => return Ok(text),
                b'\\' => {
                    let escape = self.take().ok_or_else(|| {
                        format!("unterminated escape at offset {}", self.position)
                    })?;
                    match escape {
                        b'"' => text.push('"'),
                        b'\\' => text.push('\\'),
                        b'/' => text.push('/'),
                        b'b' => text.push('\u{8}'),
                        b'f' => text.push('\u{c}'),
                        b'n' => text.push('\n'),
                        b'r' => text.push('\r'),
                        b't' => text.push('\t'),
                        b'u' => {
                            let code = self.hexadecimal()?;
                            let character = char::from_u32(code)
                                .ok_or_else(|| format!("surrogate at offset {}", self.position))?;
                            text.push(character);
                        }
                        _ => return Err(format!("unknown escape at offset {}", self.position)),
                    }
                }
                byte if byte.is_ascii_control() => {
                    return Err(format!(
                        "control byte in a string at offset {}",
                        self.position
                    ))
                }
                byte => {
                    // The receipt is ASCII, so a non-ASCII byte is a fault.
                    if byte.is_ascii() {
                        text.push(char::from(byte));
                    } else {
                        return Err(format!(
                            "non-ASCII byte in a string at offset {}",
                            self.position
                        ));
                    }
                }
            }
        }
    }

    fn hexadecimal(&mut self) -> Result<u32, String> {
        let mut code = 0u32;
        for _ in 0..4 {
            let digit = self
                .take()
                .ok_or_else(|| format!("truncated escape at offset {}", self.position))?;
            let value = (digit as char)
                .to_digit(16)
                .ok_or_else(|| format!("not a hex digit at offset {}", self.position))?;
            code = code * 16 + value;
        }
        Ok(code)
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.position;
        while self.peek().is_some_and(|byte| {
            byte.is_ascii_digit()
                || byte == b'-'
                || byte == b'+'
                || byte == b'.'
                || byte == b'e'
                || byte == b'E'
        }) {
            self.position += 1;
        }
        let text = std::str::from_utf8(&self.text[start..self.position])
            .map_err(|_| format!("not a number at offset {start}"))?;
        text.parse::<u64>()
            .map(Json::Number)
            .map_err(|_| format!("`{text}` at offset {start} is not an unsigned number"))
    }

    fn literal(&mut self, text: &str, value: Json) -> Result<Json, String> {
        if self.text[self.position..].starts_with(text.as_bytes()) {
            self.position += text.len();
            Ok(value)
        } else {
            Err(format!("expected `{text}` at offset {}", self.position))
        }
    }

    fn whitespace(&mut self) {
        while self
            .peek()
            .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
        {
            self.position += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.text.get(self.position).copied()
    }

    fn take(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.position += 1;
        Some(byte)
    }

    fn expect(&mut self, byte: u8) -> Result<(), String> {
        match self.peek() {
            Some(found) if found == byte => {
                self.position += 1;
                Ok(())
            }
            _ => Err(format!(
                "expected `{}` at offset {}",
                char::from(byte),
                self.position
            )),
        }
    }
}
