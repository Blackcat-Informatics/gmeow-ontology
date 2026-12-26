// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Synthetic native producer verdicts at CLI and feedback publication boundaries.

use super::{collect_feedback, pipeline_feedback, record_gate_verdict};
use gmeow_errors::{
    Diag, DiagLedger, FindingCategory, Grade, Severity, StageId, Standpoint, register_code,
};
use gmeow_pipeline::run::{RunMode, RunReport};

#[derive(Default)]
struct CapturedReports(std::sync::Mutex<Vec<gmeow_errors::Report>>);

impl gmeow_cli_core::Reporter for CapturedReports {
    fn report(&self, report: &gmeow_errors::Report) {
        self.0.lock().unwrap().push(report.clone());
    }

    fn stage_start(&self, _stage: &str) {}
    fn stage_end(&self, _stage: &str, _elapsed: std::time::Duration) {}
    fn summary(&self, _report: &gmeow_errors::Report) {}
}

fn native_report(grade: Grade) -> RunReport {
    let mut ledger = DiagLedger::new();
    ledger.attach(
        &Diag::new(
            register_code("gmeow-dev.sync.drift"),
            grade,
            "synthetic producer finding",
        ),
        StageId::new("stage-pipeline-reconcile"),
    );
    RunReport {
        mode: RunMode::Update,
        produced: 0,
        reproduced: 0,
        written: 0,
        skipped_writes: 0,
        removed: 0,
        ledger,
        drifted: vec![],
        timings: vec![],
        stage_receipt_root: String::new(),
        stage_timings: vec![],
        stage_phase_timings: vec![],
        stage_memory: vec![],
        level_timings: vec![],
        stage_receipts: vec![],
        output_paths: vec![],
        certification:
            gmeow_logic::dag_profile::certify_acyclic(std::iter::empty::<(&str, &str)>())
                .into_reasoning_result("urn:synthetic:build-contract", "urn:synthetic:build-world")
                .expect("empty build graph is acyclic"),
    }
}

#[test]
fn cli_and_feedback_preserve_the_native_verdict_and_every_finding() {
    let reporter = gmeow_dev_support::dev_common::reporter_for(gmeow_cli_core::ConsoleMode::Text);
    for (grade, expected) in [
        (
            Grade::new(
                Severity::Info,
                FindingCategory::Transient,
                Standpoint::Advisory,
            ),
            true,
        ),
        (
            Grade::new(
                Severity::Warning,
                FindingCategory::ModelingDisciplineViolation,
                Standpoint::Binding,
            ),
            true,
        ),
        (
            Grade::new(
                Severity::Error,
                FindingCategory::ModelingDisciplineViolation,
                Standpoint::Advisory,
            ),
            true,
        ),
        (
            Grade::new(
                Severity::Error,
                FindingCategory::PermittedEpistemicConflict,
                Standpoint::Binding,
            ),
            true,
        ),
        (
            Grade::new(
                Severity::Error,
                FindingCategory::ModelingDisciplineViolation,
                Standpoint::Binding,
            ),
            false,
        ),
    ] {
        let run = native_report(grade);
        let original = serde_json::to_vec(&run.findings().collect::<Vec<_>>()).unwrap();
        assert_eq!(
            crate::dev_sync::accept_pipeline_report(reporter.as_ref(), &run, false).is_ok(),
            expected
        );
        let (mut report, accepted) = pipeline_feedback(&run);
        assert_eq!(accepted, expected, "{grade:?}");
        assert_eq!(serde_json::to_vec(&report.findings).unwrap(), original);
        record_gate_verdict(&mut report, "gate_verdict", accepted);
        let restored: gmeow_errors::Report =
            gmeow_errors::Report::from_json_slice(&report.to_json().unwrap().into_bytes()).unwrap();
        let expected_verdict = if expected {
            gmeow_errors::GateVerdict::Collected
        } else {
            gmeow_errors::GateVerdict::Fatal
        };
        for key in ["pipeline_gate_verdict", "gate_verdict"] {
            assert_eq!(
                restored.metadata[key].string().unwrap().as_deref(),
                Some(expected_verdict.as_str())
            );
        }
    }
}

#[test]
fn drift_and_fatal_ledger_cannot_be_hidden_by_the_feedback_projection() {
    let fatal = native_report(Grade::new(
        Severity::Error,
        FindingCategory::ModelingDisciplineViolation,
        Standpoint::Binding,
    ));
    let mut detached: Vec<_> = fatal.findings().collect();
    detached.clear();
    assert_eq!(fatal.findings().count(), 1);
    assert!(!pipeline_feedback(&fatal).1);
    let mut drift = native_report(Grade::new(
        Severity::Info,
        FindingCategory::Transient,
        Standpoint::Advisory,
    ));
    drift.drifted.push("generated/synthetic.ttl".into());
    let (report, accepted) = pipeline_feedback(&drift);
    assert!(!accepted);
    assert_eq!(report.findings.len(), 2);
    assert_eq!(report.findings[0].code, "generator.drift");
    assert_eq!(report.findings[0].standpoint, Some(Standpoint::Binding));
    assert_eq!(report.findings[1].severity, Severity::Info);
}

/// A deferred verdict reports materialization and nothing more: a refusing ledger is
/// never acceptance, and drift is refused whichever verdict is selected.
#[test]
fn a_deferred_verdict_never_accepts_a_refused_run_and_never_excuses_drift() {
    use crate::SyncVerdict;
    use crate::dev_sync::{RunStanding, grade_pipeline_report};
    let reporter = CapturedReports::default();
    let fatal = native_report(Grade::new(
        Severity::Error,
        FindingCategory::ModelingDisciplineViolation,
        Standpoint::Binding,
    ));
    assert_eq!(
        grade_pipeline_report(&reporter, &fatal, false, SyncVerdict::Defer),
        Ok(RunStanding::Materialized)
    );
    assert!(grade_pipeline_report(&reporter, &fatal, false, SyncVerdict::Enforce).is_err());
    let mut drift = native_report(Grade::new(
        Severity::Info,
        FindingCategory::Transient,
        Standpoint::Advisory,
    ));
    assert_eq!(
        grade_pipeline_report(&reporter, &drift, false, SyncVerdict::Defer),
        Ok(RunStanding::Accepted)
    );
    drift.drifted.push("generated/synthetic.ttl".into());
    assert!(grade_pipeline_report(&reporter, &drift, false, SyncVerdict::Defer).is_err());
}

#[test]
fn late_ledger_findings_reach_both_cli_and_feedback_with_the_native_verdict() {
    let mut run = native_report(Grade::new(
        Severity::Info,
        FindingCategory::Transient,
        Standpoint::Advisory,
    ));
    let earlier: Vec<_> = run.findings().collect();
    assert_eq!(earlier.len(), 1);
    assert!(run.is_clean());
    run.ledger.attach(
        &Diag::new(
            register_code("pipeline.drift"),
            Grade::new(
                Severity::Error,
                FindingCategory::ModelingDisciplineViolation,
                Standpoint::Binding,
            ),
            "late reconciliation failure",
        )
        .with_focus("generated/late.ttl"),
        StageId::new("stage-pipeline-reconcile"),
    );
    let reporter = CapturedReports::default();
    assert!(crate::dev_sync::accept_pipeline_report(&reporter, &run, false).is_err());
    let emitted = reporter.0.lock().unwrap();
    assert!(
        emitted
            .iter()
            .flat_map(|report| &report.findings)
            .any(|finding| {
                finding.code == "pipeline.drift" && finding.message == "late reconciliation failure"
            })
    );
    assert!(
        emitted
            .iter()
            .flat_map(|report| &report.findings)
            .any(|finding| {
                finding.message == "synthetic producer finding"
                    && finding.severity == Severity::Info
            })
    );
    let (report, accepted) = pipeline_feedback(&run);
    assert!(!accepted);
    assert_eq!(report.findings.len(), 2);
    assert!(report.findings.iter().any(|finding| {
        finding.code == "pipeline.drift"
            && finding.message == "late reconciliation failure"
            && finding.severity == Severity::Error
            && finding.standpoint == Some(Standpoint::Binding)
    }));
    assert!(report.findings.iter().any(|finding| {
        finding.message == "synthetic producer finding" && finding.severity == Severity::Info
    }));
}

#[test]
fn failed_selected_surface_retains_the_successful_pipeline_verdict() {
    let run = native_report(Grade::new(
        Severity::Info,
        FindingCategory::Transient,
        Standpoint::Advisory,
    ));
    let (report, accepted) = collect_feedback(
        Ok(pipeline_feedback(&run)),
        [(
            "selected",
            Err(gmeow_dev_support::error::feedback(
                "synthetic selected surface failure",
            )),
        )],
    );
    assert!(!accepted);
    let restored: gmeow_errors::Report =
        gmeow_errors::Report::from_json_slice(&report.to_json().unwrap().into_bytes()).unwrap();
    assert_eq!(
        restored.metadata["pipeline_gate_verdict"],
        gmeow_errors::JsonEvidence::from("collected")
    );
    assert_eq!(
        restored.metadata["gate_verdict"],
        gmeow_errors::JsonEvidence::from("fatal")
    );
    assert_eq!(restored.findings.len(), 2);
    assert_eq!(restored.findings[0].message, "synthetic producer finding");
    assert!(
        restored
            .to_json()
            .unwrap()
            .contains("synthetic selected surface failure")
    );
}

#[test]
fn hard_producer_failure_retains_diagnostics_and_publishes_the_feedback_record() {
    let error = Diag::new(
        register_code("gmeow-dev.sync.drift"),
        Grade::new(
            Severity::Error,
            FindingCategory::ModelingDisciplineViolation,
            Standpoint::Binding,
        ),
        "synthetic unreadable producer source",
    );
    let mut later = gmeow_errors::Report::new("later-surface");
    later.add_finding(gmeow_errors::Finding::new(
        Severity::Info,
        "synthetic.later",
        "later surface retained",
    ));
    let visited = std::cell::Cell::new(0);
    let (report, accepted) = collect_feedback(
        Err(error),
        [("later-surface", Ok(later))].into_iter().inspect(|_| {
            visited.set(visited.get() + 1);
        }),
    );
    assert!(!accepted);
    assert_eq!(visited.get(), 1);
    assert_eq!(report.findings.len(), 2);
    assert_eq!(report.findings[0].code, "gmeow-dev.sync.drift");
    let encoded = report.to_json().unwrap();
    assert!(encoded.contains("synthetic unreadable producer source"));
    assert!(encoded.contains("feedback surface generated failed"));
    for key in ["pipeline_gate_verdict", "gate_verdict"] {
        assert_eq!(
            report.metadata[key],
            gmeow_errors::JsonEvidence::from("fatal")
        );
    }

    let directory = tempfile::tempdir().unwrap();
    let config = gmeow_cli_core::DiagnosticsConfig::resolve(
        Some("text"),
        Some("json,sarif"),
        Some(directory.path()),
        Some("producer-failure"),
        None,
        &std::collections::HashMap::new(),
        false,
        directory.path(),
    )
    .unwrap();
    super::write_artifacts(&report, &config).unwrap();
    super::write_feedback_bundle(&report, &config).unwrap();
    let restored: gmeow_errors::Report = gmeow_errors::Report::from_json_slice(
        &std::fs::read(directory.path().join("producer-failure.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(restored.metadata, report.metadata);
    assert_eq!(restored.findings.len(), report.findings.len());
    let bytes = std::fs::read(directory.path().join("producer-failure.gts")).unwrap();
    let mut graph = purrdf::gts::reader::read(&bytes, true, None);
    let blobs = crate::feedback_bundle::read_report_blobs(&mut graph).unwrap();
    let bundled: gmeow_errors::Report =
        gmeow_errors::Report::from_json_slice(&blobs[crate::feedback_bundle::REP_FINDINGS])
            .unwrap();
    assert_eq!(bundled.findings, restored.findings);
    for key in ["pipeline_gate_verdict", "gate_verdict"] {
        assert_eq!(bundled.metadata[key], restored.metadata[key]);
    }
    assert!(directory.path().join("producer-failure.sarif").is_file());
}
