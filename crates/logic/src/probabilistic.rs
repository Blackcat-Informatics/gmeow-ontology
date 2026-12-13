// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Probabilistic / weighted inference under `logic:ProbabilisticProfile` (v6).
//!
//! Compute exact marginal probabilities by weighted model counting.
//!
//! # Semantics
//!
//! A probabilistic fact (`:- probability(pred(S,O), p).`) is a Bernoulli variable.
//! A **total choice** θ fixes a truth value for every probabilistic variable. Under
//! the declared model:
//!
//! - [`QProbModel::FullIndependence`] (`logic:FullIndependence`): every probabilistic
//!   fact is independent, so `P(θ) = ∏_{f true in θ} p_f · ∏_{f false in θ} (1 − p_f)`.
//! - [`QProbModel::Dependency`] (`logic:DependencyModel`): an explicit joint table over a
//!   correlated fact set replaces the product for those facts; any `probability(...)`
//!   fact outside the correlated set stays independent and factorizes as usual.
//! - [`QProbModel::Artifact`] (`:- probability_model_artifact(...)`): one `math:` joint
//!   table artifact in the queried world that the query selects by IRI. It is validated
//!   against the world and lowered to a [`QProbModel::Dependency`] before enumeration;
//!   a selection that cannot be validated is refused with a [`ModelSelectionFailure`],
//!   and the answer retains the [`SelectedModel`] identity.
//!
//! For each θ we compute the **least Herbrand model** of `(Horn rules ∪ deterministic
//! facts ∪ the facts θ makes true)`. The **marginal** of a query binding is the sum of
//! `P(θ)` over the choices whose model derives it. Exact enumeration is `#P-hard`
//! in general. The evaluator bounds both choice count and rational components.
//!
//! # Epistemic hygiene (the named failure mode this prevents)
//!
//! Probabilities enter ONLY through `:- probability(...)` / `:- joint(...)` or the
//! `logic:jointProbability` masses of an explicitly selected artifact. A
//! `:- confidence(...)` annotation is treated as metadata on an asserted (deterministic)
//! fact and is **never** read as a probability — the structural confidence≠probability
//! guard (LOGIC-SEMANTICS §Confidence, probability, weight, and evidence). And with
//! probabilistic facts but **no declared model**, inference REFUSES (returns
//! [`ProbStatus::Unknown`]) rather than silently assuming independence.

mod model_selection;
#[cfg(test)]
mod test_support;

use gmeow_math::{ExactRational, exact};
use std::collections::{BTreeMap, BTreeSet, HashSet};

pub use gmeow_math::Probability;

use crate::profile_gate::is_probabilistic_profile;
use crate::query_ir::{QAtom, QBodyLit, QGoal, QProbModel, QProgram, QRule, QTerm};
use crate::store::WorldStore;

pub use model_selection::{ModelSelectionFailure, ModelSelectionFailureKind, SelectedModel};

/// Wrap a probabilistic-inference condition message as a typed diagnostic on the
/// shared substrate, preserving the authored text verbatim.
fn probabilistic_err(detail: String) -> gmeow_errors::Diag {
    gmeow_errors::Diag::of_kind(crate::error::Probabilistic { detail })
}

/// Bound the depth of the binary choice tree and the full joint cross product.
const MAX_INDEPENDENT_FACTS: usize = 20;
const MAX_CHOICES: usize = 1 << MAX_INDEPENDENT_FACTS;

/// The certified fragment a complete probabilistic result is relative to:
/// `logic:PositiveBinaryHornFragment`, binary Horn rules whose bodies are positive
/// atoms, with probabilistic facts under a declared probability model and at most
/// [`MAX_INDEPENDENT_FACTS`] independent facts. A program outside it is refused,
/// never evaluated by dropping the literals the fragment does not carry.
pub const FRAGMENT: &str = "https://blackcatinformatics.ca/logic/PositiveBinaryHornFragment";

/// Content identity of one probabilistic evaluation contract: the certified
/// fragment, the reasoning contract, the program (rules, goal, probabilistic
/// facts, model and confidence annotations), the profile and the enumeration and
/// exact-arithmetic budgets.
fn contract_identity(
    program: &QProgram,
    profile: &str,
    selected: Option<&SelectedModel>,
) -> String {
    let mut facts: Vec<String> = program
        .prob_facts
        .iter()
        .map(|f| format!("{} p={}", crate::counterfactual::atom_str(&f.atom), f.prob))
        .collect();
    facts.sort();
    let model = match &program.prob_model {
        None => "model:none".to_owned(),
        Some(QProbModel::FullIndependence) => "model:independence".to_owned(),
        Some(QProbModel::Dependency { joints }) => {
            format!("model:dependency\n{}", dependency_rows(joints).join("\n"))
        }
        Some(QProbModel::Artifact(selection)) => {
            format!("model:artifact <{}>", selection.artifact)
        }
    };
    let selected =
        selected.map(|model| format!("{} {} {}", model.artifact, model.kind, model.digest));
    let mut confidences: Vec<String> = program
        .confidences
        .iter()
        .map(|c| {
            format!(
                "{} c={}",
                crate::counterfactual::atom_str(&c.atom),
                c.confidence
            )
        })
        .collect();
    confidences.sort();
    let declarations = format!(
        "{}\n--\n{model}\n--\n{}",
        facts.join("\n"),
        confidences.join("\n")
    );
    let budgets = format!(
        "exact-rational-v1;max_independent_facts={MAX_INDEPENDENT_FACTS};max_choices={MAX_CHOICES};max_numeric_bytes={};max_exponent={};max_limbs={}",
        exact::MAX_NUMERIC_BYTES,
        exact::MAX_DECIMAL_EXPONENT,
        exact::MAX_RATIONAL_LIMBS
    );
    let rules = crate::counterfactual::hash_rules(program);
    let goal = crate::counterfactual::hash_goal(&program.goal);
    let engine = crate::runtime::EngineContract::current();
    let profile = crate::profile_gate::canonical_profile_identity(profile);
    let mut components: Vec<&[u8]> = vec![
        FRAGMENT.as_bytes(),
        engine.descriptor_hash.as_bytes(),
        profile.as_bytes(),
        &rules[..],
        &goal[..],
        declarations.as_bytes(),
        budgets.as_bytes(),
    ];
    // A selected artifact is part of the contract only when the query selects one, so
    // every other probabilistic contract keeps its identity.
    if let Some(selected) = &selected {
        components.push(selected.as_bytes());
    }
    crate::versioning::evaluator_contract_identity("probabilistic", &components)
}

/// The canonical, order-independent rendering of a joint table's rows.
fn dependency_rows(joints: &[crate::query_ir::QJointOutcome]) -> Vec<String> {
    let mut rows: Vec<String> = joints
        .iter()
        .map(|j| {
            let mut atoms: Vec<String> = j
                .true_atoms
                .iter()
                .map(crate::counterfactual::atom_str)
                .collect();
            atoms.sort();
            format!("{} p={}", atoms.join(","), j.prob)
        })
        .collect();
    rows.sort();
    rows
}

/// A ground RDF fact: `(bare predicate IRI, subject const, object const)`.
///
/// Subject/object are in canonical `<iri>`/n3-literal form — the same surface
/// [`QTerm::Const`] and [`crate::provenance::term_n3`] use — so matching is string
/// equality.
type Fact = (String, String, String);

/// Status of a probabilistic resolution.
///
/// Engine-internal: the *public* answer status is the typed
/// [`crate::result::ReasoningResult`] on [`ProbAnswer`], folded via [`prob_result`];
/// the byte-pinned conformance string projects back via [`prob_status_string`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProbStatus {
    /// Marginals computed.
    Ok,
    /// Refused: probabilistic facts present with no declared probability model.
    Unknown,
}

/// Fold the engine-internal [`ProbStatus`] into the typed shared
/// [`crate::result::ReasoningResult`] — the canonical answer status. A
/// no-declared-model refusal is `unsupported` + `not-evaluated` (NOT the Belnap
/// `neither`); a computed run is `completed` + `complete-for-fragment` with
/// `information=undetermined` (the graded marginal carries no discretization
/// policy, SEMANTICS:303-305).
///
/// `world` is propagated into [`ResultProvenance`] (lossless, fixes the prior
/// empty-string drop). `payload` carries the marginal bindings for the `Ok` path
/// or an empty [`ResultPayload::Marginals`] for the refusal path — never
/// [`ResultPayload::Empty`], so the typed model is fully lossless.
/// `projection_class` mirrors `preservation` (same idiom as result.rs:821/:883).
fn prob_result(
    status: ProbStatus,
    world: &str,
    contract_hash: &str,
    payload: crate::result::ResultPayload,
) -> crate::result::ReasoningResult {
    use crate::result::{
        CompletenessStatus, EvaluationStatus, InformationState, InputStatus, PreservationClaim,
        ReasoningResult, ResultProvenance,
    };
    let mut provenance = ResultProvenance::native(contract_hash, world);
    match status {
        ProbStatus::Ok => {
            let preservation = PreservationClaim::exact();
            provenance.projection_class = preservation.clone();
            provenance.certified_fragment = Some(FRAGMENT.to_owned());
            ReasoningResult::new(
                InputStatus::Valid,
                EvaluationStatus::Completed,
                CompletenessStatus::CompleteForFragment,
                preservation,
                InformationState::Undetermined,
                provenance,
                payload,
            )
        }
        ProbStatus::Unknown => {
            let preservation = PreservationClaim::default();
            provenance.projection_class = preservation.clone();
            ReasoningResult::new(
                InputStatus::Valid,
                EvaluationStatus::Unsupported,
                CompletenessStatus::Unknown,
                preservation,
                InformationState::NotEvaluated,
                provenance,
                payload,
            )
        }
    }
}

/// Project a probabilistic [`crate::result::ReasoningResult`] back to the
/// byte-pinned conformance answer string (`ok`/`unknown`). The lossless inverse
/// of [`prob_result`].
pub fn prob_status_string(result: &crate::result::ReasoningResult) -> &'static str {
    use crate::result::EvaluationStatus;
    if result.evaluation == EvaluationStatus::Unsupported {
        "unknown"
    } else {
        "ok"
    }
}

/// One answer binding with its marginal probability.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProbBinding {
    /// Goal-variable bindings (variable name → canonical constant). Empty for a
    /// fully-ground goal.
    pub vars: BTreeMap<String, String>,
    /// The reduced marginal probability of this binding.
    pub probability: Probability,
}

/// The result of a probabilistic query.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbAnswer {
    /// Bindings with non-zero marginal, canonically sorted.
    pub bindings: Vec<ProbBinding>,
    /// The typed shared result status — the canonical answer status. The
    /// historical string projects from it via [`prob_status_string`].
    pub result: crate::result::ReasoningResult,
    /// The model artifact the query explicitly selected and the answer was computed
    /// under; `None` when the query declares its model inline.
    pub selected_model: Option<SelectedModel>,
}

impl ProbAnswer {
    /// The byte-pinned conformance status string for this answer.
    pub fn status_str(&self) -> &'static str {
        prob_status_string(&self.result)
    }
}

/// Evaluate a probabilistic query program against `world` in `store`.
///
/// `profile` must denote `logic:ProbabilisticProfile` (the caller routes on this).
///
/// `declared_row_schema`: when `Some`, the result's bindings are validated against
/// the caller's declared schema and the schema is attached via
/// [`crate::result::ReasoningResult::with_declared_row_schema`] as a post-step.
/// When `None`, behaviour is unchanged.
///
/// # Errors
///
/// Returns a typed probabilistic diagnostic on a malformed model (bad probability token, joint
/// probabilities not summing to one, an atom that is both correlated and independent),
/// on a selected model artifact that is absent, not an evaluable probability model,
/// malformed or not covering a queried variable (its source is a
/// [`ModelSelectionFailure`]; no default model replaces the selection),
/// a program outside the positive binary Horn fragment (cut, default negation, a
/// builtin literal, or a non-binary atom), an unbound probability variable, or a
/// [`crate::result_shape::ContractViolation`] when the declared schema does not
/// match the result bindings.
pub fn evaluate(
    store: &WorldStore,
    world: &str,
    program: &QProgram,
    profile: &str,
    declared_row_schema: Option<crate::result_shape::ResultShape>,
) -> gmeow_errors::Result<ProbAnswer> {
    if !is_probabilistic_profile(profile) {
        return Err(probabilistic_err(format!(
            "probabilistic::evaluate called with non-probabilistic profile {profile:?}"
        )));
    }

    // An explicitly selected artifact is validated against the world and lowered to
    // the joint table the rest of the evaluation runs under; a model that is merely
    // present in the world is never read.
    let lowered;
    let (program, selected_model) = match &program.prob_model {
        Some(QProbModel::Artifact(selection)) => {
            let resolved = model_selection::resolve(store, world, selection)?;
            lowered = QProgram {
                prob_model: Some(resolved.model),
                ..program.clone()
            };
            (&lowered, Some(resolved.identity))
        }
        _ => (program, None),
    };

    admit_positive_binary_horn(program)?;

    let contract = contract_identity(program, profile, selected_model.as_ref());

    // ── Refusal guard: probabilistic facts but no declared model → unknown ────
    // Never silently assume independence over the logic:probability facts.
    if !program.prob_facts.is_empty() && program.prob_model.is_none() {
        let result = prob_result(
            ProbStatus::Unknown,
            world,
            &contract,
            crate::result::ResultPayload::Marginals(vec![]),
        );
        let result = if let Some(schema) = declared_row_schema {
            result
                .with_declared_row_schema(schema)
                .map_err(|v| probabilistic_err(v.to_string()))?
        } else {
            result
        };
        return Ok(ProbAnswer {
            bindings: vec![],
            result,
            selected_model,
        });
    }

    // ── Controlled facts: those whose truth a probabilistic choice fixes ──────
    // Probabilistic facts and all atoms named by any joint outcome. These are
    // EXCLUDED from the deterministic set so the enumeration fully controls them
    // (a base triple accidentally also asserted in the EDB must not pin them true).
    let mut controlled: HashSet<Fact> = HashSet::new();
    for pf in &program.prob_facts {
        controlled.insert(atom_to_fact(&pf.atom)?);
    }
    if let Some(QProbModel::Dependency { joints }) = &program.prob_model {
        for j in joints {
            for a in &j.true_atoms {
                controlled.insert(atom_to_fact(a)?);
            }
        }
    }

    // ── Deterministic facts D ─────────────────────────────────────────────────
    // EDB (materialized world) + body-less program facts + confidence-annotated
    // atoms (asserted facts; the confidence value is metadata, never a probability),
    // minus the controlled set.
    let mut deterministic: HashSet<Fact> = HashSet::new();
    for q in store.quads_in_world(world) {
        // q = [subject, predicate, object, world]; predicate is `<iri>` → bare.
        let pred = strip_angle(&q[1]);
        deterministic.insert((pred, q[0].clone(), q[2].clone()));
    }
    for rule in &program.rules {
        if rule.body.is_empty()
            && let Some(f) = ground_atom_to_fact(&rule.head)
        {
            deterministic.insert(f);
        }
    }
    for c in &program.confidences {
        deterministic.insert(atom_to_fact(&c.atom)?);
    }
    for f in &controlled {
        deterministic.remove(f);
    }

    // ── Horn rules (non-fact rules) ───────────────────────────────────────────
    let rules: Vec<&QRule> = program
        .rules
        .iter()
        .filter(|r| !r.body.is_empty())
        .collect();

    // Each choice contributes its exact mass once per distinct answer. The map
    // orders bindings lexicographically and contains no zero-mass rows.
    let mut marginals: BTreeMap<BTreeMap<String, String>, ExactRational> = BTreeMap::new();
    for_each_choice(program, &mut |true_facts, weight| {
        let mut facts = deterministic.clone();
        facts.extend(true_facts.iter().cloned());
        let model = closure(facts, &rules);
        for binding in goal_bindings(&program.goal, &model) {
            let mass = marginals.entry(binding).or_insert_with(ExactRational::zero);
            *mass = mass.checked_add(weight.value())?;
        }
        Ok(())
    })?;

    let bindings = marginals
        .into_iter()
        .map(|(vars, mass)| {
            Ok(ProbBinding {
                vars,
                probability: Probability::try_from(mass)?,
            })
        })
        .collect::<gmeow_errors::Result<Vec<_>>>()?;

    let result = prob_result(
        ProbStatus::Ok,
        world,
        &contract,
        crate::result::ResultPayload::Marginals(bindings.clone()),
    );
    let result = if let Some(schema) = declared_row_schema {
        result
            .with_declared_row_schema(schema)
            .map_err(|v| probabilistic_err(v.to_string()))?
    } else {
        result
    };
    Ok(ProbAnswer {
        bindings,
        result,
        selected_model,
    })
}

/// A fact and its false and true branch probabilities.
struct Bernoulli<'a> {
    fact: Fact,
    absent: Probability,
    present: &'a Probability,
}

type ChoiceSink<'a> = dyn FnMut(&[Fact], &Probability) -> gmeow_errors::Result<()> + 'a;

/// Stream one positive-mass leaf at a time, sharing partial products between
/// descendants. The stack and scratch fact list are bounded by the admitted
/// independent depth plus the initial joint assignment.
fn visit_choices(
    independent: &[Bernoulli<'_>],
    facts: &mut Vec<Fact>,
    weight: &Probability,
    sink: &mut ChoiceSink<'_>,
) -> gmeow_errors::Result<()> {
    if weight.value().is_zero() {
        return Ok(());
    }
    let Some((next, rest)) = independent.split_first() else {
        return sink(facts, weight);
    };
    visit_choices(rest, facts, &weight.checked_mul(&next.absent)?, sink)?;
    facts.push(next.fact.clone());
    visit_choices(rest, facts, &weight.checked_mul(next.present)?, sink)?;
    facts.pop();
    Ok(())
}

/// Each joint assignment owns a disjoint part of the probability space. Validate
/// the full table before evaluating any choices, including rows of mass zero.
fn for_each_choice(program: &QProgram, sink: &mut ChoiceSink<'_>) -> gmeow_errors::Result<()> {
    let count = program.prob_facts.len();
    if count > MAX_INDEPENDENT_FACTS {
        return Err(probabilistic_err(format!(
            "too many independent probabilistic facts ({count}); exact weighted model counting is \
             limited to {MAX_INDEPENDENT_FACTS}"
        )));
    }
    let mut independent = Vec::with_capacity(count);
    let mut seen = HashSet::new();
    for pf in &program.prob_facts {
        let fact = atom_to_fact(&pf.atom)?;
        if !seen.insert(fact.clone()) {
            return Err(probabilistic_err(format!(
                "duplicate probability(...) declaration for fact {fact:?}; each probabilistic \
                 fact must be declared at most once"
            )));
        }
        independent.push(Bernoulli {
            fact,
            absent: pf.prob.complement(),
            present: &pf.prob,
        });
    }

    // Canonical order keeps intermediate arithmetic limits independent of input order.
    independent.sort_unstable_by(|a, b| a.fact.cmp(&b.fact));
    let joints = match &program.prob_model {
        Some(QProbModel::Dependency { joints }) => joints,
        Some(QProbModel::Artifact(selection)) => {
            return Err(probabilistic_err(format!(
                "selected artifact <{}> reached enumeration without a joint table",
                selection.artifact
            )));
        }
        Some(QProbModel::FullIndependence) | None => {
            return visit_choices(&independent, &mut Vec::new(), &Probability::one(), sink);
        }
    };
    if joints.len() > MAX_CHOICES >> count {
        return Err(probabilistic_err(format!(
            "{} joint outcomes × 2^{count} independent choices exceeds the limit of {MAX_CHOICES}",
            joints.len()
        )));
    }
    let mut assignments = BTreeMap::new();
    for joint in joints {
        let facts = joint
            .true_atoms
            .iter()
            .map(atom_to_fact)
            .collect::<gmeow_errors::Result<BTreeSet<_>>>()?;
        if let Some(fact) = facts.iter().find(|f| seen.contains(*f)) {
            return Err(probabilistic_err(format!(
                "fact {fact:?} is declared both as an independent probability(...) and in a joint(...) outcome"
            )));
        }
        if assignments.insert(facts, &joint.prob).is_some() {
            return Err(probabilistic_err("duplicate joint(...) assignment".into()));
        }
    }
    let sum = assignments
        .values()
        .try_fold(ExactRational::zero(), |sum, mass| {
            sum.checked_add(mass.value())
        })?;
    if sum != ExactRational::one() {
        return Err(probabilistic_err(format!(
            "joint(...) outcome probabilities must sum to 1; got {sum}"
        )));
    }
    for (facts, mass) in assignments {
        visit_choices(&independent, &mut facts.into_iter().collect(), mass, sink)?;
    }
    Ok(())
}

/// Admit exactly the fragment the weighted model counter evaluates: positive,
/// function-free, binary Horn rules and a binary goal. Over that fragment each total
/// choice has a finite least Herbrand model, so the enumeration is a decision
/// procedure and its result is complete for the fragment.
///
/// # Errors
/// Refuses cut (operational, meaningful only under `ProceduralPrologProfile`),
/// default negation and builtin literals (the per-choice closure has no stratified
/// negation or value generation, so evaluating such a rule without them would report
/// a complete answer for a different program), and any rule head, body, goal,
/// probability, confidence or joint atom that is not binary, any atom carrying a
/// structured (function-symbol) argument, and any rule whose head variable no positive
/// body atom binds (such a rule has no finite ground instance to derive).
fn admit_positive_binary_horn(program: &QProgram) -> gmeow_errors::Result<()> {
    let binary = admit_flat_binary_atom;
    for rule in &program.rules {
        binary(&rule.head, "rule head")?;
        let mut bound: BTreeSet<&str> = BTreeSet::new();
        for literal in &rule.body {
            match literal {
                QBodyLit::Atom(atom) => {
                    binary(atom, "rule body")?;
                    bound.extend(atom.args.iter().filter_map(qterm_var));
                }
                QBodyLit::Cut => {
                    return Err(probabilistic_err(
                        "program contains cut (`!`) under ProbabilisticProfile; cut is \
                         permitted only under ProceduralPrologProfile"
                            .to_owned(),
                    ));
                }
                QBodyLit::Neg(atom) => {
                    return Err(probabilistic_err(format!(
                        "rule for {:?} negates {:?}; ProbabilisticProfile evaluates positive \
                         Horn rules only",
                        rule.head.pred, atom.pred
                    )));
                }
                QBodyLit::Builtin(_) => {
                    return Err(probabilistic_err(format!(
                        "rule for {:?} carries a builtin literal; ProbabilisticProfile \
                         evaluates positive Horn rules only",
                        rule.head.pred
                    )));
                }
            }
        }
        if let Some(unbound) = rule
            .head
            .args
            .iter()
            .filter_map(qterm_var)
            .find(|var| !bound.contains(var))
        {
            return Err(probabilistic_err(format!(
                "rule head {:?} variable {unbound:?} is not bound by a positive body atom; \
                 ProbabilisticProfile evaluates range-restricted rules only",
                rule.head.pred
            )));
        }
    }
    for atom in &program.goal.atoms {
        binary(atom, "goal")?;
    }
    for fact in &program.prob_facts {
        binary(&fact.atom, "probability")?;
    }
    for annotation in &program.confidences {
        binary(&annotation.atom, "confidence")?;
    }
    if let Some(QProbModel::Dependency { joints }) = &program.prob_model {
        for atom in joints.iter().flat_map(|joint| joint.true_atoms.iter()) {
            binary(atom, "joint")?;
        }
    }
    Ok(())
}

/// The variable name of a [`QTerm::Var`], `None` for every other term.
fn qterm_var(term: &QTerm) -> Option<&str> {
    match term {
        QTerm::Var(v) => Some(v.as_str()),
        QTerm::Const(_) | QTerm::Num(_) | QTerm::Struct(_) | QTerm::Triple { .. } => None,
    }
}

/// Admit one atom of the flat binary fragment: exactly two arguments, none structured.
fn admit_flat_binary_atom(atom: &QAtom, role: &str) -> gmeow_errors::Result<()> {
    if atom.args.len() != 2 {
        return Err(probabilistic_err(format!(
            "{role} atom {:?} has arity {}; ProbabilisticProfile evaluates binary atoms only",
            atom.pred,
            atom.args.len()
        )));
    }
    if atom.args.iter().any(|t| matches!(t, QTerm::Struct(_))) {
        return Err(probabilistic_err(format!(
            "{role} atom {:?} carries a structured argument; ProbabilisticProfile evaluates \
             flat atoms only",
            atom.pred
        )));
    }
    Ok(())
}

/// Least-Herbrand-model closure of `facts` under the Horn `rules` (naive fixpoint).
///
/// [`admit_positive_binary_horn`] has already admitted every rule: bodies are positive
/// flat binary atoms, heads are flat binary, and every head variable is bound by a body
/// atom, so each rule binding instantiates a ground head.
fn closure(mut facts: HashSet<Fact>, rules: &[&QRule]) -> HashSet<Fact> {
    loop {
        let mut added = false;
        for rule in rules {
            let body: Vec<QAtom> = rule
                .body
                .iter()
                .filter_map(|l| l.clone().into_atom())
                .collect();
            for binding in solve_conjunction(&body, &facts) {
                if let Some(f) = instantiate_head(&rule.head, &binding)
                    && facts.insert(f)
                {
                    added = true;
                }
            }
        }
        if !added {
            break;
        }
    }
    facts
}

/// All variable bindings satisfying the conjunction `atoms` over `facts`.
fn solve_conjunction(atoms: &[QAtom], facts: &HashSet<Fact>) -> Vec<BTreeMap<String, String>> {
    let mut partials = vec![BTreeMap::new()];
    for atom in atoms {
        let mut next: Vec<BTreeMap<String, String>> = Vec::new();
        for binding in &partials {
            for fact in facts {
                if fact.0 != atom.pred {
                    continue;
                }
                if let Some(b2) = try_match(atom, fact, binding) {
                    next.push(b2);
                }
            }
        }
        partials = next;
        if partials.is_empty() {
            break;
        }
    }
    partials
}

/// Try to match `atom`'s two args against `fact`'s (subject, object) under `binding`.
///
/// Returns the extended binding on success, `None` on a constant clash or variable
/// inconsistency. Predicate equality is the caller's responsibility.
fn try_match(
    atom: &QAtom,
    fact: &Fact,
    binding: &BTreeMap<String, String>,
) -> Option<BTreeMap<String, String>> {
    let comps = [&fact.1, &fact.2];
    let mut b = binding.clone();
    for (i, term) in atom.args.iter().enumerate() {
        let comp = comps[i];
        match term {
            QTerm::Const(c) => {
                if c != comp {
                    return None;
                }
            }
            QTerm::Var(v) => match b.get(v) {
                Some(bound) if bound != comp => return None,
                Some(_) => {}
                None => {
                    b.insert(v.clone(), comp.clone());
                }
            },
            // A bare numeric operand only matches its own decimal text. Probabilistic
            // programs never carry builtins (gated), so this is for exhaustiveness.
            QTerm::Num(n) => {
                if n.to_string() != *comp {
                    return None;
                }
            }
            // A structured term never appears in a probabilistic (flat) program.
            QTerm::Struct(_) => return None,
            // A ground quoted-triple matches only its own canonical surface.
            QTerm::Triple { .. } => {
                if crate::query_ir::qterm_display(term) != *comp {
                    return None;
                }
            }
        }
    }
    Some(b)
}

/// Instantiate a binary head atom to a ground fact under `binding`.
///
/// Returns `None` if a head variable is unbound (no derivation).
fn instantiate_head(head: &QAtom, binding: &BTreeMap<String, String>) -> Option<Fact> {
    let mut comps: Vec<String> = Vec::with_capacity(2);
    for term in &head.args {
        match term {
            QTerm::Const(c) => comps.push(c.clone()),
            QTerm::Var(v) => comps.push(binding.get(v)?.clone()),
            QTerm::Num(n) => comps.push(n.to_string()),
            QTerm::Struct(_) => return None,
            // A ground quoted-triple is a valid ground head component (its canonical surface).
            QTerm::Triple { .. } => comps.push(crate::query_ir::qterm_display(term)),
        }
    }
    Some((head.pred.clone(), comps[0].clone(), comps[1].clone()))
}

/// All distinct goal-variable bindings satisfied by `model`.
fn goal_bindings(goal: &QGoal, model: &HashSet<Fact>) -> Vec<BTreeMap<String, String>> {
    let solved = solve_conjunction(&goal.atoms, model);
    // Deduplicate (the same binding may be produced by multiple fact orders).
    let set: BTreeSet<Vec<(String, String)>> = solved
        .into_iter()
        .map(|b| b.into_iter().collect::<Vec<_>>())
        .collect();
    set.into_iter().map(|v| v.into_iter().collect()).collect()
}

// ── small helpers ─────────────────────────────────────────────────────────────

/// Convert a (possibly variable-bearing) atom to a ground [`Fact`], erroring on a
/// variable — used for `probability`/`joint`/`confidence` atoms, which must be ground.
fn atom_to_fact(atom: &QAtom) -> gmeow_errors::Result<Fact> {
    ground_atom_to_fact(atom).ok_or_else(|| {
        probabilistic_err(format!(
            "atom {:?} must be ground (no variables) in a probabilistic declaration",
            atom.pred
        ))
    })
}

/// Convert an atom to a ground [`Fact`], returning `None` if any arg is a variable.
fn ground_atom_to_fact(atom: &QAtom) -> Option<Fact> {
    let mut comps: Vec<String> = Vec::with_capacity(2);
    for term in &atom.args {
        match term {
            QTerm::Const(c) => comps.push(c.clone()),
            QTerm::Var(_) => return None,
            // A ground probabilistic atom never carries a bare number; treat it as a
            // non-ground/invalid term for fact conversion.
            QTerm::Num(_) => return None,
            QTerm::Struct(_) => return None,
            // A ground quoted-triple is itself a ground value (its canonical surface).
            QTerm::Triple { .. } => comps.push(crate::query_ir::qterm_display(term)),
        }
    }
    if comps.len() != 2 {
        return None;
    }
    Some((atom.pred.clone(), comps[0].clone(), comps[1].clone()))
}

/// Strip surrounding angle brackets from an `<iri>` string; pass other forms through.
fn strip_angle(s: &str) -> String {
    if s.starts_with('<') && s.ends_with('>') && s.len() >= 2 {
        s[1..s.len() - 1].to_owned()
    } else {
        s.to_owned()
    }
}

// ── Unit tests ────────────────────────────────────────────────────────────────

#[path = "probabilistic.tests.rs"]
#[cfg(test)]
mod tests;
