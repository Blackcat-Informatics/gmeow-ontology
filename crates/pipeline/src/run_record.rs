// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The recorded reads of one pipeline run, published as RDF 1.2.
//!
//! The pipeline records and the gate grades. A run's stage receipts carry what each stage
//! body read of each producer's product ([`crate::cache::ReceiptReads`]); this module
//! projects those receipts into one `gmeow:PipelineRun` with a `gmeow:StageReceipt` per
//! stage, so the `logic:Constraint`s of the pipeline slice grade the run through the native
//! engine against the authored pipeline graph.
//!
//! One receipt names each producer receipt it read through `gmeow:receiptReadsProduct`, and
//! the lanes it read are RDF 1.2 annotations on that triple, spelled with the same
//! `gmeow:flowReads*` predicates the authored edge declares them with.
//!
//! A receipt whose reads were not recorded (a stage served from a cache entry written
//! before reads were recorded, or a receipt made without them) states
//! `gmeow:receiptReadsRecorded false` and nothing else about reads, so it is never taken for
//! a stage that read nothing and no constraint grades it.
//!
//! The run is stamped with its receipt root and combined product digest
//! (`gmeow:runReceiptRoot`, `gmeow:runCombinedDigest`); the run IRI is minted from the root.
//! A reader proves the record current by comparing the root with the synchronization
//! manifest of the same run.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use crate::cache::StageReceipt;
use crate::reads::Read;

/// The IRI base of the pipeline vocabulary.
const GMEOW_PREFIX: &str = "gmeow";

/// The relative path of the run record a run of this output scope writes.
#[must_use]
pub fn run_record_relative_path(scope: crate::run::RunOutputScope) -> String {
    let scope = match scope {
        crate::run::RunOutputScope::All => "all",
        crate::run::RunOutputScope::Committed => "committed",
    };
    format!(".cache/gmeow-sync/pipeline-run-record-{scope}-v1.ttl")
}

fn invalid(message: impl Into<String>) -> gmeow_errors::Diag {
    gmeow_errors::Diag::of_kind(crate::error::InvalidDeclaration {
        message: message.into(),
    })
}

/// Whether `text` is a hexadecimal digest of 64 digits.
#[must_use]
pub fn is_hex_digest(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The prefixed name of the run minted from its receipt root.
fn run_name(receipt_root: &str) -> String {
    format!("{GMEOW_PREFIX}:pipeline-run-{receipt_root}")
}

/// The prefixed name of the receipt of `stage` in the run named `run`.
fn receipt_name(run: &str, stage: &str) -> String {
    format!("{run}-{stage}")
}

/// A stage identifier usable inside a prefixed name.
fn check_stage_id(stage: &str) -> Result<(), gmeow_errors::Diag> {
    if !stage.is_empty()
        && stage
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Ok(());
    }
    Err(invalid(format!(
        "stage identifier {stage:?} cannot name a receipt in the run record"
    )))
}

/// The Turtle of one run's record.
///
/// `receipts` are the run's receipts in topological commit order, `receipt_root` and
/// `combined_digest` the identity of the run.
///
/// # Errors
/// A malformed root or digest, a stage identifier that cannot be named, two receipts of one
/// stage, a read of a producer that has no receipt in the run, or a stored lane that is not
/// a lane spelling.
pub fn run_record_turtle(
    receipts: &[StageReceipt],
    receipt_root: &str,
    combined_digest: &str,
) -> Result<String, gmeow_errors::Diag> {
    if !is_hex_digest(receipt_root) || !is_hex_digest(combined_digest) {
        return Err(invalid(
            "the run record is stamped with a receipt root and a combined digest of 64 hexadecimal digits",
        ));
    }
    let run = run_name(receipt_root);
    let mut by_stage: BTreeMap<&str, &StageReceipt> = BTreeMap::new();
    for receipt in receipts {
        let stage = receipt.context.stage_id.as_str();
        check_stage_id(stage)?;
        if by_stage.insert(stage, receipt).is_some() {
            return Err(invalid(format!(
                "the run has two receipts of {stage}; a run record holds one per stage"
            )));
        }
    }

    let mut out = String::new();
    out.push_str(
        "# The recorded reads of one pipeline run; graded by the pipeline slice's constraints.\n\
         @prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .\n\n",
    );
    let _ = write!(out, "{run}\n    a gmeow:PipelineRun ;\n");
    let _ = writeln!(out, "    gmeow:runReceiptRoot {receipt_root:?} ;");
    let _ = write!(out, "    gmeow:runCombinedDigest {combined_digest:?}");
    for stage in by_stage.keys() {
        let _ = write!(
            out,
            " ;\n    gmeow:hasStageReceipt {}",
            receipt_name(&run, stage)
        );
    }
    out.push_str(" .\n\n");

    for (stage, receipt) in &by_stage {
        let name = receipt_name(&run, stage);
        let _ = write!(
            out,
            "{name}\n    a gmeow:StageReceipt ;\n    gmeow:receiptOfStage gmeow:{stage} ;\n    gmeow:receiptDigest {:?}",
            receipt.digest()
        );
        match &receipt.reads {
            None => out.push_str(" ;\n    gmeow:receiptReadsRecorded false"),
            Some(reads) => {
                out.push_str(" ;\n    gmeow:receiptReadsRecorded true");
                let _ = write!(out, " ;\n    gmeow:receiptHoldsExit {}", reads.holds_exit);
                for edge in &reads.edges {
                    if !by_stage.contains_key(edge.producer.as_str()) {
                        return Err(invalid(format!(
                            "{stage} records a read of {}, which has no receipt in the run",
                            edge.producer
                        )));
                    }
                    let mut lanes = Vec::with_capacity(edge.lanes.len());
                    for lane in &edge.lanes {
                        lanes.push(
                            Read::from_record(lane)
                                .ok_or_else(|| {
                                    invalid(format!(
                                        "{stage} records the unknown read lane {lane:?} of {}",
                                        edge.producer
                                    ))
                                })?
                                .turtle(),
                        );
                    }
                    let _ = write!(
                        out,
                        " ;\n    gmeow:receiptReadsProduct {} {{| {} |}}",
                        receipt_name(&run, &edge.producer),
                        lanes.join(" ; ")
                    );
                }
            }
        }
        out.push_str(" .\n\n");
    }
    Ok(out)
}

/// Write the run record at `path` below `root`, replacing any earlier record.
///
/// # Errors
/// A record that cannot be built, or a file that cannot be written.
pub fn write_run_record(
    root: &Path,
    scope: crate::run::RunOutputScope,
    receipts: &[StageReceipt],
    receipt_root: &str,
    combined_digest: &str,
) -> Result<(), gmeow_errors::Diag> {
    let turtle = run_record_turtle(receipts, receipt_root, combined_digest)?;
    let path = root.join(run_record_relative_path(scope));
    let parent = path
        .parent()
        .ok_or_else(|| invalid("the run record path has no parent directory"))?;
    std::fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    std::io::Write::write_all(&mut temporary, turtle.as_bytes())?;
    temporary
        .persist(&path)
        .map_err(|error| gmeow_errors::Diag::from(error.error))?;
    Ok(())
}

/// The identity a run record is stamped with, and the stages it holds a receipt of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordIdentity {
    /// The root over the run's stage receipts in topological order.
    pub receipt_root: String,
    /// The order-independent digest folding every stage product of the run.
    pub combined_digest: String,
    /// The ids of the stages the record holds a receipt of.
    pub stages: std::collections::BTreeSet<String>,
}

const IDENTITY_QUERY: &str = "
PREFIX gmeow: <https://blackcatinformatics.ca/gmeow/>
SELECT DISTINCT ?root ?combined ?stage WHERE {
  ?run a gmeow:PipelineRun ;
       gmeow:runReceiptRoot ?root ;
       gmeow:runCombinedDigest ?combined ;
       gmeow:hasStageReceipt ?receipt .
  ?receipt gmeow:receiptOfStage ?stage .
}";

/// Read the stamp and the stage census of a run record.
///
/// # Errors
/// A record that does not parse, that does not hold exactly one run, a run that lacks a
/// stamp of 64 hexadecimal digits, or a run with no receipt. A record that cannot prove
/// what it is the record of is refused, never read as empty.
pub fn record_identity(record: &str) -> Result<RecordIdentity, gmeow_errors::Diag> {
    use gmeow_select_rows::{SelectFoldError, fold_select_rows};
    use purrdf::TermValue;

    let dataset = purrdf::parse_dataset(record.as_bytes(), "text/turtle", None)
        .map_err(|error| invalid(format!("the run record does not parse: {error}")))?;
    let engine = purrdf::sparql::NativeSparqlEngine::new();
    let prepared = engine
        .prepare_query(IDENTITY_QUERY, None)
        .map_err(|error| invalid(format!("the run record query does not prepare: {error}")))?;
    let text = |cell: &Option<TermValue>, what: &str| -> Result<String, gmeow_errors::Diag> {
        match cell {
            Some(TermValue::Literal { lexical_form, .. }) => Ok(lexical_form.clone()),
            other => Err(invalid(format!("the run record has no {what}: {other:?}"))),
        }
    };
    let (stamps, stages) = fold_select_rows(
        &engine,
        &dataset,
        &prepared,
        &[],
        &["root", "combined", "stage"],
        (BTreeSet::new(), BTreeSet::new()),
        |(stamps, stages), columns, cells| -> Result<(), gmeow_errors::Diag> {
            let &[root, combined, stage] = columns.required() else {
                return Err(invalid("the run record query lost a required column"));
            };
            let Some(TermValue::Iri(stage)) = &cells[stage] else {
                return Err(invalid(
                    "the run record names a receipt stage that is not an IRI",
                ));
            };
            let id = stage
                .strip_prefix(crate::node::GMEOW)
                .filter(|id| !id.is_empty())
                .ok_or_else(|| {
                    invalid(format!(
                        "the run record names stage {stage} outside the build namespace"
                    ))
                })?;
            stages.insert(id.to_owned());
            stamps.insert((
                text(&cells[root], "receipt root")?,
                text(&cells[combined], "combined digest")?,
            ));
            Ok(())
        },
    )
    .map_err(|error| match error {
        SelectFoldError::Step(diag) => diag,
        other => invalid(format!("the run record query failed: {other}")),
    })?;
    let mut stamps = stamps.into_iter();
    let (Some((receipt_root, combined_digest)), None) = (stamps.next(), stamps.next()) else {
        return Err(invalid(
            "the run record holds no run with receipts, or more than one run stamp",
        ));
    };
    if !is_hex_digest(&receipt_root) || !is_hex_digest(&combined_digest) {
        return Err(invalid(
            "the run record is stamped with a receipt root and a combined digest that are not 64 hexadecimal digits",
        ));
    }
    Ok(RecordIdentity {
        receipt_root,
        combined_digest,
        stages,
    })
}

/// The `logic:Constraint`s of the pipeline slice that grade a recorded run.
pub const RUN_CONSTRAINTS: [&str; 2] = [
    "https://blackcatinformatics.ca/gmeow/UnreadDataflowEdgeConstraint",
    "https://blackcatinformatics.ca/gmeow/DeadStageProductConstraint",
];

/// One finding of [`grade`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RecordFinding {
    /// The IRI of the condemned record: an edge of the pipeline graph, or a stage receipt.
    pub focus: String,
    /// The IRI of the constraint that condemned it.
    pub constraint: String,
    /// The authored failure class of that constraint.
    pub failure_class: String,
    /// The authored message of that constraint.
    pub message: String,
}

/// Grade a run record against the authored pipeline description through the native engine.
///
/// `description` is the Turtle of the pipeline slice and `record` the Turtle of
/// [`run_record_turtle`]; they are read as one graph. The constraints in
/// [`RUN_CONSTRAINTS`] are extracted from the description and lowered; each must be present
/// and each must lower.
///
/// # Errors
/// Turtle that does not parse, a constraint of [`RUN_CONSTRAINTS`] that the description does
/// not carry or that does not lower, or an engine failure.
pub fn grade(description: &str, record: &str) -> Result<Vec<RecordFinding>, gmeow_errors::Diag> {
    let text = format!("{description}\n{record}");
    let dataset = purrdf::parse_dataset(text.as_bytes(), "text/turtle", None).map_err(|error| {
        invalid(format!(
            "the run record or description does not parse: {error}"
        ))
    })?;
    let (all, diagnostics) = gmeow_logic_compile::frontend::extract_all_constraints(&dataset)?;
    let selected: Vec<_> = all
        .into_iter()
        .filter(|constraint| RUN_CONSTRAINTS.contains(&constraint.iri.as_str()))
        .collect();
    for iri in RUN_CONSTRAINTS {
        if !selected.iter().any(|constraint| constraint.iri == iri) {
            return Err(invalid(format!(
                "the pipeline description carries no admissible constraint <{iri}>; extraction reported {} diagnostic(s)",
                diagnostics.len()
            )));
        }
    }
    let messages: BTreeMap<String, String> = selected
        .iter()
        .map(|constraint| {
            (
                constraint.iri.clone(),
                constraint
                    .messages
                    .first()
                    .map(|message| message.lexical_form.clone())
                    .unwrap_or_default(),
            )
        })
        .collect();
    Ok(gmeow_logic::reason::grade_constraints(selected, &dataset)?
        .into_iter()
        .map(|finding| RecordFinding {
            message: messages
                .get(&finding.constraint)
                .cloned()
                .unwrap_or_default(),
            focus: finding.focus,
            constraint: finding.constraint,
            failure_class: finding.failure_class,
        })
        .collect())
}

#[cfg(test)]
#[path = "run_record.tests.rs"]
mod tests;
