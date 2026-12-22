//! Measured correctness receipts.
//!
//! Every number in the document is produced by the code it describes. The
//! record-type coverage is read back from the registries the decoders are built
//! from — [`TYPED_RECORD_TYPES`](crate::emf::TYPED_RECORD_TYPES),
//! [`TYPED_RECORD_TYPES`](crate::wmf::TYPED_RECORD_TYPES) and
//! [`RECORD_TYPES`](crate::emf_plus::RECORD_TYPES) — and the corpus statistics
//! come from running [`parse`](crate::parse()) over the committed fixture corpus
//! and comparing what the parser writes back with what it read.
//!
//! Nothing is written down by hand, and a value that cannot be measured is
//! omitted rather than estimated. Two omissions follow from that rule:
//!
//! * There is no spec-defined total to divide the implemented record types by.
//!   This crate holds constants only for the record types it implements, so a
//!   denominator would be a guess dressed up as a measurement.
//! * There are no fuzz run counts and no timestamp. Run counts belong to the
//!   fuzzing workflow that produces them, and a timestamp would make two runs
//!   over identical code produce different documents.
//!
//! # Reading a receipt
//!
//! ```
//! use std::path::Path;
//!
//! let corpus = Path::new("tests/fixtures");
//! let targets = Path::new("../../fuzz/fuzz_targets");
//! if corpus.is_dir() && targets.is_dir() {
//!     let receipt = eikogram_emf_core::receipts::document(corpus, targets)?;
//!     assert!(receipt.to_string().starts_with("{\"schema\":1,"));
//! }
//! # Ok::<(), std::io::Error>(())
//! ```

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::emf::records::EmfRecord;
use crate::emf::TYPED_RECORD_TYPES as EMF_RECORD_TYPES;
use crate::emf_plus::{EmfPlusBody, EmfPlusBodyKind, RECORD_TYPES as EMF_PLUS_RECORD_TYPES};
use crate::error::ParseError;
use crate::wmf::{WmfRecord, TYPED_RECORD_TYPES as WMF_RECORD_TYPES};
use crate::{Format, Metafile};

/// Version of the receipt's JSON schema.
///
/// A document whose fields change shape gets a new number, so a consumer can
/// tell whether it understands what it is reading.
pub const SCHEMA: u32 = 1;

/// A JSON value, as a receipt is assembled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Json {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// An unsigned number; every count a receipt holds is one.
    Number(u64),
    /// A string.
    String(String),
    /// An array.
    Array(Vec<Json>),
    /// An object, with its keys in the order they were added.
    Object(Vec<(String, Json)>),
}

impl Json {
    /// An object with the given keys, in the given order.
    pub fn object(keys: Vec<(&str, Json)>) -> Self {
        Self::Object(
            keys.into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    /// An array of the given values.
    pub fn array(values: Vec<Json>) -> Self {
        Self::Array(values)
    }
}

impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => f.write_str("null"),
            Self::Bool(true) => f.write_str("true"),
            Self::Bool(false) => f.write_str("false"),
            Self::Number(number) => write!(f, "{number}"),
            Self::String(text) => write_json_string(f, text),
            Self::Array(values) => {
                f.write_str("[")?;
                for (index, value) in values.iter().enumerate() {
                    if index > 0 {
                        f.write_str(",")?;
                    }
                    write!(f, "{value}")?;
                }
                f.write_str("]")
            }
            Self::Object(keys) => {
                f.write_str("{")?;
                for (index, (key, value)) in keys.iter().enumerate() {
                    if index > 0 {
                        f.write_str(",")?;
                    }
                    write_json_string(f, key)?;
                    f.write_str(":")?;
                    write!(f, "{value}")?;
                }
                f.write_str("}")
            }
        }
    }
}

/// Writes `text` as a JSON string, escaping what JSON requires.
fn write_json_string(f: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    f.write_str("\"")?;
    for character in text.chars() {
        match character {
            '"' => f.write_str("\\\"")?,
            '\\' => f.write_str("\\\\")?,
            '\n' => f.write_str("\\n")?,
            '\r' => f.write_str("\\r")?,
            '\t' => f.write_str("\\t")?,
            '\u{8}' => f.write_str("\\b")?,
            '\u{c}' => f.write_str("\\f")?,
            control if control.is_control() => write!(f, "\\u{:04x}", u32::from(control))?,
            other => f.write_str(other.encode_utf8(&mut [0; 4]))?,
        }
    }
    f.write_str("\"")
}

/// Builds the receipt: what the parser implements, what the committed corpus
/// does under it, and which fuzz targets the repository carries.
///
/// `corpus_dir` is walked recursively for `.emf` and `.wmf` files, and
/// `fuzz_target_dir` is read for its `.rs` files. Both live outside the crate,
/// so a caller names them: `examples/receipts.rs` passes the ones this
/// repository holds.
pub fn document(corpus_dir: &Path, fuzz_target_dir: &Path) -> io::Result<Json> {
    let corpus = measure_corpus(corpus_dir).map_err(|error| at_path(error, corpus_dir))?;
    let fuzz = fuzz(fuzz_target_dir).map_err(|error| at_path(error, fuzz_target_dir))?;
    Ok(Json::object(vec![
        ("schema", Json::Number(u64::from(SCHEMA))),
        ("engine", Json::String(String::from(env!("CARGO_PKG_NAME")))),
        (
            "version",
            Json::String(String::from(env!("CARGO_PKG_VERSION"))),
        ),
        ("coverage", coverage(&corpus)),
        ("corpus", corpus_summary(&corpus)),
        ("fuzz", fuzz),
    ]))
}

/// Names the directory an error came from, so a caller is told which path was
/// wrong rather than only that something was.
fn at_path(error: io::Error, path: &Path) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

/// The coverage section: one matrix per record vocabulary.
fn coverage(corpus: &Corpus) -> Json {
    Json::object(vec![(
        "record_types",
        Json::object(vec![
            ("emf", emf_coverage(corpus).to_json()),
            ("wmf", wmf_coverage(corpus).to_json()),
            ("emfplus", emf_plus_coverage(corpus).to_json()),
        ]),
    )])
}

/// How much of one record vocabulary the model types, and how far the corpus
/// exercises it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct VocabularyCoverage {
    /// Record types the model has a typed layout for.
    typed: usize,
    /// One row per typed record type, in record type code order.
    types: Vec<Json>,
    /// Record type codes the corpus holds that the registry does not.
    corpus_types_without_a_layout: Vec<Json>,
}

impl VocabularyCoverage {
    /// The coverage as the receipt reports it.
    fn to_json(&self) -> Json {
        Json::object(vec![
            ("typed", Json::Number(self.typed as u64)),
            // A record type outside the registry is still walked and written
            // back byte for byte; only its payload stays undecoded.
            ("untyped_round_trip", Json::Bool(true)),
            ("types", Json::array(self.types.clone())),
            (
                "corpus_types_without_a_layout",
                Json::array(self.corpus_types_without_a_layout.clone()),
            ),
        ])
    }
}

/// One row of a record-type registry, in the shape the coverage matrix needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RegistryRow {
    /// The record type code as it appears on the wire.
    code: u32,
    /// The record type name as the spec spells it.
    name: &'static str,
    /// Whether the model decodes this record type's payload, for the
    /// vocabularies that name record types they do not decode.
    decodes: Option<bool>,
}

/// Builds one vocabulary's matrix from its registry and the corpus counts
/// behind it.
fn matrix(mut registry: Vec<RegistryRow>, counts: &BTreeMap<u32, Records>) -> VocabularyCoverage {
    registry.sort_by_key(|row| row.code);
    let types = registry
        .iter()
        .map(|row| {
            let mut json = type_row(row.code, row.name, counts);
            if let (Some(decodes), Json::Object(keys)) = (row.decodes, &mut json) {
                keys.push((String::from("decodes_body"), Json::Bool(decodes)));
            }
            json
        })
        .collect();
    VocabularyCoverage {
        typed: registry
            .iter()
            .filter(|row| row.decodes.unwrap_or(true))
            .count(),
        types,
        corpus_types_without_a_layout: untyped_rows(counts, |code| {
            registry.iter().any(|row| row.code == code)
        }),
    }
}

/// The EMF matrix: every record type the model has a typed layout for.
fn emf_coverage(corpus: &Corpus) -> VocabularyCoverage {
    let registry = EMF_RECORD_TYPES
        .iter()
        .map(|record_type| RegistryRow {
            code: record_type.code,
            name: record_type.name,
            decodes: None,
        })
        .collect();
    matrix(registry, corpus.records_of(Vocabulary::Emf))
}

/// The WMF matrix: every record type the model has a typed layout for.
fn wmf_coverage(corpus: &Corpus) -> VocabularyCoverage {
    let registry = WMF_RECORD_TYPES
        .iter()
        .map(|record_type| RegistryRow {
            code: u32::from(record_type.code),
            name: record_type.name,
            decodes: None,
        })
        .collect();
    matrix(registry, corpus.records_of(Vocabulary::Wmf))
}

/// The EMF+ matrix: every record type the model names, saying for each whether
/// it decodes that type's body.
fn emf_plus_coverage(corpus: &Corpus) -> VocabularyCoverage {
    let registry = EMF_PLUS_RECORD_TYPES
        .iter()
        .map(|record_type| RegistryRow {
            code: u32::from(record_type.code),
            name: record_type.name,
            decodes: Some(record_type.body != EmfPlusBodyKind::Undecoded),
        })
        .collect();
    matrix(registry, corpus.records_of(Vocabulary::EmfPlus))
}

/// One row of a coverage matrix: a record type, its name, and how many corpus
/// records behind it were typed and how many stayed raw.
fn type_row(code: u32, name: &str, counts: &BTreeMap<u32, Records>) -> Json {
    let records = counts.get(&code).copied().unwrap_or_default();
    Json::object(vec![
        ("code", Json::Number(u64::from(code))),
        ("name", Json::String(String::from(name))),
        ("corpus_records", Json::Number(records.total as u64)),
        ("corpus_undecoded", Json::Number(records.undecoded as u64)),
    ])
}

/// The corpus record types that have no registry entry, in code order.
fn untyped_rows(counts: &BTreeMap<u32, Records>, is_typed: impl Fn(u32) -> bool) -> Vec<Json> {
    counts
        .iter()
        .filter(|(code, _)| !is_typed(**code))
        .map(|(code, records)| {
            Json::object(vec![
                ("code", Json::Number(u64::from(*code))),
                ("corpus_records", Json::Number(records.total as u64)),
            ])
        })
        .collect()
}

/// The three record vocabularies the parser walks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Vocabulary {
    /// The EMF records of an EMF metafile.
    Emf,
    /// The WMF records of a WMF metafile.
    Wmf,
    /// The EMF+ records an EMF metafile carries in its comments.
    EmfPlus,
}

/// How many corpus records one record type code accounts for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Records {
    /// Records with this type code.
    total: usize,
    /// Records among them the model kept as raw bytes.
    undecoded: usize,
}

/// What one corpus file did under the parser.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Fixture {
    /// Path of the file, relative to the corpus root.
    path: String,
    /// What the parser did with it.
    outcome: Outcome,
}

/// The outcome of parsing one corpus file.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Outcome {
    /// The file parsed, and writing it back reproduced the bytes read.
    RoundTrip {
        /// The format the file was recognized as.
        format: &'static str,
        /// Records after the header.
        records: usize,
    },
    /// The file parsed, but writing it back produced different bytes.
    Differs {
        /// The format the file was recognized as.
        format: &'static str,
        /// Records after the header.
        records: usize,
    },
    /// The file was rejected, with this error kind.
    Rejected(&'static str),
}

/// The corpus, measured.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Corpus {
    /// Every metafile file, in path order.
    fixtures: Vec<Fixture>,
    /// Files in the tree that are not metafiles.
    skipped: usize,
    /// Record counts per vocabulary, then per record type code.
    records: BTreeMap<Vocabulary, BTreeMap<u32, Records>>,
}

impl Corpus {
    /// The record counts of one vocabulary, by record type code.
    fn records_of(&self, vocabulary: Vocabulary) -> &BTreeMap<u32, Records> {
        self.records.get(&vocabulary).unwrap_or(&EMPTY_RECORDS)
    }

    /// How many fixtures meet a condition.
    fn fixtures_matching(&self, condition: impl Fn(&Fixture) -> bool) -> usize {
        self.fixtures
            .iter()
            .filter(|fixture| condition(fixture))
            .count()
    }
}

/// The record counts of a vocabulary the corpus says nothing about.
static EMPTY_RECORDS: BTreeMap<u32, Records> = BTreeMap::new();

/// Parses every metafile under `dir` and records what the parser did with each.
///
/// This is the same walk the corpus tests in `tests/fixtures.rs` assert about,
/// driven over every metafile in the tree instead of a named list, so a fixture
/// added to the repository is counted before anything is written about it.
fn measure_corpus(dir: &Path) -> io::Result<Corpus> {
    let mut corpus = Corpus::default();
    let mut files = Vec::new();
    collect_metafiles(dir, dir, &mut files, &mut corpus.skipped)?;

    for (path, relative) in files {
        let bytes = fs::read(&path)?;
        let outcome = match crate::parse(&bytes) {
            Err(error) => Outcome::Rejected(error_kind(&error)),
            Ok(metafile) => {
                count_records(&mut corpus.records, &metafile);
                let records = metafile.record_count();
                let format = format_name(metafile.format());
                if metafile.to_bytes() == bytes {
                    Outcome::RoundTrip { format, records }
                } else {
                    Outcome::Differs { format, records }
                }
            }
        };
        corpus.fixtures.push(Fixture {
            path: relative,
            outcome,
        });
    }
    Ok(corpus)
}

/// Collects the metafiles under `dir`, and counts the files that are not.
fn collect_metafiles(
    root: &Path,
    dir: &Path,
    files: &mut Vec<(PathBuf, String)>,
    skipped: &mut usize,
) -> io::Result<()> {
    let mut entries: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(dir)? {
        entries.push(entry?.path());
    }
    entries.sort();

    for path in entries {
        if path.is_dir() {
            collect_metafiles(root, &path, files, skipped)?;
        } else if is_metafile(&path) {
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            files.push((path, relative));
        } else {
            *skipped += 1;
        }
    }
    Ok(())
}

/// True for the two file extensions the committed corpus uses.
fn is_metafile(path: &Path) -> bool {
    let extension = path.extension().and_then(|extension| extension.to_str());
    matches!(extension, Some("emf" | "wmf"))
}

/// Counts the records of one parsed metafile, per vocabulary and type code.
fn count_records(records: &mut RecordsByVocabulary, metafile: &Metafile) {
    if let Some(document) = metafile.as_emf() {
        for record in document.records() {
            let undecoded = usize::from(matches!(record, EmfRecord::Generic(_)));
            tally(records, Vocabulary::Emf, record.record_type(), undecoded);
        }
        if let Some(stream) = document.emf_plus() {
            for record in stream.records() {
                let undecoded = usize::from(matches!(record.body(), EmfPlusBody::Unknown));
                tally(
                    records,
                    Vocabulary::EmfPlus,
                    u32::from(record.record_type()),
                    undecoded,
                );
            }
        }
    }
    if let Some(document) = metafile.as_wmf() {
        for record in document.records() {
            let undecoded = usize::from(matches!(record, WmfRecord::Generic(_)));
            tally(
                records,
                Vocabulary::Wmf,
                u32::from(record.function()),
                undecoded,
            );
        }
    }
}

/// Record counts of the three vocabularies.
type RecordsByVocabulary = BTreeMap<Vocabulary, BTreeMap<u32, Records>>;

/// Adds one record to the counts.
fn tally(records: &mut RecordsByVocabulary, vocabulary: Vocabulary, code: u32, undecoded: usize) {
    let entry = records
        .entry(vocabulary)
        .or_default()
        .entry(code)
        .or_default();
    entry.total += 1;
    entry.undecoded += undecoded;
}

/// The receipt's name for a format.
fn format_name(format: Format) -> &'static str {
    match format {
        Format::Wmf => "wmf",
        Format::Emf => "emf",
        Format::EmfPlus => "emfplus",
    }
}

/// The receipt's name for a parse error, which is its variant name.
fn error_kind(error: &ParseError) -> &'static str {
    match error {
        ParseError::UnexpectedEof { .. } => "UnexpectedEof",
        ParseError::BadSignature { .. } => "BadSignature",
        ParseError::InvalidRecordSize { .. } => "InvalidRecordSize",
        ParseError::MisalignedSize { .. } => "MisalignedSize",
        ParseError::TrailingBytes { .. } => "TrailingBytes",
        ParseError::MissingEof { .. } => "MissingEof",
        ParseError::InvalidHeader { .. } => "InvalidHeader",
        ParseError::InvalidEmfPlus { .. } => "InvalidEmfPlus",
        ParseError::InputTooLarge { .. } => "InputTooLarge",
        ParseError::TooManyRecords { .. } => "TooManyRecords",
    }
}

/// The corpus section of the receipt.
fn corpus_summary(corpus: &Corpus) -> Json {
    let identical =
        corpus.fixtures_matching(|fixture| matches!(fixture.outcome, Outcome::RoundTrip { .. }));
    let differs =
        corpus.fixtures_matching(|fixture| matches!(fixture.outcome, Outcome::Differs { .. }));
    let rejected =
        corpus.fixtures_matching(|fixture| matches!(fixture.outcome, Outcome::Rejected(_)));
    let parsed = corpus.fixtures.len() - rejected;

    let mut by_error: BTreeMap<&'static str, usize> = BTreeMap::new();
    for fixture in &corpus.fixtures {
        if let Outcome::Rejected(kind) = fixture.outcome {
            *by_error.entry(kind).or_default() += 1;
        }
    }

    Json::object(vec![
        ("files", Json::Number(corpus.fixtures.len() as u64)),
        ("skipped_non_metafiles", Json::Number(corpus.skipped as u64)),
        ("parsed_ok", Json::Number(parsed as u64)),
        ("rejected_typed_error", Json::Number(rejected as u64)),
        ("round_trip_byte_identical", Json::Number(identical as u64)),
        ("round_trip_different", Json::Number(differs as u64)),
        (
            "rejected_by_error",
            Json::object(
                by_error
                    .into_iter()
                    .map(|(kind, count)| (kind, Json::Number(count as u64)))
                    .collect(),
            ),
        ),
        (
            "records",
            Json::object(vec![
                ("emf", record_totals(corpus, Vocabulary::Emf)),
                ("wmf", record_totals(corpus, Vocabulary::Wmf)),
                ("emfplus", record_totals(corpus, Vocabulary::EmfPlus)),
            ]),
        ),
        (
            "fixtures",
            Json::array(corpus.fixtures.iter().map(fixture_row).collect()),
        ),
    ])
}

/// The record totals of one vocabulary.
fn record_totals(corpus: &Corpus, vocabulary: Vocabulary) -> Json {
    let mut total = 0usize;
    let mut undecoded = 0usize;
    for records in corpus.records_of(vocabulary).values() {
        total += records.total;
        undecoded += records.undecoded;
    }
    Json::object(vec![
        ("total", Json::Number(total as u64)),
        ("decoded", Json::Number((total - undecoded) as u64)),
        ("undecoded", Json::Number(undecoded as u64)),
        (
            "distinct_types",
            Json::Number(corpus.records_of(vocabulary).len() as u64),
        ),
    ])
}

/// One row of the fixture list.
fn fixture_row(fixture: &Fixture) -> Json {
    let mut row = vec![("path", Json::String(fixture.path.clone()))];
    match fixture.outcome {
        Outcome::RoundTrip { format, records } => {
            row.push(("parsed", Json::Bool(true)));
            row.push(("round_trip_byte_identical", Json::Bool(true)));
            row.push(("format", Json::String(String::from(format))));
            row.push(("records", Json::Number(records as u64)));
        }
        Outcome::Differs { format, records } => {
            row.push(("parsed", Json::Bool(true)));
            row.push(("round_trip_byte_identical", Json::Bool(false)));
            row.push(("format", Json::String(String::from(format))));
            row.push(("records", Json::Number(records as u64)));
        }
        Outcome::Rejected(kind) => {
            row.push(("parsed", Json::Bool(false)));
            row.push(("error", Json::String(String::from(kind))));
        }
    }
    Json::object(row)
}

/// The fuzz section of the receipt: which targets the repository carries.
///
/// Run counts are deliberately absent, because they are produced by the fuzzing
/// workflow rather than by building this crate, and cannot be measured here.
fn fuzz(dir: &Path) -> io::Result<Json> {
    let mut targets: Vec<String> = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let is_target = path.is_file()
            && path.extension().and_then(|extension| extension.to_str()) == Some("rs");
        if is_target {
            if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
                targets.push(String::from(stem));
            }
        }
    }
    targets.sort();
    Ok(Json::object(vec![(
        "targets",
        Json::array(targets.into_iter().map(Json::String).collect()),
    )]))
}
