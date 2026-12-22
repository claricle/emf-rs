//! Independent serializer oracle: generated with emf 0.2.1's Ruby backend.
//! Regenerate using fixtures/gen/ruby_golden.rb; Ruby is not needed by Cargo.

use std::fs;
use std::path::{Path, PathBuf};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn read(relative: &str) -> Vec<u8> {
    fs::read(fixture_dir().join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn serialized(relative: &str) -> (Vec<u8>, Vec<u8>) {
    let input = read(relative);
    let rust = eikogram_emf_core::parse(&input)
        .unwrap_or_else(|error| panic!("cannot parse {relative}: {error}"))
        .to_bytes();
    let ruby = read(&format!("golden/{relative}.ruby.bin"));
    (rust, ruby)
}

fn assert_parity(relative: &str) {
    let (rust, ruby) = serialized(relative);
    let first_difference = rust.iter().zip(&ruby).position(|(a, b)| a != b);
    assert!(
        first_difference.is_none() && rust.len() == ruby.len(),
        "{relative}: Rust has {} bytes, Ruby has {}; first difference at byte {}",
        rust.len(),
        ruby.len(),
        first_difference.unwrap_or(rust.len().min(ruby.len()))
    );
}

fn assert_directory_parity(directory: &str, extension: &str) {
    let mut fixtures: Vec<_> = fs::read_dir(fixture_dir().join(directory))
        .expect("fixture directory")
        .map(|entry| entry.expect("fixture entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == extension))
        .collect();
    fixtures.sort();
    assert!(!fixtures.is_empty(), "no fixtures in {directory}");
    for fixture in fixtures {
        let name = fixture.file_name().unwrap().to_str().unwrap();
        assert_parity(&format!("{directory}/{name}"));
    }
}

#[test]
fn every_valid_emf_matches_the_ruby_serializer() {
    // Includes test-182.emf and its padding after EMR_EOF.
    assert_directory_parity("emf/valid", "emf");
}

#[test]
fn every_valid_wmf_matches_the_ruby_serializer() {
    assert_directory_parity("wmf/valid", "wmf");
}

#[test]
fn valid_synthetic_files_match_the_ruby_serializer() {
    for relative in [
        "synth/minimal.emf",
        "synth/emfplus-dual.emf",
        "synth/placeable-polygon.wmf",
        "synth/standard-polygon.wmf",
    ] {
        assert_parity(relative);
    }
}

#[test]
fn known_deviation_ruby_repairs_the_placeable_checksum() {
    // Pending a maintainer's decision: Ruby's Wmf::Serializer recomputes the
    // checksum, while Rust preserves even an invalid checksum on round-trip.
    // Assert the entire difference, rather than exempting this file from parity.
    let relative = "synth/placeable-bad-checksum.wmf";
    let (rust, ruby) = serialized(relative);
    assert_eq!(rust, read(relative), "Rust preserves the original checksum");
    assert_eq!(rust.len(), ruby.len());
    let differences: Vec<_> = rust
        .iter()
        .zip(&ruby)
        .enumerate()
        .filter_map(|(offset, (&a, &b))| (a != b).then_some((offset, a, b)))
        .collect();
    assert_eq!(
        differences,
        [(20, 0x34, 0xa9), (21, 0x12, 0x52)],
        "only the checksum changes: 0x1234 (input/Rust) to 0x52a9 (Ruby)"
    );
}
