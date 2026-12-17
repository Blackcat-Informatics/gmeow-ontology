// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The one construction of the print documentation's Typst source.
//!
//! `gmeow-dev sync` writes `gmeow.typ` and `docs-measure` checks the compiled PDF
//! against it. Both render through [`render_print_source`], so the two sources are
//! byte-identical by construction. They differ only in where the schema digest comes
//! from: `gmeow-dev sync` reads the committed schema files ([`source_docs_model`]), and
//! the measurement takes this run's products. The shipped print source carries no reasoning verdict:
//! its consistency row reads "not evaluated", because the model is discovered from
//! the repository and only the committed schema fragments are attached.

use std::path::Path;

use gmeow_docs::DocsModel;
use gmeow_errors::Diag;

use crate::error::StageFailed;
use crate::stages::compile_logic::{CANONICAL_RDF12_PATH, DATALOG_PATH, OWL_DL_PATH, OWL_EL_PATH};
use crate::stages::references::BIB_PATH;

/// The compiled logic/DL projections the print source lists, as repository-relative
/// paths under the generated tree.
pub const AXIOM_FILES: [&str; 4] = [OWL_DL_PATH, OWL_EL_PATH, CANONICAL_RDF12_PATH, DATALOG_PATH];

/// A rendered print source and the bibliography it cites.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintSource {
    /// The Typst source, as written to `gmeow.typ`.
    pub typ: String,
    /// The `references.bib` bytes the source cites.
    pub bib: Vec<u8>,
}

/// Discover the documentation model of the repository at `root` and attach the
/// per-term JSON-Schema fragment digest read from the committed `generated/schemas`.
///
/// # Errors
///
/// Returns a diagnostic when the model cannot be discovered or the schema source is
/// missing or malformed.
pub fn source_docs_model(root: &Path) -> Result<DocsModel, Diag> {
    let mut model = DocsModel::discover(root)?;
    let digest = crate::stages::docs_render::schema_fragments_from_generated(root, &model.terms)?;
    model.attach_schema_fragments(digest);
    Ok(model)
}

/// Render the Typst source for `model` from the generated tree under `root`: the
/// compiled axiom listings and `references.bib`, with a loss appendix over every
/// documentation format.
///
/// # Errors
///
/// Returns a diagnostic when an axiom listing or the bibliography cannot be read.
pub fn render_print_source(root: &Path, model: &DocsModel) -> Result<PrintSource, Diag> {
    let mut axioms = std::collections::BTreeMap::new();
    for rel in AXIOM_FILES {
        axioms.insert(rel.to_string(), read_generated(root, rel)?);
    }
    let bib = read_generated(root, BIB_PATH)?;
    // `DocFormat::ALL`, never a re-typed variant list: the loss appendix must cover
    // every rendered format.
    let losses = gmeow_docs::formats::DocFormat::ALL
        .into_iter()
        .map(gmeow_docs::formats::format_capabilities)
        .collect::<Vec<_>>();
    let typ = docs_print_source::render_typ(model, &axioms, &bib, &losses);
    Ok(PrintSource { typ, bib })
}

fn read_generated(root: &Path, rel: &str) -> Result<Vec<u8>, Diag> {
    let path = root.join(rel);
    std::fs::read(&path).map_err(|e| {
        Diag::of_kind(StageFailed::caused_by(
            "print-source".to_string(),
            format!(
                "cannot read {}; materialize it with `make check-sync SYNC_MODE=update`",
                path.display()
            ),
            e,
        ))
    })
}

#[cfg(test)]
mod tests;
