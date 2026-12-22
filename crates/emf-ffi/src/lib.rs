//! C ABI over the `eikogram-emf-core` metafile parser, for the emf gem's native binding.
//!
//! The surface follows the opaque-handle-plus-buffer-protocol shape: a caller
//! parses bytes into a [`Document`] handle, questions it by index, and releases
//! it. Every entry point catches panics, so no unwinding reaches C, and every
//! failure is reported through [`emf_last_error_message`].
//!
//! ## Symbols
//!
//! | Symbol | Purpose |
//! | --- | --- |
//! | [`emf_parse`] | Parse bytes into a document handle. |
//! | [`emf_rs_version`] | Library version, as a static string. |
//! | [`emf_document_kind`] | Which format the document was parsed as. |
//! | [`emf_record_count`] | Number of records after the header. |
//! | [`emf_record_type`] | Record type, or WMF function code, of one record. |
//! | [`emf_record_size`] | Total size in bytes of one record. |
//! | [`emf_record_payload`] | Parameter bytes of one record, into a caller buffer. |
//! | [`emf_serialize`] | The whole metafile, into a caller buffer. |
//! | [`emf_document_free`] | Release a document handle. |
//! | [`emf_last_error_message`] | Why the last call on this thread failed. |
//!
//! ## Declaration a C caller can copy
//!
//! ```c
//! typedef struct EmfDocument EmfDocument;
//!
//! EmfDocument *emf_parse(const uint8_t *data, size_t len);
//! const char *emf_rs_version(void);
//! uint32_t emf_document_kind(const EmfDocument *doc);
//! size_t emf_record_count(const EmfDocument *doc);
//! uint32_t emf_record_type(const EmfDocument *doc, size_t index);
//! uint32_t emf_record_size(const EmfDocument *doc, size_t index);
//! size_t emf_record_payload(const EmfDocument *doc, size_t index,
//!                           uint8_t *out, size_t capacity);
//! size_t emf_serialize(const EmfDocument *doc, uint8_t *out, size_t capacity);
//! void emf_document_free(EmfDocument *doc);
//! const char *emf_last_error_message(void);
//! ```
//!
//! ## Testing
//!
//! The integration tests call these `extern "C"` functions directly from Rust.
//! They exercise the same code a C caller reaches — the crate is also built as
//! a `cdylib` and a `staticlib` — without a C toolchain in the test path.

#![forbid(unsafe_op_in_unsafe_fn)]

mod document;
mod error;
pub mod ffi;

pub use document::{Document, DocumentKind};
pub use ffi::{
    emf_document_free, emf_document_kind, emf_last_error_message, emf_parse, emf_record_count,
    emf_record_payload, emf_record_size, emf_record_type, emf_rs_version, emf_serialize,
    EMF_KIND_EMF, EMF_KIND_EMF_PLUS, EMF_KIND_INVALID, EMF_KIND_WMF,
};
