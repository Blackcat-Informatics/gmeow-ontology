// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

#[test]
fn native_fact_dedup_negation_and_model_keys_preserve_datatype_identity() {
    let plain = TermValue::simple_literal("a");
    let langless = TermValue::Literal {
        lexical_form: "a".into(),
        datatype: gmeow_term_arena::engine::RDF_LANG_STRING.into(),
        language: None,
        direction: None,
    };
    let fact = |object| Fact {
        subject: TermValue::iri("urn:s"),
        predicate: "urn:p".into(),
        object,
    };
    let mut store = FactStore::new();
    assert_eq!(store.insert(fact(plain.clone())), Some(0));
    assert_eq!(store.insert(fact(plain.clone())), None);
    assert!(!store.contains_key(&fact(langless.clone()).key()));
    let atom = EvalAtom::positive(
        EvalTerm::named("urn:s"),
        "urn:p",
        EvalTerm::ConstLit(langless.clone()),
    );
    assert!(!negated_atom_satisfied(
        &atom,
        &Solution {
            bindings: vec![],
            source_facts: vec![]
        },
        &store
    ));
    assert_eq!(store.insert(fact(langless.clone())), Some(1));
    assert!(negated_atom_satisfied(
        &atom,
        &Solution {
            bindings: vec![],
            source_facts: vec![]
        },
        &store
    ));
    assert_eq!(store.key_set().len(), 2);
    let cloned = store.clone();
    assert_eq!(cloned.row_index(&fact(langless).key()), Some(1));
    assert_eq!(cloned.row_index(&fact(plain).key()), Some(0));
}

/// Protects the recorded derivation witness of a conclusion with two valid derivations.
///
/// Two rules derive the same head from different premises at equal proof height. The
/// premises are swapped between the rules, which changes every content-addressed
/// reifier the derivations carry while the rules, their priority and the conclusion stay
/// the same. The recorded witness must be the same rule in both runs: a choice that
/// follows hash-derived identifiers cannot satisfy both, because one of the two
/// assignments orders the reifiers against the other.
#[test]
fn recorded_witness_follows_rule_priority_not_content_addressed_identifiers() {
    const TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
    let witness_rule = |first_premise: &str, second_premise: &str| -> String {
        let mut edb = FactStore::new();
        for predicate in ["urn:premise:one", "urn:premise:two"] {
            edb.insert(Fact {
                subject: TermValue::iri("urn:instance"),
                predicate: predicate.to_owned(),
                object: TermValue::iri("urn:object"),
            });
        }
        let rule = |rule_iri: &str, premise: &str| {
            EvalRule::positive(
                rule_iri,
                EvalAtom::positive(EvalTerm::var("?x"), TYPE, EvalTerm::named("urn:class")),
                vec![EvalAtom::positive(
                    EvalTerm::var("?x"),
                    premise,
                    EvalTerm::var("?y"),
                )],
            )
        };
        let rules = [
            rule("urn:rule:a", first_premise),
            rule("urn:rule:b", second_premise),
        ];
        let result = least_model_of_reduct(&edb, &rules, &FactStore::new())
            .expect("the two rules are a valid positive program");
        let [row] = result.derivations.as_slice() else {
            panic!("the conclusion is derived exactly once");
        };
        assert_eq!(row.predicate, TYPE);
        row.rule_iri.clone()
    };

    let one_then_two = witness_rule("urn:premise:one", "urn:premise:two");
    let two_then_one = witness_rule("urn:premise:two", "urn:premise:one");
    assert_eq!(one_then_two, "urn:rule:a");
    assert_eq!(two_then_one, "urn:rule:a");
}
