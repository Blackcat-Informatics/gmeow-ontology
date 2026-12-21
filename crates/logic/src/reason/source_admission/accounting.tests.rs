// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The accounting tables, exercised through the production source-admission entries
//! over tiny owned Turtle sources. Nothing here reads a repository corpus.

use super::*;
use crate::physical::{DomainProfile, LogicalGraph, SelectedDomains, SelectedLogicalWorld};
use crate::query_ir::Budget;
use crate::reason::{
    NativeSourceAdmission, prepare_selected_source_proof, prepare_selected_theory_input,
    reason_admitted_theory_within,
};
use gmeow_logic_compile::frontend::{PreparedLogicSource, SourceSelection};
use gmeow_logic_compile::ir::TheorySelection;
use gmeow_logic_compile::source_inventory::SourceInventory;

const PREFIXES: &str = r#"@prefix logic: <https://blackcatinformatics.ca/logic/> .
@prefix ex:    <https://example.org/accounting/> .
"#;

const UNBOUNDED: Budget = Budget {
    max_answers: None,
    max_steps: None,
};

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Consistent,
    Inconsistent,
    NotDecided,
}

/// The verdict `gmeow prove` derives from the native leg: a clash is inconsistent, a
/// completed clash-free closure whose every unit is accounted is consistent, and
/// anything else, including an engine refusal, is not decided.
fn verdict(body: &str) -> Verdict {
    verdict_selecting(body, &TheorySelection::top_level_only())
}

/// The verdict of the theory formed by composing the named module of the source.
fn verdict_in_module(body: &str) -> Verdict {
    verdict_selecting(
        body,
        &TheorySelection::composed_modules(["https://example.org/accounting/Theory".to_owned()])
            .expect("an absolute module root"),
    )
}

fn verdict_selecting(body: &str, request: &TheorySelection) -> Verdict {
    let dataset =
        purrdf::parse_dataset(format!("{PREFIXES}{body}").as_bytes(), "text/turtle", None)
            .expect("the owned source is valid Turtle");
    verdict_over(&dataset, request)
}

fn verdict_over(dataset: &purrdf::RdfDataset, request: &TheorySelection) -> Verdict {
    reason_over(dataset, request).0
}

/// The verdict and the n-ary atoms the native closure holds, as `(relation, arguments)`.
fn reason_over(
    dataset: &purrdf::RdfDataset,
    request: &TheorySelection,
) -> (Verdict, std::collections::BTreeSet<(String, Vec<String>)>) {
    let theory = PreparedLogicSource::new(dataset)
        .expect("the owned source prepares")
        .into_compiled(None)
        .expect("the owned source compiles");
    let inventory = SourceInventory::new(&theory, SourceSelection::all_classical_roots(&theory));
    let selection = inventory
        .resolve_theory_selection(request)
        .expect("selected source resolution");
    let (input, ingress) =
        prepare_selected_theory_input(&inventory, &LogicalGraph::Default, &selection)
            .expect("claim ingress");
    let selected =
        prepare_selected_source_proof(&inventory, &ingress).expect("selected source lowering");
    let mut admission =
        NativeSourceAdmission::inspect_selected(&inventory, ingress.resolved_selection())
            .expect("source admission");
    let domains = SelectedDomains::new([SelectedLogicalWorld::new(
        LogicalGraph::Default,
        DomainProfile::NonemptyObjectDomainV1,
        "urn:accounting:test-authority".to_owned(),
        *input.ingress_contract(),
    )
    .expect("the default world is selectable")])
    .expect("one selected world");
    let result = match reason_admitted_theory_within(
        &mut admission,
        &selected,
        input,
        &domains,
        &ingress,
        &UNBOUNDED,
    ) {
        Ok(result) => result,
        Err(error)
            if error
                .downcast_ref::<crate::error::NativeRefusal>()
                .is_some() =>
        {
            return (Verdict::NotDecided, Default::default());
        }
        Err(error) => panic!("the native engine failed to execute: {error}"),
    };
    let derived = nary_atoms(result.inferred());
    let verdict = if !result.native_verdict().expect("native verdict").consistent {
        Verdict::Inconsistent
    } else if admission
        .complete_for(&result)
        .expect("completion of the live result")
        && admission.drops().next().is_none()
    {
        Verdict::Consistent
    } else {
        Verdict::NotDecided
    };
    (verdict, derived)
}

/// The n-ary atoms of a closure: each reifier node is one atom, its relation and its ordered
/// arguments read from `logic:instanceOf` and `logic:naryArg<N>`.
fn nary_atoms(
    inferred: &[crate::reason::InferredAxiom],
) -> std::collections::BTreeSet<(String, Vec<String>)> {
    let mut nodes: std::collections::BTreeMap<
        &str,
        (Option<String>, std::collections::BTreeMap<usize, String>),
    > = std::collections::BTreeMap::new();
    for axiom in inferred {
        let purrdf::TermValue::Iri(object) = &axiom.object else {
            continue;
        };
        let entry = nodes.entry(&axiom.subject).or_default();
        if axiom.predicate.ends_with("/logic/instanceOf") {
            entry.0 = Some(object.to_string());
        } else if let Some(index) = axiom.predicate.rsplit_once("/logic/naryArg") {
            entry.1.insert(
                index.1.parse().expect("an argument index"),
                object.to_string(),
            );
        }
    }
    nodes
        .into_values()
        .filter_map(|(relation, args)| {
            let name = |iri: String| iri.rsplit('/').next().unwrap_or_default().to_owned();
            Some((name(relation?), args.into_values().map(name).collect()))
        })
        .collect()
}

fn local(iri: &str) -> &str {
    iri.rsplit(['/', '#']).next().expect("a split has a tail")
}

/// A theory using one table entry in an accounted position beside ordinary
/// neighbours, and the further statements that contradict it.
struct Scenario {
    neighbour: String,
    conflict: String,
}

/// Whether the entry's own law text says it has no law to contradict.
fn lawless(law: &str) -> bool {
    law.contains("without a law")
}

/// The statements that contradict a property characteristic, keyed by the
/// lower-cased local name of its sort. A characteristic that only conflicts through
/// a second one has that second characteristic declared beside the conflict.
fn characteristic_conflict(sort: &str) -> Option<&'static str> {
    Some(match sort {
        "transitiveproperty" => {
            "ex:p logic:instanceOf logic:irreflexiveProperty . ex:x ex:p ex:y . ex:y ex:p ex:x ."
        }
        "symmetricproperty" => "ex:p logic:instanceOf logic:asymmetricProperty . ex:x ex:p ex:y .",
        "irreflexiveproperty" => "ex:x ex:p ex:x .",
        "asymmetricproperty" => "ex:x ex:p ex:y . ex:y ex:p ex:x .",
        "functionalproperty" => "ex:x ex:p ex:y . ex:x ex:p ex:z . ex:y logic:differentFrom ex:z .",
        "inversefunctionalproperty" => {
            "ex:y ex:p ex:x . ex:z ex:p ex:x . ex:y logic:differentFrom ex:z ."
        }
        _ => return None,
    })
}

/// The scenario for one membership marker that has a law.
fn marker_scenario(marker: &str) -> Scenario {
    let sort = local(marker).to_ascii_lowercase();
    if let Some(conflict) = characteristic_conflict(&sort) {
        return Scenario {
            neighbour: format!("ex:p logic:instanceOf <{marker}> ."),
            conflict: conflict.to_owned(),
        };
    }
    if sort == "nothing" {
        return Scenario {
            neighbour: "ex:x logic:instanceOf ex:A .".to_owned(),
            conflict: format!("ex:x logic:instanceOf <{marker}> ."),
        };
    }
    Scenario {
        neighbour: format!("ex:x logic:instanceOf <{marker}> ."),
        conflict: format!("<{marker}> logic:disjointWith ex:B . ex:x logic:instanceOf ex:B ."),
    }
}

/// The scenario for one characteristic record sort.
fn record_scenario(sort: &str) -> Scenario {
    let conflict = characteristic_conflict(&local(sort).to_ascii_lowercase())
        .expect("every characteristic record sort has a conflict");
    Scenario {
        neighbour: format!(
            "ex:record logic:characterizes ex:p ; logic:characteristicSort <{sort}> ."
        ),
        conflict: conflict.to_owned(),
    }
}

/// The scenario for one predicate entry that has a law, written with its full IRI.
fn predicate_scenario(predicate: &str) -> Scenario {
    let p = format!("<{predicate}>");
    let disjoint_class = "ex:B logic:disjointWith ex:C . ex:x logic:instanceOf ex:C .";
    let asymmetric = "ex:q logic:instanceOf logic:asymmetricProperty . ex:y ex:q ex:x .";
    let (neighbour, conflict) = match local(predicate) {
        "type" | "instanceOf" => (
            format!("ex:x {p} ex:A ."),
            "ex:A logic:disjointWith ex:B . ex:x logic:instanceOf ex:B .",
        ),
        "subClassOf" | "equivalentClass" => (
            format!("ex:A {p} ex:B . ex:x logic:instanceOf ex:A ."),
            disjoint_class,
        ),
        "disjointWith" => (
            format!("ex:A {p} ex:B . ex:x logic:instanceOf ex:A ."),
            "ex:x logic:instanceOf ex:B .",
        ),
        "subPropertyOf" | "equivalentProperty" => {
            (format!("ex:p {p} ex:q . ex:x ex:p ex:y ."), asymmetric)
        }
        "inverseOf" => (
            format!("ex:p {p} ex:q . ex:x ex:p ex:y ."),
            "ex:p logic:instanceOf logic:asymmetricProperty . ex:x ex:q ex:y .",
        ),
        "domain" => (
            format!("ex:p {p} ex:A . ex:x ex:p ex:y ."),
            "ex:A logic:disjointWith ex:B . ex:x logic:instanceOf ex:B .",
        ),
        "range" => (
            format!("ex:p {p} ex:A . ex:x ex:p ex:y ."),
            "ex:A logic:disjointWith ex:B . ex:y logic:instanceOf ex:B .",
        ),
        "sameAs" => (
            format!("ex:x {p} ex:x ."),
            "ex:x logic:differentFrom ex:x .",
        ),
        "differentFrom" => (format!("ex:x {p} ex:y ."), "ex:x logic:sameAs ex:y ."),
        other => panic!(
            "accounted predicate {other} has no conflicting-neighbour scenario; add one, or give the entry the law text `without a law`"
        ),
    };
    Scenario {
        neighbour,
        conflict: conflict.to_owned(),
    }
}

/// PROTECTS: a completed native closure is never `consistent` for a theory that
/// contradicts an entry of the accounting tables. Every entry that has a law is
/// used in an accounted position beside ordinary neighbours, and a deliberately
/// conflicting neighbour then makes the verdict anything but `consistent`. An
/// entry whose own law text says it has no law is exempt: nothing can contradict it.
#[test]
fn a_conflicting_neighbour_is_never_consistent_for_any_accounting_entry() {
    let scenarios: Vec<(&str, Scenario)> = ACCOUNTED_PREDICATES
        .iter()
        .filter(|(_, _, law)| !lawless(law))
        .map(|(predicate, _, _)| (*predicate, predicate_scenario(predicate)))
        .chain(
            ACCOUNTED_MARKERS
                .iter()
                .filter(|(_, law)| !lawless(law))
                .map(|(marker, _)| (*marker, marker_scenario(marker))),
        )
        .chain(
            ACCOUNTED_CHARACTERISTIC_RECORDS
                .iter()
                .map(|(sort, _)| (*sort, record_scenario(sort))),
        )
        .collect();
    assert!(!scenarios.is_empty());
    for (entry, scenario) in scenarios {
        assert_ne!(
            verdict(&scenario.neighbour),
            Verdict::Inconsistent,
            "{entry}: the neighbour alone must not already be contradictory\n{}",
            scenario.neighbour
        );
        let conflicted = format!("{}\n{}", scenario.neighbour, scenario.conflict);
        assert_ne!(
            verdict(&conflicted),
            Verdict::Consistent,
            "{entry}: a conflicting neighbour must not end consistent\n{conflicted}"
        );
    }
}

fn distinct_formula(left: &str, right: &str) -> String {
    format!(
        "ex:Theory a logic:Module ; logic:hasFormula ex:f .
         ex:f a logic:Formula ; logic:relation logic:termDistinct ; logic:argument ex:t0, ex:t1 .
         ex:t0 logic:termIndex 0 ; logic:termIri {left} .
         ex:t1 logic:termIndex 1 ; logic:termIri {right} ."
    )
}

/// PROTECTS: a standalone top-level ground `logic:termDistinct` formula is an asserted
/// non-identity of its two terms. Alone it is consistent and leaves no unread formula; beside a
/// derived sameness of the same two terms, or over one term twice, it is inconsistent.
#[test]
fn a_ground_term_distinct_formula_is_read_as_an_asserted_non_identity() {
    assert_eq!(
        verdict_in_module(&distinct_formula("ex:a", "ex:b")),
        Verdict::Consistent
    );
    assert_eq!(
        verdict_in_module(&format!(
            "{} ex:a logic:sameAs ex:c . ex:c logic:sameAs ex:b .",
            distinct_formula("ex:a", "ex:b")
        )),
        Verdict::Inconsistent
    );
    assert_eq!(
        verdict_in_module(&distinct_formula("ex:a", "ex:a")),
        Verdict::Inconsistent
    );
}

/// PROTECTS: two class terms that are not the same class stay satisfiable together: the
/// non-identity is about the reified class individuals, so it is not disjointness and shared
/// instances remain consistent.
#[test]
fn class_non_identity_does_not_claim_disjointness() {
    assert_eq!(
        verdict_in_module(&format!(
            "{} ex:i logic:instanceOf ex:A , ex:B .",
            distinct_formula("ex:A", "ex:B")
        )),
        Verdict::Consistent
    );
}

fn schematic_theory(facts: &str) -> String {
    format!(
        "logic:isDeterminationOf a logic:transitiveProperty .
         logic:isConcretizationOf logic:propertyChainAxiom ( logic:isConcretizationOf logic:isDeterminationOf ) ;
             logic:range ex:Realized .
         ex:Realized logic:disjointWith ex:Unrealized .
         {facts}"
    )
}

/// PROTECTS: a concretization of a determination, through any number of determinations, also
/// concretizes the ancestor, so an ancestor typed as disjoint from every concretized individual
/// is a clash. Without a determination link, or against its direction, nothing is entailed and
/// the theory is consistent: the property chain is accounted, so a clash-free closure is
/// decided rather than left undecided.
#[test]
fn concretization_is_inherited_through_determination_and_only_through_it() {
    let chain =
        "ex:unit logic:isConcretizationOf ex:revB . ex:revB logic:isDeterminationOf ex:model .
                 ex:model a ex:Unrealized .";
    assert_eq!(verdict(&schematic_theory(chain)), Verdict::Inconsistent);

    let deep = "ex:unit logic:isConcretizationOf ex:variant .
                ex:variant logic:isDeterminationOf ex:revB . ex:revB logic:isDeterminationOf ex:model .
                ex:model a ex:Unrealized .";
    assert_eq!(verdict(&schematic_theory(deep)), Verdict::Inconsistent);

    let unrelated_revision =
        "ex:unit logic:isConcretizationOf ex:revB . ex:model a ex:Unrealized .";
    assert_eq!(
        verdict(&schematic_theory(unrelated_revision)),
        Verdict::Consistent
    );

    let downward =
        "ex:unit logic:isConcretizationOf ex:model . ex:revB logic:isDeterminationOf ex:model .
                    ex:revB a ex:Unrealized .";
    assert_eq!(
        verdict(&schematic_theory(downward)),
        Verdict::Consistent,
        "concretizing the determined individual does not concretize its determinations"
    );
}

/// PROTECTS: the property-chain account is bounded. A chain through a relation that carries an
/// engine law of its own, or a chain of one property, has no account, so a clash-free closure
/// stays undecided instead of consistent.
#[test]
fn a_property_chain_outside_the_accounted_relations_is_not_decided() {
    for chain in [
        "ex:q logic:propertyChainAxiom ( ex:p logic:sameAs ) .",
        "ex:q logic:propertyChainAxiom ( ex:p ) .",
    ] {
        assert_eq!(
            verdict(&format!("{chain} ex:a ex:p ex:b .")),
            Verdict::NotDecided,
            "{chain}"
        );
    }
    assert_eq!(
        verdict("ex:q logic:propertyChainAxiom ( ex:p ex:r ) . ex:a ex:p ex:b ."),
        Verdict::Consistent,
        "a chain of plain relations is accounted"
    );
}

const EXTERNAL_NAMESPACE: &str = "https://example.org/external-clif/";
const EXTERNAL_MODULE: &str = "https://example.org/external-clif/theory.cl";

/// The native closure of external CLIF text as the consumer reads it: compiled from the
/// sentences alone, carried as a `logic:Module` source, then prepared and reasoned over.
fn external_closure(
    sentences: &str,
) -> (Verdict, std::collections::BTreeSet<(String, Vec<String>)>) {
    let clif = format!("(cl:ttl \"{EXTERNAL_MODULE}\" {sentences})");
    let theory =
        gmeow_logic_compile::clif::external::read_external_clif("test", &clif, EXTERNAL_NAMESPACE)
            .expect("the external text compiles");
    let dataset = theory
        .to_module_dataset()
        .expect("the module source builds");
    reason_over(
        &dataset,
        &TheorySelection::composed_modules([EXTERNAL_MODULE.to_owned()])
            .expect("an absolute module root"),
    )
}

fn has(
    derived: &std::collections::BTreeSet<(String, Vec<String>)>,
    relation: &str,
    args: &[&str],
) -> bool {
    derived.contains(&(
        relation.to_owned(),
        args.iter().map(|a| (*a).to_owned()).collect(),
    ))
}

/// PROTECTS: an admitted external formula reaches the native reasoner with its argument order,
/// time argument and equivalence intact. The inverse law derives `has-part y x t0` from
/// `part-of x y t0`; the same law written without the swap derives `has-part x y t0` instead.
#[test]
fn external_timed_parthood_reaches_the_native_reasoner() {
    let (verdict, derived) = external_closure(
        "(forall (a b t) (iff (part-of a b t) (has-part b a t))) (part-of x y t0)",
    );
    assert_eq!(verdict, Verdict::Consistent);
    assert!(has(&derived, "has-part", &["y", "x", "t0"]), "{derived:?}");
    assert!(!has(&derived, "has-part", &["x", "y", "t0"]));
    assert!(!has(&derived, "has-part", &["y", "x", "t1"]));

    let (_, unswapped) = external_closure(
        "(forall (a b t) (iff (part-of a b t) (has-part a b t))) (part-of x y t0)",
    );
    assert!(
        has(&unswapped, "has-part", &["x", "y", "t0"]),
        "{unswapped:?}"
    );
    assert!(!has(&unswapped, "has-part", &["y", "x", "t0"]));

    let (_, converse) =
        external_closure("(forall (a b t) (if (has-part b a t) (part-of a b t))) (part-of x y t0)");
    assert!(
        !converse.iter().any(|(relation, _)| relation == "has-part"),
        "an implication does not run backwards: {converse:?}"
    );
}
