//! Conformance against the shared corpus when the emf-testsuite checkout
//! is present: every fixture parses without panicking, and the parse
//! outcome matches the emf-rs oracle manifest.

use std::fs;
use std::path::{Path, PathBuf};

fn suite_dir() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("EMF_TESTSUITE") {
        return Some(PathBuf::from(path));
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find_map(|dir| {
            let candidate = dir.join("emf-testsuite");
            (candidate
                .join("expectations")
                .join("manifest.json")
                .exists())
            .then_some(candidate)
        })
}

fn corpus_paths(corpus: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut stack = vec![corpus.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("corpus directory is readable") {
            let path = entry.expect("corpus entry is readable").path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| matches!(extension.to_str(), Some("emf") | Some("wmf")))
            {
                paths.push(path);
            }
        }
    }
    paths.sort();
    paths
}

#[test]
fn the_shared_corpus_matches_the_emf_r_oracle() {
    let Some(suite) = suite_dir() else {
        eprintln!("skipping: no emf-testsuite checkout next to this repo");
        return;
    };
    let manifest: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(suite.join("expectations").join("manifest.json"))
            .expect("manifest is readable"),
    )
    .expect("manifest is valid JSON");
    let corpus = suite.join("corpus");

    let mut checked = 0;
    for path in corpus_paths(&corpus) {
        let relative = path
            .strip_prefix(&corpus)
            .expect("corpus path")
            .to_string_lossy()
            .replace('\\', "/");
        let Some(entry) = manifest["fixtures"].get(&relative) else {
            panic!("{relative}: missing from the manifest");
        };
        let bytes = fs::read(&path).expect("fixture is readable");
        let result = eikogram_emf_core::parse(&bytes);
        checked += 1;

        let parsed = entry["parsed"].as_bool().expect("manifest parsed flag");
        match (parsed, result) {
            (false, Err(_)) => {}
            (false, Ok(_)) => {
                panic!("{relative}: the oracle rejects this input; the engine accepted it")
            }
            (true, Err(error)) => {
                panic!("{relative}: the oracle reads this file; the engine failed with {error}")
            }
            (true, Ok(_)) => {}
        }
    }
    assert!(
        checked >= 40,
        "the corpus unexpectedly shrank: only {checked} fixtures"
    );
}
