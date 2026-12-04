// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use std::path::PathBuf;

use super::*;

const M: &str = "https://blackcatinformatics.ca/logic/Event";
const N: &str = "https://blackcatinformatics.ca/logic/Agent";
const LOZE: &str = "https://loze-ontology.org/Eventuality";
const BFO: &str = "http://purl.obolibrary.org/obo/BFO_0000003";
const DUL: &str = "http://www.ontologydesignpatterns.org/ont/dul/DUL.owl#Event";
const SUMO: &str = "http://www.ontologyportal.org/SUMO.owl#Process";

fn leg(source: &str, relation: &str, target: &str, preservation: &str) -> Leg {
    Leg {
        source: source.to_owned(),
        relation: relation.to_owned(),
        target: target.to_owned(),
        preservation: preservation.to_owned(),
        morphism_kind: "CommitmentShiftingBridge".to_owned(),
        loss: Some("commitments are not emitted".to_owned()),
    }
}

fn family_of(target: &str) -> Option<String> {
    match target {
        BFO => Some("BFO".to_owned()),
        DUL => Some("DUL".to_owned()),
        SUMO => Some("SUMO".to_owned()),
        _ => None,
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// An external target bridged from a different GMEOW identity than the LOZE leg's shares no
/// intermediate with it, so it yields no composed row and never an exact equivalence.
#[test]
fn a_shared_external_target_without_a_shared_source_composes_nothing() {
    let legs = [
        leg(M, "broadMatch", LOZE, "ValidationOnly"),
        leg(N, "closeMatch", BFO, "ValidationOnly"),
        leg(M, "closeMatch", DUL, "ValidationOnly"),
    ];
    let trace = trace(&legs, family_of);
    assert!(trace.composed.iter().all(|row| row.external_target != BFO));
    assert!(trace.composed.iter().all(|row| !row.exact));
}

/// A composition is exact only when both legs are exactMatch rows with ExactPreservation; a
/// commitment-shifting LOZE leg yields a subsumption or relatedMatch with the guard and loss.
#[test]
fn only_two_exact_legs_compose_to_an_exact_row() {
    let weak = trace(
        &[
            leg(M, "exactMatch", LOZE, "ValidationOnly"),
            leg(M, "exactMatch", BFO, "ExactPreservation"),
        ],
        family_of,
    );
    assert_eq!(weak.composed.len(), 1);
    assert!(!weak.composed[0].exact);

    let both = trace(
        &[
            leg(M, "exactMatch", LOZE, "ExactPreservation"),
            leg(M, "exactMatch", BFO, "ExactPreservation"),
        ],
        family_of,
    );
    assert_eq!(both.composed[0].relation, Relation::ExactMatch);

    let above = trace(
        &[
            leg(M, "broadMatch", LOZE, "ValidationOnly"),
            leg(M, "broadMatch", BFO, "ValidationOnly"),
        ],
        family_of,
    );
    let row = &above.composed[0];
    assert_eq!(row.relation, Relation::RelatedMatch);
    assert!(row.guard.contains(M) && !row.loss.is_empty());
}

/// A sibling whose family is not traced, or whose judgment is Unsupported, is listed with its
/// reason rather than silently dropped or composed.
#[test]
fn untraced_and_unsupported_siblings_are_excluded_with_a_reason() {
    let legs = [
        leg(M, "broadMatch", LOZE, "ValidationOnly"),
        leg(M, "closeMatch", SUMO, "ValidationOnly"),
        leg(M, "closeMatch", DUL, "Unsupported"),
        leg(
            M,
            "closeMatch",
            "https://example.org/unregistered",
            "ValidationOnly",
        ),
    ];
    let trace = trace(&legs, family_of);
    assert!(trace.composed.is_empty());
    assert_eq!(trace.excluded.len(), 3);
    assert!(trace.excluded.iter().all(|e| !e.reason.is_empty()));
}

/// The check rejects an exact row that lacks two exact legs and a sibling that is unaccounted.
#[test]
fn the_check_rejects_unwarranted_exactness_and_unaccounted_siblings() {
    let legs = [
        leg(M, "broadMatch", LOZE, "ValidationOnly"),
        leg(M, "closeMatch", BFO, "ValidationOnly"),
    ];
    let mut traced = trace(&legs, family_of);
    traced.composed[0].exact = true;
    let mut survey = Survey::default();
    survey.declared.insert(M.to_owned(), "slice".to_owned());
    let named = BTreeSet::from([LOZE.to_owned()]);
    let shipped = BTreeSet::new();
    let kinds: BTreeSet<_> = findings(&traced, &legs, &named, &survey, &shipped)
        .into_iter()
        .map(|f| f.kind)
        .collect();
    assert!(kinds.contains(&FindingKind::UnwarrantedExact));
    assert!(
        kinds.contains(&FindingKind::Unshipped),
        "a composed row without an authored composite is not in the graph"
    );

    traced.composed.clear();
    let kinds: BTreeSet<_> = findings(&traced, &legs, &named, &survey, &shipped)
        .into_iter()
        .map(|f| f.kind)
        .collect();
    assert!(kinds.contains(&FindingKind::Unaccounted));
}

/// The committed trace is the derivation of the committed bridge catalogs, passes every check,
/// and contains no exact row.
#[test]
fn committed_trace_is_the_derivation_of_the_bridge_catalogs() {
    let summary = execute(&repo_root(), Mode::Check).expect("trace derives and matches");
    assert!(summary.contains("composed"), "{summary}");
    let committed = std::fs::read_to_string(repo_root().join(TRACE_PATH)).expect("present");
    assert!(!committed.contains("\"exact\": true"));
}
