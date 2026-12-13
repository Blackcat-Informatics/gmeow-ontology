// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Unit tests for the native explanation engine.
//!
//! The `transitive_derivation_*` tests reconstruct the committed conformance case
//! `conformance/logic/cases/explanation/transitive-derivation/` from inline rows and
//! assert the derived quad's `cited_iris` equals the golden `cited-iri-skeleton`
//! block (the parity anchor).  The remaining tests cover the reifier recipe, cycle
//! detection, the trivial asserted-fact explanation, and the faithfulness gate.

use super::*;

const BASE: &str = "https://example.org/explanation/transitive-derivation/";

/// An ideal-world goal needs that world's evidence even with an identical local fact.
#[test]
fn goal_explanation_resolves_only_the_selected_observation() {
    let mut rows = transitive_rows();
    let mut observed = rows[0].clone();
    observed.predicate = "http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies".into();
    observed.obj = "<<( <urn:s> <urn:p> <urn:o> )>>".into();
    observed.source_quad_ids = vec![reifier_from_row(&observed)];
    rows[0] = observed.clone();
    observed.graph = "urn:world:ideal".into();
    rows[2].rule_iri = crate::teleology::TELEOLOGY_RULE_IRI.into();
    rows[2].source_quad_ids[0] = crate::modal::occurrence_id(
        &observed.graph,
        &observed.subject,
        &observed.predicate,
        &observed.obj,
    );
    assert!(matches!(
        explain_one(&rows, 2),
        Err(ExplainError::UnresolvedReifier { .. })
    ));
    rows.push(observed);
    let proof = explain_one(&rows, 2).expect("the selected world supplies the observation");
    assert!(proof.cited_iris.contains("urn:world:ideal"));
    assert!(proof.cited_iris.iter().all(|iri| !iri.starts_with('<')));
    assert!(
        proof
            .step_skeleton
            .iter()
            .any(|step| step.graph_iri == "urn:world:ideal")
    );
}

/// Build the three rows for the transitive-derivation case (two asserted facts +
/// one derived quad), in the same input order the runner produces them.
fn transitive_rows() -> Vec<Row> {
    let world = format!("{BASE}world-main");
    let a = format!("{BASE}A");
    let b = format!("{BASE}B");
    let c = format!("{BASE}C");
    let sub_of = format!("{BASE}subOf");
    let rule = format!("{BASE}ruleTransitiveSubOf");
    let assert_rule = ASSERT_RULE_IRI.to_owned();

    // Reifiers (golden-pinned values from the committed .md).
    let r_ab =
        "https://blackcatinformatics.ca/gmeow/reifier/2a1d02ad634a4477d506abf9016855e8254c0cdc";
    let r_bc =
        "https://blackcatinformatics.ca/gmeow/reifier/a04391d8bb175265efcb8bbc9bcd0611e03dcf0d";

    let d_ab =
        "https://blackcatinformatics.ca/gmeow/derivation/3979c926fb3ed2fc3308b1056e6fa759cee8bf74";
    let d_bc =
        "https://blackcatinformatics.ca/gmeow/derivation/f403cceecb4702c0ef59c169674eeb05b0aa7d6d";
    let d_ac =
        "https://blackcatinformatics.ca/gmeow/derivation/23b05cdc161584b4de12f42c4a840d71f4bf0149";

    vec![
        // A subOf B (asserted)
        Row {
            modal_evaluation: None,
            graph: world.clone(),
            subject: a.clone(),
            predicate: sub_of.clone(),
            obj: format!("<{b}>"),
            derivation_id: d_ab.to_owned(),
            rule_iri: assert_rule.clone(),
            source_quad_ids: vec![r_ab.to_owned()],
        },
        // B subOf C (asserted)
        Row {
            modal_evaluation: None,
            graph: world.clone(),
            subject: b.clone(),
            predicate: sub_of.clone(),
            obj: format!("<{c}>"),
            derivation_id: d_bc.to_owned(),
            rule_iri: assert_rule.clone(),
            source_quad_ids: vec![r_bc.to_owned()],
        },
        // A subOf C (derived by ruleTransitiveSubOf from A subOf B + B subOf C)
        Row {
            modal_evaluation: None,
            graph: world.clone(),
            subject: a.clone(),
            predicate: sub_of.clone(),
            obj: format!("<{c}>"),
            derivation_id: d_ac.to_owned(),
            rule_iri: rule.clone(),
            source_quad_ids: vec![r_ab.to_owned(), r_bc.to_owned()],
        },
    ]
}

// ── Reifier recipe golden ──────────────────────────────────────────────────────

#[test]
fn reifier_recipe_golden() {
    // The derived quad A subOf C must mint the golden target reifier.
    let row = &transitive_rows()[2];
    assert_eq!(
        reifier_from_row(row),
        "https://blackcatinformatics.ca/gmeow/reifier/b2fb756dbd211fce14c818c1fdd042e04d46f4e0",
        "reifier recipe must be byte-identical to the Python oracle golden"
    );
}

// ── Transitive-derivation prose snapshot (T8) ─────────────────────────────

#[test]
fn transitive_derivation_render_markdown_snapshot() {
    // The full `render_markdown` prose for the derived `A subOf C` quad, pinned by
    // an insta `.snap` golden. This replaces the bespoke `include_str!`-golden +
    // `parse_cited_iri_skeleton` compare: the snapshot's `<!-- cited-iri-skeleton
    // -->` block IS `exp.cited_iris`, so it subsumes the old cited-IRI check AND
    // adds full-prose regression the conformance gate lacks (the native
    // `crates/conformance` harness compares only the cited-IRI skeleton, not the
    // prose body — that gate is untouched).
    let rows = transitive_rows();
    // The derived quad is the third row (input order).
    let exp = explain_one(&rows, 2).expect("explanation must reconstruct");

    assert_eq!(
        exp.target_quad_reifier,
        "https://blackcatinformatics.ca/gmeow/reifier/b2fb756dbd211fce14c818c1fdd042e04d46f4e0"
    );

    insta::assert_snapshot!(render_markdown(&exp));
}

#[test]
fn transitive_derivation_step_order_and_rules() {
    let rows = transitive_rows();
    let exp = explain_one(&rows, 2).expect("explanation must reconstruct");

    // DFS order: derived step first (depth 0), then the two asserted antecedents.
    assert_eq!(exp.step_skeleton.len(), 3);
    assert_eq!(exp.step_skeleton[0].depth, 0);
    assert!(!exp.step_skeleton[0].is_asserted);
    assert_eq!(
        exp.step_skeleton[0].rule_iri,
        format!("{BASE}ruleTransitiveSubOf")
    );
    // Antecedents are sorted by reifier: r_ab (2a1d02...) < r_bc (a04391...),
    // so A subOf B precedes B subOf C.
    assert!(exp.step_skeleton[1].is_asserted);
    assert!(exp.step_skeleton[2].is_asserted);
    assert_eq!(exp.step_skeleton[1].subject_iri, format!("{BASE}A"));
    assert_eq!(exp.step_skeleton[2].subject_iri, format!("{BASE}B"));

    // source_step_ids on the derived step = sorted derivation_ids of the two
    // antecedents' first steps.
    let mut expected_sources = vec![
        "https://blackcatinformatics.ca/gmeow/derivation/3979c926fb3ed2fc3308b1056e6fa759cee8bf74"
            .to_owned(),
        "https://blackcatinformatics.ca/gmeow/derivation/f403cceecb4702c0ef59c169674eeb05b0aa7d6d"
            .to_owned(),
    ];
    expected_sources.sort();
    assert_eq!(exp.step_skeleton[0].source_step_ids, expected_sources);
}

#[test]
fn explain_all_is_input_order() {
    let rows = transitive_rows();
    let all = explain_all(&rows).expect("all explanations must reconstruct");
    assert_eq!(all.len(), 3);
    // One explanation per row, same order; targets match the row reifiers.
    for (i, exp) in all.iter().enumerate() {
        assert_eq!(exp.target_quad_reifier, reifier_from_row(&rows[i]));
        assert_eq!(exp.target_derivation_id, rows[i].derivation_id);
    }
}

// ── Reflexive self-overlap dedup ────────────────────────────────────────

/// Build the two rows for a reflexive `overlaps(X, X)` derivation (one asserted
/// `properPartOf(P, X)` witness + the derived self-overlap).  The shared-part rule
/// `properPartOf(P, X) ∧ properPartOf(P, Y) → overlaps(X, Y)` binds a *single* witness
/// to both conjuncts when `X = Y`, so the chase records that one witness reifier
/// **twice** in the derived row's `source_quad_ids`.  This fixture reproduces that
/// exact provenance shape so the renderer's dedup is exercised in isolation.
fn reflexive_self_overlap_rows() -> Vec<Row> {
    let world = "https://example.org/holon/schema".to_owned();
    let part = "https://example.org/holon/Henchman".to_owned();
    let whole = "https://example.org/holon/Warlord".to_owned();
    let proper_part_of = "https://blackcatinformatics.ca/logic/properPartOf".to_owned();
    let overlaps = "https://blackcatinformatics.ca/logic/overlaps".to_owned();

    // properPartOf(Henchman, Warlord) — asserted; carries its own reifier as the
    // self-reference, mirroring how the runner emits asserted rows.
    let witness_obj = format!("<{whole}>");
    let witness_reifier = reifier_from_strings(&part, &proper_part_of, &witness_obj);

    // overlaps(Warlord, Warlord) — derived; the single witness fills BOTH conjuncts,
    // so source_quad_ids lists `witness_reifier` twice (the condition).
    let overlap_obj = format!("<{whole}>");

    vec![
        Row {
            modal_evaluation: None,
            graph: world.clone(),
            subject: part.clone(),
            predicate: proper_part_of.clone(),
            obj: witness_obj.clone(),
            derivation_id: "https://example.org/holon/d-properPartOf".to_owned(),
            rule_iri: ASSERT_RULE_IRI.to_owned(),
            source_quad_ids: vec![witness_reifier.clone()],
        },
        Row {
            modal_evaluation: None,
            graph: world.clone(),
            subject: whole.clone(),
            predicate: overlaps.clone(),
            obj: overlap_obj.clone(),
            derivation_id: "https://example.org/holon/d-overlaps".to_owned(),
            rule_iri: "https://blackcatinformatics.ca/logic/rule/anonymous".to_owned(),
            // The duplicate witness — both conjuncts satisfied by the one part.
            source_quad_ids: vec![witness_reifier.clone(), witness_reifier.clone()],
        },
    ]
}

#[test]
fn reflexive_self_overlap_cites_witness_once() {
    let rows = reflexive_self_overlap_rows();
    // Explain the derived overlaps(Warlord, Warlord) quad (row index 1).
    let exp = explain_one(&rows, 1).expect("reflexive self-overlap must reconstruct");

    // Without the dedup the derived step would descend the duplicate witness twice,
    // yielding 3 steps (1 derived + 2 identical asserted).  With it: exactly 2.
    assert_eq!(
        exp.step_skeleton.len(),
        2,
        "the single properPartOf witness must be cited once, not twice"
    );
    let asserted_steps: Vec<_> = exp.step_skeleton.iter().filter(|s| s.is_asserted).collect();
    assert_eq!(
        asserted_steps.len(),
        1,
        "exactly one asserted-fact step for the lone witness"
    );

    // The derived step's source_step_ids must likewise carry the witness derivation
    // once (it feeds the BTreeSet-backed cited_iris, so this also pins that surface).
    assert_eq!(
        exp.step_skeleton[0].source_step_ids,
        vec!["https://example.org/holon/d-properPartOf".to_owned()],
        "the deduped antecedent yields a single source_step_id"
    );
}

#[test]
fn reflexive_self_overlap_render_markdown_snapshot() {
    // Byte-level prose snapshot — the SOLE regression guard for the double-cite.
    // The native `crates/conformance` harness compares only the cited-IRI skeleton
    // (a BTreeSet, byte-identical with or without the dedup), so it cannot catch a
    // duplicated `**Asserted fact**` prose block.  This snapshot can.
    let rows = reflexive_self_overlap_rows();
    let exp = explain_one(&rows, 1).expect("reflexive self-overlap must reconstruct");
    insta::assert_snapshot!(render_markdown(&exp));
}

// ── Asserted-fact trivial explanation ──────────────────────────────────────────

#[test]
fn asserted_fact_is_single_depth_zero_step() {
    let rows = transitive_rows();
    // Row 0 is the asserted A subOf B.
    let exp = explain_one(&rows, 0).expect("asserted-fact explanation must reconstruct");
    assert_eq!(
        exp.step_skeleton.len(),
        1,
        "asserted fact has a single step"
    );
    let step = &exp.step_skeleton[0];
    assert_eq!(step.depth, 0);
    assert!(step.is_asserted);
    assert_eq!(step.rule_iri, ASSERT_RULE_IRI);
    assert!(
        step.source_step_ids.is_empty(),
        "asserted fact has no antecedent steps (self-reifier is filtered out)"
    );
}

// ── Cycle detection ────────────────────────────────────────────────────────────

#[test]
fn cycle_is_detected() {
    let world = "https://example.org/w".to_owned();
    let s = "https://example.org/x".to_owned();
    let p = "https://example.org/p".to_owned();
    let obj = "<https://example.org/y>".to_owned();
    let self_reifier = reifier_from_strings(&s, &p, &obj);

    // A quad whose source_quad_ids references ITSELF as a non-self antecedent.
    // We engineer the cycle by pointing source at a *different* reifier that
    // resolves back to this same quad's key.  Simplest: two quads that cite each
    // other.  Quad-1 (x p y) cites quad-2's reifier; quad-2 (a p b) cites quad-1's.
    let s2 = "https://example.org/a".to_owned();
    let obj2 = "<https://example.org/b>".to_owned();
    let r1 = reifier_from_strings(&s, &p, &obj);
    let r2 = reifier_from_strings(&s2, &p, &obj2);

    let rows = vec![
        Row {
            modal_evaluation: None,
            graph: world.clone(),
            subject: s.clone(),
            predicate: p.clone(),
            obj: obj.clone(),
            derivation_id: "https://example.org/d1".to_owned(),
            rule_iri: "https://example.org/rule".to_owned(),
            source_quad_ids: vec![r2.clone()],
        },
        Row {
            modal_evaluation: None,
            graph: world.clone(),
            subject: s2.clone(),
            predicate: p.clone(),
            obj: obj2.clone(),
            derivation_id: "https://example.org/d2".to_owned(),
            rule_iri: "https://example.org/rule".to_owned(),
            source_quad_ids: vec![r1.clone()],
        },
    ];
    let _ = self_reifier; // silence unused on some toolchains
    let err = explain_one(&rows, 0).expect_err("a derivation cycle must be a hard error");
    match err {
        ExplainError::Cycle { .. } => {}
        other => panic!("expected Cycle, got {other:?}"),
    }
}

// ── Unresolved reifier ─────────────────────────────────────────────────────────

#[test]
fn unresolved_antecedent_is_error() {
    let world = "https://example.org/w".to_owned();
    let rows = vec![Row {
        modal_evaluation: None,
        graph: world.clone(),
        subject: "https://example.org/x".to_owned(),
        predicate: "https://example.org/p".to_owned(),
        obj: "<https://example.org/y>".to_owned(),
        derivation_id: "https://example.org/d1".to_owned(),
        rule_iri: "https://example.org/rule".to_owned(),
        source_quad_ids: vec!["https://blackcatinformatics.ca/gmeow/reifier/deadbeef".to_owned()],
    }];
    let err = explain_one(&rows, 0).expect_err("an unresolved antecedent must be a hard error");
    match err {
        ExplainError::UnresolvedReifier { .. } => {}
        other => panic!("expected UnresolvedReifier, got {other:?}"),
    }
}

// ── Faithfulness gate ──────────────────────────────────────────────────────────

#[test]
fn faithfulness_passes_for_valid_explanation() {
    let rows = transitive_rows();
    let exp = explain_one(&rows, 2).expect("explanation must reconstruct");
    assert_faithful(&exp, &rows).expect("a valid explanation is faithful by construction");
}

#[test]
fn faithfulness_rejects_fabricated_cited_iri() {
    let rows = transitive_rows();
    let mut exp = explain_one(&rows, 2).expect("explanation must reconstruct");
    // Inject an IRI that is NOT anywhere in the proof trace.
    let fabricated = "https://example.org/HALLUCINATED".to_owned();
    exp.cited_iris.insert(fabricated.clone());
    let err =
        assert_faithful(&exp, &rows).expect_err("a cited IRI outside the trace must be rejected");
    assert_eq!(err.cited_iri, fabricated);
}

// ── Reasoning-result bridge (`explanations_for_result`) ─────────────────────────

/// The bridge maps a real reasoning result to owned explanations: reasoning over
/// `A ⊑ B, B ⊑ C` derives the transitive `A ⊑ C`, whose explanation must carry a
/// NON-EMPTY cited-IRI set that includes the two asserted antecedents' reifiers —
/// the faithful 2-step derivation surfaced through the production reasoner.
#[test]
fn explanations_for_result_carries_faithful_two_step_derivation() {
    use crate::provenance::reifier_from_strings;
    use purrdf::{RdfDatasetBuilder, RdfQuad, RdfTerm};

    const W: &str = "http://gmeow.example/w";
    const SUBCLASS: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
    const A: &str = "http://gmeow.example/A";
    const B: &str = "http://gmeow.example/B";
    const C: &str = "http://gmeow.example/C";

    let quad = |s: &str, o: &str| {
        RdfQuad::new(RdfTerm::iri(s), SUBCLASS, RdfTerm::iri(o)).in_graph(RdfTerm::iri(W))
    };
    let mut builder = RdfDatasetBuilder::new();
    builder.push_owned_quad(&quad(A, B)).unwrap();
    builder.push_owned_quad(&quad(B, C)).unwrap();
    let edb = builder.freeze().expect("valid edb");

    let input =
        crate::reason::prepare_reasoning_input(edb.as_ref()).expect("prepare explanation source");
    let domains =
        crate::physical::SelectedDomains::new([crate::physical::SelectedLogicalWorld::new(
            crate::physical::LogicalGraph::Named(purrdf::TermValue::iri(W)),
            crate::physical::DomainProfile::NonemptyObjectDomainV1,
            "urn:test:explanation:source-world".to_owned(),
            *input.ingress_contract(),
        )
        .expect("explicit explanation world")])
        .expect("one explanation world");
    let result = crate::reason::reason_all(input, &domains).expect("reason_all must decide");
    let explanations =
        explanations_for_result(&result).expect("explanations must build for a real verdict");

    // The derived transitive quad A ⊑ C (object rendered as its N3 IRI surface).
    let object_c = format!("<{C}>");
    let derived = explanations
        .iter()
        .find(|e| {
            let target = &e.step_skeleton[0];
            target.subject_iri == A && target.predicate_iri == SUBCLASS && target.obj_n3 == object_c
        })
        .expect("the transitive A ⊑ C derivation must have an explanation");

    // A genuine 2-step derivation: a non-empty cited set that names both asserted
    // antecedent reifiers.
    assert!(
        !derived.cited_iris.is_empty(),
        "the derived quad's cited-IRI set must be non-empty"
    );
    let r_ab = reifier_from_strings(A, SUBCLASS, &format!("<{B}>"));
    let r_bc = reifier_from_strings(B, SUBCLASS, &format!("<{C}>"));
    assert!(
        derived.cited_iris.contains(&r_ab) && derived.cited_iris.contains(&r_bc),
        "the derived quad must cite BOTH asserted antecedent reifiers; cited: {:?}",
        derived.cited_iris
    );
    // Its own target reifier is cited too, and the world is the citation root.
    assert!(derived.cited_iris.contains(&derived.target_quad_reifier));
    assert!(derived.cited_iris.contains(W));
}

/// An asserted (EDB) axiom maps to a leaf explanation: the assert-rule fires, the
/// tree is a single step, and the cited set is exactly the one asserted quad's
/// surface (never an unresolved-antecedent error).
#[test]
fn explanations_for_result_asserted_fact_is_a_leaf() {
    use purrdf::{RdfDatasetBuilder, RdfQuad, RdfTerm};

    const W: &str = "http://gmeow.example/w";
    const SUBCLASS: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
    const A: &str = "http://gmeow.example/A";
    const B: &str = "http://gmeow.example/B";

    let mut builder = RdfDatasetBuilder::new();
    builder
        .push_owned_quad(
            &RdfQuad::new(RdfTerm::iri(A), SUBCLASS, RdfTerm::iri(B)).in_graph(RdfTerm::iri(W)),
        )
        .unwrap();
    let edb = builder.freeze().expect("valid edb");

    let input =
        crate::reason::prepare_reasoning_input(edb.as_ref()).expect("prepare explanation source");
    let domains =
        crate::physical::SelectedDomains::new([crate::physical::SelectedLogicalWorld::new(
            crate::physical::LogicalGraph::Named(purrdf::TermValue::iri(W)),
            crate::physical::DomainProfile::NonemptyObjectDomainV1,
            "urn:test:explanation:source-world".to_owned(),
            *input.ingress_contract(),
        )
        .expect("explicit explanation world")])
        .expect("one explanation world");
    let result = crate::reason::reason_all(input, &domains).expect("reason_all must decide");
    let explanations = explanations_for_result(&result).expect("explanations must build");

    let asserted = explanations
        .iter()
        .find(|e| e.step_skeleton[0].subject_iri == A)
        .expect("the asserted A ⊑ B quad must have an explanation");
    assert!(
        asserted.step_skeleton[0].is_asserted,
        "an EDB axiom's target step is asserted (rule = logic:assert)"
    );
    assert_eq!(
        asserted.step_skeleton.len(),
        1,
        "an asserted fact is a leaf: exactly one step (no antecedent subtree)"
    );
}
