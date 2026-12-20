// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use crate::provenance::ASSERT_RULE_IRI;
use crate::rule_ir::{EvalAtom, EvalTerm};
use purrdf::TermValue;

const SM: &str = "https://example.org/profiles/stable-model/";

fn sm_rules() -> Vec<EvalRule> {
    let atom = |predicate: &str, negated| EvalAtom {
        subject: EvalTerm::var("?X"),
        predicate: format!("{SM}{predicate}"),
        object: EvalTerm::var("?X"),
        negated,
    };
    let rule = |head: &str, blocked: &str, name: &str| EvalRule {
        numeric: Vec::new(),
        head: atom(head, false),
        body: vec![atom("candidate", false), atom(blocked, true)],
        rule_iri: format!("{SM}{name}"),
        distinct_pairs: Vec::new(),
        builtins: Vec::new(),
        reduction: None,
        constraint_tag: None,
    };
    vec![
        rule("inSet", "outSet", "ruleInSet"),
        rule("outSet", "inSet", "ruleOutSet"),
    ]
}

fn sm_fact(name: &str) -> Fact {
    Fact {
        subject: TermValue::iri(format!("{SM}{name}")),
        predicate: format!("{SM}candidate"),
        object: TermValue::iri(format!("{SM}{name}")),
    }
}

#[test]
fn exactly_two_stable_models() {
    let rules = sm_rules();
    let models = stable_models_for_slice(&[sm_fact("x")], &rules).expect("stable models");
    assert_eq!(models.len(), 2, "exactly two stable models: {models:#?}");

    // Model 1 = {candidate, inSet}; Model 2 = {candidate, outSet} (canonical
    // order: inSet < outSet lexicographically).
    let predicates: Vec<Vec<String>> = models
        .iter()
        .map(|m| {
            m.atoms
                .iter()
                .map(|f| f.predicate.as_str().to_owned())
                .collect()
        })
        .collect();
    assert!(
        predicates
            .iter()
            .any(|ps| ps.contains(&format!("{SM}inSet"))),
        "an inSet model exists: {predicates:?}"
    );
    assert!(
        predicates
            .iter()
            .any(|ps| ps.contains(&format!("{SM}outSet"))),
        "an outSet model exists: {predicates:?}"
    );
    // Neither model contains BOTH inSet and outSet.
    for ps in &predicates {
        let has_in = ps.contains(&format!("{SM}inSet"));
        let has_out = ps.contains(&format!("{SM}outSet"));
        assert!(!(has_in && has_out), "no model has both: {ps:?}");
    }
}

#[test]
fn cautious_emits_only_asserted_candidate() {
    let rules = sm_rules();
    let world = format!("{SM}world-choice");
    let session = IncrementalStableModelSession::new("contract", &world, [sm_fact("x")], &rules)
        .expect("stable-model session");
    let rows = session.rows();

    // Cautious intersection is empty → only the asserted candidate(x,x) quad.
    assert_eq!(rows.len(), 1, "exactly one (asserted) row: {rows:#?}");
    let row = &rows[0];
    assert_eq!(row.rule_iri, ASSERT_RULE_IRI);
    assert_eq!(row.predicate.as_str(), format!("{SM}candidate"));
    assert_eq!(
        crate::provenance::term_display(&row.subject),
        format!("<{SM}x>")
    );
    assert_eq!(
        crate::provenance::term_display(&row.object),
        format!("<{SM}x>")
    );
    // No derived (non-asserted) rows.
    assert!(
        !rows.iter().any(|r| r.rule_iri != ASSERT_RULE_IRI),
        "no derived rows in the cautious materialization"
    );
}
