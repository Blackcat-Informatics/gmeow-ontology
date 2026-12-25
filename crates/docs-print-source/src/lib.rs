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

/// Where the PDF compiler records what its `gmeow.pdf` was compiled from, relative to
/// the project root. The record sits outside the `pdf` distribution tree so the
/// content-addressed distribution holds only the source and the PDF.
pub const PDF_COMPILE_RECORD_REL: &str = "dist/gmeow-docs.print-compile.blake3";

/// The digest of the font set embedded in the PDF compiler (`docs_print::
/// embedded_font_digest`). The `docs-print` tests assert it equals the computed value.
pub const EMBEDDED_FONT_DIGEST: &str =
    "d3a5dca598dc43a03b81913cfe790d7efe69fc9883a40c4941d65c008d343e0e";

/// The `blake3:<hex>` key over the input files a compile reads: the Typst source, the
/// bibliography database and the embedded font set. The compiler's world serves
/// nothing else (any other path is a compile error). The key does not name the
/// compiler itself: `docs-print-pdf` records the digest of its own executable beside
/// it (see [`render_record`]), and only the compiler can verify that half.
#[must_use]
pub fn input_key(typ: &[u8], bib: &[u8]) -> String {
    let mut hasher = purrdf_hash::blake3::Hasher::new();
    for field in [typ, bib, EMBEDDED_FONT_DIGEST.as_bytes()] {
        purrdf_hash::frame::frame_le_into(&mut hasher, field);
    }
    format!(
        "blake3:{}",
        purrdf_hash::hex::encode(hasher.finalize().as_bytes())
    )
}

/// The `blake3:<hex>` digest of the bytes of a compiled `gmeow.pdf`. The compile record
/// names it, so a consumer detects a PDF that was truncated or replaced after compilation.
#[must_use]
pub fn pdf_digest(pdf: &[u8]) -> String {
    let mut hasher = purrdf_hash::blake3::Hasher::new();
    hasher.update(pdf);
    format!(
        "blake3:{}",
        purrdf_hash::hex::encode(hasher.finalize().as_bytes())
    )
}

/// The text of the compile record: the [`input_key`], the digest of the compiler
/// executable that produced the PDF and the [`pdf_digest`] of the PDF, one `name=value`
/// line each.
#[must_use]
pub fn render_record(input_key: &str, compiler_digest: &str, pdf_digest: &str) -> String {
    format!("inputs={input_key}\ncompiler={compiler_digest}\npdf={pdf_digest}\n")
}

/// The value recorded under `name` in a record written by [`render_record`].
#[must_use]
pub fn record_field<'a>(record: &'a str, name: &str) -> Option<&'a str> {
    record
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
        .map(str::trim)
}
