// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use crate::query_ir::parse_query_program;
use gmeow_term_arena::engine::StructNodeParts;

const PROFILE: &str = "https://blackcatinformatics.ca/logic/ProbabilisticProfile";
const WORLD: &str = "https://example.org/prob/world";
const BASE: &str = "https://example.org/prob/";

fn const_iri(local: &str) -> String {
    format!("<{BASE}{local}>")
}

/// Find the marginal for a single-variable binding `var = <BASE+local>`.
fn marginal_for(ans: &ProbAnswer, var: &str, local: &str) -> Option<String> {
    ans.bindings
        .iter()
        .find(|b| b.vars.get(var) == Some(&const_iri(local)))
        .map(|b| b.probability.to_string())
}

// ── AC1: independent marginals ────────────────────────────────────────────

#[test]
fn independent_or_marginal_is_noisy_or() {
    // wet :- rain.  wet :- sprinkler.   rain=0.5 (indep), sprinkler=0.5 (indep).
    // P(wet) = 1 - (1-0.5)(1-0.5) = 0.75.
    let store = WorldStore::new().unwrap();
    let src = format!(
        ":- prefix(ex, '{BASE}').\n\
             :- probability_model(full_independence).\n\
             :- probability(ex:rain(ex:today, ex:true), 0.5).\n\
             :- probability(ex:sprinkler(ex:today, ex:true), 0.5).\n\
             ex:wet(D, ex:true) :- ex:rain(D, ex:true).\n\
             ex:wet(D, ex:true) :- ex:sprinkler(D, ex:true).\n\
             ?- ex:wet(ex:today, X).\n"
    );
    let prog = parse_query_program(&src).unwrap();
    let ans = evaluate(&store, WORLD, &prog, PROFILE, None).unwrap();
    assert_eq!(ans.status_str(), "ok");
    assert_eq!(ans.bindings.len(), 1, "exactly one binding: {ans:?}");
    assert_eq!(marginal_for(&ans, "X", "true").as_deref(), Some("3/4"));
}

#[test]
fn independent_and_marginal_is_product() {
    // both :- a, b.   a=0.5, b=0.4 independent → P(both) = 0.2.
    let store = WorldStore::new().unwrap();
    let src = format!(
        ":- prefix(ex, '{BASE}').\n\
             :- probability_model(full_independence).\n\
             :- probability(ex:a(ex:s, ex:on), 0.5).\n\
             :- probability(ex:b(ex:s, ex:on), 0.4).\n\
             ex:both(S, ex:on) :- ex:a(S, ex:on), ex:b(S, ex:on).\n\
             ?- ex:both(ex:s, X).\n"
    );
    let prog = parse_query_program(&src).unwrap();
    let ans = evaluate(&store, WORLD, &prog, PROFILE, None).unwrap();
    assert_eq!(marginal_for(&ans, "X", "on").as_deref(), Some("1/5"));
}

// ── Dependency joint: correlated facts differ from the independence reading ─

#[test]
fn dependency_joint_marginal_uses_the_joint() {
    // a and b are perfectly correlated: joint(0.5, a, b), joint(0.5).
    // both :- a, b.  P(both) = 0.5  (vs 0.5*0.5=0.25 under independence).
    let store = WorldStore::new().unwrap();
    let src = format!(
        ":- prefix(ex, '{BASE}').\n\
             :- probability_model(dependency).\n\
             :- joint(0.5, ex:a(ex:s, ex:on), ex:b(ex:s, ex:on)).\n\
             :- joint(0.5).\n\
             ex:both(S, ex:on) :- ex:a(S, ex:on), ex:b(S, ex:on).\n\
             ?- ex:both(ex:s, X).\n"
    );
    let prog = parse_query_program(&src).unwrap();
    let ans = evaluate(&store, WORLD, &prog, PROFILE, None).unwrap();
    assert_eq!(
        marginal_for(&ans, "X", "on").as_deref(),
        Some("1/2"),
        "perfectly-correlated joint gives 0.5, not the independent 0.25: {ans:?}"
    );
}

// ── AC2: confidence is NOT promoted to probability ────────────────────────

#[test]
fn confidence_is_not_a_probability_guard() {
    // diagnosis is asserted with confidence 0.9 — under ProbabilisticProfile with
    // a declared model, its marginal MUST be 1.0 (an asserted fact), NEVER 0.9.
    let store = WorldStore::new().unwrap();
    let src = format!(
        ":- prefix(ex, '{BASE}').\n\
             :- probability_model(full_independence).\n\
             :- confidence(ex:diagnosis(ex:patient, ex:flu), 0.9).\n\
             ?- ex:diagnosis(ex:patient, X).\n"
    );
    let prog = parse_query_program(&src).unwrap();
    let ans = evaluate(&store, WORLD, &prog, PROFILE, None).unwrap();
    assert_eq!(ans.status_str(), "ok");
    let m = marginal_for(&ans, "X", "flu");
    assert_eq!(
        m.as_deref(),
        Some("1/1"),
        "confidence must NOT become probability: {ans:?}"
    );
}

// ── No-model refusal guard ────────────────────────────────────────────────

#[test]
fn no_declared_model_refuses_with_unknown() {
    // A probability fact with NO probability_model → unknown (never assume independence).
    // The parser allows this; the evaluator refuses.
    let store = WorldStore::new().unwrap();
    let src = format!(
        ":- prefix(ex, '{BASE}').\n\
             :- probability(ex:rain(ex:today, ex:true), 0.5).\n\
             ex:wet(D, ex:true) :- ex:rain(D, ex:true).\n\
             ?- ex:wet(ex:today, X).\n"
    );
    let prog = parse_query_program(&src).unwrap();
    let ans = evaluate(&store, WORLD, &prog, PROFILE, None).unwrap();
    assert_eq!(ans.status_str(), "unknown");
    assert!(
        ans.bindings.is_empty(),
        "refusal yields no marginals: {ans:?}"
    );
}

#[test]
fn a_model_in_the_world_does_not_replace_the_query_selected_model() {
    let store = WorldStore::new().unwrap();
    store.insert_quad(
        WORLD,
        &format!("{BASE}catalogue-model"),
        "https://blackcatinformatics.ca/logic/instanceOf",
        "https://blackcatinformatics.ca/logic/ProbabilityModel",
    );
    let body = format!(
        ":- prefix(ex, '{BASE}').\n\
         :- probability(ex:rain(ex:today, ex:true), 0.5).\n\
         ?- ex:rain(ex:today, X).\n"
    );
    let unselected = parse_query_program(&body).unwrap();
    let refused = evaluate(&store, WORLD, &unselected, PROFILE, None).unwrap();
    assert_eq!(refused.status_str(), "unknown");
    assert!(refused.bindings.is_empty());

    let selected =
        parse_query_program(&format!(":- probability_model(full_independence).\n{body}")).unwrap();
    let answered = evaluate(&store, WORLD, &selected, PROFILE, None).unwrap();
    assert_eq!(answered.status_str(), "ok");
    assert_eq!(marginal_for(&answered, "X", "true").as_deref(), Some("1/2"));
}

#[test]
fn prob_status_string_round_trips() {
    // The typed ReasoningResult losslessly carries the prob status.
    assert_eq!(
        prob_status_string(&prob_result(
            ProbStatus::Ok,
            WORLD,
            "contract-hash",
            crate::result::ResultPayload::Marginals(vec![])
        )),
        ProbStatus::Ok.as_str()
    );
    assert_eq!(
        prob_status_string(&prob_result(
            ProbStatus::Unknown,
            WORLD,
            "contract-hash",
            crate::result::ResultPayload::Marginals(vec![])
        )),
        ProbStatus::Unknown.as_str()
    );
}

#[test]
fn prob_unknown_is_unsupported_not_evaluated() {
    use crate::result::{EvaluationStatus, InformationState};
    // A no-declared-model refusal is unsupported + not-evaluated — explicitly
    // NOT the Belnap `neither`, and distinct from cf's revision-tie unknown.
    let r = prob_result(
        ProbStatus::Unknown,
        WORLD,
        "contract-hash",
        crate::result::ResultPayload::Marginals(vec![]),
    );
    assert_eq!(r.evaluation, EvaluationStatus::Unsupported);
    assert_eq!(r.information, InformationState::NotEvaluated);
    assert!(r.validate().is_ok());
}

// ── Deterministic EDB facts participate with probability 1.0 ──────────────

#[test]
fn edb_fact_is_deterministic_probability_one() {
    let store = WorldStore::new().unwrap();
    store.insert_quad(
        WORLD,
        &format!("{BASE}s"),
        &format!("{BASE}known"),
        &format!("{BASE}yes"),
    );
    let src = format!(
        ":- prefix(ex, '{BASE}').\n\
             :- probability_model(full_independence).\n\
             ?- ex:known(ex:s, X).\n"
    );
    let prog = parse_query_program(&src).unwrap();
    let ans = evaluate(&store, WORLD, &prog, PROFILE, None).unwrap();
    assert_eq!(marginal_for(&ans, "X", "yes").as_deref(), Some("1/1"));
}

// ── Duplicate probabilistic fact is rejected (no double-counting) ─────────

#[test]
fn duplicate_probability_fact_is_rejected() {
    // The same fact declared twice would be counted as two independent
    // variables, corrupting the marginal — must hard-fail.
    let store = WorldStore::new().unwrap();
    let src = format!(
        ":- prefix(ex, '{BASE}').\n\
             :- probability_model(full_independence).\n\
             :- probability(ex:rain(ex:today, ex:yes), 0.5).\n\
             :- probability(ex:rain(ex:today, ex:yes), 0.3).\n\
             ?- ex:rain(ex:today, X).\n"
    );
    let prog = parse_query_program(&src).unwrap();
    let err = evaluate(&store, WORLD, &prog, PROFILE, None).unwrap_err();
    assert!(
        err.message().contains("duplicate"),
        "unexpected error: {err}"
    );
}

// ── Too many independent facts is refused, not panicked ───────────────────

#[test]
fn too_many_independent_facts_is_rejected() {
    // 2^N enumeration is capped: over MAX_INDEPENDENT_FACTS hard-fails with a
    // clear message rather than overflowing the shift or exhausting memory.
    let store = WorldStore::new().unwrap();
    let mut src = format!(
        ":- prefix(ex, '{BASE}').\n\
             :- probability_model(full_independence).\n"
    );
    for i in 0..(MAX_INDEPENDENT_FACTS + 1) {
        src.push_str(&format!(":- probability(ex:f{i}(ex:s, ex:yes), 0.5).\n"));
    }
    src.push_str("?- ex:f0(ex:s, X).\n");
    let prog = parse_query_program(&src).unwrap();
    let err = evaluate(&store, WORLD, &prog, PROFILE, None).unwrap_err();
    assert!(
        err.message().contains("too many"),
        "unexpected error: {err}"
    );
}

// ── Only the positive binary Horn fragment is admitted ────────────────────

/// A complete-for-fragment marginal is issued only for the program the weighted
/// model counter actually evaluates. Cut, default negation, a builtin and a
/// non-binary atom are refused before enumeration; none is dropped from a rule body
/// while the result still claims an exact, complete answer. (Dropping the negated
/// literal below would report `P(p(a, b)) = 0.5` where the program entails `0`.)
#[test]
fn literals_outside_positive_binary_horn_are_refused_not_dropped() {
    let store = WorldStore::new().unwrap();
    for (rule, refusal) in [
        ("ex:p(X, Y) :- ex:q(X, Y), !.", "cut"),
        ("ex:p(X, Y) :- ex:q(X, Y), \\+ ex:r(X, Y).", "negates"),
        ("ex:p(X, N) :- ex:q(X, M), N is M + 1.", "builtin"),
        ("ex:p(X, Y) :- ex:q(X, Y, X).", "arity 3"),
    ] {
        let src = format!(
            ":- prefix(ex, '{BASE}').\n\
                 :- probability_model(full_independence).\n\
                 :- probability(ex:q(ex:a, ex:b), 0.5).\n\
                 ex:r(ex:a, ex:b).\n\
                 {rule}\n\
                 ?- ex:p(ex:a, Y).\n"
        );
        let prog = parse_query_program(&src).unwrap();
        let err = evaluate(&store, WORLD, &prog, PROFILE, None).unwrap_err();
        assert!(
            err.message().contains(refusal),
            "{rule}: unexpected error: {err}"
        );
    }
}

/// A rule whose head variable no positive body atom binds derives nothing for that
/// variable, so evaluating it would report a complete marginal set with the bindings
/// silently omitted. Admission refuses it with a probabilistic diagnostic instead,
/// whether the head variable is the one a body atom leaves free or the rule has no body.
#[test]
fn an_unsafe_head_is_refused_not_evaluated_to_a_complete_result() {
    let store = WorldStore::new().unwrap();
    for rule in [
        "ex:p(X, Y) :- ex:q(X, Z).",
        "ex:p(X, ex:b) :- ex:q(ex:a, ex:b).",
        "ex:p(X, ex:b).",
    ] {
        let src = format!(
            ":- prefix(ex, '{BASE}').\n\
                 :- probability_model(full_independence).\n\
                 :- probability(ex:q(ex:a, ex:b), 0.5).\n\
                 {rule}\n\
                 ?- ex:p(ex:a, Y).\n"
        );
        let prog = parse_query_program(&src).unwrap();
        let err = evaluate(&store, WORLD, &prog, PROFILE, None).unwrap_err();
        assert!(
            err.message().contains("not bound by a positive body atom"),
            "{rule}: unexpected error: {err}"
        );
    }

    let safe = format!(
        ":- prefix(ex, '{BASE}').\n\
             :- probability_model(full_independence).\n\
             :- probability(ex:q(ex:a, ex:b), 0.5).\n\
             ex:p(X, Y) :- ex:q(X, Y).\n\
             ?- ex:p(ex:a, Y).\n"
    );
    let prog = parse_query_program(&safe).unwrap();
    let ans = evaluate(&store, WORLD, &prog, PROFILE, None).unwrap();
    assert_eq!(marginal_for(&ans, "Y", "b").as_deref(), Some("1/2"));
}

/// A structured (function-symbol) argument is outside the flat binary fragment. A
/// body-less fact carrying one is refused rather than silently dropped from the
/// closure while the result still claims completeness.
#[test]
fn a_structured_argument_in_a_fact_is_refused_not_dropped() {
    let store = WorldStore::new().unwrap();
    let src = format!(
        ":- prefix(ex, '{BASE}').\n\
             :- probability_model(full_independence).\n\
             :- probability(ex:q(ex:a, ex:b), 0.5).\n\
             ?- ex:q(ex:a, Y).\n"
    );
    let mut prog = parse_query_program(&src).unwrap();
    let mut dag = gmeow_term_arena::engine::TermDag::new();
    let node = dag.intern_leaf(&purrdf::TermValue::iri("https://example.org/prob/opaque"));
    prog.rules.push(QRule {
        head: QAtom {
            pred: format!("{BASE}p"),
            args: vec![
                QTerm::Struct(crate::query_ir::StructNode::wrap(node, dag.arena())),
                QTerm::Const(const_iri("b")),
            ],
        },
        body: vec![],
    });
    let err = evaluate(&store, WORLD, &prog, PROFILE, None).unwrap_err();
    assert!(
        err.message().contains("structured argument"),
        "unexpected error: {err}"
    );
}

// ── Malformed joint table: probabilities must sum to one ──────────────────

#[test]
fn joint_probabilities_must_sum_to_one() {
    let store = WorldStore::new().unwrap();
    let src = format!(
        ":- prefix(ex, '{BASE}').\n\
             :- probability_model(dependency).\n\
             :- joint(0.5, ex:a(ex:s, ex:on)).\n\
             :- joint(0.50000000000000000000000000000000000000001).\n\
             ?- ex:a(ex:s, X).\n"
    );
    let prog = parse_query_program(&src).unwrap();
    let err = evaluate(&store, WORLD, &prog, PROFILE, None).unwrap_err();
    assert!(
        err.message().contains("sum to 1"),
        "unexpected error: {err}"
    );
}

/// A tiny joint × independent product survives enumeration, reduction and
/// typed answer serialization. A zero-mass sibling contributes no binding.
#[test]
fn tiny_mixed_marginal_survives_exact_wire_round_trip() {
    let source = format!(
        ":- prefix(ex, '{BASE}').\n\
         :- probability_model(dependency).\n\
         :- joint(1/3, ex:a(ex:s, ex:on)).\n\
         :- joint(2/3).\n\
         :- probability(ex:b(ex:s, ex:on), 3e-400).\n\
         :- probability(ex:b(ex:s, ex:off), 0).\n\
         ?- ex:a(ex:s, ex:on), ex:b(ex:s, X).\n"
    );
    let program = parse_query_program(&source).expect("valid decimal and fractional masses");
    let answer = evaluate(
        &WorldStore::new().expect("empty world"),
        WORLD,
        &program,
        PROFILE,
        None,
    )
    .expect("bounded exact enumeration");
    assert_eq!(answer.bindings.len(), 1);
    let crate::result::ResultPayload::Marginals(rows) = answer.result.payload() else {
        panic!("expected typed marginal rows")
    };
    assert_eq!(rows, &answer.bindings);
    let wire = serde_json::to_value(&rows[0]).expect("serializable marginal");
    assert_eq!(wire["probability"]["numerator"], "1");
    assert_eq!(
        wire["probability"]["denominator"],
        format!("1{}", "0".repeat(400))
    );
    assert_eq!(
        serde_json::from_value::<ProbBinding>(wire).expect("canonical fraction"),
        rows[0]
    );
}

/// A malformed or oversized mass cannot acquire a rounded unit value or
/// an exact-preservation claim.
#[test]
fn impossible_masses_and_excessive_products_are_refused() {
    for token in [
        "1.00000000000000000000000000001",
        "-1e-400",
        "1/0",
        "NaN",
        "1e-99999999",
    ] {
        let source = format!(
            ":- prefix(ex, '{BASE}').\n\
             :- probability_model(full_independence).\n\
             :- probability(ex:a(ex:s, ex:on), {token}).\n\
             ?- ex:a(ex:s, X).\n"
        );
        assert!(parse_query_program(&source).is_err(), "{token}");
    }
    let source = format!(
        ":- prefix(ex, '{BASE}').\n\
         :- probability_model(full_independence).\n\
         :- probability(ex:a(ex:s, ex:on), 1e-3000).\n\
         :- probability(ex:b(ex:s, ex:on), 1e-3000).\n\
         ?- ex:a(ex:s, X), ex:b(ex:s, X).\n"
    );
    let program = parse_query_program(&source).expect("each operand fits the budget");
    let failure = evaluate(
        &WorldStore::new().expect("empty world"),
        WORLD,
        &program,
        PROFILE,
        None,
    )
    .expect_err("the exact product exceeds the component budget");
    assert!(failure.is::<gmeow_math::ExactResourceLimit>());
}

// ── row_schema facet: declared schema is validated and attached ────────────

/// A matching schema: the result binds IRI-valued `X`; the schema declares
/// `Required Iri` for `X`. Schema is attached and `row_schema.is_some()`.
#[test]
fn declared_schema_matching_attaches_row_schema() {
    use gmeow_logic_compile::result_shape::{
        ColumnBinding, ColumnKind, ResultColumn, ResultShape, RowCardinality,
    };

    let store = WorldStore::new().unwrap();
    let src = format!(
        ":- prefix(ex, '{BASE}').\n\
             :- probability_model(full_independence).\n\
             :- probability(ex:rain(ex:today, ex:true), 0.5).\n\
             ex:wet(D, ex:true) :- ex:rain(D, ex:true).\n\
             ?- ex:wet(ex:today, X).\n"
    );
    let prog = parse_query_program(&src).unwrap();

    // Declare: one Required IRI column `X`, any number of rows.
    let schema = ResultShape::new(
        vec![ResultColumn {
            var: "X".to_owned(),
            kind: ColumnKind::Iri,
            binding: ColumnBinding::Required,
        }],
        RowCardinality::Contains,
    );

    let ans = evaluate(&store, WORLD, &prog, PROFILE, Some(schema)).unwrap();
    assert_eq!(ans.status_str(), "ok");
    assert!(
        ans.result.row_schema.is_some(),
        "row_schema must be attached when a declared schema matches"
    );
}

/// A mismatching schema: the result binds IRI-valued `X`; the schema declares
/// `Required BlankNode` for `X`. Must return Err (ContractViolation propagated).
#[test]
fn declared_schema_mismatch_returns_err() {
    use gmeow_logic_compile::result_shape::{
        ColumnBinding, ColumnKind, ResultColumn, ResultShape, RowCardinality,
    };

    let store = WorldStore::new().unwrap();
    let src = format!(
        ":- prefix(ex, '{BASE}').\n\
             :- probability_model(full_independence).\n\
             :- probability(ex:rain(ex:today, ex:true), 0.5).\n\
             ex:wet(D, ex:true) :- ex:rain(D, ex:true).\n\
             ?- ex:wet(ex:today, X).\n"
    );
    let prog = parse_query_program(&src).unwrap();

    // Declare: `X` must be a blank-node — but the binding is an IRI → mismatch.
    let schema = ResultShape::new(
        vec![ResultColumn {
            var: "X".to_owned(),
            kind: ColumnKind::BlankNode,
            binding: ColumnBinding::Required,
        }],
        RowCardinality::Contains,
    );

    let err = evaluate(&store, WORLD, &prog, PROFILE, Some(schema)).unwrap_err();
    assert!(
        err.message().contains("result-shape violation"),
        "ContractViolation must be propagated as Err: {err}"
    );
}

// ── Completeness is bound to the certified fragment and the contract ──────

fn independent_program(prob: &str, goal_var: &str) -> QProgram {
    parse_query_program(&format!(
        ":- prefix(ex, '{BASE}').\n\
             :- probability_model(full_independence).\n\
             :- probability(ex:rain(ex:today, ex:true), {prob}).\n\
             ex:wet(D, ex:true) :- ex:rain(D, ex:true).\n\
             ?- ex:wet(ex:today, {goal_var}).\n"
    ))
    .unwrap()
}

/// INVARIANT: a complete probabilistic result names the positive binary Horn
/// fragment that warrants it and carries a contract identity that digests the
/// program (not the literal `probabilistic`); a refusal names no fragment.
#[test]
fn complete_probabilistic_result_certifies_the_horn_fragment_and_binds_its_program() {
    let store = WorldStore::new().unwrap();
    let evaluate_with = |prob: &str| {
        evaluate(
            &store,
            WORLD,
            &independent_program(prob, "X"),
            PROFILE,
            None,
        )
        .unwrap()
    };
    let half = evaluate_with("0.5");
    assert_eq!(
        half.result.completeness,
        crate::result::CompletenessStatus::CompleteForFragment
    );
    assert_eq!(
        half.result.provenance.certified_fragment.as_deref(),
        Some(FRAGMENT)
    );
    assert!(half.result.validate().is_ok());

    let identity = &half.result.provenance.contract_hash;
    assert_ne!(identity, "probabilistic");
    assert_eq!(identity.len(), 64, "a hex BLAKE3 digest: {identity}");
    assert_eq!(
        identity,
        &evaluate_with("2/4").result.provenance.contract_hash
    );
    assert_ne!(
        identity,
        &evaluate_with("0.25").result.provenance.contract_hash,
        "the declared probabilities are part of the program"
    );

    let no_model = parse_query_program(&format!(
        ":- prefix(ex, '{BASE}').\n\
             :- probability(ex:rain(ex:today, ex:true), 0.5).\n\
             ?- ex:rain(ex:today, X).\n"
    ))
    .unwrap();
    let refused = evaluate(&store, WORLD, &no_model, PROFILE, None).unwrap();
    assert_eq!(refused.result.provenance.certified_fragment, None);
    assert_eq!(refused.result.provenance.contract_hash.len(), 64);
}
