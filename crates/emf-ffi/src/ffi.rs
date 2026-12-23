//! The C ABI surface.
//!
//! Every function is `extern "C"`, catches panics at the boundary so no
//! unwinding reaches C, and reports failures through
//! [`emf_last_error_message`] rather than a Rust value. All raw pointer
//! handling in the crate lives in this module, and every dereference carries a
//! safety comment.
//!
//! # Buffer protocol
//!
//! Two functions hand bytes back to the caller, `emf_record_payload` and
//! `emf_serialize`. Both take a pointer and a capacity, copy at most `capacity`
//! bytes, and return the full length:
//!
//! ```c
//! size_t needed = emf_serialize(doc, NULL, 0);
//! uint8_t *buf = malloc(needed);
//! if (buf && emf_serialize(doc, buf, needed) != needed) { /* handle */ }
//! ```

use std::ffi::c_char;
use std::panic::{self, AssertUnwindSafe};

use crate::document::{Document, DocumentKind};
use crate::error;

/// `EMF_KIND_INVALID`: no document, or an index out of range.
pub const EMF_KIND_INVALID: u32 = DocumentKind::Invalid as u32;
/// `EMF_KIND_WMF`: a Windows Metafile.
pub const EMF_KIND_WMF: u32 = DocumentKind::Wmf as u32;
/// `EMF_KIND_EMF`: an Enhanced Metafile.
pub const EMF_KIND_EMF: u32 = DocumentKind::Emf as u32;
/// `EMF_KIND_EMF_PLUS`: an Enhanced Metafile that carries EMF+ records.
pub const EMF_KIND_EMF_PLUS: u32 = DocumentKind::EmfPlus as u32;

/// Version of the `eikogram-emf-core` crate this library wraps.
static RS_VERSION: &[u8] = concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes();

/// Runs `body`, turning a panic into an error message and a default value.
///
/// No unwind may cross the C boundary: a panic that escaped would abort the
/// host process, so every entry point wraps its work here.
fn guarded<T>(default: T, body: impl FnOnce() -> T) -> T {
    error::clear();
    match panic::catch_unwind(AssertUnwindSafe(body)) {
        Ok(value) => value,
        Err(panic) => {
            let message = panic
                .downcast_ref::<&str>()
                .map(|value| (*value).to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "panic with a non-string payload".to_string());
            error::set(format!("internal error: {message}"));
            default
        }
    }
}

/// Parses a metafile and returns an opaque document handle.
///
/// `data` may be null only when `len` is zero. The returned handle belongs to
/// the caller and must be released with [`emf_document_free`]. Returns null when
/// the input cannot be parsed, with the reason in
/// [`emf_last_error_message`].
///
/// # Safety
///
/// `data` must point to `len` readable bytes, or be null with `len` zero.
#[no_mangle]
pub unsafe extern "C" fn emf_parse(data: *const u8, len: usize) -> *mut Document {
    guarded(std::ptr::null_mut(), || {
        if data.is_null() {
            error::set("emf_parse: data is null");
            return std::ptr::null_mut();
        }
        // SAFETY: the caller guarantees `len` readable bytes at `data`, and a
        // null pointer is rejected above, so the slice stays in bounds for the
        // whole parse.
        let bytes = unsafe { std::slice::from_raw_parts(data, len) };
        match Document::parse(bytes) {
            Ok(document) => Box::into_raw(Box::new(document)),
            Err(parse_error) => {
                error::set_parse_error(&parse_error);
                std::ptr::null_mut()
            }
        }
    })
}

/// The version of this library, as a static NUL-terminated string.
///
/// The pointer is valid for the lifetime of the process.
#[no_mangle]
pub extern "C" fn emf_rs_version() -> *const c_char {
    // `RS_VERSION` is a static, NUL-terminated byte string, so the pointer
    // stays valid and readable for the whole process lifetime.
    RS_VERSION.as_ptr() as *const c_char
}

/// Reports which format the document was parsed as.
///
/// Returns `EMF_KIND_INVALID` for a null handle.
///
/// # Safety
///
/// `doc` must be a handle from [`emf_parse`] that has not been freed.
#[no_mangle]
pub unsafe extern "C" fn emf_document_kind(doc: *const Document) -> u32 {
    guarded(EMF_KIND_INVALID, || {
        if doc.is_null() {
            error::set("emf_document_kind: document is null");
            return EMF_KIND_INVALID;
        }
        // SAFETY: the caller guarantees a live handle from `emf_parse`, and
        // `Document` is only released through `emf_document_free`.
        let document = unsafe { &*doc };
        document.kind() as u32
    })
}

/// Reports the number of records after the header, including the closing EOF
/// record.
///
/// # Safety
///
/// `doc` must be a handle from [`emf_parse`] that has not been freed.
#[no_mangle]
pub unsafe extern "C" fn emf_record_count(doc: *const Document) -> usize {
    guarded(0, || {
        if doc.is_null() {
            error::set("emf_record_count: document is null");
            return 0;
        }
        // SAFETY: the caller guarantees a live handle from `emf_parse`.
        let document = unsafe { &*doc };
        document.record_count()
    })
}

/// Reports the record type of one record, as declared on the wire.
///
/// WMF reports the record's function code. Returns zero for a null handle or an
/// index out of range.
///
/// # Safety
///
/// `doc` must be a handle from [`emf_parse`] that has not been freed.
#[no_mangle]
pub unsafe extern "C" fn emf_record_type(doc: *const Document, index: usize) -> u32 {
    guarded(0, || {
        if doc.is_null() {
            error::set("emf_record_type: document is null");
            return 0;
        }
        // SAFETY: the caller guarantees a live handle from `emf_parse`.
        let document = unsafe { &*doc };
        match document.record_type(index) {
            Some(record_type) => record_type,
            None => {
                error::set(format!(
                    "emf_record_type: index {index} is out of range, the document holds {} records",
                    document.record_count()
                ));
                0
            }
        }
    })
}

/// Reports the total size of one record in bytes, including its framing fields.
///
/// Returns zero for a null handle or an index out of range.
///
/// # Safety
///
/// `doc` must be a handle from [`emf_parse`] that has not been freed.
#[no_mangle]
pub unsafe extern "C" fn emf_record_size(doc: *const Document, index: usize) -> u32 {
    guarded(0, || {
        if doc.is_null() {
            error::set("emf_record_size: document is null");
            return 0;
        }
        // SAFETY: the caller guarantees a live handle from `emf_parse`.
        let document = unsafe { &*doc };
        match document.record_size(index) {
            Some(size) => size,
            None => {
                error::set(format!(
                    "emf_record_size: index {index} is out of range, the document holds {} records",
                    document.record_count()
                ));
                0
            }
        }
    })
}

/// Copies the parameter bytes of one record into `out`.
///
/// The payload is everything after the record's framing fields. At most
/// `capacity` bytes are written; the full length is returned, so a caller can
/// pass `out == NULL` and `capacity == 0` to learn the size first. Returns zero
/// for a null handle or an index out of range.
///
/// # Safety
///
/// `doc` must be a handle from [`emf_parse`] that has not been freed. `out` must
/// point to `capacity` writable bytes, or be null with `capacity` zero.
#[no_mangle]
pub unsafe extern "C" fn emf_record_payload(
    doc: *const Document,
    index: usize,
    out: *mut u8,
    capacity: usize,
) -> usize {
    guarded(0, || {
        if doc.is_null() {
            error::set("emf_record_payload: document is null");
            return 0;
        }
        // SAFETY: the caller guarantees a live handle from `emf_parse`.
        let document = unsafe { &*doc };
        let Some(payload) = document.record_payload(index) else {
            error::set(format!(
                "emf_record_payload: index {index} is out of range, the document holds {} records",
                document.record_count()
            ));
            return 0;
        };
        let copied = payload.len().min(capacity);
        if copied > 0 {
            // SAFETY: `copied` is bounded by `capacity`, which the caller
            // guarantees is writable at `out`, and a zero length never
            // dereferences the pointer.
            unsafe { std::ptr::copy_nonoverlapping(payload.as_ptr(), out, copied) };
        }
        payload.len()
    })
}

/// Serializes the whole metafile into `out`.
///
/// The bytes are identical to the input the document was parsed from. At most
/// `capacity` bytes are written; the full length is returned, so a caller can
/// pass `out == NULL` and `capacity == 0` to learn the size first.
///
/// # Safety
///
/// `doc` must be a handle from [`emf_parse`] that has not been freed. `out` must
/// point to `capacity` writable bytes, or be null with `capacity` zero.
#[no_mangle]
pub unsafe extern "C" fn emf_serialize(
    doc: *const Document,
    out: *mut u8,
    capacity: usize,
) -> usize {
    guarded(0, || {
        if doc.is_null() {
            error::set("emf_serialize: document is null");
            return 0;
        }
        // SAFETY: the caller guarantees a live handle from `emf_parse`.
        let document = unsafe { &*doc };
        let bytes = document.to_bytes();
        let copied = bytes.len().min(capacity);
        if copied > 0 {
            // SAFETY: `copied` is bounded by `capacity`, which the caller
            // guarantees is writable at `out`.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, copied) };
        }
        bytes.len()
    })
}

/// Releases a document handle.
///
/// Passing null is a no-op.
///
/// # Safety
///
/// `doc` must be a handle from [`emf_parse`] that has not been freed yet. Any
/// pointer derived from the handle, including the payload and serialization
/// buffers the caller owns, becomes invalid.
#[no_mangle]
pub unsafe extern "C" fn emf_document_free(doc: *mut Document) {
    if doc.is_null() {
        return;
    }
    // SAFETY: the caller guarantees the handle came from `emf_parse` and is
    // freed exactly once, so taking ownership here cannot double-free.
    unsafe { drop(Box::from_raw(doc)) };
}

/// The error message of the last failed call on this thread.
///
/// The pointer is never null: it points at an empty string when no error is
/// pending, and that string is static. A stored message belongs to this thread
/// until its next call into this library, so copy the bytes if they must
/// outlive that call.
#[no_mangle]
pub extern "C" fn emf_last_error_message() -> *const c_char {
    error::message_ptr()
}
