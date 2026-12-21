// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Object witnesses must feed the authored fixed point with exact world-local
//! evidence. These independent inputs never build or read the repository corpus.

use super::*;
use gmeow_logic_compile::ir::{Formula, LogicProgram, Term};
use purrdf::{RdfDatasetBuilder, RdfLiteral, RdfQuad, RdfTerm};

const TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const ON_PROPERTY: &str = "https://blackcatinformatics.ca/logic/onProperty";
const ON_CLASS: &str = "https://blackcatinformatics.ca/logic/onClass";
const MIN: &str = "https://blackcatinformatics.ca/logic/minQualifiedCardinality";
const EXACT: &str = "https://blackcatinformatics.ca/logic/qualifiedCardinality";
const DIFFERENT: &str = "http://www.w3.org/2002/07/owl#differentFrom";
const P: &str = "urn:minimum:p";
const R: &str = "urn:minimum:restriction";
const C: &str = "urn:minimum:class";
const S: &str = "urn:minimum:subject";
const SEEN: &str = "urn:minimum:seen";
const SRC: &str = "urn:minimum:src";

fn fact(s: &str, p: &str, o: &str) -> RdfQuad {
    RdfQuad::new(RdfTerm::iri(s), p, RdfTerm::iri(o))
}

fn request(predicate: &str, count: &str, class: &str) -> Vec<RdfQuad> {
    vec![
        fact(R, ON_PROPERTY, P),
        fact(R, ON_CLASS, class),
        fact(S, TYPE, R),
        RdfQuad::new(
            RdfTerm::iri(R),
            predicate,
            RdfTerm::Literal(RdfLiteral::typed(
                count,
                "http://www.w3.org/2001/XMLSchema#integer",
            )),
        ),
    ]
}

fn source(rows: Vec<RdfQuad>) -> Arc<RdfDataset> {
    let mut builder = RdfDatasetBuilder::new();
    for row in rows {
        builder.push_owned_quad(&row).unwrap();
    }
    builder.freeze().unwrap()
}

fn copying(edges: &[(&str, &str)]) -> LogicProgram {
    let atom = |predicate: &str| {
        Formula::atom(
            Term::iri(predicate).unwrap(),
            vec![Term::var("x").unwrap(), Term::var("y").unwrap()],
        )
        .unwrap()
    };
    LogicProgram::new(vec![], vec![], vec![], None).with_formulas(
        edges
            .iter()
            .map(|(from, to)| Formula::Forall {
                vars: vec!["x".to_owned(), "y".to_owned()],
                body: Box::new(Formula::Implies(Box::new(atom(from)), Box::new(atom(to)))),
            })
            .collect(),
    )
}

fn run(
    rows: Vec<RdfQuad>,
    edges: &[(&str, &str)],
    budget: Option<u64>,
) -> gmeow_errors::Result<ProgramClosure> {
    let prepared = crate::program_analysis::prepare_program(&copying(edges))?;
    execute(
        &prepared,
        crate::reason::program::prepare_reasoning_input(&source(rows)).unwrap(),
        &crate::physical::SelectedDomains::new([]).unwrap(),
        budget,
    )
}

fn fillers(result: &ProgramClosure, predicate: &str) -> std::collections::BTreeSet<TermValue> {
    result
        .inferred
        .iter()
        .filter(|row| row.subject == S && row.predicate == predicate)
        .map(|row| row.object.clone())
        .collect()
}

/// Independent copies of the authored finance/music cycle, including finance's
/// typed and universal minima. This never reads or builds the repository corpus.
fn inverse_cycle_source(
    parent: &str,
    child: &str,
    forward: &str,
    reverse: &str,
    typed_forward: bool,
) -> Arc<RdfDataset> {
    let filler = if typed_forward {
        format!("g:{child}")
    } else {
        "logic:Thing".to_owned()
    };
    let universal = if typed_forward {
        format!(
            "g:{parent} logic:subClassOf [ a logic:Restriction ;
             logic:onProperty g:{forward} ; logic:minQualifiedCardinality 2 ;
             logic:onClass logic:Thing ] ."
        )
    } else {
        String::new()
    };
    let text = format!(
        "@prefix g: <https://blackcatinformatics.ca/gmeow/> .
         @prefix logic: <https://blackcatinformatics.ca/logic/> .
         g:{parent} a logic:Class ; logic:subClassOf [ a logic:Restriction ;
             logic:onProperty g:{forward} ; logic:minQualifiedCardinality 2 ;
             logic:onClass {filler} ] .
         g:{child} a logic:Class ; logic:subClassOf [ a logic:Restriction ;
             logic:onProperty g:{reverse} ; logic:someValuesFrom g:{parent} ] .
         g:{forward} a logic:ObjectProperty ; logic:domain g:{parent} ; logic:range g:{child} .
         g:{reverse} a logic:ObjectProperty ; logic:inverseOf g:{forward} ;
             logic:domain g:{child} ; logic:range g:{parent} .
         <urn:inverse-cycle:root> a g:{parent} .
         {universal}"
    );
    purrdf::parse_dataset(text.as_bytes(), "text/turtle", None).unwrap()
}

/// The two real inverse-cycle patterns retain their minimum of two, terminate
/// under native scheduling, and refuse unbounded execution without the inverse.
#[test]
fn finance_and_music_inverse_cycles_keep_their_authored_minimums() {
    const ROOT: &str = "urn:inverse-cycle:root";
    const GMEOW: &str = "https://blackcatinformatics.ca/gmeow/";
    let prepared = crate::program_analysis::prepare_program(&copying(&[])).unwrap();
    let domains = crate::physical::SelectedDomains::new([]).unwrap();
    let execute_source = |store: &Arc<RdfDataset>, budget| {
        execute(
            &prepared,
            crate::reason::program::prepare_reasoning_input(store).unwrap(),
            &domains,
            budget,
        )
    };
    for (parent, child, forward, reverse, typed) in [
        (
            "JournalEntry",
            "Posting",
            "journalEntryPostings",
            "postingJournalEntry",
            true,
        ),
        (
            "PitchTrajectory",
            "PitchTrajectoryControlPoint",
            "trajectoryControlPoint",
            "controlPointOfTrajectory",
            false,
        ),
    ] {
        let store = inverse_cycle_source(parent, child, forward, reverse, typed);
        let result = execute_source(&store, None).unwrap();
        let bounded = execute_source(&store, Some(512)).unwrap();
        assert_eq!(result.status, crate::seam::BudgetStatus::Ok, "{parent}");
        assert_eq!(bounded.status, crate::seam::BudgetStatus::Ok, "{parent}");
        assert!(
            result.certificates.iter().any(|certificate| {
                matches!(
                    certificate.admission,
                    crate::physical::ChaseAdmission::RestrictedJointlyAcyclic { .. }
                )
            }),
            "{parent}: {:?}",
            result.certificates
        );
        let children = |closure: &ProgramClosure| -> std::collections::BTreeSet<_> {
            closure
                .inferred
                .iter()
                .filter(|row| row.subject == ROOT && row.predicate == format!("{GMEOW}{forward}"))
                .map(|row| row.object.clone())
                .collect()
        };
        let actual = children(&result);
        assert!(actual.len() >= 2, "{parent}: {actual:?}");
        assert_eq!(actual, children(&bounded), "{parent}");
        let facts = |closure: &ProgramClosure| -> std::collections::BTreeSet<_> {
            closure
                .inferred
                .iter()
                .map(|row| {
                    (
                        row.world.clone(),
                        row.subject.clone(),
                        row.predicate.clone(),
                        row.object.clone(),
                    )
                })
                .collect()
        };
        assert_eq!(facts(&result), facts(&bounded), "{parent}");
        let child_keys: std::collections::BTreeSet<_> = actual
            .iter()
            .map(|value| {
                crate::reason::subject_iri(crate::facts::skolemize(value).as_ref()).unwrap()
            })
            .collect();
        assert!(
            result.inferred.iter().any(|row| {
                row.predicate == DIFFERENT
                    && child_keys.contains(&row.subject)
                    && crate::facts::skolemize(&row.object)
                        .as_iri()
                        .is_some_and(|other| {
                            other != row.subject.as_str() && child_keys.contains(other)
                        })
            }),
            "{parent}: no distinct qualified filler pair"
        );
        for subject in child_keys {
            assert!(
                result.inferred.iter().any(|row| {
                    row.subject == subject
                        && row.predicate == format!("{GMEOW}{reverse}")
                        && row.object == TermValue::iri(ROOT)
                }),
                "{parent}: missing inverse for {subject}"
            );
            assert!(
                result.inferred.iter().any(|row| {
                    row.subject == subject
                        && row.predicate == TYPE
                        && row.object == TermValue::iri(format!("{GMEOW}{child}"))
                }),
                "{parent}: missing range type for {subject}"
            );
        }
        assert!(
            result
                .inferred
                .iter()
                .filter(|row| {
                    row.predicate == TYPE
                        && row.object == TermValue::iri(format!("{GMEOW}{parent}"))
                })
                .all(|row| row.subject == ROOT),
            "{parent}: invented another parent"
        );
        let mutant = source(
            store
                .owned_quads()
                .filter(|quad| quad.predicate != "https://blackcatinformatics.ca/logic/inverseOf")
                .collect(),
        );
        let error = match execute_source(&mutant, None) {
            Ok(_) => panic!("{parent}: a genuine cycle must refuse"),
            Err(error) => error,
        };
        assert!(
            error.to_string().contains("NonTerminatingExistential"),
            "{parent}: {error}"
        );
    }
}

#[test]
fn qualified_minimum_and_exact_witnesses_feed_native_consumers_with_actual_premises() {
    for predicate in [MIN, EXACT] {
        let result = run(request(predicate, "2", C), &[(P, SEEN)], Some(100)).unwrap();
        assert_eq!(result.status, crate::seam::BudgetStatus::Ok);
        assert_eq!(fillers(&result, P).len(), 2);
        assert_eq!(fillers(&result, P), fillers(&result, SEEN));
        assert_eq!(result.witnesses.len(), 2);
        for row in result.inferred.iter().filter(|row| {
            row.rule_name
                .as_deref()
                .is_some_and(|name| name.starts_with("dl:minimum-witness:"))
        }) {
            assert_eq!(row.premises.len(), 4);
            assert!(
                row.premises
                    .iter()
                    .any(|(s, p, _)| s == R && p == predicate)
            );
            assert!(
                row.premises
                    .iter()
                    .any(|(s, p, _)| s == R && p == ON_PROPERTY)
            );
            assert!(row.premises.iter().any(|(s, p, _)| s == R && p == ON_CLASS));
            assert!(row.premises.iter().any(|(s, p, _)| s == S && p == TYPE));
        }
        assert!(result.inferred.iter().any(|row| row.predicate == DIFFERENT));
    }
}

#[test]
fn universal_qualifiers_reuse_existing_resources_without_requiring_type_evidence() {
    const EXISTING: &str = "urn:minimum:existing";
    for class in [
        "https://blackcatinformatics.ca/logic/Thing",
        "http://www.w3.org/2002/07/owl#Thing",
    ] {
        let mut rows = request(MIN, "1", class);
        rows.push(fact(S, P, EXISTING));
        let result = run(rows, &[(P, SEEN)], Some(100)).unwrap();
        assert_eq!(result.status, crate::seam::BudgetStatus::Ok);
        assert!(result.witnesses.is_empty(), "universal qualifier {class}");
        assert_eq!(
            fillers(&result, P),
            [TermValue::iri(EXISTING)].into_iter().collect()
        );
        assert_eq!(fillers(&result, P), fillers(&result, SEEN));
        assert!(result.inferred.iter().any(|row| {
            row.subject == R && row.predicate == ON_CLASS && row.object == TermValue::iri(class)
        }));
    }
}

#[test]
fn a_nonuniversal_qualifier_still_requires_explicit_member_evidence() {
    for class in [C, "urn:minimum:Thing"] {
        let mut rows = request(MIN, "1", class);
        rows.push(fact(S, P, "urn:minimum:existing"));
        let result = run(rows, &[(P, SEEN)], Some(100)).unwrap();
        assert_eq!(result.status, crate::seam::BudgetStatus::Ok);
        assert_eq!(result.witnesses.len(), 1);
        assert_eq!(fillers(&result, P).len(), 2);
        assert_eq!(fillers(&result, P), fillers(&result, SEEN));
        assert!(result.inferred.iter().any(|row| {
            row.predicate == TYPE && row.object == TermValue::iri(class) && !row.is_edb
        }));
    }
}

#[test]
fn a_complete_distinct_subset_blocks_invention_after_a_failed_greedy_prefix() {
    let mut rows = request(MIN, "2", C);
    for value in ["urn:minimum:a", "urn:minimum:b", "urn:minimum:c"] {
        rows.extend([fact(S, P, value), fact(value, TYPE, C)]);
    }
    rows.push(fact("urn:minimum:c", DIFFERENT, "urn:minimum:b"));
    let result = run(rows, &[(P, SEEN)], Some(100)).unwrap();
    assert_eq!(result.status, crate::seam::BudgetStatus::Ok);
    assert!(
        result.witnesses.is_empty(),
        "the reverse-only b/c pair satisfies the lower bound"
    );
    assert_eq!(fillers(&result, SEEN).len(), 3);
}

#[test]
fn late_restriction_fields_activate_the_witness_family_in_the_same_fixed_point() {
    let mut rows = request(MIN, "2", C);
    for row in &mut rows {
        row.predicate = match row.predicate.as_str() {
            ON_PROPERTY => "urn:minimum:property-seed",
            ON_CLASS => "urn:minimum:class-seed",
            MIN => "urn:minimum:count-seed",
            _ => continue,
        }
        .to_owned();
    }
    let result = run(
        rows,
        &[
            ("urn:minimum:property-seed", ON_PROPERTY),
            ("urn:minimum:class-seed", ON_CLASS),
            ("urn:minimum:count-seed", MIN),
            (P, SEEN),
        ],
        Some(100),
    )
    .unwrap();
    assert_eq!(result.status, crate::seam::BudgetStatus::Ok);
    assert_eq!(fillers(&result, SEEN).len(), 2);
}

#[test]
fn witness_identity_retains_the_world_even_for_identical_source_terms() {
    let mut rows = Vec::new();
    for world in ["urn:minimum:world-a", "urn:minimum:world-b"] {
        for row in request(MIN, "1", C) {
            rows.push(row.in_graph(RdfTerm::iri(world)));
        }
    }
    let result = run(rows, &[(P, SEEN)], Some(100)).unwrap();
    assert_eq!(result.status, crate::seam::BudgetStatus::Ok);
    let witnesses = fillers(&result, SEEN);
    assert_eq!(
        witnesses.len(),
        2,
        "separate standpoints cannot share one witness identity"
    );
    assert_eq!(result.witnesses.len(), 2);
}

#[test]
fn a_huge_count_withholds_before_allocating_witnesses_or_a_quadratic_head() {
    let result = run(
        // The native XSD integer value representation is signed i128. Its largest
        // admitted count still overflows a naive quadratic u128 head calculation.
        request(MIN, &i128::MAX.to_string(), C),
        &[(P, SEEN)],
        Some(100),
    )
    .unwrap();
    assert_eq!(result.status, crate::seam::BudgetStatus::Exhausted);
    assert!(result.witnesses.is_empty());
    assert!(fillers(&result, P).is_empty());
    assert!(!result.frontier.saturated_preds.contains(P));
}

#[test]
fn cyclic_witnesses_withhold_without_publishing_a_model_only_self_loop() {
    let result = run(request(MIN, "1", R), &[(P, SEEN)], Some(12)).unwrap();
    assert_eq!(result.status, crate::seam::BudgetStatus::Exhausted);
    assert!(
        result
            .inferred
            .iter()
            .filter(|row| row.predicate == P)
            .all(|row| row.object != TermValue::iri(&row.subject))
    );
    assert!(!result.frontier.saturated_preds.contains(P));
}

#[test]
fn finite_object_witnesses_receive_source_bound_unbounded_admission() {
    let result = run(request(MIN, "2", C), &[(P, SEEN)], None).unwrap();
    assert_eq!(result.status, crate::seam::BudgetStatus::Ok);
    assert_eq!(fillers(&result, SEEN).len(), 2);
    assert!(!result.certificates.is_empty());
    assert_ne!(result.input_contract, [0; 32]);
    assert!(
        result
            .certificates
            .iter()
            .all(|certificate| certificate.admission.admits_native())
    );
    assert!(
        result
            .certificates
            .iter()
            .all(|certificate| certificate.input_contract == result.input_contract)
    );
}

#[test]
fn cached_finite_admission_cannot_authorize_a_cyclic_definition_with_the_same_abstract_columns() {
    let prepared = crate::program_analysis::prepare_program(&copying(&[(P, SEEN)])).unwrap();
    let finite = source(request(MIN, "2", C));
    let cyclic = source(request(MIN, "2", R));
    let first = execute(
        &prepared,
        crate::reason::program::prepare_reasoning_input(&finite).unwrap(),
        &crate::physical::SelectedDomains::new([]).unwrap(),
        None,
    )
    .unwrap();
    assert!(
        execute(
            &prepared,
            crate::reason::program::prepare_reasoning_input(&cyclic).unwrap(),
            &crate::physical::SelectedDomains::new([]).unwrap(),
            None
        )
        .is_err()
    );
    let again = execute(
        &prepared,
        crate::reason::program::prepare_reasoning_input(&finite).unwrap(),
        &crate::physical::SelectedDomains::new([]).unwrap(),
        None,
    )
    .unwrap();
    assert_eq!(first.certificates, again.certificates);
    assert_eq!(fillers(&first, SEEN), fillers(&again, SEEN));
}

#[test]
fn every_immutable_definition_binding_participates_and_mutable_fields_are_not_frozen() {
    let mut ambiguous = request(MIN, "1", C);
    ambiguous.push(fact(R, ON_CLASS, R));
    assert!(run(ambiguous, &[(P, SEEN)], None).is_err());

    let mut mutable = request(MIN, "1", C);
    mutable.push(fact(R, "urn:minimum:class-seed", R));
    assert!(
        run(
            mutable,
            &[("urn:minimum:class-seed", ON_CLASS), (P, SEEN)],
            None
        )
        .is_err()
    );
}

#[test]
fn static_inheritance_can_activate_a_finite_witness_chain_without_a_runtime_budget() {
    let mut rows = request(MIN, "1", C);
    rows.retain(|row| row.predicate != TYPE);
    rows.extend([
        fact(S, TYPE, "urn:minimum:subclass"),
        fact(
            "urn:minimum:subclass",
            "https://blackcatinformatics.ca/logic/subClassOf",
            R,
        ),
    ]);
    let result = run(rows, &[(P, SEEN)], None).unwrap();
    assert_eq!(result.status, crate::seam::BudgetStatus::Ok);
    assert_eq!(fillers(&result, SEEN).len(), 1);
}

#[test]
fn unqualified_object_and_some_value_obligations_share_the_witness_pipeline() {
    const OBJECT_PROPERTY: &str = "http://www.w3.org/2002/07/owl#ObjectProperty";
    for predicate in [
        "http://www.w3.org/2002/07/owl#minCardinality",
        "http://www.w3.org/2002/07/owl#cardinality",
    ] {
        let mut rows = request(predicate, "2", C);
        rows.retain(|row| row.predicate != ON_CLASS);
        rows.push(fact(P, TYPE, OBJECT_PROPERTY));
        let result = run(rows, &[(P, SEEN)], Some(100)).unwrap();
        assert_eq!(fillers(&result, SEEN).len(), 2);
    }
    let result = run(
        vec![
            fact(R, ON_PROPERTY, P),
            fact(S, TYPE, R),
            fact(P, TYPE, OBJECT_PROPERTY),
            fact(R, "http://www.w3.org/2002/07/owl#someValuesFrom", C),
        ],
        &[(P, SEEN)],
        Some(100),
    )
    .unwrap();
    assert_eq!(fillers(&result, SEEN).len(), 1);
}

#[test]
fn universal_object_qualification_accepts_existing_resources_without_invented_membership() {
    let mut rows = request(MIN, "1", "http://www.w3.org/2002/07/owl#Thing");
    rows.push(fact(S, P, "urn:minimum:existing"));
    let result = run(rows, &[(P, SEEN)], Some(100)).unwrap();
    assert!(result.witnesses.is_empty());
    assert_eq!(fillers(&result, SEEN).len(), 1);
}

#[test]
fn an_unfinished_distinct_subset_probe_never_authorizes_invention() {
    // Eight pairs of indistinguishable resources: every cross-pair inequality is
    // present, but no nine-clique exists. Searching its subsets exceeds the small
    // traversal budget even though nine new witnesses would fit its row ceiling.
    let mut rows = request(MIN, "9", C);
    let values: Vec<_> = (0..16)
        .map(|index| format!("urn:minimum:value:{index:02}"))
        .collect();
    for (index, value) in values.iter().enumerate() {
        rows.extend([fact(S, P, value), fact(value, TYPE, C)]);
        for (prior, other) in values[..index].iter().enumerate() {
            if prior / 2 != index / 2 {
                rows.push(fact(other, DIFFERENT, value));
            }
        }
    }
    let limited = run(rows.clone(), &[(P, SEEN)], Some(64)).unwrap();
    assert_eq!(limited.status, crate::seam::BudgetStatus::Exhausted);
    assert!(limited.witnesses.is_empty());
    assert!(!limited.frontier.saturated_preds.contains(P));
    let complete = run(rows, &[(P, SEEN)], Some(100_000)).unwrap();
    assert_eq!(complete.status, crate::seam::BudgetStatus::Ok);
    assert_eq!(complete.witnesses.len(), 9);
}

#[test]
fn recursion_requiring_three_distinct_siblings_cannot_hide_in_a_two_ordinal_analysis() {
    let atom = |predicate: &str, left: &str, right: Term| {
        Formula::atom(
            Term::iri(predicate).unwrap(),
            vec![Term::var(left).unwrap(), right],
        )
        .unwrap()
    };
    let body = Formula::And(vec![
        atom(DIFFERENT, "a", Term::var("b").unwrap()),
        atom(DIFFERENT, "b", Term::var("c").unwrap()),
        atom(DIFFERENT, "a", Term::var("c").unwrap()),
    ]);
    let program = copying(&[]).with_formulas(vec![Formula::Forall {
        vars: vec!["a".into(), "b".into(), "c".into()],
        body: Box::new(Formula::Implies(
            Box::new(body),
            Box::new(atom(TYPE, "a", Term::iri(R).unwrap())),
        )),
    }]);
    let prepared = crate::program_analysis::prepare_program(&program).unwrap();
    let source = source(request(MIN, "3", C));
    assert!(
        execute(
            &prepared,
            crate::reason::program::prepare_reasoning_input(&source).unwrap(),
            &crate::physical::SelectedDomains::new([]).unwrap(),
            None
        )
        .is_err()
    );
    let bounded = execute(
        &prepared,
        crate::reason::program::prepare_reasoning_input(&source).unwrap(),
        &crate::physical::SelectedDomains::new([]).unwrap(),
        Some(100),
    )
    .unwrap();
    assert_eq!(bounded.status, crate::seam::BudgetStatus::Exhausted);
    assert!(!bounded.frontier.saturated_preds.contains(P));
}

#[test]
fn an_existing_existential_witness_does_not_materialize_the_rest_of_its_relation() {
    let mut rows = request(MIN, "1", C);
    for index in 0..256 {
        let value = format!("urn:minimum:existing:{index}");
        rows.extend([fact(S, P, &value), fact(&value, TYPE, C)]);
    }
    let result = run(rows, &[], Some(8)).unwrap();
    assert_eq!(result.status, crate::seam::BudgetStatus::Ok);
    assert!(result.witnesses.is_empty());
}

#[test]
fn mutable_selector_rows_past_the_analysis_bound_leave_the_input_certificate_decidable() {
    // Thousands of membership rows are input-scale data, not schema: the
    // certificate's join never reads a mutable relation, so they cannot exhaust
    // the bounded analysis of the proved-immutable schema rows.
    let mut rows = request(MIN, "2", C);
    rows.extend((0..4_200).map(|index| fact(&format!("urn:minimum:pad:{index}"), TYPE, SEEN)));
    let result = run(rows, &[(P, SEEN)], None).unwrap();
    assert_eq!(result.status, crate::seam::BudgetStatus::Ok);
    assert_eq!(fillers(&result, P).len(), 2);
    assert_eq!(fillers(&result, P), fillers(&result, SEEN));
}

#[test]
#[ignore = "heavy: 262,145 selector rows take about 22 s in the engine; runs in make maint-rust-heavy and by hand on a change to admission.rs or MAX_BINDINGS"]
fn immutable_selector_rows_past_the_analysis_bound_name_the_undecided_certificate() {
    // Schema rows past the bound leave the input certificate undecided. The
    // source-independent certificate refuses the minimum laws alone, and the
    // refusal says the input-specific certificate was not attempted and why.
    // One row past the 2^18-row analysis bound (the request adds one more).
    const PAST_BOUND: usize = (1 << 18) + 1;
    let mut rows = request(MIN, "2", C);
    rows.extend(
        (0..PAST_BOUND)
            .map(|index| fact(&format!("urn:minimum:restriction:{index}"), ON_PROPERTY, P)),
    );
    let Err(error) = run(rows, &[(P, SEEN)], None) else {
        panic!("an undecided input certificate must not admit the minimum laws");
    };
    // The bound is its own channel of the refusal, never one more per-rule reason.
    let refusal = error
        .downcast_ref::<crate::error::NativeRefusal>()
        .expect("a typed refusal")
        .clone();
    assert_eq!(refusal.bounds.len(), 1, "{refusal:?}");
    assert!(
        refusal
            .gaps
            .iter()
            .all(|gap| !gap.contains("input-specific termination certificate")),
        "{refusal:?}"
    );
    let error = error.to_string();
    assert!(
        error.contains("input-specific termination certificate not decided"),
        "{error}"
    );
    assert!(error.contains("proved-immutable selector rows"), "{error}");
    assert!(error.contains("262144-row"), "{error}");
    let heaviest = format!("heaviest: {ON_PROPERTY}={}", PAST_BOUND + 1);
    assert!(
        error.contains(&heaviest),
        "the refusal names the heaviest immutable predicate: {error}"
    );
}

#[test]
fn a_schema_past_the_former_row_bound_still_reaches_its_input_certificate() {
    // Production schemas carry thousands of restriction descriptors. Fifteen hundred
    // qualified-minimum restrictions (4,500 immutable rows, past the former 4,096-row
    // bound) are analysed exactly and certify; only the one restriction with a member
    // mints witnesses.
    let mut rows = request(MIN, "2", C);
    for index in 0..1_500 {
        let restriction = format!("urn:minimum:schema-restriction:{index}");
        rows.extend([
            fact(
                &restriction,
                ON_PROPERTY,
                &format!("urn:minimum:schema-property:{index}"),
            ),
            fact(&restriction, ON_CLASS, C),
            RdfQuad::new(
                RdfTerm::iri(&restriction),
                MIN,
                RdfTerm::Literal(RdfLiteral::typed(
                    "1",
                    "http://www.w3.org/2001/XMLSchema#integer",
                )),
            ),
        ]);
    }
    let result = run(rows, &[(P, SEEN)], None).unwrap();
    assert_eq!(result.status, crate::seam::BudgetStatus::Ok);
    assert_eq!(fillers(&result, P).len(), 2);
    assert_eq!(result.witnesses.len(), 2);
}

#[test]
fn one_universal_qualifier_in_both_spellings_is_one_qualifier() {
    // A projected view restates `logic:onClass logic:Thing` as `owl:onClass owl:Thing`.
    // The qualified count reads both spellings of its field; they name one qualifier,
    // so admission completes instead of withholding every completed read.
    const OWL_ON_CLASS: &str = "http://www.w3.org/2002/07/owl#onClass";
    const EXISTING: &str = "urn:minimum:existing";
    let mut rows = request(MIN, "1", "https://blackcatinformatics.ca/logic/Thing");
    rows.push(fact(R, OWL_ON_CLASS, "http://www.w3.org/2002/07/owl#Thing"));
    rows.push(fact(S, P, EXISTING));
    let result = run(rows, &[(P, SEEN)], Some(100)).unwrap();
    assert_eq!(
        result.native_status,
        crate::reason::refute::native::NativeClosureStatus::Completed
    );
    assert!(result.witnesses.is_empty());
    assert_eq!(
        fillers(&result, P),
        [TermValue::iri(EXISTING)].into_iter().collect()
    );
}

#[test]
fn two_distinct_qualifiers_still_obstruct_a_qualified_count() {
    // Spelling aliases collapse; genuinely different qualifiers do not.
    const OWL_ON_CLASS: &str = "http://www.w3.org/2002/07/owl#onClass";
    let mut rows = request(MIN, "1", C);
    rows.push(fact(R, OWL_ON_CLASS, "urn:minimum:other"));
    let result = run(rows, &[(P, SEEN)], Some(100)).unwrap();
    assert!(matches!(
        result.native_status,
        crate::reason::refute::native::NativeClosureStatus::Blocked { .. }
    ));
}

/// Inert copy rules whose bodies no statement matches, enough that the joint template's
/// retained metadata passes the cacheable bound.
fn inert_padding(rules: usize) -> Vec<Formula> {
    let atom = |predicate: String| {
        Formula::atom(
            Term::iri(&predicate).unwrap(),
            vec![Term::var("x").unwrap(), Term::var("y").unwrap()],
        )
        .unwrap()
    };
    (0..rules)
        .map(|index| Formula::Forall {
            vars: vec!["x".to_owned(), "y".to_owned()],
            body: Box::new(Formula::Implies(
                Box::new(atom(format!("urn:minimum:pad:from:{index}"))),
                Box::new(atom(format!("urn:minimum:pad:to:{index}"))),
            )),
        })
        .collect()
}

/// How many inert rules the padded programs carry: past the 1 MiB template bound.
const PADDING: usize = 700;

/// The padding alone must pass the cacheable bound, or a padded fixture would protect
/// nothing: the template the run builds also carries the program's own rules.
fn assert_padding_passes_the_cacheable_bound(padding: usize) {
    let program =
        LogicProgram::new(vec![], vec![], vec![], None).with_formulas(inert_padding(padding));
    let prepared = crate::program_analysis::prepare_program(&program).unwrap();
    let template = crate::physical::JointTemplate::with_sources(
        &prepared.rules,
        &prepared.existential_rules,
        &[],
        crate::native_semantics::SemanticVocabulary::Exact,
        &[],
        None,
        &crate::physical::SelectedDomains::new([]).unwrap(),
    )
    .unwrap();
    assert!(
        !template.cacheable(),
        "{padding} inert rules no longer pass the cacheable bound; raise PADDING"
    );
}

fn run_formulas(
    rows: Vec<RdfQuad>,
    formulas: Vec<Formula>,
    budget: Option<u64>,
) -> gmeow_errors::Result<ProgramClosure> {
    let program = LogicProgram::new(vec![], vec![], vec![], None).with_formulas(formulas);
    let prepared = crate::program_analysis::prepare_program(&program)?;
    execute(
        &prepared,
        crate::reason::program::prepare_reasoning_input(&source(rows)).unwrap(),
        &crate::physical::SelectedDomains::new([]).unwrap(),
        budget,
    )
}

#[test]
fn a_program_padded_past_the_cacheable_bound_is_certified_and_runs() {
    // The template's size decides only whether it is cached, never whether the
    // input-specific termination certificate is tried. The minimum laws certify only
    // that way, so padding them with inert rules must not turn a decided program into a
    // refusal.
    assert_padding_passes_the_cacheable_bound(PADDING);
    let result = run_formulas(
        request(MIN, "2", C),
        inert_padding(PADDING)
            .into_iter()
            .chain(copying(&[(P, SEEN)]).formulas.iter().cloned())
            .collect(),
        None,
    )
    .unwrap();
    assert_eq!(result.status, crate::seam::BudgetStatus::Ok);
    assert_eq!(fillers(&result, P).len(), 2);
    assert_eq!(fillers(&result, P), fillers(&result, SEEN));
}

/// `law(vars, body, head)`: the universal closure of `body -> head`.
fn law(vars: &[&str], body: Formula, head: Formula) -> Formula {
    Formula::Forall {
        vars: vars.iter().map(|var| (*var).to_owned()).collect(),
        body: Box::new(Formula::Implies(Box::new(body), Box::new(head))),
    }
}

/// A predication whose arguments are variables (`?name`) or IRIs.
fn relation(predicate: &str, arguments: &[&str]) -> Formula {
    Formula::atom(
        Term::iri(predicate).unwrap(),
        arguments
            .iter()
            .map(|argument| match argument.strip_prefix('?') {
                Some(name) => Term::var(name).unwrap(),
                None => Term::iri(*argument).unwrap(),
            })
            .collect(),
    )
    .unwrap()
}

fn exists(vars: &[&str], body: Formula) -> Formula {
    Formula::Exists {
        vars: vars.iter().map(|var| (*var).to_owned()).collect(),
        body: Box::new(body),
    }
}

/// Every refusal of a genuine value-invention cycle names the offending rule by its
/// compiler-produced identity and the relations it writes, padded or not.
fn assert_cycle_refusal_names_its_rules(laws: Vec<Formula>, relations: &[&str]) {
    assert_padding_passes_the_cacheable_bound(PADDING);
    for padding in [0, PADDING] {
        let formulas: Vec<Formula> = laws.iter().cloned().chain(inert_padding(padding)).collect();
        let error = run_formulas(vec![fact(S, TYPE, SRC)], formulas, None)
            .err()
            .expect("a genuine existential cycle has no termination certificate");
        let refusal = error
            .downcast_ref::<crate::error::NativeRefusal>()
            .unwrap_or_else(|| panic!("the refusal is typed: {error}"));
        assert!(
            refusal.reason.contains("NonTerminatingExistential"),
            "{refusal:?}"
        );
        let named = refusal
            .gaps
            .iter()
            .filter(|gap| gap.contains("formula-existential/"))
            .collect::<Vec<_>>();
        assert!(!named.is_empty(), "padding {padding}: {refusal:?}");
        for relation in relations {
            assert!(
                named
                    .iter()
                    .any(|gap| gap.contains(&format!("<{relation}>"))),
                "padding {padding}: the cycle's relation {relation} is named: {refusal:?}"
            );
        }
        for gap in &named {
            let list = gap
                .split("head relations [")
                .nth(1)
                .and_then(|rest| rest.split(']').next())
                .unwrap_or_default();
            assert!(
                !list.contains("naryArg") && !list.contains("/instanceOf>"),
                "head relations never name the reified encoding: {gap}"
            );
        }
        assert!(
            refusal.gaps.len() <= 20,
            "the reasons stay bounded in number: {refusal:?}"
        );
    }
}

#[test]
fn a_direct_existential_cycle_stays_refused_and_names_its_rule() {
    // Src(a) -> exists y. Src(y) and rel(a, y)
    assert_cycle_refusal_names_its_rules(
        vec![law(
            &["a"],
            relation(TYPE, &["?a", SRC]),
            exists(
                &["y"],
                Formula::And(vec![
                    relation(TYPE, &["?y", SRC]),
                    relation("urn:minimum:rel", &["?a", "?y"]),
                ]),
            ),
        )],
        &[SRC, "urn:minimum:rel"],
    );
}

#[test]
fn an_existential_cycle_through_an_nary_argument_stays_refused_and_names_its_rules() {
    // Src(a) -> r(a, a, a);  r(a, b, c) -> exists y. p(b, y);  p(b, y) -> r(y, y, y)
    assert_cycle_refusal_names_its_rules(
        vec![
            law(
                &["a"],
                relation(TYPE, &["?a", SRC]),
                relation("urn:minimum:r", &["?a", "?a", "?a"]),
            ),
            law(
                &["a", "b", "c"],
                relation("urn:minimum:r", &["?a", "?b", "?c"]),
                exists(&["y"], relation("urn:minimum:p", &["?b", "?y"])),
            ),
            law(
                &["b", "y"],
                relation("urn:minimum:p", &["?b", "?y"]),
                relation("urn:minimum:r", &["?y", "?y", "?y"]),
            ),
        ],
        &["urn:minimum:p"],
    );
}

#[test]
fn a_cycle_through_a_reified_nary_head_names_the_relation_not_its_encoding() {
    // r(a, b, c) -> exists y. r(b, y, c): the head is a reified ternary tuple, so the
    // refusal reports the relation `r`, never `instanceOf` and `naryArg0..`.
    assert_cycle_refusal_names_its_rules(
        vec![
            law(
                &["a"],
                relation(TYPE, &["?a", SRC]),
                relation("urn:minimum:r", &["?a", "?a", "?a"]),
            ),
            law(
                &["a", "b", "c"],
                relation("urn:minimum:r", &["?a", "?b", "?c"]),
                exists(&["y"], relation("urn:minimum:r", &["?b", "?y", "?c"])),
            ),
        ],
        &["urn:minimum:r"],
    );
}
