//! C ABI tests.
//!
//! These call the `extern "C"` entry points directly from Rust: they reach the
//! same code a C caller does, without a C toolchain in the test path. Every
//! pointer the tests hand to the ABI is derived from a live `Document`, so the
//! tests themselves hold no unsafe beyond those calls.

use std::ffi::{c_char, CStr, CString};
use std::fs;
use std::path::{Path, PathBuf};

use emf_ffi::{
    emf_document_free, emf_document_kind, emf_last_error_message, emf_parse, emf_record_count,
    emf_record_payload, emf_record_size, emf_record_type, emf_rs_version, emf_serialize, Document,
    EMF_KIND_EMF, EMF_KIND_EMF_PLUS, EMF_KIND_INVALID, EMF_KIND_WMF,
};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../eikogram-emf-core/tests/fixtures")
        .canonicalize()
        .expect("the eikogram-emf-core crate's fixture directory")
}

fn read(relative: &str) -> Vec<u8> {
    let path = fixture_dir().join(relative);
    fs::read(&path).unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

/// Parses `bytes` through the ABI, panicking with the C error message on
/// failure so a failing test names the cause.
fn parse_ok(bytes: &[u8]) -> *mut Document {
    let doc = unsafe { emf_parse(bytes.as_ptr(), bytes.len()) };
    if doc.is_null() {
        panic!("emf_parse failed: {}", last_error());
    }
    doc
}

/// Reads the pending error message as an owned string.
fn last_error() -> String {
    // SAFETY: `emf_last_error_message` always returns a valid, NUL-terminated
    // pointer that lives at least until the next call.
    unsafe {
        let pointer = emf_last_error_message();
        CStr::from_ptr(pointer).to_string_lossy().into_owned()
    }
}

/// Serializes `doc` through the two-call buffer protocol.
fn serialize(doc: *const Document) -> Vec<u8> {
    // SAFETY: `doc` is a live handle from `emf_parse`.
    let needed = unsafe { emf_serialize(doc, std::ptr::null_mut(), 0) };
    let mut buffer = vec![0u8; needed];
    // SAFETY: `buffer` holds `needed` writable bytes, which the ABI fills.
    let written = unsafe { emf_serialize(doc, buffer.as_mut_ptr(), buffer.len()) };
    assert_eq!(written, needed, "the second call reports the same length");
    buffer
}

#[test]
fn the_version_string_is_static_and_terminated() {
    // SAFETY: the returned pointer is static and NUL-terminated.
    let version = unsafe {
        let pointer = emf_rs_version();
        CStr::from_ptr(pointer)
            .to_str()
            .expect("the version is UTF-8")
            .to_string()
    };
    assert!(!version.is_empty(), "the version string is not empty");
    assert!(
        version.chars().all(|c| c.is_ascii_digit() || c == '.'),
        "{version}"
    );
}

#[test]
fn a_real_emf_fixture_round_trips_through_the_abi() {
    let bytes = read("emf/valid/test-030.emf");
    let doc = parse_ok(&bytes);

    // SAFETY: `doc` is a live handle for the whole test.
    unsafe {
        assert_eq!(emf_document_kind(doc), EMF_KIND_EMF);
        // Ten stock-object selections, then the closing record.
        assert_eq!(emf_record_count(doc), 11);
        assert_eq!(
            emf_record_type(doc, 0),
            37,
            "the first record is EMR_SELECTOBJECT"
        );
        assert_eq!(emf_record_size(doc, 0), 12);
        assert_eq!(emf_record_payload(doc, 0, std::ptr::null_mut(), 0), 4);
        assert_eq!(emf_record_type(doc, 10), 14, "the last record is EMR_EOF");
        assert_eq!(emf_record_size(doc, 10), 20);
    }
    assert_eq!(serialize(doc), bytes, "serialization is byte identical");
    // SAFETY: the handle is released exactly once, at the end of the test.
    unsafe { emf_document_free(doc) };
}

#[test]
#[cfg_attr(miri, ignore)] // Bulk corpus traversal; the focused ABI tests still run.
fn every_fixture_round_trips_through_the_abi() {
    for path in [
        "emf/valid/test-027.emf",
        "emf/valid/test-152.emf",
        "emf/valid/test-184.emf",
        "emf/valid/EA-test-file-014.emf",
        "wmf/valid/placeable-line.wmf",
        "wmf/valid/standard-line.wmf",
        "synth/minimal.emf",
        "synth/emfplus-dual.emf",
        "synth/placeable-polygon.wmf",
    ] {
        let bytes = read(path);
        let doc = parse_ok(&bytes);
        // SAFETY: `doc` is a live handle; it is freed below.
        unsafe {
            let count = emf_record_count(doc);
            assert!(count > 0, "{path} reported no records");
            // EMF records open with eight bytes of framing, WMF records with six.
            let minimum = if path.ends_with(".wmf") { 6 } else { 8 };
            for index in 0..count {
                assert!(
                    emf_record_type(doc, index) != 0 || path.ends_with(".wmf"),
                    "{path} record {index} reported type zero"
                );
                let size = emf_record_size(doc, index);
                assert!(
                    size >= minimum,
                    "{path} record {index} reported size {size}"
                );
            }
        }
        assert_eq!(serialize(doc), bytes, "serialization of {path}");
        // SAFETY: the handle is released exactly once.
        unsafe { emf_document_free(doc) };
    }
}

#[test]
fn the_document_kind_separates_emf_from_emf_plus_and_wmf() {
    let cases = [
        ("synth/minimal.emf", EMF_KIND_EMF),
        ("synth/emfplus-dual.emf", EMF_KIND_EMF_PLUS),
        ("emf/valid/test-184.emf", EMF_KIND_EMF_PLUS),
        ("wmf/valid/standard-line.wmf", EMF_KIND_WMF),
    ];
    for (path, expected) in cases {
        let bytes = read(path);
        let doc = parse_ok(&bytes);
        // SAFETY: `doc` is a live handle; it is freed below.
        let kind = unsafe { emf_document_kind(doc) };
        assert_eq!(kind, expected, "kind of {path}");
        // SAFETY: the handle is released exactly once.
        unsafe { emf_document_free(doc) };
    }
}

#[test]
fn record_payload_follows_the_buffer_protocol() {
    let bytes = read("synth/minimal.emf");
    let doc = parse_ok(&bytes);

    // SAFETY: `doc` is a live handle, and the buffer matches the length the
    // first call reported.
    unsafe {
        let needed = emf_record_payload(doc, 0, std::ptr::null_mut(), 0);
        assert_eq!(needed, 8, "EMR_SETWINDOWEXTEX carries one SizeL");
        let mut buffer = vec![0u8; needed];
        assert_eq!(
            emf_record_payload(doc, 0, buffer.as_mut_ptr(), buffer.len()),
            8
        );
        assert_eq!(
            &buffer,
            &bytes[88 + 8..88 + 16],
            "payload of the first record"
        );

        // A short buffer copies what fits and still reports the full length.
        let mut short = [0u8; 4];
        assert_eq!(
            emf_record_payload(doc, 0, short.as_mut_ptr(), short.len()),
            8
        );
        assert_eq!(&short, &bytes[88 + 8..88 + 12]);
    }
    // SAFETY: the handle is released exactly once.
    unsafe { emf_document_free(doc) };
}

#[test]
fn a_corrupt_input_returns_null_and_names_the_cause() {
    let bytes = read("synth/record-size-unaligned.emf");
    // SAFETY: `bytes` outlives the call and holds exactly `bytes.len()` bytes.
    let doc = unsafe { emf_parse(bytes.as_ptr(), bytes.len()) };
    assert!(doc.is_null(), "a corrupt metafile yields no handle");
    let message = last_error();
    assert!(
        message.contains("not a multiple of 4"),
        "error message was {message:?}"
    );

    let bytes = read("synth/bad-signature.emf");
    // SAFETY: as above.
    let doc = unsafe { emf_parse(bytes.as_ptr(), bytes.len()) };
    assert!(doc.is_null());
    assert!(
        last_error().contains("signature"),
        "error message was {message:?}"
    );
}

#[test]
fn a_null_input_returns_null_and_names_the_cause() {
    // SAFETY: a null data pointer is the documented "no input" case.
    let doc = unsafe { emf_parse(std::ptr::null(), 0) };
    assert!(doc.is_null());
    assert_eq!(last_error(), "emf_parse: data is null");
}

#[test]
fn every_accessor_refuses_a_null_handle() {
    // SAFETY: each call passes a null handle, which the ABI documents as
    // supported and answered with its empty value.
    unsafe {
        assert_eq!(emf_document_kind(std::ptr::null()), EMF_KIND_INVALID);
        assert_eq!(last_error(), "emf_document_kind: document is null");
        assert_eq!(emf_record_count(std::ptr::null()), 0);
        assert_eq!(last_error(), "emf_record_count: document is null");
        assert_eq!(emf_record_type(std::ptr::null(), 0), 0);
        assert_eq!(last_error(), "emf_record_type: document is null");
        assert_eq!(emf_record_size(std::ptr::null(), 0), 0);
        assert_eq!(last_error(), "emf_record_size: document is null");
        assert_eq!(
            emf_record_payload(std::ptr::null(), 0, std::ptr::null_mut(), 0),
            0
        );
        assert_eq!(last_error(), "emf_record_payload: document is null");
        assert_eq!(emf_serialize(std::ptr::null(), std::ptr::null_mut(), 0), 0);
        assert_eq!(last_error(), "emf_serialize: document is null");
        // Freeing a null handle is a no-op.
        emf_document_free(std::ptr::null_mut());
    }
}

#[test]
fn an_out_of_range_index_is_refused() {
    let bytes = read("synth/minimal.emf");
    let doc = parse_ok(&bytes);
    // SAFETY: `doc` is a live handle; it is freed below.
    unsafe {
        assert_eq!(emf_record_count(doc), 9);
        assert_eq!(emf_record_type(doc, 9), 0);
        assert!(
            last_error().contains("out of range"),
            "error message was {:?}",
            last_error()
        );
        assert_eq!(emf_record_size(doc, usize::MAX), 0);
        assert_eq!(emf_record_payload(doc, 9, std::ptr::null_mut(), 0), 0);
    }
    // SAFETY: the handle is released exactly once.
    unsafe { emf_document_free(doc) };
}

#[test]
fn freeing_a_handle_then_using_it_is_not_attempted() {
    // The ABI documents that a freed handle is unusable; this test only checks
    // that freeing a live handle twice is not something the tests do, and that
    // the error message pointer survives being read.
    let bytes = read("synth/minimal.emf");
    let doc = parse_ok(&bytes);
    // SAFETY: `doc` is live, and it is freed exactly once.
    unsafe {
        emf_document_free(doc);
    }
    let message: *const c_char = emf_last_error_message();
    assert!(!message.is_null(), "the error pointer is never null");
}

#[test]
fn the_message_of_a_successful_call_is_an_empty_string_that_stays_valid() {
    let bytes = read("synth/minimal.emf");
    let doc = parse_ok(&bytes);
    // SAFETY: `doc` is a live handle; it is freed below.
    unsafe {
        assert!(emf_record_count(doc) > 0);
        // An allocation of the size a dropped message would leave free takes
        // that block, so a message the library no longer kept would not read
        // back empty.
        let _occupied = CString::new("occupied").unwrap();
        let message = CStr::from_ptr(emf_last_error_message());
        assert!(
            message.is_empty(),
            "no error is pending, but the message read {message:?}"
        );
        emf_document_free(doc);
    }
}

#[test]
fn the_wmf_function_codes_are_reported_as_record_types() {
    let bytes = read("wmf/valid/placeable-line.wmf");
    let doc = parse_ok(&bytes);
    // SAFETY: `doc` is a live handle; it is freed below.
    unsafe {
        assert_eq!(emf_document_kind(doc), EMF_KIND_WMF);
        assert_eq!(emf_record_count(doc), 4);
        assert_eq!(emf_record_type(doc, 0), 0x0214, "META_MOVETO");
        assert_eq!(
            emf_record_type(doc, 1),
            0x7FFE,
            "the undefined function code"
        );
        assert_eq!(emf_record_size(doc, 0), 10, "five words");
        assert_eq!(emf_record_payload(doc, 0, std::ptr::null_mut(), 0), 4);
    }
    assert_eq!(serialize(doc), bytes);
    // SAFETY: the handle is released exactly once.
    unsafe { emf_document_free(doc) };
}
