// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The native reasoning commands: `reason`, `verify`, `reason-verify`, `explain`,
//! and the `certify` static profile check.
//!
//! All read the folded `gmeow.gts` snapshot. The default lane reuses its shipped
//! `graph/reasoning` typed verdict (contract-hash-checked); fresh lanes first project
//! the snapshot back to the exact object-level EDB the pipeline authority used, so
//! shipped mapping/correspondence/report graphs remain meta-level and never enter
//! closure. `certify` statically certifies a `.logic` program against its declared
//! semantic profile.

use std::path::{Path, PathBuf};
use std::time::Instant;

use gmeow_logic::reason::{native_contract_hash, reason_all};
use gmeow_logic::result::ReasoningResult;
use gmeow_logic::verify::{PreparedReasonedGates, PreparedVerification};

use gmeow_dev_support::dev_common::{
    elapsed_ms, emit_report, fail, note, project_root, snapshot_bytes, write_timings_json,
};
use gmeow_dev_support::error;

const TELEMETRY_SCHEMA_VERSION: u32 = 1;

/// Import the committed snapshot through the content-keyed graph-preserving dataset
/// product. The original bytes remain available to the independent frame/profile gates;
/// this boundary only eliminates repeated container decode/freeze/index work.
fn snapshot_import(root: &Path) -> Result<(gmeow_bundle_import::ImportOutcome, Vec<u8>), i32> {
    let bytes = snapshot_bytes(root)?;
    gmeow_bundle_import::import_graph_preserving_cached(
        &root.join(".cache/gmeow-bundle-import"),
        &bytes,
    )
    .map(|imported| (imported, bytes))
    .map_err(|e| fail(format!("cannot read snapshot: {e}")))
}

fn snapshot_dataset(root: &Path) -> Result<std::sync::Arc<purrdf::RdfDataset>, i32> {
    snapshot_import(root).map(|(outcome, _bytes)| outcome.dataset)
}

/// Read the dataset and native law preparation from the same captured bundle bytes.
/// Native laws are producer outputs; verification never recompiles their authored RDF.
fn snapshot_verification_input(
    root: &Path,
) -> Result<
    (
        gmeow_bundle_import::ImportOutcome,
        PreparedReasonedGates,
        Vec<u8>,
    ),
    i32,
> {
    let bytes = snapshot_bytes(root)?;
    let imported = gmeow_bundle_import::import_graph_preserving_cached(
        &root.join(".cache/gmeow-bundle-import"),
        &bytes,
    )
    .map_err(|error| fail(format!("cannot read snapshot: {error}")))?;
    let bundle = gmeow_pipeline::bundle_blobs::Bundle::from_snapshot(&bytes)
        .map_err(|error| fail(format!("cannot read snapshot native laws: {error}")))?;
    let laws = bundle
        .prepared_reasoned_gates()
        .map_err(|error| fail(format!("cannot read snapshot native laws: {error}")))?;
    let gates = PreparedReasonedGates::from_json_bytes(&laws)
        .map_err(|error| fail(format!("cannot decode snapshot native laws: {error}")))?;
    gates
        .validate_source_identity()
        .map_err(|error| fail(format!("cannot admit snapshot native laws: {error}")))?;
    Ok((imported, gates, bytes))
}

/// Recover the exact object-level reasoning EDB from a full shipped snapshot. The
/// shared pipeline projector is the authority for the graph boundary, keeping CLI
/// fresh reasoning byte-for-byte aligned with `stage-reason` rather than reasoning
/// over every ontology-resident meta/report graph.
fn snapshot_reasoning_dataset(
    snapshot: &purrdf::RdfDataset,
) -> Result<std::sync::Arc<purrdf::RdfDataset>, i32> {
    gmeow_pipeline::stages::carrier::snapshot_reasoning_edb(snapshot)
        .map_err(|e| fail(format!("cannot project snapshot reasoning EDB: {e}")))
}

/// Re-derive the SHIPPED typed reasoning result from the snapshot's
/// `graph/reasoning` projection — the SAME reverse parse the pipeline cache uses —
/// and refuse a verdict minted under a different reasoning contract than this
/// binary's engine: a stale bundle must be regenerated (or re-reasoned with
/// `--fresh`), never re-reported as current.
fn shipped_reasoning_result(bytes: &[u8]) -> gmeow_errors::Result<ReasoningResult> {
    let result = gmeow_logic::result_rdf::parse_reasoning_artifact_graph(
        bytes,
        Some(gmeow_logic::result_rdf::GRAPH_REASONING),
    )
    .map_err(error::reasoning)?;
    check_shipped_reasoning_contract(&result)?;
    Ok(result)
}

fn check_shipped_reasoning_contract(result: &ReasoningResult) -> gmeow_errors::Result<()> {
    let current = native_contract_hash();
    if result.provenance.contract_hash != current {
        return Err(error::reasoning(format!(
            "the shipped graph/reasoning verdict was minted under reasoning contract \
             {shipped} but this binary implements {current}; run `make check` to \
             re-mint the bundle (or re-reason with --fresh)",
            shipped = result.provenance.contract_hash,
        )));
    }
    Ok(())
}

/// `gmeow-dev reason [--mode --fresh --merge …]` — native EL/DL reasoning. By
/// default the shipped `graph/reasoning` verdict is reused (contract-hash-checked);
/// `--fresh` recomputes the closure with the native engine.
pub(crate) fn reason(mode: &str, fresh: bool, timings_json: Option<&Path>) -> i32 {
    if mode != "native" {
        return fail(format!(
            "unknown reasoning mode: {mode:?} (only the native Docker-free reasoner exists)"
        ));
    }
    let root = project_root();
    let started = Instant::now();
    let (imported, snapshot_bytes) = match snapshot_import(&root) {
        Ok(imported) => imported,
        Err(code) => return code,
    };
    let import_work = purrdf_lex::json::Value::from(
        purrdf_lex::json::Object::new()
            .with("action_key", imported.receipt.action_key.as_str())
            .with("source_digest", imported.receipt.source_digest.as_str())
            .with("source_bytes", imported.receipt.source_bytes)
            .with("pack_digest", imported.receipt.pack_digest.as_str())
            .with("pack_bytes", imported.receipt.pack_bytes)
            .with("dataset_quads", imported.receipt.dataset_quads)
            .with("named_graphs", imported.receipt.named_graphs),
    );
    let import_built = imported.built;
    let import_transfer_bytes = imported.transferred_bytes;
    let dataset = imported.dataset;
    let (result, phase, edb_quads) = if fresh {
        let edb = match snapshot_reasoning_dataset(dataset.as_ref()) {
            Ok(edb) => edb,
            Err(code) => return code,
        };
        let edb_quads = edb.quad_count();
        match gmeow_logic::reason::prepare_reasoning_input(edb.as_ref()).and_then(|input| {
            reason_all(
                input,
                &gmeow_logic::reasoning_graphs::object_level_domains()?,
            )
        }) {
            Ok(r) => (r, "reason-native", Some(edb_quads)),
            Err(e) => return fail(format!("native reasoning failed: {e}")),
        }
    } else {
        match shipped_reasoning_result(&snapshot_bytes) {
            Ok(r) => (r, "reason-shipped", None),
            Err(e) => return fail(format!("cannot reuse the shipped verdict: {e}")),
        }
    };
    let elapsed = elapsed_ms(started);
    // A positive headline requires a DECIDED consistency proof, not merely the
    // absence of a glut: an out-of-fragment bundle is honestly cannot-decide, and
    // reporting it as "consistent" would silently ignore the undecided axioms.
    let ok = result.is_decided_consistent();
    if let Some(path) = timings_json {
        let payload = purrdf_lex::json::Value::from(
            purrdf_lex::json::Object::new()
                .with("schema_version", TELEMETRY_SCHEMA_VERSION)
                .with("command", "reason")
                .with("mode", "native")
                .with("ok", ok)
                .with(
                    "deterministic_work",
                    purrdf_lex::json::Value::from(
                        purrdf_lex::json::Object::new()
                            .with("gts_imports", 1)
                            .with("gts_import", import_work)
                            .with("closure_constructions", usize::from(fresh))
                            .with("edb_quads", edb_quads)
                            .with("inferred_axioms", result.inferred().len())
                            .with(
                                "budget_consumed",
                                result.provenance.consumed_budget.consumed,
                            )
                            .with(
                                "budget_allowance",
                                result.provenance.consumed_budget.allowance,
                            )
                            .with(
                                "budget_limit",
                                result
                                    .provenance
                                    .consumed_budget
                                    .limit
                                    .map(|limit| limit.wire()),
                            ),
                    ),
                )
                .with(
                    "observations",
                    purrdf_lex::json::Value::from(
                        purrdf_lex::json::Object::new()
                            .with("gts_import_built", import_built)
                            .with("gts_import_transfer_bytes", import_transfer_bytes)
                            .with(
                                "timings",
                                purrdf_lex::json::Value::Array(vec![
                                    purrdf_lex::json::Value::from(
                                        purrdf_lex::json::Object::new()
                                            .with("phase", phase)
                                            .with("elapsed_ms", elapsed)
                                            .with("metadata", purrdf_lex::json::Value::Null),
                                    ),
                                ]),
                            ),
                    ),
                )
                .with(
                    "timings",
                    purrdf_lex::json::Value::Array(vec![purrdf_lex::json::Value::from(
                        purrdf_lex::json::Object::new()
                            .with("phase", phase)
                            .with("elapsed_ms", elapsed)
                            .with("metadata", purrdf_lex::json::Value::Null),
                    )]),
                ),
        );
        let code = write_timings_json(path, &payload);
        if code != 0 {
            return code;
        }
    }
    if ok {
        println!(
            "native EL/DL reasoning (Docker-free, {source}): consistent, {n} inferred axiom(s)",
            source = if fresh {
                "fresh closure"
            } else {
                "shipped verdict"
            },
            n = result.inferred().len()
        );
        0
    } else if result.is_consistent() {
        // Undetermined: no contradiction was derived, but the native path did not
        // decide every construct — an honest cannot-decide, never a wrong
        // "consistent".
        fail(format!(
            "cannot decide consistency: {n} out-of-fragment construct(s) the native \
             path does not decide ({constructs})",
            n = result.preservation.unsupported_constructs.len(),
            constructs = result
                .preservation
                .unsupported_constructs
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
        ))
    } else {
        fail("inconsistent ontology")
    }
}

/// `gmeow-dev verify [--mode --fresh …]` — reasoned-graph negative tests. By
/// default the queries run against the shipped closure + verdict already folded
/// into the snapshot (contract-hash-checked, no second chase); `--fresh`
/// recomputes the closure with the native engine first.
pub(crate) fn verify(mode: &str, fresh: bool, timings_json: Option<&Path>) -> i32 {
    if mode != "native" {
        return fail(format!(
            "unknown verify mode: {mode:?} (only the native Docker-free verifier exists)"
        ));
    }
    let root = project_root();
    let started = Instant::now();
    let (imported, gates, snapshot_bytes) = match snapshot_verification_input(&root) {
        Ok(input) => input,
        Err(code) => return code,
    };
    let dataset = imported.dataset.clone();
    let edb = match snapshot_reasoning_dataset(dataset.as_ref()) {
        Ok(edb) => edb,
        Err(code) => return code,
    };
    let queries = gmeow_logic::verify::embedded_verify_queries();
    let result = if fresh {
        match gmeow_logic::reason::prepare_reasoning_input(edb.as_ref()).and_then(|input| {
            reason_all(
                input,
                &gmeow_logic::reasoning_graphs::object_level_domains()?,
            )
        }) {
            Ok(result) => result,
            Err(e) => return fail(format!("native verify reasoning failed: {e}")),
        }
    } else {
        match shipped_reasoning_result(&snapshot_bytes) {
            Ok(result) => result,
            Err(e) => return fail(format!("cannot reuse the shipped verdict: {e}")),
        }
    };
    let verification = match PreparedVerification::new(&queries, &gates) {
        Ok(verification) => verification,
        Err(error) => return fail(format!("native verify preparation failed: {error}")),
    };
    let report = match verification.verify_with_reasoning_result(edb.as_ref(), &result) {
        Ok(r) => r,
        Err(e) => return fail(format!("native verify failed: {e}")),
    };
    let elapsed = elapsed_ms(started);
    emit_report(&report);
    if let Some(path) = timings_json {
        let payload = purrdf_lex::json::Value::from(
            purrdf_lex::json::Object::new()
                .with("schema_version", TELEMETRY_SCHEMA_VERSION)
                .with("command", "verify")
                .with("mode", "native")
                .with("ok", report.ok())
                .with(
                    "deterministic_work",
                    purrdf_lex::json::Value::from(
                        purrdf_lex::json::Object::new()
                            .with("gts_imports", 1)
                            .with(
                                "gts_import",
                                purrdf_lex::json::Value::from(
                                    purrdf_lex::json::Object::new()
                                        .with("action_key", imported.receipt.action_key.as_str())
                                        .with(
                                            "source_digest",
                                            imported.receipt.source_digest.as_str(),
                                        )
                                        .with("source_bytes", imported.receipt.source_bytes)
                                        .with("pack_digest", imported.receipt.pack_digest.as_str())
                                        .with("pack_bytes", imported.receipt.pack_bytes)
                                        .with("dataset_quads", imported.receipt.dataset_quads)
                                        .with("named_graphs", imported.receipt.named_graphs),
                                ),
                            )
                            .with("closure_constructions", usize::from(fresh))
                            .with("edb_quads", edb.quad_count())
                            .with("verify_queries", queries.len())
                            .with("inferred_axioms", result.inferred().len())
                            .with(
                                "budget_consumed",
                                result.provenance.consumed_budget.consumed,
                            )
                            .with(
                                "budget_allowance",
                                result.provenance.consumed_budget.allowance,
                            )
                            .with(
                                "budget_limit",
                                result
                                    .provenance
                                    .consumed_budget
                                    .limit
                                    .map(|limit| limit.wire()),
                            )
                            .with("verify_errors", report.error_count())
                            .with("verify_warnings", report.warning_count()),
                    ),
                )
                .with(
                    "observations",
                    purrdf_lex::json::Value::from(
                        purrdf_lex::json::Object::new()
                            .with("gts_import_built", imported.built)
                            .with("gts_import_transfer_bytes", imported.transferred_bytes)
                            .with(
                                "timings",
                                purrdf_lex::json::Value::Array(vec![
                                    purrdf_lex::json::Value::from(
                                        purrdf_lex::json::Object::new()
                                            .with("phase", "verify-native")
                                            .with("elapsed_ms", elapsed)
                                            .with("metadata", purrdf_lex::json::Value::Null),
                                    ),
                                ]),
                            ),
                    ),
                )
                .with(
                    "timings",
                    purrdf_lex::json::Value::Array(vec![purrdf_lex::json::Value::from(
                        purrdf_lex::json::Object::new()
                            .with("phase", "verify-native")
                            .with("elapsed_ms", elapsed)
                            .with("metadata", purrdf_lex::json::Value::Null),
                    )]),
                ),
        );
        let code = write_timings_json(path, &payload);
        if code != 0 {
            return code;
        }
    }
    if report.ok() {
        println!("verify: no violations on the reasoned graph (native, Docker-free)");
        0
    } else {
        fail(format!(
            "verify: {} violation(s) on the reasoned graph",
            report.error_count()
        ))
    }
}

struct ReasonVerifyEvaluation {
    result: ReasoningResult,
    report: gmeow_errors::Report,
    result_ms: u128,
    verify_ms: u128,
}

/// Obtain one complete reasoning result and verify that exact value.
///
/// The producer is `FnOnce` deliberately: the type prevents this orchestration
/// seam from invoking a fresh reasoner twice. Both the focused fresh command and
/// the aggregate reason gate use this path.
fn evaluate_reason_verify_once<F>(
    dataset: &purrdf::RdfDataset,
    verification: &PreparedVerification<'_>,
    produce_result: F,
) -> gmeow_errors::Result<ReasonVerifyEvaluation>
where
    F: FnOnce() -> gmeow_errors::Result<ReasoningResult>,
{
    let result_started = Instant::now();
    let result = produce_result()?;
    let result_ms = elapsed_ms(result_started);

    if !result.is_decided_consistent() {
        return if result.is_consistent() {
            // Name them. The sibling refusal in `run_reason` lists the constructs, and a
            // refusal that reports only a COUNT cannot be acted on: it says an axiom took
            // the ontology out of the decided fragment without saying which one, which is
            // the whole content of the diagnosis.
            Err(error::reasoning(format!(
                "cannot decide consistency: {n} out-of-fragment construct(s) the native \
                 path does not decide; refusing to verify ({constructs})",
                n = result.preservation.unsupported_constructs.len(),
                constructs = result
                    .preservation
                    .unsupported_constructs
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "),
            )))
        } else {
            Err(error::reasoning("inconsistent ontology"))
        };
    }

    let verify_started = Instant::now();
    let report = verification
        .verify_with_reasoning_result(dataset, &result)
        .map_err(|e| error::reasoning(format!("native reason+verify failed: {e}")))?;
    let verify_ms = elapsed_ms(verify_started);

    Ok(ReasonVerifyEvaluation {
        result,
        report,
        result_ms,
        verify_ms,
    })
}

/// `gmeow-dev reason-verify [--fresh --merge --timings-json]` — reason + verify in
/// one pass. The shipped path validates the verdict and retains its native
/// receipt in one artifact admission. The fresh path computes one complete
/// native closure and verifies that value.
pub(crate) fn reason_verify(fresh: bool, timings_json: Option<&Path>) -> i32 {
    let root = project_root();
    let started = Instant::now();
    let snapshot_started = Instant::now();
    let (imported, gates, snapshot_bytes) = match snapshot_verification_input(&root) {
        Ok(input) => input,
        Err(code) => return code,
    };
    let dataset = imported.dataset.clone();
    let edb = match snapshot_reasoning_dataset(dataset.as_ref()) {
        Ok(edb) => edb,
        Err(code) => return code,
    };
    let snapshot_ms = elapsed_ms(snapshot_started);
    let queries = gmeow_logic::verify::embedded_verify_queries();
    let verification = match PreparedVerification::new(&queries, &gates) {
        Ok(verification) => verification,
        Err(error) => return fail(format!("native verify preparation failed: {error}")),
    };
    let mut shipped_receipt = None;
    let (evaluation, result_phase) = if fresh {
        (
            evaluate_reason_verify_once(edb.as_ref(), &verification, || {
                gmeow_logic::reason::prepare_reasoning_input(edb.as_ref())
                    .and_then(|input| {
                        reason_all(
                            input,
                            &gmeow_logic::reasoning_graphs::object_level_domains()?,
                        )
                    })
                    .map_err(|e| error::reasoning(format!("native reason+verify failed: {e}")))
            }),
            "reason-native",
        )
    } else {
        (
            evaluate_reason_verify_once(edb.as_ref(), &verification, || {
                let (result, receipt) =
                    gmeow_logic::result_rdf::parse_reasoning_artifact_graph_with_receipt(
                        &snapshot_bytes,
                        Some(gmeow_logic::result_rdf::GRAPH_REASONING),
                    )
                    .map_err(|error| {
                        error::reasoning(format!("cannot reuse the shipped verdict: {error}"))
                    })?;
                check_shipped_reasoning_contract(&result)?;
                shipped_receipt = receipt;
                Ok(result)
            }),
            "reason-result-shipped",
        )
    };
    let evaluation = match evaluation {
        Ok(evaluation) => evaluation,
        Err(message) => return fail(message),
    };
    // Grade the producer's two verify projections independently. The query battery
    // above evaluated the exact EDB/result pair; now re-render its graph and normalized
    // record and require byte/graph identity with what the single producer shipped.
    // This never constructs another closure and prevents a stale positive attestation
    // from passing merely because the typed reasoning result itself is fresh.
    let verify_record_path =
        root.join(gmeow_pipeline::stages::verify_attestation::VERIFY_JSON_PATH);
    let verify_record = match std::fs::read(&verify_record_path) {
        Ok(bytes) => bytes,
        Err(error) => {
            if !evaluation.report.ok() {
                emit_report(&evaluation.report);
            }
            return fail(format!(
                "cannot read shipped verify record {}: {error}",
                verify_record_path.display()
            ));
        }
    };
    let fresh_publication = if fresh {
        match gmeow_logic::result_rdf::ResultProjection::reasoning(&evaluation.result) {
            Ok(publication) => Some(publication),
            Err(error) => {
                return fail(format!(
                    "cannot publish fresh verification receipt: {error}"
                ));
            }
        }
    } else {
        None
    };
    let native_receipt = fresh_publication
        .as_ref()
        .and_then(gmeow_logic::result_rdf::ResultProjection::receipt)
        .or_else(|| {
            shipped_receipt
                .as_ref()
                .map(gmeow_logic::result_rdf::NativeReceipt::as_ref)
        });
    let attestation = match gmeow_pipeline::stages::verify_attestation::grade_shipped_attestation(
        (dataset.as_ref(), &verify_record),
        edb.as_ref(),
        &evaluation.result,
        native_receipt,
        &queries,
        &evaluation.report,
        &gates,
    ) {
        Ok(attestation) => attestation,
        Err(error) => {
            if !evaluation.report.ok() {
                emit_report(&evaluation.report);
            }
            return fail(format!("verify attestation freshness failed: {error}"));
        }
    };
    // The moded-builtin family (exact-rational arithmetic, SI-dimension vectors and
    // `bilinearSqDist`) runs on this gate against the answers the math slice froze.
    match crate::dev_moded_builtins::run(&root) {
        Ok(cases) => note(
            "gmeow-dev.reason-verify.moded-builtins",
            format!("moded-builtin gold: {cases} case(s) reproduced"),
        ),
        Err(drift) => return fail(format!("moded-builtin gold drifted:\n  {drift}")),
    }
    let elapsed = elapsed_ms(started);
    if let Some(path) = timings_json {
        let payload = purrdf_lex::json::Value::from(
            purrdf_lex::json::Object::new()
                .with("schema_version", TELEMETRY_SCHEMA_VERSION)
                .with("command", "reason-verify")
                .with("mode", "native")
                .with("ok", evaluation.report.ok())
                .with(
                    "metrics",
                    purrdf_lex::json::Value::from(
                        purrdf_lex::json::Object::new()
                            .with("inferred_axioms", evaluation.result.inferred().len())
                            .with("verify_errors", evaluation.report.error_count())
                            .with("bundle_import_builds", usize::from(imported.built))
                            .with("bundle_import_bytes", imported.transferred_bytes)
                            .with("bundle_import_quads", imported.receipt.dataset_quads)
                            .with("bundle_import_named_graphs", imported.receipt.named_graphs)
                            .with("closure_constructions", usize::from(fresh))
                            .with(
                                "attestation_closure_constructions",
                                attestation.closure_constructions,
                            )
                            .with("attestation_graph_digest", attestation.graph_digest.clone())
                            .with(
                                "attestation_record_digest",
                                attestation.record_digest.clone(),
                            )
                            .with("verify_queries", queries.len())
                            .with("edb_quads", edb.quad_count())
                            .with(
                                "budget_consumed",
                                evaluation.result.provenance.consumed_budget.consumed,
                            )
                            .with(
                                "budget_allowance",
                                evaluation.result.provenance.consumed_budget.allowance,
                            )
                            .with(
                                "budget_limit",
                                evaluation
                                    .result
                                    .provenance
                                    .consumed_budget
                                    .limit
                                    .map(|limit| limit.wire()),
                            ),
                    ),
                )
                .with(
                    "deterministic_work",
                    purrdf_lex::json::Value::from(
                        purrdf_lex::json::Object::new()
                            .with("bundle_import_actions", 1)
                            .with("verdict_artifact_admissions", usize::from(!fresh))
                            .with(
                                "gts_import",
                                purrdf_lex::json::Value::from(
                                    purrdf_lex::json::Object::new()
                                        .with("action_key", imported.receipt.action_key.as_str())
                                        .with(
                                            "source_digest",
                                            imported.receipt.source_digest.as_str(),
                                        )
                                        .with("source_bytes", imported.receipt.source_bytes)
                                        .with("pack_digest", imported.receipt.pack_digest.as_str())
                                        .with("pack_bytes", imported.receipt.pack_bytes)
                                        .with("dataset_quads", imported.receipt.dataset_quads)
                                        .with("named_graphs", imported.receipt.named_graphs),
                                ),
                            )
                            .with("closure_constructions", usize::from(fresh))
                            .with(
                                "attestation",
                                purrdf_lex::json::Value::from(
                                    purrdf_lex::json::Object::new()
                                        .with(
                                            "closure_constructions",
                                            attestation.closure_constructions,
                                        )
                                        .with("graph_digest", attestation.graph_digest.as_str())
                                        .with("record_digest", attestation.record_digest.as_str())
                                        .with("query_count", attestation.query_count),
                                ),
                            )
                            .with("verify_queries", queries.len())
                            .with("edb_quads", edb.quad_count())
                            .with("inferred_axioms", evaluation.result.inferred().len())
                            .with(
                                "budget_consumed",
                                evaluation.result.provenance.consumed_budget.consumed,
                            )
                            .with(
                                "budget_allowance",
                                evaluation.result.provenance.consumed_budget.allowance,
                            )
                            .with(
                                "budget_limit",
                                evaluation
                                    .result
                                    .provenance
                                    .consumed_budget
                                    .limit
                                    .map(|limit| limit.wire()),
                            )
                            .with("verify_errors", evaluation.report.error_count()),
                    ),
                )
                .with(
                    "observations",
                    purrdf_lex::json::Value::from(
                        purrdf_lex::json::Object::new()
                            .with("gts_import_built", imported.built)
                            .with("gts_import_transfer_bytes", imported.transferred_bytes)
                            .with(
                                "timings",
                                purrdf_lex::json::Value::Array(vec![
                                    purrdf_lex::json::Value::from(
                                        purrdf_lex::json::Object::new()
                                            .with("phase", "snapshot-import")
                                            .with("elapsed_ms", snapshot_ms)
                                            .with("metadata", purrdf_lex::json::Value::Null),
                                    ),
                                    purrdf_lex::json::Value::from(
                                        purrdf_lex::json::Object::new()
                                            .with("phase", result_phase)
                                            .with("elapsed_ms", evaluation.result_ms)
                                            .with("metadata", purrdf_lex::json::Value::Null),
                                    ),
                                    purrdf_lex::json::Value::from(
                                        purrdf_lex::json::Object::new()
                                            .with("phase", "verify-native")
                                            .with("elapsed_ms", evaluation.verify_ms)
                                            .with("metadata", purrdf_lex::json::Value::Null),
                                    ),
                                    purrdf_lex::json::Value::from(
                                        purrdf_lex::json::Object::new()
                                            .with("phase", "reason-verify-total")
                                            .with("elapsed_ms", elapsed)
                                            .with("metadata", purrdf_lex::json::Value::Null),
                                    ),
                                ]),
                            ),
                    ),
                )
                .with(
                    "timings",
                    purrdf_lex::json::Value::Array(vec![
                        purrdf_lex::json::Value::from(
                            purrdf_lex::json::Object::new()
                                .with("phase", "snapshot-import")
                                .with("elapsed_ms", snapshot_ms)
                                .with("metadata", purrdf_lex::json::Value::Null),
                        ),
                        purrdf_lex::json::Value::from(
                            purrdf_lex::json::Object::new()
                                .with("phase", result_phase)
                                .with("elapsed_ms", evaluation.result_ms)
                                .with("metadata", purrdf_lex::json::Value::Null),
                        ),
                        purrdf_lex::json::Value::from(
                            purrdf_lex::json::Object::new()
                                .with("phase", "verify-native")
                                .with("elapsed_ms", evaluation.verify_ms)
                                .with("metadata", purrdf_lex::json::Value::Null),
                        ),
                        purrdf_lex::json::Value::from(
                            purrdf_lex::json::Object::new()
                                .with("phase", "reason-verify-total")
                                .with("elapsed_ms", elapsed)
                                .with("metadata", purrdf_lex::json::Value::Null),
                        ),
                    ]),
                ),
        );
        let code = write_timings_json(path, &payload);
        if code != 0 {
            return code;
        }
    }
    if !evaluation.report.ok() {
        // Emit the findings, exactly as the standalone `verify` command does. A
        // refusal that reports only a COUNT cannot be acted on: it says the reasoned
        // graph carries a violation without saying WHICH, and the whole content of
        // the diagnosis is which obligation, query, or gate produced it.
        emit_report(&evaluation.report);
        return fail(format!(
            "verify: {} violation(s) on the reasoned graph",
            evaluation.report.error_count()
        ));
    }
    println!("native EL/DL reasoning + reasoned-graph verify (Docker-free)");
    0
}

/// `gmeow-dev explain` — explain unsatisfiable classes / inconsistency.
pub(crate) fn explain() -> i32 {
    let root = project_root();
    let dataset = match snapshot_dataset(&root) {
        Ok(d) => d,
        Err(code) => return code,
    };
    let edb = match snapshot_reasoning_dataset(dataset.as_ref()) {
        Ok(edb) => edb,
        Err(code) => return code,
    };
    let result =
        match gmeow_logic::reason::prepare_reasoning_input(edb.as_ref()).and_then(|input| {
            reason_all(
                input,
                &gmeow_logic::reasoning_graphs::object_level_domains()?,
            )
        }) {
            Ok(r) => r,
            Err(e) => return fail(format!("explain failed: {e}")),
        };
    if result.is_consistent() {
        println!("no unsatisfiable classes");
        return 0;
    }
    // The native explanation: enumerate the contradiction witnesses the reasoner
    // recorded for the glut. The native verdict stands here.
    let witnesses = &result.provenance.contradiction_witnesses;
    note(
        "gmeow-dev.explain.inconsistent",
        format!(
            "ontology is inconsistent: {} contradiction witness(es)",
            witnesses.len()
        ),
    );
    for w in witnesses {
        note("gmeow-dev.explain.witness", format!("  {w:?}"));
    }
    fail("inconsistent ontology")
}

/// The six `logic:ReasoningPreset` local names.
const VALID_PROFILES: &[&str] = &[
    "PositiveHornProfile",
    "StratifiedNAFProfile",
    "WellFoundedProfile",
    "StableModelProfile",
    "ProceduralPrologProfile",
    "ProbabilisticProfile",
];

/// `gmeow-dev certify INPUT --profile P` — statically certify a `.logic` program.
pub(crate) fn certify(input_path: &Path, profile: Option<&str>) -> i32 {
    if !input_path.is_file() {
        return fail(format!(
            "certify: input not found: {}",
            input_path.display()
        ));
    }
    let profile_str = match resolve_profile(input_path, profile) {
        Ok(p) => p,
        Err(code) => return code,
    };
    if !VALID_PROFILES.contains(&profile_str.as_str()) {
        return fail(format!(
            "certify: unknown profile {profile_str:?}; must be one of {VALID_PROFILES:?}"
        ));
    }
    let source_ttl = match std::fs::read_to_string(input_path) {
        Ok(s) => s,
        Err(e) => {
            return fail(format!(
                "certify: cannot read {}: {e}",
                input_path.display()
            ));
        }
    };
    let (program, _diag) = match gmeow_logic_compile::frontend::parse_logic_str(&source_ttl, None) {
        Ok(p) => p,
        Err(e) => {
            return fail(format!(
                "certify: cannot compile {}: {e:#}",
                input_path.display()
            ));
        }
    };
    let verdict = match gmeow_logic::certify::certify_program(&program, &profile_str) {
        Ok(v) => v,
        Err(e) => return fail(format!("certify: native certifier failed: {e}")),
    };
    if verdict.violations.is_empty() {
        let name = input_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("input");
        println!("certify: {name} is certified for {profile_str}");
        0
    } else {
        for v in &verdict.violations {
            note("gmeow-dev.certify.violation", format!("  {v}"));
        }
        fail(format!(
            "certify: {} violation(s) for {profile_str}",
            verdict.violations.len()
        ))
    }
}

/// Resolve the declared profile: `--profile` > sibling `profile.json` > default.
fn resolve_profile(input_path: &Path, profile: Option<&str>) -> Result<String, i32> {
    if let Some(p) = profile {
        return Ok(p.to_owned());
    }
    let sibling = input_path
        .parent()
        .map(|p| p.join("profile.json"))
        .unwrap_or_else(|| PathBuf::from("profile.json"));
    if sibling.is_file() {
        let text = std::fs::read_to_string(&sibling)
            .map_err(|e| fail(format!("certify: cannot read {}: {e}", sibling.display())))?;
        let data = purrdf_lex::json::record::read_document(text.as_bytes())
            .map_err(|e| fail(format!("certify: cannot read {}: {e}", sibling.display())))?;
        if let Some(contract) = data.get("reasoning_contract") {
            let preset = contract.get("preset").and_then(|v| v.as_str());
            match preset {
                Some(p) => return Ok(p.to_owned()),
                None => {
                    return Err(fail(format!(
                        "certify: malformed reasoning_contract in {}: expected an object with a string 'preset'",
                        sibling.display()
                    )));
                }
            }
        }
    }
    Ok("PositiveHornProfile".to_owned())
}

#[path = "dev_reason.tests.rs"]
#[cfg(test)]
mod tests;
