// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use gmeow_logic_compile::ir::{
    CorrespondenceRelation, MorphismClass, MorphismKind, PreservationKind, TransactionProgramIr,
};
use purrdf::{BlankScope, RdfDatasetBuilder};

use super::*;
use purrdf_lex::json::record::from_slice;

const FIRST: &str = "urn:gmeow:composition:first";
const SECOND: &str = "urn:gmeow:composition:second";
const COMPOSITE: &str = "urn:gmeow:composition:result";
const DECLARATION: &str = "urn:gmeow:composition:declaration";
const P: &str = "urn:gmeow:path:p";
const Q: &str = "urn:gmeow:path:q";
const STANDPOINT: &str = "urn:gmeow:standpoint:clinical";

fn correspondence(iri: &str, get: &str, source: &str, target: &str) -> Correspondence {
    Correspondence::new(
        iri,
        CorrespondenceRelation::RelatedMatch,
        MorphismClass::BridgeView,
        MorphismKind::InstitutionMorphism,
        false,
        None,
        Some(get.to_owned()),
        None,
        Vec::new(),
        None,
        None,
        None,
        None,
        Some(STANDPOINT.to_owned()),
        Some(PreservationKind::SoundUnder),
    )
    .unwrap()
    .with_endpoints(source, target)
    .unwrap()
}

fn program() -> CorrespondenceProgram {
    let first_get = "urn:gmeow:composition:first/get";
    let second_get = "urn:gmeow:composition:second/get";
    let composite_get = "urn:gmeow:composition:result/get";
    let composition = CorrespondenceComposition::new(
        DECLARATION.to_owned(),
        FIRST.to_owned(),
        SECOND.to_owned(),
        COMPOSITE.to_owned(),
    )
    .unwrap();
    CorrespondenceProgram::new(
        vec![
            correspondence(FIRST, first_get, "urn:type:S", "urn:type:M"),
            correspondence(SECOND, second_get, "urn:type:M", "urn:type:T"),
            correspondence(COMPOSITE, composite_get, "urn:type:S", "urn:type:T"),
        ],
        PreservationKind::SoundUnder,
    )
    .with_compositions(vec![composition])
    .with_leg_programs(vec![
        TransactionProgramIr {
            iri: first_get.to_owned(),
            body: LegPath::Step(P.to_owned()),
        },
        TransactionProgramIr {
            iri: second_get.to_owned(),
            body: LegPath::Step(Q.to_owned()),
        },
        TransactionProgramIr {
            iri: composite_get.to_owned(),
            body: LegPath::Seq(vec![
                LegPath::Step(P.to_owned()),
                LegPath::Step(Q.to_owned()),
            ]),
        },
    ])
}

fn dataset() -> Arc<RdfDataset> {
    let mut builder = RdfDatasetBuilder::new();
    let source = builder.intern_iri("urn:data:source").unwrap();
    let p = builder.intern_iri(P).unwrap();
    let q = builder.intern_iri(Q).unwrap();
    let middle_one = builder.intern_blank("middle-one", BlankScope(7)).unwrap();
    let middle_two = builder.intern_iri("urn:data:middle-two").unwrap();
    let target_one = builder.intern_iri("urn:data:target-one").unwrap();
    let target_two = builder.intern_iri("urn:data:target-two").unwrap();
    builder.push_quad(source, p, middle_one, None).unwrap();
    builder.push_quad(source, p, middle_two, None).unwrap();
    builder.push_quad(middle_one, q, target_one, None).unwrap();
    builder.push_quad(middle_two, q, target_one, None).unwrap();
    builder.push_quad(middle_two, q, target_two, None).unwrap();

    // Unselected carrier structure must remain part of the input identity even
    // though the default-graph relation query does not mutate or return it.
    let graph = builder.intern_iri("urn:data:standpoint-graph").unwrap();
    let empty = builder.intern_iri("urn:data:empty-graph").unwrap();
    builder.declare_named_graph(empty).unwrap();
    let provenance = builder
        .intern_iri("http://www.w3.org/ns/prov#wasDerivedFrom")
        .unwrap();
    let origin = builder.intern_iri("urn:data:record").unwrap();
    builder
        .push_quad(source, provenance, origin, Some(graph))
        .unwrap();
    let statement = builder.intern_triple(source, p, middle_two).unwrap();
    let reifier = builder.intern_iri("urn:data:claim").unwrap();
    builder
        .push_reifier_in_graph(reifier, statement, Some(graph))
        .unwrap();
    builder
        .push_annotation_in_graph(reifier, provenance, origin, Some(graph))
        .unwrap();
    builder.freeze().unwrap()
}

#[test]
fn fused_witness_join_matches_original_without_intermediate_relations() {
    let program = program();
    let fused =
        PreparedCompositionProgram::prepare(&program, CompositionPlanLimits::default()).unwrap();
    assert!(matches!(
        fused.report().certificates[0].selected,
        CompositionPhysicalPlan::FusedWitnessJoin
    ));
    let original =
        PreparedCompositionProgram::prepare(&program, CompositionPlanLimits { max_path_nodes: 0 })
            .unwrap();
    assert!(matches!(
        original.report().certificates[0].selected,
        CompositionPhysicalPlan::Original {
            reason: OriginalPlanReason::SearchLimit
        }
    ));

    let fused_bytes = fused.report_json();
    assert!(fused_bytes.starts_with(b"{\n  \"version\": "));
    assert!(!fused_bytes.ends_with(b"\n"));
    let fused_report: CompositionPlanReport = from_slice(&fused_bytes).unwrap();
    assert_eq!(&fused_report, fused.report());
    verify_composition_report(&fused_report, &program).unwrap();
    let original_report: CompositionPlanReport = from_slice(&original.report_json()).unwrap();
    assert_eq!(&original_report, original.report());
    verify_composition_report(&original_report, &program).unwrap();

    let dataset = dataset();
    let fused_result = fused.execute(DECLARATION, &dataset).unwrap();
    let original_result = original.execute(DECLARATION, &dataset).unwrap();
    assert_eq!(fused_result.rows, original_result.rows);
    assert_eq!(fused_result.rows.len(), 3);
    assert_eq!(fused_result.receipt.materialized_intermediate_rows, 0);
    assert_eq!(original_result.receipt.materialized_intermediate_rows, 5);
    assert_eq!(fused_result.receipt.logical_stages.len(), 3);
    assert!(
        fused_result
            .receipt
            .logical_stages
            .iter()
            .all(|stage| stage.checks.as_slice() == STAGE_CHECKS)
    );
}

/// Repeated alternatives can disappear under endpoint-set projection while
/// both distinct middle witnesses survive. Exhausted searches execute the
/// original plan even when the original syntax fits inside the node budget.
#[test]
fn saturation_preserves_witnesses_and_rejects_unexplained_reductions() {
    let mut program = program();
    let step = LegPath::Step(P.into());
    let redundant = LegPath::Alt(vec![step.clone(), step]);
    for leg in &mut program.leg_programs {
        if leg.iri.ends_with("first/get") {
            leg.body = redundant.clone();
        } else if leg.iri.ends_with("result/get") {
            leg.body = LegPath::Seq(vec![redundant.clone(), LegPath::Step(Q.into())]);
        }
    }
    let saturated = PreparedCompositionProgram::prepare(&program, CompositionPlanLimits::default())
        .expect("duplicate alternatives are admitted in the set relation");
    let original =
        PreparedCompositionProgram::prepare(&program, CompositionPlanLimits { max_path_nodes: 5 })
            .expect("the original remains admitted on extraction exhaustion");
    let data = dataset();
    let left = saturated
        .execute(DECLARATION, &data)
        .expect("optimized endpoint relation");
    let right = original
        .execute(DECLARATION, &data)
        .expect("admitted original relation");
    assert_eq!(left.rows, right.rows);
    assert_eq!(left.rows.len(), 3);
    assert!(matches!(
        right.receipt.mode,
        CompositionPhysicalPlan::Original {
            reason: OriginalPlanReason::SearchLimit
        }
    ));
    let mut forged = saturated.report().certificates[0].clone();
    assert!(forged.selected_cost.path_nodes < forged.original_cost.path_nodes);
    forged.applied_rules.remove(0);
    forged.certificate_digest = certificate_digest(&forged);
    assert!(verify_composition_certificate(&forged, &program).is_err());
}

#[test]
fn certificate_recheck_rejects_context_and_program_rebinding() {
    let program = program();
    let prepared =
        PreparedCompositionProgram::prepare(&program, CompositionPlanLimits::default()).unwrap();
    let report: CompositionPlanReport = from_slice(&prepared.report_json()).unwrap();
    assert_eq!(&report, prepared.report());
    verify_composition_report(&report, &program).unwrap();
    let certificate = &report.certificates[0];
    verify_composition_certificate(certificate, &program).unwrap();

    let mut forged = certificate.clone();
    forged.scope.context_digest = digest_text("forged", "context");
    assert!(verify_composition_certificate(&forged, &program).is_err());

    let mut rebound = program.clone();
    rebound.leg_programs[0].body = LegPath::Inverse(Box::new(LegPath::Step(P.to_owned())));
    assert!(verify_composition_certificate(certificate, &rebound).is_err());

    let mut incomplete = prepared.report().clone();
    incomplete.certificates.clear();
    assert!(verify_composition_report(&incomplete, &program).is_err());

    let mut rebound_report = prepared.report().clone();
    rebound_report.program_digest = digest_text("forged", "program");
    assert!(verify_composition_report(&rebound_report, &program).is_err());
}

#[test]
fn a_declared_composite_with_a_different_body_is_rejected() {
    let mut program = program();
    let result_leg = program
        .leg_programs
        .iter_mut()
        .find(|leg| leg.iri == "urn:gmeow:composition:result/get")
        .unwrap();
    result_leg.body = LegPath::Step("urn:gmeow:path:unrelated".to_owned());
    let error =
        match PreparedCompositionProgram::prepare(&program, CompositionPlanLimits::default()) {
            Ok(_) => panic!("false composite body must be rejected"),
            Err(error) => error,
        };
    assert!(
        error
            .message()
            .contains("not the normalized sequential composition")
    );
}

#[test]
fn a_standpoint_change_requires_an_explicit_context_transport() {
    let mut program = program();
    program
        .correspondences
        .iter_mut()
        .find(|value| value.iri == SECOND)
        .unwrap()
        .according_to = Some("urn:gmeow:standpoint:other".to_owned());
    let error =
        match PreparedCompositionProgram::prepare(&program, CompositionPlanLimits::default()) {
            Ok(_) => panic!("implicit standpoint change must be rejected"),
            Err(error) => error,
        };
    assert!(error.message().contains("context transport"));
}
