// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `gmeow-dev pipeline-run-grade`: the gate that grades the recorded reads of the last run.
//!
//! The pipeline records and the gate grades. A synchronization run publishes the reads each
//! stage made as RDF ([`gmeow_pipeline::run_record`]); this command reads that record beside
//! the authored pipeline description and runs the pipeline slice's recorded-read
//! `logic:Constraint`s over both through the native engine. It reads files and never runs
//! the pipeline.
//!
//! A record is graded only when it is proven current and complete. The record is stamped
//! with its receipt root, which must equal the root recorded by the synchronization manifest
//! of the selected output and profile, and that manifest must be current for the authored
//! inputs on disk. The record must hold a receipt of exactly the stages the run executed.
//! An absent, unstamped, stale or incomplete record is a failure, never a skip.

use std::collections::BTreeSet;
use std::path::Path;

use crate::{SyncOutput, SyncProfile};
use gmeow_errors::{Diag, Result};
use gmeow_pipeline::run::{RunOutputScope, spec_for_scope};
use gmeow_pipeline::run_record::{grade, record_identity, run_record_relative_path};
use gmeow_pipeline::{default_registry, full_spec};

/// The emitting tool name.
const TOOL: &str = "pipeline-run-grade";

/// The authored pipeline description the run was made from.
const DESCRIPTION: &str = "slices/core/pipeline/module.ttl";

fn refusal(message: impl Into<String>) -> Diag {
    gmeow_dev_support::error::sync(message.into())
}

fn read_text(root: &Path, relative: &str, hint: &str) -> Result<String> {
    std::fs::read_to_string(root.join(relative))
        .map_err(|error| refusal(format!("cannot read {relative} ({error}); {hint}")))
}

/// The stages the run of `scope` executes, by id.
fn executed_stages(scope: RunOutputScope) -> Result<BTreeSet<String>> {
    let spec = spec_for_scope(full_spec(), scope, &default_registry())?;
    Ok(spec.stages.iter().map(|stage| stage.id.clone()).collect())
}

/// Grade the record of the selected synchronization; the findings, one per condemned record.
fn grade_record(
    root: &Path,
    output: SyncOutput,
    profile: SyncProfile,
) -> Result<Vec<gmeow_pipeline::run_record::RecordFinding>> {
    let scope = match output {
        SyncOutput::All => RunOutputScope::All,
        SyncOutput::Generated | SyncOutput::Docs => RunOutputScope::Committed,
    };
    let record_path = run_record_relative_path(scope);
    let record = read_text(
        root,
        &record_path,
        "the pipeline run that publishes it has not completed cleanly; run `make check-sync SYNC_MODE=update`",
    )?;
    let identity = record_identity(&record)?;
    let language = std::env::var("GMEOW_LANG").unwrap_or_else(|_| "default".to_owned());
    let witnessed = crate::dev_sync::witnessed_receipt_root(root, output, profile, &language)?;
    if identity.receipt_root != witnessed {
        return Err(refusal(format!(
            "{record_path} is stale: it records receipt root {}, but the current synchronization \
             manifest witnesses {witnessed}; run `make check-sync SYNC_MODE=update`",
            identity.receipt_root
        )));
    }
    let executed = executed_stages(scope)?;
    if identity.stages != executed {
        let missing: Vec<_> = executed.difference(&identity.stages).cloned().collect();
        let unexpected: Vec<_> = identity.stages.difference(&executed).cloned().collect();
        return Err(refusal(format!(
            "{record_path} is incomplete: it lacks receipts of {missing:?} and holds receipts of \
             stages the run does not execute {unexpected:?}"
        )));
    }
    let description = read_text(
        root,
        DESCRIPTION,
        "the authored pipeline description is required",
    )?;
    grade(&description, &record)
}

/// Grade the last run's recorded reads. Returns 0 when no record is condemned, 1 otherwise.
pub(crate) fn run(output: SyncOutput, profile: SyncProfile) -> i32 {
    let root = gmeow_dev_support::dev_common::project_root();
    let findings = match grade_record(root.as_path(), output, profile) {
        Ok(findings) => findings,
        Err(error) => {
            eprintln!("{TOOL}: {error:#}");
            return 1;
        }
    };
    if findings.is_empty() {
        println!("{TOOL}: the recorded run satisfies every recorded-read constraint");
        return 0;
    }
    for finding in &findings {
        let class = finding
            .failure_class
            .rsplit('/')
            .next()
            .unwrap_or(&finding.failure_class);
        eprintln!(
            "{TOOL}: {class}: <{}>\n    {}",
            finding.focus, finding.message
        );
    }
    eprintln!("{TOOL}: {} recorded-read finding(s)", findings.len());
    1
}
