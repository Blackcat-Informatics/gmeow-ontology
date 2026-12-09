// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Frozen expected answers for the moded-builtin family.
//!
//! A gold case is a JSON record naming a query program, its input facts (transport
//! literals under `facts`, Turtle under `facts_ttl`) and the answer a hand derivation
//! fixed. [`check_case`] compares a case with the outcome of the public procedural
//! dispatch surface ([`crate::observations::numeric_oracle`]) and names every drift.
//! The independent oracle corpus and the slice-owned corpus share this one comparison.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::observations::NumericOutcome;

/// One variable expectation: which goal variable, how its surface is read, and the
/// hand-derived lexical form.
#[derive(Debug, Deserialize)]
struct Check {
    var: String,
    value_kind: String,
    expected: String,
}

/// One frozen case, parsed from its committed JSON.
#[derive(Debug, Deserialize)]
pub struct GoldCase {
    op: String,
    mode: String,
    #[serde(default)]
    checks: Vec<Check>,
    expect_bindings: Option<u64>,
    expected_gap_kind: Option<String>,
}

impl GoldCase {
    /// Parse one case record.
    ///
    /// # Errors
    ///
    /// Returns `Err` when the record is not a well-formed gold case.
    pub fn parse(bytes: &[u8]) -> gmeow_errors::Result<Self> {
        serde_json::from_slice(bytes).map_err(gmeow_errors::Diag::from)
    }
}

/// The exact bound-surface string the evaluator emits for a lexical form of `value_kind`.
fn expected_surface(value_kind: &str, expected: &str) -> Option<String> {
    Some(match value_kind {
        "integer" => format!("\"{expected}\"^^<http://www.w3.org/2001/XMLSchema#integer>"),
        "rational" => format!("\"{expected}\"^^<urn:gmeow:transport:rational>"),
        "dimension" => format!("\"{expected}\"^^<urn:gmeow:transport:dimension>"),
        "quantity" => format!("\"{expected}\"^^<urn:gmeow:transport:quantity>"),
        "const" => expected.to_owned(),
        _ => return None,
    })
}

fn check_bindings(ctx: &str, case: &GoldCase, binding: &BTreeMap<String, String>) -> Vec<String> {
    let mut failures = Vec::new();
    for check in &case.checks {
        match expected_surface(&check.value_kind, &check.expected) {
            None => failures.push(format!(
                "{ctx}: unknown check value_kind {:?}",
                check.value_kind
            )),
            Some(want) => match binding.get(&check.var) {
                Some(got) if *got == want => {}
                Some(got) => failures.push(format!(
                    "{ctx}: var {} = {got:?}, expected {want:?}",
                    check.var
                )),
                None => failures.push(format!(
                    "{ctx}: goal variable {} is not bound in the answer: {binding:?}",
                    check.var
                )),
            },
        }
    }
    failures
}

/// Compare one case with the dispatch outcome and return every drift, empty when the
/// outcome reproduces the gold.
///
/// A `value` case needs exactly one answer binding whose checked variables match; a
/// `compare` case needs exactly `expect_bindings` bindings, the first matching its
/// checks; a `gap` case needs a refusal naming the ledgered `math:` failure class.
#[must_use]
pub fn check_case(file: &str, case: &GoldCase, outcome: &NumericOutcome) -> Vec<String> {
    let ctx = format!("{file} (op={})", case.op);
    match (case.mode.as_str(), outcome) {
        ("gap", outcome) => {
            let Some(kind) = case.expected_gap_kind.as_deref() else {
                return vec![format!("{ctx}: mode=gap requires `expected_gap_kind`")];
            };
            match outcome {
                Ok(answer) => vec![format!(
                    "{ctx}: expected a refusal (derived gap kind {kind}) but the engine \
                     DECIDED an answer: {answer:?}"
                )],
                Err(diag) => {
                    let class = match kind {
                        // BuiltinError::DimensionMismatch anchors the inhomogeneity class.
                        "DimensionMismatch" => "DimensionalInhomogeneity",
                        "MetricForm" => "NonPositiveDefiniteNorm",
                        other => other,
                    };
                    let needle = format!("https://blackcatinformatics.ca/math/{class}");
                    if diag.to_string().contains(&needle) {
                        Vec::new()
                    } else {
                        vec![format!(
                            "{ctx}: expected the refusal to name the ledgered gap class \
                             {needle} (derived kind {kind}), got {:?}",
                            diag.to_string()
                        )]
                    }
                }
            }
        }
        ("value" | "compare", Err(diag)) => {
            vec![format!(
                "{ctx}: expected a decided answer but the engine refused: {diag}"
            )]
        }
        ("value", Ok(answer)) => {
            if answer.bindings.len() != 1 {
                return vec![format!(
                    "{ctx}: expected exactly one answer binding, got {}: {:?}",
                    answer.bindings.len(),
                    answer.bindings
                )];
            }
            check_bindings(&ctx, case, &answer.bindings[0])
        }
        ("compare", Ok(answer)) => {
            let Some(expected) = case.expect_bindings else {
                return vec![format!("{ctx}: mode=compare requires `expect_bindings`")];
            };
            if answer.bindings.len() as u64 != expected {
                return vec![format!(
                    "{ctx}: expected {expected} answer binding(s), got {}: {:?}",
                    answer.bindings.len(),
                    answer.bindings
                )];
            }
            answer
                .bindings
                .first()
                .map_or_else(Vec::new, |binding| check_bindings(&ctx, case, binding))
        }
        (other, _) => vec![format!("{ctx}: unknown mode {other:?}")],
    }
}
