// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Installed goal proving against the embedded canon.

use std::io::Write as _;

use gmeow_logic::reason::prepared_canon::{
    AuthenticatedPreparedCanon, CanonGoalResult, CanonGoalVerdict, CanonProofRequest,
    PreparedCanonBinding,
};
use serde::Serialize;

use super::super::reasoning_report::ReportDiagnostic;
use super::{
    DecisionClass, FilePlan, InputIdentity, OpenedInput, OutputFormat, ProveReport, ProveRequest,
    Reporter, caused_failure, emit_error, failure, publish_failure, with_inputs, write_evidence,
};

#[derive(Serialize)]
struct Report {
    schema_version: u32,
    bundle_blake3: String,
    prepared_blake3: String,
    prepared_bytes: usize,
    preparation_identity: String,
    binding: PreparedCanonBinding,
    input: InputIdentity,
    #[serde(flatten)]
    result: CanonGoalResult,
}

#[derive(Serialize)]
struct EvidenceFailure<'a> {
    schema_version: u32,
    verdict: &'static str,
    decision: DecisionClass,
    diagnostics: [ReportDiagnostic; 1],
    completed: &'a Report,
}

pub(super) fn prove(
    reporter: &dyn Reporter,
    options: &ProveRequest<'_>,
    files: &FilePlan,
    input: &OpenedInput,
) -> i32 {
    if options.dir.is_some()
        || !options.modules.is_empty()
        || options.step_cap.is_some()
        || options.out.is_some()
        || options.proof_out.is_some()
        || options.check_proof.is_some()
    {
        return publish_failure(
            reporter,
            ProveReport::blank(
                DecisionClass::Malformed,
                &failure(
                    "CANON_PROOF_OPTIONS",
                    "a canon proof request selects the embedded theory and the native goal operation",
                ),
            ),
            options,
            files,
        );
    }
    let result = run(input, options.max_steps);
    let report = match result {
        Ok(report) => report,
        Err(report) => return publish_failure(reporter, *report, options, files),
    };
    let evidence_failure = options.evidence_out.and_then(|path| {
        let error = write_evidence(files, &report).err()?;
        let diagnostic = caused_failure(
            "EVIDENCE_WRITE_FAILED",
            error,
            format!("write evidence report {}", path.display()),
        );
        emit_error(
            reporter,
            "gmeow-cli.prove.evidence-write-failed",
            diagnostic.message().to_owned(),
        );
        let decision = DecisionClass::ExecutionFailure;
        Some(EvidenceFailure {
            schema_version: report.schema_version,
            verdict: decision.as_str(),
            decision,
            diagnostics: [ReportDiagnostic::from_diag(&diagnostic)
                .with_operation_code("EVIDENCE_WRITE_FAILED")],
            completed: &report,
        })
    });
    let verdict = match report.result.verdict {
        CanonGoalVerdict::Proved => "proved",
        CanonGoalVerdict::Inconsistent => "inconsistent",
        CanonGoalVerdict::NotDecided => "not-decided",
    };
    match options.format {
        OutputFormat::Json => {
            let output = (|| {
                let mut stdout = std::io::stdout().lock();
                match &evidence_failure {
                    Some(failure) => serde_json::to_writer_pretty(&mut stdout, failure),
                    None => serde_json::to_writer_pretty(&mut stdout, &report),
                }
                .map_err(std::io::Error::other)?;
                stdout.write_all(b"\n")
            })();
            if let Err(error) = output {
                emit_error(
                    reporter,
                    "gmeow-cli.prove.report-write-failed",
                    error.to_string(),
                );
                return 5;
            }
        }
        OutputFormat::Text => {
            if let Some(failure) = &evidence_failure {
                println!("{}", failure.verdict);
                println!("completed verdict {verdict}");
            } else {
                println!("{verdict}");
            }
            println!("bundle {}", report.bundle_blake3);
            println!("prepared canon {}", report.prepared_blake3);
            if !report.result.drops.is_empty() {
                println!(
                    "{} source or execution boundaries",
                    report.result.drops.len()
                );
            }
        }
    }
    if evidence_failure.is_some() {
        5
    } else if options.gate {
        3
    } else {
        0
    }
}

fn run(input: &OpenedInput, max_steps: Option<u64>) -> Result<Report, Box<ProveReport<'static>>> {
    let bytes = input.read().map_err(|error| {
        Box::new(ProveReport::blank(
            DecisionClass::Malformed,
            &caused_failure(
                "CANON_PROOF_READ_FAILED",
                error,
                format!("read {}", input.path.display()),
            ),
        ))
    })?;
    let identity = InputIdentity::from_bytes(
        &input.path,
        "canon-proof-request",
        "application/json",
        None,
        &bytes,
    );
    let request: CanonProofRequest = serde_json::from_slice(&bytes).map_err(|error| {
        Box::new(ProveReport::blank(DecisionClass::Malformed, &with_inputs(
            caused_failure(
                "CANON_PROOF_REQUEST_INVALID",
                error,
                "supply typed premises and a goal in the canonical logic carrier. Ordinary domain triples require an admitted correspondence",
            ),
            std::slice::from_ref(&identity),
        )))
    })?;
    drop(bytes);
    let execution_failure = |error| {
        Box::new(ProveReport::blank(
            DecisionClass::ExecutionFailure,
            &with_inputs(error, std::slice::from_ref(&identity)),
        ))
    };
    let prepared = AuthenticatedPreparedCanon::open_embedded(crate::shipped_bundle())
        .map_err(execution_failure)?;
    let (bundle_digest, prepared_digest, prepared_bytes) = prepared.identities();
    let preparation_identity = prepared.preparation().preparation_identity().to_hex();
    let binding = prepared.preparation().binding().clone();
    let result = prepared.evaluate(&request, max_steps).map_err(|error| {
        let decision = if error.is::<gmeow_logic::error::CanonProofRequest>() {
            DecisionClass::Malformed
        } else {
            DecisionClass::ExecutionFailure
        };
        Box::new(ProveReport::blank(
            decision,
            &with_inputs(error, std::slice::from_ref(&identity)),
        ))
    })?;
    Ok(Report {
        schema_version: 1,
        bundle_blake3: bundle_digest.to_hex(),
        prepared_blake3: prepared_digest.to_hex(),
        prepared_bytes,
        preparation_identity,
        binding,
        input: identity,
        result,
    })
}
