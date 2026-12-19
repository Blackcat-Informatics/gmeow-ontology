// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use crate::code::register_code;
use static_assertions::assert_not_impl_all;
use std::io;

// The two structural invariants that keep the blanket-From coherent and the
// serialization boundary single. macro_rules-based, no brittle stderr.
assert_not_impl_all!(Diag: std::error::Error);
assert_not_impl_all!(Diag: serde::Serialize);

/// A deliberately non-cloneable cause exercises the existing-payload macro path.
#[derive(Debug)]
struct EvidenceFailure {
    source: io::Error,
}

impl fmt::Display for EvidenceFailure {
    /// Show the payload message without consuming its non-cloneable IO cause.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "evidence unavailable: {}", self.source)
    }
}

impl StdError for EvidenceFailure {
    /// Expose the original typed IO error through the standard source chain.
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.source)
    }
}

crate::impl_diag_kind! {
    EvidenceFailure;
    code = "test.diagkind.evidence-failure";
    grade = Grade::new(Severity::Error, FindingCategory::IncompleteCheck, Standpoint::Binding);
    failure_class = "urn:test:evidence-failure";
}

/// Shared registration preserves code, grade, downcasting and the original IO cause.
#[test]
fn existing_payload_registration_preserves_noncloneable_evidence() {
    let diag = Diag::of_kind(EvidenceFailure {
        source: io::Error::new(io::ErrorKind::NotFound, "receipt missing"),
    });
    assert_eq!(diag.code(), EvidenceFailure::register());
    assert_eq!(diag.code(), register_code(EvidenceFailure::CODE));
    assert_eq!(diag.grade().category, FindingCategory::IncompleteCheck);
    let payload = diag
        .downcast_ref::<EvidenceFailure>()
        .expect("original payload");
    let source = payload
        .source()
        .expect("original cause")
        .downcast_ref::<io::Error>()
        .expect("typed IO cause");
    assert_eq!(source.kind(), io::ErrorKind::NotFound);
    assert_eq!(payload.failure_class(), Some("urn:test:evidence-failure"));
    assert_eq!(payload.to_string(), "evidence unavailable: receipt missing");
}

#[test]
fn diag_ref_index_roundtrips() {
    for i in [0usize, 1, 7, 4096, u32::MAX as usize - 1] {
        assert_eq!(DiagRef::from_index(i).index(), i);
    }
}

#[test]
fn diag_is_one_word() {
    assert_eq!(std::mem::size_of::<Diag>(), std::mem::size_of::<usize>());
}

#[test]
fn result_of_diag_is_pointer_sized() {
    assert_eq!(
        std::mem::size_of::<Result<(), Diag>>(),
        std::mem::size_of::<*const ()>()
    );
}

#[derive(Debug)]
struct MyKind;
impl fmt::Display for MyKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("my kind failed")
    }
}
impl StdError for MyKind {}
impl DiagKind for MyKind {
    fn code(&self) -> Code {
        register_code("test.diagkind.my-kind")
    }
    fn grade(&self) -> Grade {
        Grade::new(
            Severity::Warning,
            FindingCategory::PolicyWarning,
            Standpoint::Advisory,
        )
    }
}

// Compiling this function proves BOTH From paths coexist — the reflexive
// `From<Diag> for Diag` (for the `Diag` `?`) and the blanket `From<E: Error>`
// (for the `io::Error` `?`). They can only coexist if `Diag: !Error`.
fn thread_both(fail_diag: bool) -> Result<(), Diag> {
    fn make_io() -> Result<(), io::Error> {
        Err(io::Error::other("io boom"))
    }
    fn make_diag() -> Result<(), Diag> {
        Err(Diag::new(
            code::foreign_code(),
            Grade::new(
                Severity::Error,
                FindingCategory::ContradictionWitness,
                Standpoint::Binding,
            ),
            "diag boom",
        ))
    }
    if fail_diag {
        make_diag()?; // reflexive From<Diag> for Diag
    } else {
        make_io()?; // blanket From<io::Error> for Diag
    }
    Ok(())
}

#[test]
fn both_from_paths_compose_through_question_mark() {
    assert!(thread_both(false).is_err());
    assert!(thread_both(true).is_err());
}

#[test]
fn blanket_from_preserves_downcast() {
    let diag: Diag = io::Error::new(io::ErrorKind::NotFound, "missing").into();
    let recovered = diag.downcast_ref::<io::Error>().expect("downcast");
    assert_eq!(recovered.kind(), io::ErrorKind::NotFound);
    assert!(diag.is::<io::Error>());
    // A foreign error takes the reserved code but stays a real gate-able error.
    assert_eq!(diag.code(), code::foreign_code());
    assert_eq!(diag.gate(), GateVerdict::Fatal);
}

#[test]
fn domain_diagnostic_preserves_the_original_cause_until_lowering() {
    let code = register_code("test.domain-cause");
    let grade = Grade::new(
        Severity::Error,
        FindingCategory::ModelingDisciplineViolation,
        Standpoint::Binding,
    );
    let diag = Diag::new(code, grade, "manifest could not be read").with_source(EvidenceFailure {
        source: io::Error::new(io::ErrorKind::NotFound, "original missing source"),
    });
    assert_eq!(diag.code(), code);
    assert_eq!(diag.grade(), grade);
    let cause = diag.downcast_ref::<EvidenceFailure>().unwrap();
    assert_eq!(cause.source.kind(), io::ErrorKind::NotFound);
    let mut ledger = crate::DiagLedger::new();
    ledger.attach(&diag, StageId::new("test.domain-cause"));
    let nodes = ledger.emit_sorted();
    assert_eq!(nodes[0].code, "test.domain-cause");
    assert!(
        nodes[0]
            .frames
            .iter()
            .any(|frame| frame.message == "original missing source")
    );
}

#[test]
#[should_panic(expected = "diagnostic source must not replace an existing causal chain")]
fn attaching_a_source_cannot_discard_an_existing_causal_chain() {
    let _ = Diag::from(io::Error::new(io::ErrorKind::NotFound, "original cause"))
        .with_source(io::Error::other("replacement"));
}

#[test]
fn of_kind_preserves_code_grade_and_downcast() {
    let diag = Diag::of_kind(MyKind);
    assert_eq!(diag.code(), register_code("test.diagkind.my-kind"));
    assert_eq!(diag.grade().severity, Severity::Warning);
    // An advisory PolicyWarning never gates.
    assert_eq!(diag.gate(), GateVerdict::Collected);
    assert!(diag.downcast_ref::<MyKind>().is_some());
}

#[test]
fn track_caller_captures_the_question_mark_site_not_crate_internals() {
    // The blanket From must capture the question-mark site in this test file,
    // not its own implementation in diag.rs.
    fn boom(expected_line: &mut u32) -> Result<(), Diag> {
        *expected_line = line!() + 1;
        Err(io::Error::other("x"))?;
        Ok(())
    }
    let mut expected_line = 0;
    let diag = boom(&mut expected_line).unwrap_err();
    assert_eq!(diag.emitted_at().file(), file!());
    assert_eq!(diag.emitted_at().line(), expected_line);
}

#[test]
fn result_ext_adds_context_and_display_walks_it() {
    let r: Result<(), io::Error> = Err(io::Error::other("root cause"));
    let diag = r.ctx("while loading the bundle").unwrap_err();
    let rendered = format!("{diag:#}");
    assert!(rendered.contains("while loading the bundle"));
    assert!(rendered.contains("root cause"));
}

#[test]
fn or_collect_pushes_and_continues() {
    let mut sink: Vec<Diag> = Vec::new();
    let ok: Result<u8, io::Error> = Ok(7);
    let err: Result<u8, io::Error> = Err(io::Error::other("nope"));
    assert_eq!(ok.or_collect(&mut sink), Some(7));
    assert_eq!(err.or_collect(&mut sink), None);
    assert_eq!(sink.len(), 1);
}

#[test]
fn collect_all_gathers_ok_and_sinks_err() {
    let mut sink: Vec<Diag> = Vec::new();
    let items: Vec<Result<u8, io::Error>> = vec![Ok(1), Err(io::Error::other("bad")), Ok(3)];
    let got = items.collect_all(&mut sink);
    assert_eq!(got, vec![1, 3]);
    assert_eq!(sink.len(), 1);
}

#[test]
fn declared_failure_class_survives_the_recorded_diagnostic_and_finding() {
    let diagnostic = Diag::of_kind(EvidenceFailure {
        source: io::Error::new(io::ErrorKind::NotFound, "receipt missing"),
    });
    assert!(diagnostic.downcast_ref::<EvidenceFailure>().is_some());
    let recorded = crate::DiagLedger::new().record(&diagnostic, StageId::new("test-admission"));
    let bytes = serde_json::to_vec(&recorded).expect("record diagnostic");
    let restored: crate::RecordedDiag = serde_json::from_slice(&bytes).expect("restore diagnostic");
    assert_eq!(
        restored.root.failure_class.as_deref(),
        Some("urn:test:evidence-failure")
    );
    let finding = restored.root.to_finding("test-admission");
    assert_eq!(
        finding.failure_class.as_deref(),
        Some("urn:test:evidence-failure")
    );
}

#[test]
fn macros_build_and_bail() {
    let code = register_code("test.macro.code");
    fn use_ensure(code: Code, n: i32) -> Result<(), Diag> {
        ensure!(n > 0, code, "n must be positive, got {n}");
        Ok(())
    }
    assert!(use_ensure(code, 1).is_ok());
    let err = use_ensure(code, -1).unwrap_err();
    assert!(err.message().contains("n must be positive"));
    assert_eq!(err.code(), code);
}
