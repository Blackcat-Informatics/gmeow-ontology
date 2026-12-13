// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

const SOURCE: &str = r#"
@prefix l: <https://blackcatinformatics.ca/logic/> .
@prefix g: <https://blackcatinformatics.ca/gmeow/> .
@prefix m: <https://blackcatinformatics.ca/math/> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix e: <urn:test:> .
e:source {
 e:request a l:GoalEvaluationRequest ; l:evaluatesGoal e:goal ; l:evaluatedAgainst e:world ;
   l:evaluationEvaluator e:judge ; l:evaluationCriterion e:criterion ; g:accordingTo e:observer ;
   l:evaluationPath e:path ; l:evaluationAnchor e:first ;
   l:feasibilityStatus l:FeasibilityUnknown ; l:lifecycleStatus l:LifecycleActive .
 e:path l:pathMember e:first, e:last ; l:pathFinalized true ; l:evidenceClosed true .
 e:goal l:hasGoalCondition e:root .
}
e:world {
 e:last l:temporallySucceeds e:first .
 e:first l:situationObtains e:unattributed .
 e:yes rdf:reifies <<( e:first l:situationObtains e:target )>> ;
  g:accordingTo e:observer ; g:standpointSupportStatus g:supportSupported .
 e:no rdf:reifies <<( e:last l:situationObtains e:target )>> ;
  g:accordingTo e:observer ; g:standpointSupportStatus g:supportOpposed .
}
"#;

fn dataset(source: &str) -> std::sync::Arc<RdfDataset> {
    purrdf::parse_dataset(source.as_bytes(), "application/trig", None)
        .expect("synthetic attributed goal request")
}

fn expression(kind: &str) -> String {
    format!(
        "{SOURCE}\ne:source {{ e:root l:goalExpressionKind l:{kind}Goal ; l:boundSituationType e:target . }}"
    )
}

fn evaluate(source: &str) -> GoalAssessment {
    let mut results =
        evaluate_goal_requests(&dataset(source), None, None).expect("admitted request");
    assert_eq!(results.len(), 1);
    results.pop().expect("one request")
}

fn scalar(assessment: &GoalAssessment) -> Option<&str> {
    let scalars = assessment
        .statements
        .iter()
        .filter(|statement| statement.predicate == logic(SATISFACTION_STATUS))
        .collect::<Vec<_>>();
    assert!(scalars.len() <= 1);
    scalars.first()?.object.as_iri()
}

/// The explicit query anchor determines the judgment, including the suffix
/// selected for temporal goals. Missing evidence never supplies a negative proof.
#[test]
fn goal_anchor_binds_actual_observation_and_receipt() {
    let source = expression("Atomic");
    let first = evaluate(&source);
    let last = evaluate(&source.replace("evaluationAnchor e:first", "evaluationAnchor e:last"));
    assert_eq!(first.information, Info::Supported);
    assert_eq!(last.information, Info::Opposed);
    assert_ne!(first.identity, last.identity);
    assert_eq!(first.identity, evaluate(&source).identity);
    assert_ne!(
        first.identity,
        evaluate(&source.replace("e:criterion", "e:other")).identity
    );
    assert!(
        first
            .statements
            .iter()
            .any(|row| row.predicate == logic("goalEvidence")
                && row.object.as_iri() == Some("urn:test:yes"))
    );
    assert!(first.evidence[0].result.provenance.proof.is_some());
    let anonymous = evaluate(&source.replace("e:yes rdf:reifies", "_:yes rdf:reifies"));
    let claim = anonymous
        .statements
        .iter()
        .find(|row| row.predicate == logic("goalEvidence"))
        .expect("an anonymous contributing reifier remains addressable");
    assert!(matches!(&claim.object, TermValue::Blank { .. }));
    let premise = crate::modal::occurrence_id(
        "urn:test:world",
        &crate::provenance::term_display(&claim.object),
        &gmeow(ACCORDING_TO),
        "<urn:test:observer>",
    );
    assert!(
        anonymous
            .quads
            .iter()
            .any(|row| row.predicate == logic("goalInformation")
                && row.source_quad_ids.contains(&premise))
    );
    let absent = evaluate(&source.replace(
        "boundSituationType e:target",
        "boundSituationType e:unattributed",
    ));
    assert_eq!(absent.information, Info::Neither);
    assert!(scalar(&absent).is_none());
    let conflict = evaluate(&source.replace("g:supportSupported", "g:supportBoth"));
    assert_eq!(conflict.information, Info::Both);
    assert!(
        conflict.evidence[0]
            .result
            .provenance
            .counterproof
            .is_some()
    );
    assert!(scalar(&conflict).is_none());
    let witness =
        evaluate(&expression("Achievement").replace("pathFinalized true", "pathFinalized false"));
    assert!(witness.pending && witness.conclusive);
    assert_eq!(scalar(&witness), Some(logic("Satisfied").as_str()));
    let maintained =
        evaluate(&expression("Maintenance").replace("supportOpposed", "supportSupported"));
    assert!(!maintained.conclusive && scalar(&maintained).is_none());
    assert_eq!(
        scalar(&evaluate(&expression("Maintenance"))),
        Some(logic("Violated").as_str())
    );
    let avoidance =
        expression("Avoidance").replace("evaluationAnchor e:first", "evaluationAnchor e:last");
    assert_eq!(
        scalar(&evaluate(&avoidance)),
        Some(logic("Satisfied").as_str())
    );
    let no_counterclaim =
        evaluate(&avoidance.replace("boundSituationType e:target", "boundSituationType e:absent"));
    assert!(scalar(&no_counterclaim).is_none());
}

/// Neither a contradictory guard nor an absent guard authorizes projection.
/// Independent operand evidence stays inspectable in all four quadrants.
#[test]
fn conditional_applicability_is_independent_of_the_target() {
    for (status, expected) in [
        ("Supported", Info::Supported),
        ("Opposed", Info::Opposed),
        ("Both", Info::Both),
        ("Neither", Info::Neither),
    ] {
        let source = format!(
            r#"{SOURCE}
        e:source {{ e:root l:goalExpressionKind l:ConditionalGoal ; l:guardSituation e:guard ;
           l:operand [ l:goalExpressionKind l:AtomicGoal ; l:boundSituationType e:target ] . }}
        e:world {{ e:guardClaim rdf:reifies <<( e:first l:situationObtains e:guard )>> ;
            g:accordingTo e:observer ; g:standpointSupportStatus g:support{status} . }}"#
        );
        let result = evaluate(&source);
        assert_eq!(result.applicability, expected);
        assert_eq!(result.information, Info::Supported);
        assert_eq!(scalar(&result).is_some(), expected == Info::Supported);
        let store = WorldStore::from_dataset(&dataset(&source)).expect("named source and evidence");
        let rows = materialize_teleology(&store)
            .expect("project conditional result")
            .0;
        assert_eq!(
            rows.iter().any(|row| row.predicate == gmeow(SATISFIED_BY)),
            expected == Info::Supported
        );
    }
}

/// Repeated operands are evaluated once per DAG, including shared scoped blanks.
#[test]
fn junctions_reuse_a_shared_atomic_operand() {
    let source = format!(
        r#"{SOURCE}
        e:source {{
        e:root l:goalExpressionKind l:ConjunctiveGoal ; l:operand _:a, e:choice .
        e:choice l:goalExpressionKind l:DisjunctiveGoal ; l:operand _:a, _:b .
        _:a l:goalExpressionKind l:AtomicGoal ; l:boundSituationType e:target .
        _:b l:goalExpressionKind l:AtomicGoal ; l:boundSituationType e:absent .
        }}"#
    );
    let result = evaluate(&source);
    assert_eq!(result.evidence.len(), 2);
    assert_eq!(result.information, Info::Supported);
    let unknown = evaluate(&source.replace("l:DisjunctiveGoal", "l:ConjunctiveGoal"));
    assert_eq!(unknown.information, Info::Neither);
    assert!(scalar(&unknown).is_none());
}

/// An explicitly covered interval may end inside an open path. Excluding
/// either endpoint changes the quantified positions, independently of coverage.
#[test]
fn window_selects_covered_instants_only() {
    let source = format!(r#"{SOURCE}
    e:source {{
      e:path g:hasReferenceFrame e:clock ; l:observationThrough "2024-03-01T01:00:00Z"^^xsd:dateTimeStamp .
      e:root l:goalExpressionKind l:DeadlineWindowGoal ; l:deadlineWindow e:window ;
          l:operand [ l:goalExpressionKind l:MaintenanceGoal ; l:boundSituationType e:target ] .
      e:window g:hasReferenceFrame e:clock ; l:startInclusive true ; l:endInclusive false ;
          l:windowStart "2024-03-01T00:00:00Z"^^xsd:dateTimeStamp ;
          l:windowEnd "2024-03-01T02:00:00+01:00"^^xsd:dateTimeStamp .
    }}
    e:world {{
      e:first g:hasReferenceFrame e:clock ; l:stateTime "2024-03-01T00:00:00Z"^^xsd:dateTimeStamp .
      e:last g:hasReferenceFrame e:clock ; l:stateTime "2024-03-01T01:00:00Z"^^xsd:dateTimeStamp .
    }}"#).replace("pathFinalized true","pathFinalized false");
    assert_eq!(
        scalar(&evaluate(&source)),
        Some(logic("Satisfied").as_str())
    );
    let inclusive = evaluate(&source.replace("endInclusive false", "endInclusive true"));
    assert_eq!(scalar(&inclusive), Some(logic("Violated").as_str()));
    let future = evaluate(
        &source
            .replace("02:00:00+01:00", "03:00:00+01:00")
            .replace("supportOpposed", "supportSupported"),
    );
    assert!(future.pending && !future.conclusive);
    let empty = evaluate(
        &source
            .replace("startInclusive true", "startInclusive false")
            .replace("MaintenanceGoal", "AchievementGoal"),
    );
    assert_eq!(empty.information, Info::Opposed);
    let missing = evaluate(&source.replace(
        "boundSituationType e:target",
        "boundSituationType e:missing",
    ));
    assert_eq!(missing.information, Info::Neither);
    assert!(
        evaluate_goal_requests(
            &dataset(&source.replace(
                "e:window g:hasReferenceFrame e:clock",
                "e:window g:hasReferenceFrame e:other"
            )),
            None,
            None
        )
        .is_err()
    );
}

/// A measurement cannot establish a global optimum. A typed, comparable
/// threshold can decide attainment without consuming utility or confidence.
#[test]
fn optimization_requires_a_comparable_threshold_for_boolean_use() {
    let source = format!(
        r#"{SOURCE}
    e:source {{
      e:root l:goalExpressionKind l:OptimizationGoal ; l:objectiveQuantity e:measure ; l:objectiveDirection l:Maximize .
      e:measure a m:Quantity ; m:quantityValue 42.50 ; g:unit e:unit ; m:hasDimension e:length ; g:hasReferenceFrame e:scale .
      e:limit a m:Quantity ; m:quantityValue 42.5 ; g:unit e:unit ; m:hasDimension e:length ; g:hasReferenceFrame e:scale .
    }}"#
    );
    let result = evaluate(&source);
    assert_eq!(result.information, Info::NotEvaluated);
    assert!(scalar(&result).is_none());
    assert!(
        result
            .statements
            .iter()
            .any(|row| row.predicate == logic("objectiveValue"))
    );
    assert!(
        !result
            .statements
            .iter()
            .any(|row| row.predicate == logic("satisfactionDegree"))
    );
    let covered = format!("{source} e:source {{ e:criterion l:attainmentThreshold e:limit . }}");
    for direction in ["Maximize", "Minimize"] {
        assert_eq!(
            evaluate(&covered.replace("Maximize", direction)).information,
            Info::Supported
        );
    }
    for name in ["e:unit", "e:length", "e:scale"] {
        assert_eq!(
            evaluate(&covered.replacen(name, "e:incomparable", 1)).information,
            Info::Undetermined
        );
    }
}

/// Graph isolation, native identity, order and arity are admission obligations.
#[test]
fn ambiguous_missing_foreign_and_cyclic_inputs_refuse_before_execution() {
    let source = expression("Atomic");
    for malformed in [
        source.replace("l:AtomicGoal", "l:UnknownGoal"),
        source.replace("l:AtomicGoal", "l:AtomicGoal, l:AchievementGoal"),
        source.replace("e:source { e:root", "e:foreign { e:root"),
        source
            .replace("l:pathMember e:first, e:last", "l:pathMember e:first")
            .replace("l:evaluatedAgainst e:world", "l:evaluatedAgainst e:absent"),
        source.replace("evaluationAnchor e:first", "evaluationAnchor e:elsewhere"),
        source.replace("l:feasibilityStatus l:FeasibilityUnknown ;", ""),
        source
            .replace(
                "l:pathMember e:first, e:last",
                "l:pathMember e:first, e:last, e:other",
            )
            .replace(
                "e:last l:temporallySucceeds e:first",
                "e:last l:temporallySucceeds e:first . e:other l:temporallySucceeds e:first",
            ),
        source.replace(
            "l:AtomicGoal ; l:boundSituationType e:target",
            "l:ConditionalGoal ; l:operand e:root ; l:guardSituation e:target",
        ),
    ] {
        assert!(
            evaluate_goal_requests(&dataset(&malformed), None, None).is_err(),
            "{malformed}"
        );
    }
}

/// The native producer charges the shared allowance and preserves both the
/// attributed goal receipt and the incomplete result at a zero-step boundary.
#[test]
fn native_execution_receipts_bind_the_goal_and_budget() {
    use crate::physical::{DomainProfile, LogicalGraph, SelectedDomains, SelectedLogicalWorld};
    let source = dataset(&expression("Atomic"));
    let input =
        crate::reason::prepare_reasoning_input(source.as_ref()).expect("synthetic evidence input");
    let domains = SelectedDomains::new([SelectedLogicalWorld::new(
        LogicalGraph::Named(TermValue::iri("urn:test:world")),
        DomainProfile::NonemptyObjectDomainV1,
        "urn:test:goal-domain".into(),
        *input.ingress_contract(),
    )
    .expect("explicit world")])
    .expect("one evidence world");
    // gmeow-test-input: synthetic-only
    let full = crate::reason::reason_all(input, &domains).expect("integrated goal");
    let proof = full.native_execution().expect("execution receipt");
    assert!(
        proof
            .goal_assessments
            .iter()
            .any(|row| row.predicate == logic("goalRequest")
                && row.object.as_iri() == Some("urn:test:request"))
    );
    assert!(
        proof
            .goal_assessments
            .iter()
            .any(|row| row.predicate == logic("goalEvidence")
                && row.object.as_iri() == Some("urn:test:yes"))
    );
    assert!(full.provenance.consumed_budget.consumed > 0);
    let input =
        crate::reason::prepare_reasoning_input(source.as_ref()).expect("identical synthetic input");
    // gmeow-test-input: synthetic-only
    let cut = crate::reason::reason_all_budgeted(
        input,
        &domains,
        &crate::query_ir::Budget {
            max_answers: None,
            max_steps: Some(0),
        },
    )
    .expect("bounded goal");
    let receipt = cut
        .native_execution()
        .expect("incomplete execution receipt");
    assert!(
        receipt
            .goal_assessments
            .iter()
            .any(|row| row.predicate == logic("goalExecutionStatus")
                && row.object.as_iri() == Some(logic("BudgetExhausted").as_str()))
    );
    assert!(
        !receipt
            .goal_assessments
            .iter()
            .any(|row| row.predicate == logic(SATISFACTION_STATUS))
    );
}
