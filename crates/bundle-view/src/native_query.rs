// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The oxigraph-free native SPARQL substrate for the introspection export leaves
//! (`result_shapes`, `result_shape_composition`, `research_objects`).
//!
//! Each of those leaves used to parse Turtle sources into a transient oxigraph
//! `Store` and query it via `SparqlEvaluator`. This module replaces both with the
//! native stack:
//!
//! * the data graph is a frozen [`Arc<RdfDataset>`](RdfDataset), built by parsing
//!   each Turtle source through the canonical native codec (`purrdf::parse_dataset`)
//!   and [`RdfDataset::union`]-ing them into one (blanks standardized apart per
//!   source, the same disjointness `turtle_bytes_into_store_scoped` provided);
//! * SELECT / CONSTRUCT queries run through [`NativeSparqlEngine`] (`purrdf::sparql`),
//!   the single required impl of the `purrdf` `SparqlEngine` seam;
//! * result terms are dataset-independent [`TermValue`]s, projected by column index.

use std::sync::Arc;

use gmeow_errors::DiagKind;
use gmeow_select_rows::{SelectColumns, SelectFoldError, fold_select_rows};
use purrdf::sparql::NativeSparqlEngine;
use purrdf::{RdfDataset, SparqlEngine, SparqlRequest, SparqlResult, TermValue, parse_dataset};

/// Parse one Turtle byte buffer into a frozen dataset (the native codec).
pub fn dataset_from_turtle(
    bytes: &[u8],
    context: &str,
) -> Result<Arc<RdfDataset>, gmeow_errors::Diag> {
    parse_dataset(bytes, "text/turtle", None).map_err(|e| {
        gmeow_errors::Diag::of_kind(crate::error::Parse {
            message: format!("syntax error in {context}: {e}"),
        })
    })
}

/// Read + parse a set of Turtle files and union them into ONE frozen dataset
/// (each source's blanks standardized apart by [`RdfDataset::union`], the
/// IR-native twin of accumulating scope-keyed sources into one store).
pub fn dataset_from_files(
    paths: &[std::path::PathBuf],
) -> Result<Arc<RdfDataset>, gmeow_errors::Diag> {
    let mut parsed: Vec<Arc<RdfDataset>> = Vec::with_capacity(paths.len());
    for path in paths {
        let bytes = std::fs::read(path).map_err(|e| {
            gmeow_errors::Diag::of_kind(crate::error::Io {
                message: e.to_string(),
            })
        })?;
        parsed.push(dataset_from_turtle(&bytes, &path.display().to_string())?);
    }
    let refs: Vec<&RdfDataset> = parsed.iter().map(AsRef::as_ref).collect();
    Ok(Arc::new(RdfDataset::union(&refs)?))
}

/// Run a SPARQL query over `dataset`, returning the native result.
pub fn query(dataset: &Arc<RdfDataset>, sparql: &str) -> Result<SparqlResult, gmeow_errors::Diag> {
    let engine = NativeSparqlEngine::new();
    engine
        .query(
            dataset,
            SparqlRequest {
                query: sparql,
                base_iri: None,
                substitutions: &[],
            },
        )
        .map_err(parse_diag)
}

/// Run a SELECT query and hand each solution row to `each` as the native cursor yields it,
/// hard-failing if the query is not a SELECT or does not project every `required` column. The execution must settle as complete; `each`
/// may already have run for earlier rows when a later row or the settlement fails, so a
/// caller keeps nothing it folded when this returns `Err`.
pub fn select_each(
    dataset: &Arc<RdfDataset>,
    sparql: &str,
    required: &[&str],
    mut each: impl FnMut(&SelectColumns, &[Option<TermValue>]) -> Result<(), gmeow_errors::Diag>,
) -> Result<(), gmeow_errors::Diag> {
    let engine = NativeSparqlEngine::new();
    let prepared = engine.prepare_query(sparql, None).map_err(parse_diag)?;
    fold_select_rows(
        &engine,
        dataset,
        &prepared,
        &[],
        required,
        (),
        |(), columns, cells| each(columns, cells),
    )
    .map_err(|error| match error {
        SelectFoldError::Step(diag) => diag,
        SelectFoldError::Open(diagnostic) => parse_diag(diagnostic),
        SelectFoldError::MissingColumn(name) => gmeow_errors::Diag::of_kind(crate::error::Parse {
            message: format!("query must project ?{name}"),
        }),
        other => gmeow_errors::Diag::of_kind(crate::error::Parse {
            message: format!("introspection query failed: {other}"),
        }),
    })
}

fn parse_diag(error: purrdf::RdfDiagnostic) -> gmeow_errors::Diag {
    let kind = crate::error::Parse {
        message: error.to_string(),
    };
    let mut diag =
        gmeow_errors::Diag::new(kind.code(), kind.grade(), kind.to_string()).with_rdf_source(error);
    if let Some(class) = kind.failure_class() {
        diag = diag.with_failure_class(class);
    }
    diag
}

/// The IRI a binding carries, or `None` if unbound / not an IRI.
pub fn term_iri(term: Option<&TermValue>) -> Option<String> {
    match term {
        Some(TermValue::Iri(iri)) => Some(iri.clone()),
        _ => None,
    }
}

/// The lexical string a binding carries: a literal's lexical form, or an IRI's text
/// (mirrors the prior `lit()` helper which accepted either). `None` if unbound or a
/// blank / quoted triple.
pub fn term_str(term: Option<&TermValue>) -> Option<String> {
    match term {
        Some(TermValue::Literal { lexical_form, .. }) => Some(lexical_form.clone()),
        Some(TermValue::Iri(iri)) => Some(iri.clone()),
        _ => None,
    }
}

#[cfg(test)]
#[path = "native_query.tests.rs"]
mod tests;
