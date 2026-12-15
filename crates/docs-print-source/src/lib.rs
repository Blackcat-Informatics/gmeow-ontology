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

/// Where the PDF compiler records the key of the inputs its `gmeow.pdf` was compiled
/// from, relative to the project root. The record sits outside the `pdf`
/// distribution tree so the content-addressed distribution holds only the source
/// and the PDF.
pub const PDF_COMPILE_RECORD_REL: &str = "dist/gmeow-docs.print-compile.blake3";

/// The version of the Typst engine the PDF compiler pins. The `docs-print` tests
/// assert it equals the exact pin in that crate's manifest.
pub const TYPST_VERSION: &str = "0.13.1";

/// The digest of the font set embedded in the PDF compiler (`docs_print::
/// embedded_font_digest`). The `docs-print` tests assert it equals the computed value.
pub const EMBEDDED_FONT_DIGEST: &str =
    "d3a5dca598dc43a03b81913cfe790d7efe69fc9883a40c4941d65c008d343e0e";

/// The `blake3:<hex>` key over every input a `gmeow.pdf` is compiled from: the Typst
/// source, the bibliography database, the embedded font set and the Typst version.
/// The compiler's world serves nothing else (any other path is a compile error), so
/// two equal keys name byte-identical PDFs. The compiler, the seal, the measurement
/// and check mode all compare this key against the one recorded at
/// [`PDF_COMPILE_RECORD_REL`].
#[must_use]
pub fn compile_key(typ: &[u8], bib: &[u8]) -> String {
    let mut hasher = purrdf_hash::blake3::Hasher::new();
    for field in [
        typ,
        bib,
        EMBEDDED_FONT_DIGEST.as_bytes(),
        TYPST_VERSION.as_bytes(),
    ] {
        purrdf_hash::frame::frame_le_into(&mut hasher, field);
    }
    format!(
        "blake3:{}",
        purrdf_hash::hex::encode(hasher.finalize().as_bytes())
    )
}
