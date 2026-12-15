// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `docs-print-source` — the deterministic Typst-source renderer for the GMEOW
//! print documentation projection.
//!
//! [`render_typ`] turns the shared [`DocsModel`](gmeow_docs::model::DocsModel)
//! into a pure, `insta`-goldenable Typst source string. The crate carries no
//! Typst engine: the PDF is compiled from that source by the separate
//! `docs-print` crate, so a consumer that only writes the source links none of
//! the Typst stack.

mod doc_render;
mod render;

pub use render::{FAIR_GATE, escape_typ, render_typ};

/// The virtual path of the bibliography database the rendered source cites; the
/// PDF compiler supplies the bibliography bytes under this exact path.
pub const BIB_PATH: &str = "references.bib";

/// Where the PDF compiler records which Typst source its `gmeow.pdf` was compiled
/// from, relative to the project root. The record sits outside the `pdf`
/// distribution tree so the content-addressed distribution holds only the source
/// and the PDF.
pub const PDF_SOURCE_RECORD_REL: &str = "dist/gmeow-docs.print-source.blake3";

/// The `blake3:<hex>` digest of Typst `source` bytes: the value recorded at
/// [`PDF_SOURCE_RECORD_REL`] and the value a consumer compares against the
/// current `gmeow.typ` to decide whether the PDF is current.
#[must_use]
pub fn source_digest(source: &[u8]) -> String {
    format!(
        "blake3:{}",
        purrdf_hash::hex::encode(purrdf_hash::blake3::hash(source).as_bytes())
    )
}
