//! Truncation sweep and deterministic mutation check.
//!
//! Both walk the parser with `catch_unwind`, so a panic fails the test instead
//! of unwinding the harness. The mutations come from a fixed linear
//! congruential generator, which keeps every run reproducible.

use std::fs;
use std::path::{Path, PathBuf};

use eikogram_emf_core::{Format, Metafile, ParseError};

const FIXTURES: &[&str] = &[
    "emf/valid/test-030.emf",
    "emf/valid/test-152.emf",
    "emf/valid/test-184.emf",
    "wmf/valid/placeable-line.wmf",
    "wmf/valid/standard-line.wmf",
    "synth/minimal.emf",
    "synth/emfplus-dual.emf",
    "synth/placeable-polygon.wmf",
];

/// Mutations applied per fixture.
const MUTATIONS: usize = 2_000;

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn read(relative: &str) -> Vec<u8> {
    let path = fixture_dir().join(relative);
    fs::read(&path).unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn parse_quietly(bytes: &[u8]) -> Result<Metafile, ParseError> {
    std::panic::catch_unwind(|| eikogram_emf_core::parse(bytes)).expect("the parser must not panic")
}

#[test]
fn saved_fuzz_regressions_never_panic() {
    fn replay(directory: &Path) {
        for entry in fs::read_dir(directory).expect("cannot read fuzz regressions") {
            let path = entry.expect("cannot read regression entry").path();
            if path.is_dir() {
                replay(&path);
            } else if path.file_name().unwrap() != ".keep" {
                let bytes = fs::read(&path).expect("cannot read regression input");
                let result = std::panic::catch_unwind(|| {
                    if let Ok(document) = eikogram_emf_core::parse(&bytes) {
                        let _ = document.to_bytes();
                    }
                    if let Ok(document) = eikogram_emf_core::parse_exact(&bytes) {
                        assert_eq!(document.to_bytes(), bytes);
                    }
                });
                assert!(result.is_ok(), "regression {} panicked", path.display());
            }
        }
    }

    replay(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fuzz/regressions"));
}

/// A 32-bit linear congruential generator: reproducible on every platform.
struct Lcg(u32);

impl Lcg {
    fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next_u32() as usize) % bound.max(1)
    }
}

#[cfg_attr(miri, ignore)]
#[test]
fn every_prefix_of_every_fixture_parses_or_reports_an_error() {
    let mut prefixes = 0usize;
    let mut parsed = 0usize;
    let mut rejected = 0usize;

    for path in FIXTURES {
        let bytes = read(path);
        for length in 0..=bytes.len() {
            let result = parse_quietly(&bytes[..length]);
            match &result {
                Ok(metafile) => {
                    // A prefix that parses must also round-trip to itself: the
                    // parser never invents bytes it was not given.
                    assert_eq!(
                        metafile.to_bytes(),
                        &bytes[..length],
                        "{path} prefix {length} did not round-trip"
                    );
                    parsed += 1;
                }
                Err(error) => {
                    // Every rejection must carry a message that names a cause.
                    assert!(
                        !error.to_string().is_empty(),
                        "{path} prefix {length} reported an empty error"
                    );
                    rejected += 1;
                }
            }
            prefixes += 1;
        }
    }

    assert!(prefixes > 3_000, "swept {prefixes} prefixes");
    // Only whole fixtures parse: a prefix cuts off the closing EOF record, and
    // the walk reports that instead of accepting a partial metafile.
    assert!(
        parsed >= FIXTURES.len(),
        "{parsed} prefixes parsed, expected at least one per fixture"
    );
    assert_eq!(parsed + rejected, prefixes);
    assert!(rejected > 1_000, "{rejected} prefixes were rejected");
}

#[cfg_attr(miri, ignore)]
#[test]
fn random_single_byte_mutations_never_panic() {
    let mut checked = 0usize;
    let mut still_parsed = 0usize;

    for path in FIXTURES {
        let bytes = read(path);
        let mut rng = Lcg(0x5EED_0001 ^ bytes.len() as u32);
        for _ in 0..MUTATIONS {
            let offset = rng.below(bytes.len());
            let value = (rng.next_u32() & 0xFF) as u8;
            let mut mutated = bytes.clone();
            mutated[offset] = value;

            if let Ok(metafile) = parse_quietly(&mutated) {
                still_parsed += 1;
                assert_eq!(
                    metafile.to_bytes(),
                    mutated,
                    "{path} with byte {offset} set to {value:#04x} did not round-trip"
                );
            }
            checked += 1;
        }
    }

    assert_eq!(checked, FIXTURES.len() * MUTATIONS);
    assert!(
        still_parsed < checked,
        "at least one mutation must be rejected, {still_parsed} of {checked} parsed"
    );
}

#[cfg_attr(miri, ignore)]
#[test]
fn random_splice_mutations_never_panic() {
    let mut checked = 0usize;

    for path in FIXTURES {
        let bytes = read(path);
        let mut rng = Lcg(0x5EED_0002 ^ bytes.len() as u32);
        for _ in 0..200 {
            // Replace a run of up to eight bytes, which reaches size fields
            // and counts rather than only coordinate bytes.
            let offset = rng.below(bytes.len());
            let length = 1 + rng.below(8);
            let mut mutated = bytes.clone();
            for index in offset..(offset + length).min(mutated.len()) {
                mutated[index] = (rng.next_u32() & 0xFF) as u8;
            }
            if let Ok(metafile) = parse_quietly(&mutated) {
                assert_eq!(metafile.to_bytes(), mutated, "{path} splice at {offset}");
            }
            checked += 1;
        }
    }

    assert_eq!(checked, FIXTURES.len() * 200);
}

#[test]
fn truncated_streams_stay_reproducible() {
    // The same input must always produce the same error, so a caller can log
    // and compare diagnostics.
    for path in FIXTURES {
        let bytes = read(path);
        let half = parse_quietly(&bytes[..bytes.len() / 2]);
        let again = parse_quietly(&bytes[..bytes.len() / 2]);
        assert_eq!(half, again, "{path} is not deterministic");
        match half {
            Ok(metafile) => {
                let format = metafile.format();
                assert!(
                    matches!(format, Format::Wmf | Format::Emf | Format::EmfPlus),
                    "{path} reported {format}"
                );
            }
            Err(error) => assert!(
                matches!(
                    error,
                    ParseError::UnexpectedEof { .. }
                        | ParseError::MissingEof { .. }
                        | ParseError::InvalidHeader { .. }
                        | ParseError::InvalidEmfPlus { .. }
                ),
                "{path} reported {error:?}"
            ),
        }
    }
}
