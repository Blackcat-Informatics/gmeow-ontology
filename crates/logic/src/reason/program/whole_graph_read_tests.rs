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
    // A blocked obligation names the dependency the obstructed writers withheld, not only its
    // own wider whole-world read.
    let NativeClosureStatus::Blocked { reads: withheld } = &result.native_status else {
        panic!("the closure must be blocked: {:?}", result.native_status);
    };
    for outcome in
        outcomes().filter(|outcome| outcome.family == NativeRefutationFamily::Cardinality)
    {
        if let NativeFamilyCompletion::Blocked { reads } = &outcome.completion {
            assert!(
                reads.iter().any(|read| withheld.contains(read)),
                "{:?} names no withheld read: it reports {reads:?}, withheld {withheld:?}",
                outcome.family
            );
        }
    }
}

/// A maximum bound on a datatype property leaves an unrelated cardinality definition
/// decidable.
///
/// Obstruction kind: datatype maximum consistency. The bound has no request and no asserted
/// filler, so the datatype family decides it consistent and the world's completed statement
/// read is not withheld.
#[test]
fn a_datatype_upper_bound_does_not_withhold_the_whole_graph_read() {
    assert_clash_is_decided(vec![
        fact("urn:wg:dp", TYPE, &format!("{OWL}DatatypeProperty")),
        fact("urn:wg:bounded", &format!("{OWL}onProperty"), "urn:wg:dp"),
        literal("urn:wg:bounded", MAXIMUM, "1", INTEGER),
        fact("urn:wg:holder", TYPE, "urn:wg:bounded"),
    ]);
}

/// A datatype property whose one asserted value has no admitted interpretation: the world
/// that holds it retains an `UnsupportedValue` obstruction.
fn uninterpreted_value() -> Vec<RdfQuad> {
    vec![
        fact("urn:wg:dp", TYPE, &format!("{OWL}DatatypeProperty")),
        fact(
            "urn:wg:dp",
            "http://www.w3.org/2000/01/rdf-schema#range",
            INTEGER,
        ),
        literal("urn:wg:v", "urn:wg:dp", "unknown", "urn:wg:uninterpreted"),
    ]
}

/// A necessity frame in `world` over an accessibility edge to `endpoint`. A native modal frame
/// reads the atom in every source world, so its owner reads each sibling world.
fn modal_frame_in(world: &str, endpoint: &str) -> Vec<RdfQuad> {
    use crate::modal::{
        ATOM_OBJECT, ATOM_PREDICATE, ATOM_SUBJECT, MODAL_EVAL_WORLD, NECESSARILY,
        OVER_ACCESSIBILITY,
    };
    const POSSIBLE: &str = "https://blackcatinformatics.ca/logic/epistemicallyPossible";
    let (frame, body, w0) = (
        format!("{world}#F"),
        format!("{world}#B"),
        format!("{world}#w0"),
    );
    in_world(
        world,
        vec![
            fact(&frame, NECESSARILY, &body),
            fact(&frame, OVER_ACCESSIBILITY, POSSIBLE),
            fact(&frame, MODAL_EVAL_WORLD, &w0),
            fact(&body, ATOM_SUBJECT, "urn:wg:x"),
            fact(&body, ATOM_PREDICATE, "urn:wg:p"),
            fact(&body, ATOM_OBJECT, "urn:wg:y"),
            fact(&w0, POSSIBLE, endpoint),
        ],
    )
}

/// Places every statement of `quads` in the named world `graph`.
fn in_world(graph: &str, quads: Vec<RdfQuad>) -> Vec<RdfQuad> {
    quads
        .into_iter()
        .map(|mut quad| {
            quad.graph_name = Some(RdfTerm::iri(graph));
            quad
        })
        .collect()
}

/// The family of every outcome of `world` that the closure reports as blocked.
fn blocked_outcomes_of(result: &ProgramClosure, world: &str) -> Vec<String> {
    result
        .native_families
        .iter()
        .filter(|ledger| ledger.world == world)
        .flat_map(|ledger| &ledger.outcomes)
        .filter(|outcome| matches!(outcome.completion, NativeFamilyCompletion::Blocked { .. }))
        .map(|outcome| format!("{:?}", outcome.family))
        .collect()
}

/// A world with no reader path to an obstructed sibling world is decided the same way whether
/// or not the obstructed world is present: its clash completes and none of its families is
/// withheld. The obstructed world is a datatype with an uninterpreted value, so its one
/// obstruction cannot reach the clean world's evidence. The run itself still reports Blocked and
/// the obstructed world keeps its obstruction.
#[test]
fn a_clean_world_beside_an_obstructed_sibling_is_not_withheld() {
    const CLEAN: &str = "urn:wg:clean";
    const DIRTY: &str = "urn:wg:dirty";
    let mut alone = in_world(CLEAN, clash());
    let without = run(&program(Vec::new()), &source(alone.clone()));
    alone.extend(in_world(DIRTY, uninterpreted_value()));
    let with = run(&program(Vec::new()), &source(alone));
    assert!(
        blocked_outcomes_of(&without, CLEAN).is_empty(),
        "the clean world is withheld with no obstructed sibling: {:?}",
        blocked_outcomes_of(&without, CLEAN)
    );
    assert_eq!(
        blocked_outcomes_of(&with, CLEAN),
        Vec::<String>::new(),
        "the clean world is withheld by its obstructed sibling: {:?}",
        obstructions(&with)
    );
    assert!(
        with.inferred.iter().any(|row| row.predicate == DONE),
        "the clean clash is not decided beside an obstructed sibling"
    );
    assert!(
        matches!(with.native_status, NativeClosureStatus::Blocked { .. }),
        "the run reports {:?} while a sibling world is obstructed",
        with.native_status
    );
    assert!(
        with.native_families
            .iter()
            .filter(|ledger| ledger.world == DIRTY)
            .flat_map(|ledger| &ledger.outcomes)
            .any(|outcome| !outcome.obstructions.is_empty()),
        "the obstructed sibling retains no obstruction: {:?}",
        obstructions(&with)
    );
    let evidence = |result: &ProgramClosure| -> Vec<String> {
        result
            .native_families
            .iter()
            .filter(|ledger| ledger.world == CLEAN)
            .flat_map(|ledger| &ledger.outcomes)
            .map(|outcome| format!("{:?} {:?}", outcome.family, outcome.completion))
            .collect()
    };
    assert_eq!(
        evidence(&with),
        evidence(&without),
        "the clean world's family evidence changes when an obstructed sibling is present"
    );
}

/// A world that reads an obstructed world stays withheld. The reader's modal frame reads the
/// obstructed endpoint, so the reader's cardinality definition ends Blocked and the run reports
/// Blocked; the same reader over a clean endpoint is decided.
#[test]
fn a_world_that_reads_an_obstructed_world_stays_blocked() {
    const READER: &str = "urn:wg:reader";
    const ENDPOINT: &str = "urn:wg:endpoint";
    let mut quads = in_world(READER, clash());
    quads.extend(modal_frame_in(READER, ENDPOINT));
    quads.extend(in_world(
        ENDPOINT,
        vec![fact("urn:wg:x", "urn:wg:seed", "urn:wg:y")],
    ));
    let clean = run(&program(Vec::new()), &source(quads.clone()));
    assert_eq!(
        blocked_outcomes_of(&clean, READER),
        Vec::<String>::new(),
        "the reader of a clean endpoint is withheld: {:?}",
        obstructions(&clean)
    );
    assert_eq!(clean.native_status, NativeClosureStatus::Completed);
    quads.extend(in_world(ENDPOINT, uninterpreted_value()));
    let obstructed = run(&program(Vec::new()), &source(quads));
    assert!(
        !blocked_outcomes_of(&obstructed, READER).is_empty(),
        "the reader of an obstructed endpoint is decided: {:?}",
        obstructions(&obstructed)
    );
    assert!(
        matches!(
            obstructed.native_status,
            NativeClosureStatus::Blocked { .. }
        ),
        "the run reports {:?} while a world is withheld",
        obstructed.native_status
    );
}

/// A reader of a reader of an obstructed world stays withheld: the withheld set is the
/// transitive closure of the read relation. The modal graph reads every source world, so it
/// reads the obstructed world; the reasoning graph reads the modal graph through a contextual
/// request whose context world it is, so the reasoning graph's families end Blocked beside
/// the modal graph's. With the obstruction removed the reasoning graph is decided.
#[test]
fn a_reasoning_reader_behind_a_modal_graph_stays_blocked() {
    use crate::result_rdf::GRAPH_REASONING;
    const MODAL: &str = "urn:wg:modal";
    const ENDPOINT: &str = "urn:wg:endpoint";
    const OBSTRUCTED: &str = "urn:wg:obstructed";
    let request = format!(
        r#"
@prefix logic: <https://blackcatinformatics.ca/logic/> .
@prefix ex: <urn:example:> .
ex:c a logic:AttributedContext ; logic:contextWorld <{MODAL}> ;
  logic:contextStandpoint ex:s ; logic:evidenceClosure logic:ClosedWorldClosure .
ex:request a logic:ContextualEvaluationRequest ;
  logic:queryFormula ex:formula ; logic:queryContext ex:c .
ex:formula a logic:Formula ; logic:relation ex:predicate ;
  logic:argument [ logic:termIndex 0 ; logic:termIri ex:item ],
                 [ logic:termIndex 1 ; logic:termIri ex:value ] .
"#
    );
    let request = purrdf::parse_dataset(request.as_bytes(), "application/trig", None)
        .expect("the contextual request is well formed");
    let mut quads: Vec<RdfQuad> = request.owned_quads().collect();
    quads.extend(modal_frame_in(MODAL, ENDPOINT));
    quads.extend(in_world(OBSTRUCTED, clash()));
    let clean = run(&program(Vec::new()), &source(quads.clone()));
    assert!(
        clean
            .native_families
            .iter()
            .any(|ledger| ledger.world == GRAPH_REASONING),
        "the contextual request did not run in the reasoning graph"
    );
    assert_eq!(
        blocked_outcomes_of(&clean, GRAPH_REASONING),
        Vec::<String>::new(),
        "the reasoning graph is withheld with no obstructed world: {:?}",
        obstructions(&clean)
    );
    quads.extend(in_world(OBSTRUCTED, uninterpreted_value()));
    let obstructed = run(&program(Vec::new()), &source(quads));
    assert!(
        !blocked_outcomes_of(&obstructed, MODAL).is_empty(),
        "the modal graph reads an obstructed world and is decided: {:?}",
        obstructions(&obstructed)
    );
    assert!(
        !blocked_outcomes_of(&obstructed, GRAPH_REASONING).is_empty(),
        "the reasoning graph reads the withheld modal graph and is decided: {:?}",
        obstructions(&obstructed)
    );
}

/// The chase termination demonstrators read nothing from a sibling world, so an obstructed
/// sibling withholds none of their families.
#[test]
fn the_termination_demonstrators_beside_an_obstructed_sibling_are_not_withheld() {
    const DIRTY: &str = "urn:wg:dirty";
    let demonstrators = crate::termination_demonstrators::termination_ladder_demonstrators();
    let mut quads = in_world(DIRTY, uninterpreted_value());
    for (graph, ttl) in demonstrators {
        let dataset = purrdf::parse_dataset(ttl.as_bytes(), "text/turtle", None)
            .expect("the demonstrator Turtle is well formed");
        quads.extend(in_world(graph, dataset.owned_quads().collect()));
    }
    let result = run(&program(Vec::new()), &source(quads));
    for (graph, _) in demonstrators {
        assert!(
            result
                .native_families
                .iter()
                .any(|ledger| ledger.world == graph),
            "the demonstrator <{graph}> was not run"
        );
        assert_eq!(
            blocked_outcomes_of(&result, graph),
            Vec::<String>::new(),
            "the demonstrator <{graph}> is withheld by its obstructed sibling: {:?}",
            obstructions(&result)
        );
    }
}
