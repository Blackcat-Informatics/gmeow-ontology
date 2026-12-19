// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! A whole-graph completed statement read is withheld when any one native owner retains an
//! obstruction in the world, so every cardinality definition that waits on it stays undecided.
//! Each source below carries one independent maximum-cardinality clash plus exactly one
//! construct of one obstruction kind. The clash does not depend on the construct, so the
//! native closure must complete and decide it. These inputs are inline and never build or
//! read the repository corpus.

use super::*;
use crate::reason::refute::native::{
    NativeClosureStatus, NativeFamilyCompletion, NativeRefutationFamily,
};

const OWL: &str = "http://www.w3.org/2002/07/owl#";
const RDF_FIRST: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#first";
const RDF_REST: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#rest";
const RDF_NIL: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#nil";
const NAMED: &str = "urn:wg:Named";
const EXPRESSION: &str = "urn:wg:Expression";
const OPERAND: &str = "urn:wg:Operand";
const LIST: &str = "urn:wg:list";
const WITNESS: &str = "urn:wg:member";

/// One maximum-cardinality clash: the subject has two distinct fillers where one is allowed.
fn clash() -> Vec<RdfQuad> {
    let mut quads = maximum_source(MAXIMUM, "1", INTEGER);
    quads.extend([
        fact(SUBJECT, P, "urn:wg:a"),
        fact(SUBJECT, P, "urn:wg:b"),
        fact("urn:wg:a", DIFFERENT, "urn:wg:b"),
    ]);
    quads
}

/// A one-element RDF list bound to `owner` through `predicate`.
fn list_of(owner: &str, predicate: &str, member: &str) -> Vec<RdfQuad> {
    vec![
        fact(owner, predicate, LIST),
        fact(LIST, RDF_FIRST, member),
        fact(LIST, RDF_REST, RDF_NIL),
    ]
}

/// Every retained obstruction of the closure, by owner, so a failure names its cause.
fn obstructions(result: &ProgramClosure) -> Vec<String> {
    let admissions = result
        .source_coverage
        .worlds
        .values()
        .flat_map(|world| &world.admissions)
        .flat_map(|admission| &admission.obstructions);
    let classes = result.classes.iter().flat_map(|class| &class.obstructions);
    let outcomes = result
        .native_families
        .iter()
        .flat_map(|ledger| &ledger.outcomes)
        .flat_map(|outcome| &outcome.obstructions);
    admissions
        .chain(classes)
        .chain(outcomes)
        .map(|obstruction| format!("{:?}: {}", obstruction.kind, obstruction.detail))
        .collect()
}

/// The independent clash plus `construct` must reach a completed native closure that has
/// decided the cardinality definition.
fn assert_clash_is_decided(construct: Vec<RdfQuad>) {
    let mut quads = clash();
    quads.extend(construct);
    let result = run(&program(Vec::new()), &source(quads));
    let waiting: Vec<_> = result
        .native_families
        .iter()
        .flat_map(|ledger| &ledger.outcomes)
        .filter(|outcome| outcome.family == NativeRefutationFamily::Cardinality)
        .filter_map(|outcome| match &outcome.completion {
            NativeFamilyCompletion::Blocked { reads } => Some(reads),
            _ => None,
        })
        .collect();
    assert!(
        waiting.is_empty(),
        "a cardinality definition waits on a withheld read {waiting:?}: {:?}",
        obstructions(&result)
    );
    assert_eq!(
        result.native_status,
        NativeClosureStatus::Completed,
        "the closure is blocked: {:?}",
        obstructions(&result)
    );
    assert!(
        result.inferred.iter().any(|row| row.predicate == DONE),
        "the independent maximum-cardinality clash was not decided"
    );
}

/// The baseline every obstructed case is measured against: the clash alone completes.
#[test]
fn an_unobstructed_maximum_cardinality_clash_completes_the_closure() {
    assert_clash_is_decided(Vec::new());
}

/// A class expression whose operands are all named classes is decided by the class model and
/// retains no obstruction of its own, so it is not itself what withholds the read.
#[test]
fn a_named_operand_expression_alone_does_not_withhold_the_whole_graph_read() {
    assert_clash_is_decided(list_of(EXPRESSION, &format!("{OWL}unionOf"), OPERAND));
}

/// An equivalence between a named class and a class expression leaves the world's
/// cardinality definitions decidable: the class model decides the equivalence, and the
/// clash is independent of it.
#[test]
fn class_expression_equivalence_does_not_withhold_the_whole_graph_read() {
    let mut construct = list_of(EXPRESSION, &format!("{OWL}unionOf"), OPERAND);
    construct.push(fact(NAMED, &format!("{OWL}equivalentClass"), EXPRESSION));
    construct.push(fact(WITNESS, TYPE, NAMED));
    assert_clash_is_decided(construct);
}

/// An equivalence between a named class and a class expression entails membership of the
/// expression for every member of the named class. The read is not withheld, and the
/// named-to-expression direction is decided: the expression side's general axiom and the
/// subclass path derive the witness's membership.
#[test]
fn class_expression_equivalence_entails_expression_membership_of_a_named_member() {
    let mut quads = clash();
    quads.extend(list_of(EXPRESSION, &format!("{OWL}unionOf"), OPERAND));
    quads.push(fact(NAMED, &format!("{OWL}equivalentClass"), EXPRESSION));
    quads.push(fact(WITNESS, TYPE, NAMED));
    let result = run(&program(Vec::new()), &source(quads));
    assert_eq!(
        result.native_status,
        NativeClosureStatus::Completed,
        "the closure is blocked: {:?}",
        obstructions(&result)
    );
    assert!(
        result.inferred.iter().any(|row| row.subject == WITNESS
            && row.predicate == TYPE
            && crate::provenance::term_display(&row.object) == format!("<{EXPRESSION}>")),
        "a member of the named class is not entailed to be a member of the equivalent expression"
    );
}

/// A restriction predicate on a class connected to a selected class expression leaves the
/// world's cardinality definitions decidable: the class model decides the restriction, and
/// the clash is independent of it.
#[test]
fn a_restriction_predicate_in_a_selected_class_model_does_not_withhold_the_whole_graph_read() {
    let mut construct = list_of(EXPRESSION, &format!("{OWL}unionOf"), OPERAND);
    construct.push(fact(OPERAND, &format!("{OWL}onProperty"), "urn:wg:other"));
    assert_clash_is_decided(construct);
}

/// The signature of a never-asserted property connected to a selected class expression
/// leaves the world's cardinality definitions decidable. The shape is the authored one: a
/// class bounded by a universal restriction whose filler is a union, over a property that
/// also states its domain and range, beside a property that states only its domain and
/// range. The class model decides every premise through the empty interpretation of both
/// properties.
#[test]
fn a_never_asserted_property_signature_does_not_withhold_the_whole_graph_read() {
    const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
    let values = "urn:wg:valuesOfSource";
    let source = "urn:wg:source";
    let concept = "urn:wg:concept";
    let mut construct = list_of(EXPRESSION, &format!("{OWL}unionOf"), OPERAND);
    construct.extend([
        fact(NAMED, &format!("{RDFS}subClassOf"), values),
        fact(values, TYPE, &format!("{OWL}Restriction")),
        fact(values, &format!("{OWL}onProperty"), source),
        fact(values, &format!("{OWL}allValuesFrom"), EXPRESSION),
        fact(source, TYPE, &format!("{OWL}ObjectProperty")),
        fact(source, &format!("{RDFS}domain"), NAMED),
        fact(source, &format!("{RDFS}range"), EXPRESSION),
        fact(concept, &format!("{RDFS}domain"), NAMED),
        fact(concept, &format!("{RDFS}range"), "urn:wg:Concept"),
        fact(WITNESS, TYPE, NAMED),
    ]);
    assert_clash_is_decided(construct);
}

/// A property that a program rule writes holds between elements even though no source
/// statement uses it, so its restriction premises stay retained obstructions. Deciding them
/// would hide a refutation: with `a written b` derived and `a` a member of `∀written.F` and
/// `b` of `¬F`, or `a` a member of `≤0 counted` with `a counted b` derived, the world is
/// inconsistent, and the class model does not see derived edges. Both the
/// empty-interpretation rule and the isolated-restriction rule must count the rule head as
/// a used predicate. A property first named by derived schema, here an `owl:onProperty`
/// that a rule writes, was never checked against the writers and fails closed.
#[test]
fn a_property_a_rule_writes_keeps_its_restriction_premises_obstructed() {
    const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
    let (written, counted, derived) = ("urn:wg:written", "urn:wg:counted", "urn:wg:derived");
    let (all, none, late) = ("urn:wg:allWritten", "urn:wg:noCounted", "urn:wg:allDerived");
    let mut quads = clash();
    quads.extend(list_of(EXPRESSION, &format!("{OWL}unionOf"), OPERAND));
    quads.extend([
        fact(OPERAND, &format!("{RDFS}subClassOf"), all),
        fact(all, TYPE, &format!("{OWL}Restriction")),
        fact(all, &format!("{OWL}onProperty"), written),
        fact(all, &format!("{OWL}allValuesFrom"), "urn:wg:F"),
        fact("urn:wg:notF", &format!("{OWL}complementOf"), "urn:wg:F"),
        fact(OPERAND, &format!("{RDFS}subClassOf"), none),
        fact(none, TYPE, &format!("{OWL}Restriction")),
        fact(none, &format!("{OWL}onProperty"), counted),
        literal(none, MAXIMUM, "0", INTEGER),
        fact(OPERAND, &format!("{RDFS}subClassOf"), late),
        fact(late, TYPE, &format!("{OWL}Restriction")),
        fact(late, "urn:wg:restricts", derived),
        fact(late, &format!("{OWL}allValuesFrom"), "urn:wg:F"),
        fact("urn:wg:a", TYPE, OPERAND),
        fact("urn:wg:b", TYPE, "urn:wg:notF"),
        fact("urn:wg:a", "urn:wg:seed", "urn:wg:b"),
    ]);
    let rules = vec![
        (atom("?x", "urn:wg:seed", "?y"), atom("?x", written, "?y")),
        (atom("?x", "urn:wg:seed", "?y"), atom("?x", counted, "?y")),
        (atom("?x", "urn:wg:seed", "?y"), atom("?x", derived, "?y")),
        (
            atom("?c", "urn:wg:restricts", "?q"),
            atom("?c", &format!("{OWL}onProperty"), "?q"),
        ),
    ];
    let result = run(&program(rules), &source(quads));
    let retained = obstructions(&result);
    for property in [written, counted, derived] {
        assert!(
            retained.iter().any(|obstruction| obstruction
                .ends_with(&format!("owl#onProperty> Iri(\"{property}\")"))),
            "the restriction over the rule-written property <{property}> was decided: {retained:?}"
        );
    }
}

/// A nominal class (an enumeration of individuals) leaves the world's cardinality
/// definitions decidable: the class model admits the enumeration with its set-equality, so
/// it retains no obstruction for it and the completed statement read is not withheld.
#[test]
fn a_nominal_class_does_not_withhold_the_whole_graph_read() {
    assert_clash_is_decided(list_of(NAMED, &format!("{OWL}oneOf"), WITNESS));
}

/// An asserted literal in a datatype with no admitted interpretation withholds the whole-graph
/// read, and the retained `UnsupportedValue` obstruction names that remaining unsupported
/// literal.
///
/// The value space has no decision procedure for membership and no model of its values, so
/// the premise that the literal is a member stays undecided. The cardinality definition that
/// waits on the read therefore stays blocked, and the closure carries the obstruction for the
/// unsupported value. The blocked definition reports the reads the obstructed writers
/// withheld, not the whole-world read it awaits.
#[test]
fn an_uninterpreted_literal_datatype_withholds_the_whole_graph_read() {
    let mut quads = clash();
    quads.extend([
        fact("urn:wg:dp", TYPE, &format!("{OWL}DatatypeProperty")),
        fact(
            "urn:wg:dp",
            "http://www.w3.org/2000/01/rdf-schema#range",
            INTEGER,
        ),
        literal("urn:wg:v", "urn:wg:dp", "unknown", "urn:wg:uninterpreted"),
    ]);
    let result = run(&program(Vec::new()), &source(quads));
    let outcomes = || {
        result
            .native_families
            .iter()
            .flat_map(|ledger| &ledger.outcomes)
    };
    assert!(
        outcomes()
            .filter(|outcome| outcome.family == NativeRefutationFamily::Cardinality)
            .any(|outcome| matches!(outcome.completion, NativeFamilyCompletion::Blocked { .. })),
        "the cardinality definition must wait on the withheld read: {:?}",
        obstructions(&result)
    );
    assert!(
        outcomes()
            .flat_map(|outcome| &outcome.obstructions)
            .any(|obstruction| matches!(
                obstruction.kind,
                crate::reason::refute::NativeObstructionKind::UnsupportedValue
            )),
        "the withheld read must name the unsupported value: {:?}",
        obstructions(&result)
    );
    // A blocked obligation names what the obstructed writers withheld, never its own wider
    // read: a whole-world read appears only where the closure itself withheld it.
    let NativeClosureStatus::Blocked { reads: withheld } = &result.native_status else {
        panic!("the closure must be blocked: {:?}", result.native_status);
    };
    for outcome in
        outcomes().filter(|outcome| outcome.family == NativeRefutationFamily::Cardinality)
    {
        if let NativeFamilyCompletion::Blocked { reads } = &outcome.completion {
            assert!(
                reads.iter().all(|read| withheld.contains(read)),
                "{:?} reports {reads:?}, not the withheld reads {withheld:?}",
                outcome.family
            );
        }
    }
}

/// A maximum bound on a datatype property leaves an unrelated cardinality definition
/// decidable.
///
/// Obstruction kind: datatype upper-bound consistency. The datatype owner retains an
/// obstruction until the complete native cardinality obligation decides the bound; the
/// cardinality obligation decides it, so the world's completed statement read is not
/// withheld.
#[test]
fn a_datatype_upper_bound_does_not_withhold_the_whole_graph_read() {
    assert_clash_is_decided(vec![
        fact("urn:wg:dp", TYPE, &format!("{OWL}DatatypeProperty")),
        fact("urn:wg:bounded", &format!("{OWL}onProperty"), "urn:wg:dp"),
        literal("urn:wg:bounded", MAXIMUM, "1", INTEGER),
        fact("urn:wg:holder", TYPE, "urn:wg:bounded"),
    ]);
}
