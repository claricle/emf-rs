//! Prints one aggregate coverage report for the supplied files.
//!
//! cargo run --example coverage -- first.emf second.emf drawing.wmf
//!
//! Stdout is a single JSON array conforming to docs/coverage-schema.json.
//! Any read or parse failure names the file on stderr, exits with status 1,
//! and emits no partial report. No arguments prints usage and exits with 2.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use eikogram_emf_core::coverage::Coverage;

fn main() -> ExitCode {
    let paths: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    if paths.is_empty() {
        eprintln!("usage: cargo run --example coverage -- FILE [FILE ...]");
        return ExitCode::from(2);
    }
    match report(&paths)
        .and_then(|coverage| writeln!(io::stdout().lock(), "{}", coverage.to_json()))
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("coverage: {error}");
            ExitCode::FAILURE
        }
    }
}

fn report(paths: &[PathBuf]) -> io::Result<Coverage> {
    let mut coverage = Coverage::default();
    for path in paths {
        let bytes = fs::read(path).map_err(|error| {
            io::Error::new(error.kind(), format!("{}: {error}", path.display()))
        })?;
        let metafile = eikogram_emf_core::parse(&bytes).map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: {error}", path.display()),
            )
        })?;
        coverage.add(&metafile);
    }
    Ok(coverage)
}
