// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Controls over a real `math:JointProbabilityTable` artifact: the positive control
//! selects the rain and sprinkler table that mirrors the math slice's probability example
//! and is answered under it; negative controls start from an artifact and break one
//! thing the selection depends on.

use super::ModelSelectionFailure;
use super::ModelSelectionFailureKind as Kind;
use crate::probabilistic::{ProbAnswer, evaluate};
use crate::query_ir::parse_query_program;
use crate::store::WorldStore;

const PROFILE: &str = "https://blackcatinformatics.ca/logic/ProbabilisticProfile";
const WORLD: &str = "https://example.org/prob/world";
const BASE: &str = "https://example.org/prob/";
/// The rain and sprinkler joint table, its two reified facts and its outcome rows, with
/// the namespace and masses of the math slice's probability example. The text mirrors
/// that example; tests do not read slice sources.
const SLICE_EXAMPLE: &str = "\
@prefix math:  <https://blackcatinformatics.ca/math/> .
@prefix logic: <https://blackcatinformatics.ca/logic/> .
@prefix rdf:   <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix ex:    <https://blackcatinformatics.ca/gmeow/examples/math/> .

ex:rainSprinklerJoint a math:JointProbabilityTable ;
    logic:jointOutcome ex:joRainOn , ex:joRainOff , ex:joDryOn , ex:joDryOff .

ex:joRainOn  logic:jointProbability 0.3 .
ex:joRainOff logic:jointProbability 0.2 .
ex:joDryOn   logic:jointProbability 0.4 .
ex:joDryOff  logic:jointProbability 0.1 .

ex:rainSprinklerJoint logic:correlates ex:rainFact , ex:sprinklerFact .

ex:rainFact rdf:reifies <<( ex:forecastDay ex:rainState ex:raining )>> .
ex:sprinklerFact rdf:reifies <<( ex:forecastDay ex:sprinklerState ex:running )>> .

ex:joRainOn  logic:outcomeAssignment ex:rainFact , ex:sprinklerFact .
ex:joRainOff logic:outcomeAssignment ex:rainFact .
ex:joDryOn   logic:outcomeAssignment ex:sprinklerFact .
";
const SLICE_BASE: &str = "https://blackcatinformatics.ca/gmeow/examples/math/";
const SLICE_VARIABLES: &str =
    "ex:rainState(ex:forecastDay, ex:raining), ex:sprinklerState(ex:forecastDay, ex:running)";
const VARIABLES: &str = "ex:rain(ex:today, ex:yes), ex:sprinkler(ex:today, ex:on)";

/// The rain and sprinkler joint law of the math slice's probability example, with its
/// facts as reifiers and a misleading `logic:confidence` on every part of it.
const ROWS: [(&str, &str); 4] = [
    (
        "joRainOn",
        "logic:outcomeAssignment ex:fRain , ex:fSprinkler ; logic:jointProbability 0.3 ; logic:confidence 0.9",
    ),
    (
        "joRainOff",
        "logic:outcomeAssignment ex:fRain ; logic:jointProbability 0.2 ; logic:confidence 0.9",
    ),
    (
        "joDryOn",
        "logic:outcomeAssignment ex:fSprinkler ; logic:jointProbability 0.4 ; logic:confidence 0.9",
    ),
    (
        "joDryOff",
        "logic:jointProbability 0.1 ; logic:confidence 0.9",
    ),
];

/// A second, different valid table over the same facts: perfectly correlated.
const PERFECT_CORRELATION: &str = "\
ex:perfectCorrelation a math:JointProbabilityTable ;
    logic:correlates ex:fRain , ex:fSprinkler ;
    logic:jointOutcome ex:pcBoth , ex:pcNone .
ex:pcBoth logic:outcomeAssignment ex:fRain , ex:fSprinkler ; logic:jointProbability 0.5 .
ex:pcNone logic:jointProbability 0.5 .
";

/// A second, different valid table over the slice example's facts: perfectly correlated.
const PERFECT_CORRELATION_SLICE: &str = "\
ex:perfectCorrelation a math:JointProbabilityTable ;
    logic:correlates ex:rainFact , ex:sprinklerFact ;
    logic:jointOutcome ex:pcBoth , ex:pcNone .
ex:pcBoth logic:outcomeAssignment ex:rainFact , ex:sprinklerFact ; logic:jointProbability 0.5 .
ex:pcNone logic:jointProbability 0.5 .
";

fn world_with(correlates: &str, rows: &[(&str, &str)], extras: &str) -> WorldStore {
    let list = rows
        .iter()
        .map(|(name, _)| format!("ex:{name}"))
        .collect::<Vec<_>>()
        .join(" , ");
    let definitions: String = rows
        .iter()
        .map(|(name, body)| format!("ex:{name} {body} .\n"))
        .collect();
    let trig = format!(
        "@prefix ex: <{BASE}> .
@prefix logic: <https://blackcatinformatics.ca/logic/> .
@prefix math: <https://blackcatinformatics.ca/math/> .
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
<{WORLD}> {{
    ex:rainSprinklerJoint a math:JointProbabilityTable ;
        logic:confidence 0.99 ;
        logic:correlates {correlates} ;
        logic:jointOutcome {list} .
    ex:fRain rdf:reifies <<( ex:today ex:rain ex:yes )>> ; logic:confidence 0.01 .
    ex:fSprinkler rdf:reifies <<( ex:today ex:sprinkler ex:on )>> ; logic:confidence 0.01 .
    {definitions}
    {extras}
}}"
    );
    let dataset = purrdf::parse_dataset(trig.as_bytes(), "application/trig", None)
        .expect("the fixture world is valid TriG");
    WorldStore::from_dataset(dataset.as_ref()).expect("the fixture world loads")
}

/// The mirrored example loaded into the world graph, with an optional single replacement
/// of its text and further Turtle appended (the example's prefixes apply).
fn slice_world(replacement: Option<(&str, &str)>, appended: &str) -> WorldStore {
    let mut text = SLICE_EXAMPLE.to_owned();
    if let Some((from, to)) = replacement {
        assert!(text.contains(from), "the example holds {from:?}");
        text = text.replacen(from, to, 1);
    }
    text.push('\n');
    text.push_str(appended);
    let dataset = purrdf::parse_dataset(text.as_bytes(), "text/turtle", None)
        .expect("the mirrored example is valid Turtle");
    let source: &purrdf::RdfDataset = dataset.as_ref();
    let store = WorldStore::new().expect("an empty store");
    for quad in source
        .quads()
        .chain(purrdf::DatasetView::reifier_quads(source))
        .chain(purrdf::DatasetView::annotation_quads(source))
    {
        store
            .insert_quad_terms(
                WORLD,
                source.term_value(quad.s),
                source.term_value(quad.p),
                source.term_value(quad.o),
            )
            .expect("the example rehomes into the world graph");
    }
    store
}

fn select_slice(world: &WorldStore, artifact: &str) -> gmeow_errors::Result<ProbAnswer> {
    let program = parse_query_program(&format!(
        ":- prefix(ex, '{SLICE_BASE}').\n\
         :- probability_model_artifact(ex:{artifact}, {SLICE_VARIABLES}).\n\
         ex:both(S, ex:ok) :- ex:rainState(S, ex:raining), ex:sprinklerState(S, ex:running).\n\
         ?- ex:both(ex:forecastDay, X).\n"
    ))
    .expect("the selecting query parses");
    evaluate(world, WORLD, &program, PROFILE, None)
}

fn standard_world(extras: &str) -> WorldStore {
    world_with("ex:fRain , ex:fSprinkler", &ROWS, extras)
}

fn select(world: &WorldStore, artifact: &str, variables: &str) -> gmeow_errors::Result<ProbAnswer> {
    let program = parse_query_program(&format!(
        ":- prefix(ex, '{BASE}').\n\
         :- probability_model_artifact(ex:{artifact}, {variables}).\n\
         ex:both(S, ex:ok) :- ex:rain(S, ex:yes), ex:sprinkler(S, ex:on).\n\
         ?- ex:both(ex:today, X).\n"
    ))
    .expect("the selecting query parses");
    evaluate(world, WORLD, &program, PROFILE, None)
}

fn both_marginal(answer: &ProbAnswer) -> Option<String> {
    answer
        .bindings
        .first()
        .map(|binding| binding.probability.to_string())
}

fn refusal_kind(result: gmeow_errors::Result<ProbAnswer>) -> Kind {
    let diagnostic = result.expect_err("the selection must be refused");
    diagnostic
        .downcast_ref::<ModelSelectionFailure>()
        .expect("the refusal carries a named ModelSelectionFailure")
        .kind
}

/// INVARIANT: a query that selects the math slice's rain and sprinkler joint table is
/// evaluated under that table's `logic:jointProbability` masses (0.3 for both facts, not
/// the 0.35 of independence), the result retains the identity of the selected artifact,
/// and a different valid artifact in the same world changes the answer only when it is
/// the one selected.
#[test]
fn selected_slice_artifact_governs_the_answer_and_its_identity_is_retained() {
    let world = slice_world(None, PERFECT_CORRELATION_SLICE);

    let selected = select_slice(&world, "rainSprinklerJoint").expect("a valid selection");
    assert_eq!(selected.status_str(), "ok");
    assert_eq!(both_marginal(&selected).as_deref(), Some("3/10"));
    let identity = selected
        .selected_model
        .clone()
        .expect("the selection is retained");
    assert_eq!(identity.artifact, format!("{SLICE_BASE}rainSprinklerJoint"));
    assert_eq!(
        identity.kind,
        format!("{}JointProbabilityTable", gmeow_ns::MATH_NS)
    );
    assert_eq!(
        identity.digest.len(),
        64,
        "a hex digest: {}",
        identity.digest
    );

    let again = select_slice(&world, "rainSprinklerJoint").expect("a valid selection");
    assert_eq!(again.selected_model.as_ref(), Some(&identity));

    let other = select_slice(&world, "perfectCorrelation").expect("a valid selection");
    assert_eq!(both_marginal(&other).as_deref(), Some("1/2"));
    let other_identity = other
        .selected_model
        .clone()
        .expect("the selection is retained");
    assert_eq!(
        other_identity.artifact,
        format!("{SLICE_BASE}perfectCorrelation")
    );
    assert_ne!(other_identity.digest, identity.digest);
    assert_ne!(
        other.result.provenance.contract_hash, selected.result.provenance.contract_hash,
        "the selected model is part of the evaluation contract"
    );
}

/// A selected table preserves a positive mass below machine precision and
/// refuses a normalization error of that same magnitude.
#[test]
fn selected_table_keeps_tiny_mass_and_checks_exact_normalization() {
    let tiny = format!("0.{}1", "0".repeat(59));
    let rest = format!("0.{}", "9".repeat(60));
    let table = PERFECT_CORRELATION
        .replacen("0.5", &tiny, 1)
        .replacen("0.5", &rest, 1);
    let answer =
        select(&standard_world(&table), "perfectCorrelation", VARIABLES).expect("exact unit mass");
    assert_eq!(
        both_marginal(&answer),
        Some(format!("1/1{}", "0".repeat(60)))
    );
    assert_eq!(
        refusal_kind(select(
            &standard_world(&table.replace(&rest, "1.0")),
            "perfectCorrelation",
            VARIABLES
        )),
        Kind::MassNotNormalized
    );
}

/// INVARIANT: a joint outcome whose only mass is a `logic:confidence` is refused as
/// `MalformedOutcome`, because a confidence is never read as a probability, even when
/// the rest of the artifact is the slice's valid table.
#[test]
fn a_confidence_only_row_of_the_slice_artifact_is_refused() {
    let world = slice_world(
        Some((
            "ex:joDryOff  logic:jointProbability 0.1 .",
            "ex:joDryOff  logic:confidence 0.1 .",
        )),
        "",
    );
    assert_eq!(
        refusal_kind(select_slice(&world, "rainSprinklerJoint")),
        Kind::MalformedOutcome
    );
}

/// INVARIANT: a selection that cannot be validated is refused with its named failure.
/// No other model in the world, valid or not, stands in for it, and a confidence
/// annotation is never accepted as the probability of an outcome.
#[test]
fn an_unusable_selection_is_refused_by_name_and_never_replaced() {
    let unnamed_fact_scope = |correlates: &str| world_with(correlates, &ROWS, "");
    let rows_without = |drop: &str| -> Vec<(&str, &str)> {
        ROWS.iter()
            .filter(|(name, _)| *name != drop)
            .copied()
            .collect()
    };

    // The world holds a valid table in every case; only the selection or the
    // selected artifact differs.
    let valid = standard_world(PERFECT_CORRELATION);
    assert_eq!(
        refusal_kind(select(&valid, "absentModel", VARIABLES)),
        Kind::ModelAbsent
    );
    assert_eq!(
        refusal_kind(select(
            &valid,
            "rainSprinklerJoint",
            "ex:rain(ex:today, ex:no)"
        )),
        Kind::VariableNotCovered
    );

    let typed_other = standard_world(
        "ex:quantity a math:Quantity .
         ex:independence a math:FullIndependenceModel .
         ex:emptyTable a math:JointProbabilityTable .",
    );
    assert_eq!(
        refusal_kind(select(&typed_other, "quantity", VARIABLES)),
        Kind::NotAProbabilityModel
    );
    assert_eq!(
        refusal_kind(select(&typed_other, "independence", VARIABLES)),
        Kind::UnsuitableModelKind
    );
    assert_eq!(
        refusal_kind(select(&typed_other, "emptyTable", VARIABLES)),
        Kind::IncompleteModel
    );

    assert_eq!(
        refusal_kind(select(
            &unnamed_fact_scope("ex:fRain , ex:unreified"),
            "rainSprinklerJoint",
            VARIABLES
        )),
        Kind::MalformedFact
    );

    let confidence_only: Vec<(&str, &str)> = ROWS
        .iter()
        .map(|&(name, body)| {
            if name == "joDryOff" {
                (name, "logic:confidence 0.1")
            } else {
                (name, body)
            }
        })
        .collect();
    assert_eq!(
        refusal_kind(select(
            &world_with("ex:fRain , ex:fSprinkler", &confidence_only, ""),
            "rainSprinklerJoint",
            VARIABLES
        )),
        Kind::MalformedOutcome,
        "a logic:confidence is not a joint probability"
    );

    let mut repeated = rows_without("joDryOff");
    repeated.push((
        "joRainAgain",
        "logic:outcomeAssignment ex:fRain ; logic:jointProbability 0.1",
    ));
    assert_eq!(
        refusal_kind(select(
            &world_with("ex:fRain , ex:fSprinkler", &repeated, ""),
            "rainSprinklerJoint",
            VARIABLES
        )),
        Kind::DuplicateOutcome
    );

    assert_eq!(
        refusal_kind(select(
            &world_with("ex:fRain , ex:fSprinkler", &rows_without("joDryOff"), ""),
            "rainSprinklerJoint",
            VARIABLES
        )),
        Kind::MassNotNormalized
    );
}

/// INVARIANT: a probability model that is only present in the world is never used. A
/// query that selects no artifact is not answered under the real table the world
/// carries; it is refused as having no declared model.
#[test]
fn a_present_artifact_is_not_used_unless_it_is_selected() {
    let world = standard_world("");
    let unselected = parse_query_program(&format!(
        ":- prefix(ex, '{BASE}').\n\
         :- probability(ex:rain(ex:today, ex:yes), 0.5).\n\
         :- probability(ex:sprinkler(ex:today, ex:on), 0.7).\n\
         ex:both(S, ex:ok) :- ex:rain(S, ex:yes), ex:sprinkler(S, ex:on).\n\
         ?- ex:both(ex:today, X).\n"
    ))
    .expect("the unselecting query parses");
    let refused = evaluate(&world, WORLD, &unselected, PROFILE, None).expect("evaluates");
    assert_eq!(refused.status_str(), "unknown");
    assert!(refused.bindings.is_empty());
    assert_eq!(refused.selected_model, None);
}
