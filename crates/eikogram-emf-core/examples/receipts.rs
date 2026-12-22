//! Emits the measured correctness receipt of the `eikogram-emf-core` crate as JSON.
//!
//! ```sh
//! cargo run --example receipts                       # the receipt, on stdout
//! cargo run --example receipts -- --out receipt.json # the same, in a file
//! ```
//!
//! `--corpus DIR` and `--fuzz-targets DIR` name the two directories the receipt
//! is measured from; both default to the ones this repository holds. The exit
//! status is 0 when a receipt was written, 1 when it could not be measured and 2
//! when the arguments are wrong.
//!
//! Every count in the document is measured rather than asserted: see
//! [`eikogram_emf_core::receipts`] for what is measured, and for what is
//! deliberately left out because it cannot be.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The committed fixture corpus, relative to this crate.
const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

/// The fuzz targets the repository carries, relative to this crate.
const FUZZ_TARGETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fuzz/fuzz_targets");

/// Where the receipt goes, and where it is measured from.
struct Request {
    out: Option<PathBuf>,
    corpus: PathBuf,
    fuzz_targets: PathBuf,
}

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let request = match parse_arguments(&arguments) {
        Ok(request) => request,
        Err(usage) => {
            eprintln!("receipts: {usage}");
            eprintln!("usage: cargo run --example receipts -- [--out FILE] [--corpus DIR] [--fuzz-targets DIR]");
            return ExitCode::from(2);
        }
    };
    match emit(&request) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("receipts: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Reads the arguments, or explains which one is wrong.
fn parse_arguments(arguments: &[String]) -> Result<Request, String> {
    let mut request = Request {
        out: None,
        corpus: PathBuf::from(CORPUS),
        fuzz_targets: PathBuf::from(FUZZ_TARGETS),
    };
    let mut index = 0;
    while index < arguments.len() {
        let name = arguments[index].as_str();
        let value = arguments
            .get(index + 1)
            .ok_or_else(|| format!("`{name}` needs a path"))?;
        match name {
            "--out" => request.out = Some(PathBuf::from(value)),
            "--corpus" => request.corpus = PathBuf::from(value),
            "--fuzz-targets" => request.fuzz_targets = PathBuf::from(value),
            other => return Err(format!("unrecognized argument `{other}`")),
        }
        index += 2;
    }
    Ok(request)
}

/// Measures the receipt and writes it where it was asked for.
fn emit(request: &Request) -> io::Result<()> {
    let receipt = eikogram_emf_core::receipts::document(&request.corpus, &request.fuzz_targets)?;
    let mut text = receipt.to_string();
    text.push('\n');
    match &request.out {
        Some(path) => write_to(path, text.as_bytes()),
        None => io::stdout().write_all(text.as_bytes()),
    }
}

/// Writes the receipt, reporting the path when that fails.
fn write_to(path: &Path, text: &[u8]) -> io::Result<()> {
    fs::write(path, text)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))
}
