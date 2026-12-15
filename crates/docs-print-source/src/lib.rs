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
