// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! TQL — the GMEOW Temporal Query Language executor.
//!
//! The Rust port of `gmeow_tools.temporal_query`. TQL is a small *query algebra*
//! over the events model, realized as parameterized SPARQL 1.1 queries
//! (`slices/core/temporal/queries/tql/*.rq`) rather than a bespoke temporal-query
//! engine: the model carries the Allen interval algebra and the four clocks, and
//! standard SPARQL 1.1 property paths compute the transitive temporal closures with
//! no materializing reasoner. This module is their *executor* — it binds query
//! parameters and runs them over an asserted graph through the native
//! [`NativeSparqlEngine`], the same engine the projection drivers use.
//!
//! Parameters are bound as native SPARQL **pre-bindings** (query substitutions),
//! the injection-free replacement for rdflib `initBindings`: a value never touches
//! the query text, so there is no injection surface.

use std::collections::BTreeMap;
use std::path::Path;

use purrdf::TermValue;
use purrdf::sparql::NativeSparqlEngine;

use crate::stages::native_query::dataset_from_turtle;
use gmeow_select_rows::{SelectColumns, SelectFoldError, fold_select_rows};

/// A named TQL query and the parameters it expects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemporalQuery {
    /// The registry key (also the `<name>.rq` stem).
    pub name: &'static str,
    /// The SPARQL variable names this query pre-binds (no leading `?`).
    pub parameters: &'static [&'static str],
    /// A one-line human summary.
    pub summary: &'static str,
}

/// The TQL query registry — name → its parameters + one-line summary. Mirrors the
/// Python `TEMPORAL_QUERIES` dict exactly (same names, same parameters, same order).
pub fn temporal_queries() -> BTreeMap<&'static str, TemporalQuery> {
    const ROWS: &[TemporalQuery] = &[
        TemporalQuery {
            name: "allen-closure",
            parameters: &[],
            summary: "every transitively-ordered (earlier, later) event pair",
        },
        TemporalQuery {
            name: "before-event",
            parameters: &["focus"],
            summary: "qualitative before closure plus zoned default-frame dateTime comparison",
        },
        TemporalQuery {
            name: "during-event",
            parameters: &["focus"],
            summary: "qualitative during closure plus zoned default-frame dateTime containment",
        },
        TemporalQuery {
            name: "timeline",
            parameters: &[],
            summary: "typed event placements grouped by frame/datatype/lexical form; not cross-precision chronology",
        },
        TemporalQuery {
            name: "overlapping-window",
            parameters: &["windowStart", "windowEnd"],
            summary: "zoned default-frame dateTime overlap; requires zoned dateTime window parameters",
        },
        TemporalQuery {
            name: "bitemporal",
            parameters: &["validAt", "asOf"],
            summary: "claims valid at ?validAt and asserted by ?asOf (four clocks)",
        },
        TemporalQuery {
            name: "interval-allen-closure",
            parameters: &[],
            summary: "transitively-ordered TimeInterval pairs via intervalBefore+",
        },
        TemporalQuery {
            name: "period-containment",
            parameters: &[],
            summary: "named periods and their containing ancestors via periodPartOf+",
        },
        TemporalQuery {
            name: "frame-matching",
            parameters: &["frame"],
            summary: "instants/intervals expressed in a given temporal frame",
        },
    ];
    ROWS.iter().map(|q| (q.name, q.clone())).collect()
}

/// The SPARQL text of a named TQL query, read from `query_dir/<name>.rq`.
///
/// # Errors
///
/// - The name is not a known TQL query (mirrors the Python `KeyError`).
/// - The `<name>.rq` file cannot be read.
fn query_text(query_dir: &Path, name: &str) -> Result<String, gmeow_errors::Diag> {
    let registry = temporal_queries();
    if !registry.contains_key(name) {
        let known: Vec<&str> = registry.keys().copied().collect();
        return Err(gmeow_errors::Diag::of_kind(crate::error::StageFailed {
            cause: None,
            stage: "temporal-query".to_string(),
            message: format!(
                "unknown temporal query {name:?}; known: {}",
                known.join(", ")
            ),
        }));
    }
    let path = query_dir.join(format!("{name}.rq"));
    std::fs::read_to_string(&path).map_err(|e| {
        gmeow_errors::Diag::of_kind(crate::error::StageFailed {
            cause: None,
            stage: "temporal-query".to_string(),
            message: format!("read TQL query {}: {e}", path.display()),
        })
    })
}

/// Run a named TQL query over a Turtle events graph.
///
/// The Rust port of `temporal_query.run_temporal_query`. The query is loaded from
/// `query_dir` (the caller resolves the equivalent of `TEMPORAL_QUERY_DIR`), each
/// declared parameter must appear in `bindings`, and each result row is handed to `each` as
/// the native cursor yields it. The count of rows delivered is returned; `each` may already
/// have run for earlier rows when a later row or the settlement fails.
///
/// * `query_dir` — directory holding the `<name>.rq` TQL sources.
/// * `name` — a key of [`temporal_queries`].
/// * `source_ttl` — the graph to query (ontology + instance data), as Turtle.
/// * `bindings` — values for the query's parameters (e.g. `("focus", TermValue::iri(..))`),
///   pre-bound as query substitutions — never interpolated into the text.
/// * `each` — receives the projected columns and one row of optional terms.
///
/// # Errors
///
/// - `name` is not a known TQL query.
/// - A declared parameter is missing from `bindings` (mirrors the Python `ValueError`).
/// - The events Turtle fails to parse, or the query does not evaluate to a SELECT.
pub fn run_temporal_query(
    query_dir: &Path,
    name: &str,
    source_ttl: &str,
    bindings: &[(String, TermValue)],
    mut each: impl FnMut(&SelectColumns, &[Option<TermValue>]),
) -> Result<usize, gmeow_errors::Diag> {
    let spec = temporal_queries().get(name).cloned().ok_or_else(|| {
        gmeow_errors::Diag::of_kind(crate::error::StageFailed {
            cause: None,
            stage: "temporal-query".to_string(),
            message: format!("unknown temporal query {name:?}"),
        })
    })?;

    // Every declared parameter must be supplied — a missing parameter is a HARD FAIL,
    // never a silently-unbound variable (mirrors the Python `ValueError`).
    let missing: Vec<&str> = spec
        .parameters
        .iter()
        .copied()
        .filter(|p| !bindings.iter().any(|(name, _)| name == p))
        .collect();
    if !missing.is_empty() {
        return Err(gmeow_errors::Diag::of_kind(crate::error::StageFailed {
            cause: None,
            stage: "temporal-query".to_string(),
            message: format!(
                "temporal query {name:?} needs parameter(s) {}",
                missing.join(", ")
            ),
        }));
    }

    if name == "overlapping-window" {
        const DATE_TIME: &str = "http://www.w3.org/2001/XMLSchema#dateTime";
        for parameter in ["windowStart", "windowEnd"] {
            let values: Vec<_> = bindings
                .iter()
                .filter(|(key, _)| key == parameter)
                .map(|(_, value)| value)
                .collect();
            let parameter_error = |detail: String| {
                gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                    cause: None,
                    stage: "temporal-query".to_owned(),
                    message: format!(
                        "{parameter} requires one well-formed zoned xsd:dateTime: {detail}"
                    ),
                })
            };
            if values.len() != 1 {
                return Err(parameter_error(format!(
                    "received {} bindings",
                    values.len()
                )));
            }
            let term = values[0]
                .to_rdf_term()
                .map_err(|error| parameter_error(error.to_string()))?;
            let purrdf::RdfTerm::Literal(value) = term else {
                return Err(parameter_error("received a nonliteral term".to_owned()));
            };
            if value.datatype_iri() != DATE_TIME {
                return Err(parameter_error(format!(
                    "received datatype {}",
                    value.datatype_iri()
                )));
            }
            let parsed = purrdf::xsd::parse_by_iri(&value.lexical_form, DATE_TIME)
                .map_err(|error| parameter_error(error.to_string()))?;
            match parsed {
                Some(purrdf::xsd::XsdValue::DateTime(datetime))
                    if datetime.timezone_minutes().is_some() => {}
                _ => return Err(parameter_error("the timestamp has no timezone".to_owned())),
            }
        }
    }

    let text = query_text(query_dir, name)?;
    let dataset = dataset_from_turtle(source_ttl.as_bytes(), "temporal events graph")?;
    let engine = NativeSparqlEngine::new();
    let failed = |message: String| {
        gmeow_errors::Diag::of_kind(crate::error::StageFailed {
            cause: None,
            stage: "temporal-query".to_string(),
            message,
        })
    };
    let prepared = engine
        .prepare_query(&text, None)
        .map_err(|e| failed(format!("temporal query {name:?} evaluation failed: {e}")))?;
    fold_select_rows(
        &engine,
        &dataset,
        &prepared,
        bindings,
        &[],
        0usize,
        |count, columns, cells| -> Result<(), std::convert::Infallible> {
            each(columns, cells);
            *count += 1;
            Ok(())
        },
    )
    .map_err(|error| match error {
        SelectFoldError::Open(_) => failed(format!("temporal query {name:?} must be a SELECT")),
        SelectFoldError::Step(never) => match never {},
        other => failed(format!(
            "temporal query {name:?} evaluation failed: {other}"
        )),
    })
}

#[path = "temporal.tests.rs"]
#[cfg(test)]
mod tests;
