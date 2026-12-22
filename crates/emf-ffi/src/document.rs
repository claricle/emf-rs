use eikogram_emf_core::{EmfRecord, Format, Metafile, ParseError};

/// A parsed metafile behind an opaque handle.
///
/// The handle owns the whole document, so every accessor borrows from it and
/// nothing can dangle: [`crate::emf_document_free`] releases the document and
/// every other entry point refuses a null handle.
pub struct Document {
    metafile: Metafile,
}

/// Format of a parsed document, as the C ABI reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum DocumentKind {
    /// No document: the handle was null or the index out of range.
    Invalid = 0,
    /// A Windows Metafile.
    Wmf = 1,
    /// An Enhanced Metafile.
    Emf = 2,
    /// An Enhanced Metafile that carries EMF+ records.
    EmfPlus = 3,
}

impl From<Format> for DocumentKind {
    fn from(format: Format) -> Self {
        match format {
            Format::Wmf => Self::Wmf,
            Format::Emf => Self::Emf,
            Format::EmfPlus => Self::EmfPlus,
        }
    }
}

impl Document {
    /// Parses a metafile, keeping the error for the caller to report.
    pub(crate) fn parse(data: &[u8]) -> Result<Self, ParseError> {
        Ok(Self {
            metafile: eikogram_emf_core::parse(data)?,
        })
    }

    /// The document's format.
    pub(crate) fn kind(&self) -> DocumentKind {
        DocumentKind::from(self.metafile.format())
    }

    /// Number of records after the header, including the closing EOF record.
    pub(crate) fn record_count(&self) -> usize {
        self.metafile.record_count()
    }

    /// The record type, or WMF function code, of one record.
    pub(crate) fn record_type(&self, index: usize) -> Option<u32> {
        match &self.metafile {
            Metafile::Wmf(document) => document
                .records()
                .get(index)
                .map(|record| u32::from(record.function())),
            Metafile::Emf(document) => document.records().get(index).map(EmfRecord::record_type),
        }
    }

    /// The total record size in bytes, as it is written.
    pub(crate) fn record_size(&self, index: usize) -> Option<u32> {
        match &self.metafile {
            Metafile::Wmf(document) => document
                .records()
                .get(index)
                .map(|record| u32::try_from(record.size_bytes()).unwrap_or(u32::MAX)),
            Metafile::Emf(document) => document.records().get(index).map(EmfRecord::size),
        }
    }

    /// The parameter bytes of one record: everything after the record's framing
    /// fields, re-encoded from the decoded fields.
    pub(crate) fn record_payload(&self, index: usize) -> Option<Vec<u8>> {
        match &self.metafile {
            Metafile::Wmf(document) => document.records().get(index).map(|record| {
                record.to_bytes()[eikogram_emf_core::wmf::RECORD_HEADER_SIZE..].to_vec()
            }),
            Metafile::Emf(document) => document.records().get(index).map(|record| {
                record.to_bytes()[eikogram_emf_core::emf::RECORD_HEADER_SIZE..].to_vec()
            }),
        }
    }

    /// The serialized document, for the buffer protocol.
    pub(crate) fn to_bytes(&self) -> Vec<u8> {
        self.metafile.to_bytes()
    }
}
