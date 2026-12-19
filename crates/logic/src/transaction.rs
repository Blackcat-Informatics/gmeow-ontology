// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Native Rust interpreter for the transaction-program combinators of the
//! transaction-path Evolution facet — Transaction Logic (Bonner–Kifer).
//!
//! Where [`crate::teleology`] CLASSIFIES given structure (goal satisfaction, plan
//! success, deontic ideals) over an authored path, this module EXECUTES a
//! transaction *program* and decides its **executional entailment**: a transaction
//! succeeds iff there exists a path from the start state along which the program
//! holds, and failure leaves the start state untouched.
//!
//! # Pure, situation-level, store-free
//!
//! The interpreter is a PURE function over an evolving situation-set — it never
//! mutates a store. Every elementary step is computed with
//! [`crate::teleology::apply_effect_over`] (the situation substrate family 6 uses),
//! threading the support set `(sits ∪ ins) \ del` forward across engine-minted
//! successor states. Because nothing is ever written, "failure" is simply "return an
//! empty path and emit nothing" — there is nothing to roll back, so the
//! constitutional suppression-never-erasure discipline (Principle 10) holds for free.
//!
//! # The combinators
//!
//! - **Primitive** — a program node carrying `logic:instantiatesSchema`; executable iff
//!   the schema's `logic:precondition` situations all hold in the current support set;
//!   its effect is an ins/del supersession over that set.
//! - **`logic:SerialConjunction` (φ ⊗ ψ)** — path-SPLITTING: execute φ from the start to
//!   some mid state, then ψ from the mid state; the split point is forced (φ's end).
//! - **`logic:Choice`** — dispatch on whether `logic:guardSituation` holds at the current
//!   state; left when it holds, right when it does not (NOT a fallback).
//! - **`logic:Fallback`** — try the primary (left); if its executional entailment does not
//!   hold, execute the alternate (right).
//! - **`logic:Iteration`** — while `logic:iterationCondition` holds, execute
//!   `logic:iterationBody`; a step bound keeps it terminating.
//! - **`logic:ConcurrentComposition` (φ ∥ ψ)** — both sub-programs execute and their
//!   elementary steps are interleaved over a shared support; the engine DERIVES a
//!   `logic:ConcurrentHistory` (its `logic:precedes` conflict edges) from the two legs'
//!   read/write footprints under a deterministic index-order interleaving and reuses
//!   [`crate::teleology::detect_serialization_anomaly`] to classify it. A cyclic conflict
//!   graph surfaces as a `logic:SerializationAnomaly` finding — a HISTORY-LEVEL result,
//!   never a contradiction witness and never silently linearized. The serializability
//!   *criterion* (a history property), *isolation level* (a guarantee strength), and
//!   *concurrency-control protocol* (a mechanism) stay three separately-declared concerns;
//!   this evaluator decides conflict-serializability only.
//!
//! # No-optionality
//!
//! A malformed program (no recognized program type, more than one, a binary combinator
//! missing or doubling an operand, an operand graph beyond [`MAX_PROGRAM_DEPTH`], a
//! primitive schema with no effect, or a non-terminating program beyond
//! [`MAX_TRANSACTION_STEPS`]) is a HARD ERROR — never a silent default. A
//! *precondition* that does not hold is NOT an error: it is a normal execution failure
//! that `Fallback` / `Choice` route on.

#[cfg(test)]
mod test_support;

use std::collections::BTreeSet;

use crate::provenance::{LOGIC_NAMESPACE, sha1_hex};
use crate::teleology::{SuccessorSupport, WorldFacts, apply_effect_over};

// ── Namespace + vocabulary local names ──────────────────────────────────────────

/// The `rdf:type` predicate IRI.
const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

/// Build a `logic:`-namespaced IRI string.
fn logic(local: &str) -> String {
    format!("{LOGIC_NAMESPACE}{local}")
}

/// Wrap a transaction-derivation condition message as a typed diagnostic on the
/// shared substrate, preserving the authored text verbatim.
fn transaction_err(detail: String) -> gmeow_errors::Diag {
    gmeow_errors::Diag::of_kind(crate::error::Transaction { detail })
}

// Combinator class local names.
const SERIAL_CONJUNCTION: &str = "SerialConjunction";
const CHOICE: &str = "Choice";
const FALLBACK: &str = "Fallback";
const ITERATION: &str = "Iteration";
const CONCURRENT_COMPOSITION: &str = "ConcurrentComposition";

/// The closed set of program-combinator class local names — the nodes
/// [`program_roots`] recognizes as transaction-program operators.
const COMBINATOR_CLASSES: &[&str] = &[
    SERIAL_CONJUNCTION,
    CHOICE,
    FALLBACK,
    ITERATION,
    CONCURRENT_COMPOSITION,
];

// Structure property local names.
const LEFT_OPERAND: &str = "leftOperand";
const RIGHT_OPERAND: &str = "rightOperand";
const GUARD_SITUATION: &str = "guardSituation";
const ITERATION_BODY: &str = "iterationBody";
const ITERATION_CONDITION: &str = "iterationCondition";
const INSTANTIATES_SCHEMA: &str = "instantiatesSchema";
/// `logic:instantiatesPlan` — the plan-level witness: an executed step (occurrence)
/// back-references the `logic:Plan` program it was executed under, complementing the
/// step's `logic:instantiatesSchema` (Event→Schema) with the Event→Plan link the
/// correspondence `put`-leg needs to recover the planned skeleton from a run record.
const INSTANTIATES_PLAN: &str = "instantiatesPlan";
const TRANSITION_FROM_STATE: &str = "transitionFromState";
const TRANSITION_TO_STATE: &str = "transitionToState";
const SITUATION_OBTAINS: &str = "situationObtains";
const PRECONDITION: &str = "precondition";
/// `logic:awaitsSignal` — the external signal a notification-wait schema blocks on: a
/// wait primitive does not fire until this signal obtains in the current support (the
/// engine has been told), so a plan halts at an un-signalled wait rather than executing it.
const AWAITS_SIGNAL: &str = "awaitsSignal";
/// `logic:awaitingSignal` — the witness that a run is still PENDING an external signal:
/// emitted on a `logic:TransactionOutcome` whose executed path halted at an un-signalled
/// notification-wait. It is the load-bearing distinction between a pending (UNDETERMINED)
/// outcome and a definite failure in the materialized RDF — mirrors the gate-probe witness
/// the freshness/wait gate emits in [`crate::teleology`] (`AWAITING_SIGNAL` there).
const AWAITING_SIGNAL: &str = "awaitingSignal";
const EFFECT: &str = "effect";
// Effect-footprint local names (the situations an elementary step writes).
const INS: &str = "ins";
const DEL: &str = "del";

// Execution-commitment facet local names (the hypothetical/sandbox operator).
const EXECUTED_UNDER_CONTRACT: &str = "executedUnderContract";
const EXECUTION_MODE: &str = "executionMode";
const COMMITTED_EXECUTION: &str = "CommittedExecution";
const HYPOTHETICAL_EXECUTION: &str = "HypotheticalExecution";

// ── Determinism / termination bounds ────────────────────────────────────────────

/// The recursion-depth ceiling for parsing a program's operand graph — a malformed
/// cyclic operand graph is bounded here rather than overflowing the stack.  Mirrors
/// `teleology::MAX_GOAL_DEPTH`.
const MAX_PROGRAM_DEPTH: usize = 256;

/// The hard non-termination backstop on total execution work units (elementary steps +
/// loop passes).  Set far above any conformance fixture: it is a guard against a
/// non-terminating program, NOT a semantic limit.  Exceeding it is a hard error, never a
/// silent truncation — keeping the evaluator terminating / PTIME-data.
const MAX_TRANSACTION_STEPS: usize = 4096;

/// The firing rule IRI stamped on every materialized transaction record
/// (`logic:rule/transaction`), mirroring `teleology::TELEOLOGY_RULE_IRI`.
pub(crate) const TRANSACTION_RULE_IRI: &str =
    "https://blackcatinformatics.ca/logic/rule/transaction";

// ── The transaction-program IR ──────────────────────────────────────────────────

/// A transaction-program IR node parsed from the RDF of one world.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TransactionProgram {
    /// A primitive elementary step: a program node carrying
    /// `logic:instantiatesSchema schema`.  Executable iff the schema's preconditions
    /// hold; its effect is an ins/del supersession.
    Primitive { node: String, schema: String },
    /// `logic:SerialConjunction` (φ ⊗ ψ): `left` over a prefix, `right` over the suffix.
    Serial {
        node: String,
        left: Box<TransactionProgram>,
        right: Box<TransactionProgram>,
    },
    /// `logic:Choice`: dispatch on `guard`; `left` when it holds, `right` when it does not.
    Choice {
        node: String,
        guard: String,
        left: Box<TransactionProgram>,
        right: Box<TransactionProgram>,
    },
    /// `logic:Fallback`: try `left`; on executional-entailment failure, execute `right`.
    Fallback {
        node: String,
        left: Box<TransactionProgram>,
        right: Box<TransactionProgram>,
    },
    /// `logic:Iteration`: while `condition` holds at the current state, execute `body`.
    Iteration {
        node: String,
        condition: String,
        body: Box<TransactionProgram>,
    },
    /// `logic:ConcurrentComposition` (φ ∥ ψ): `left` and `right` advance together, their
    /// elementary steps interleaved over a shared support; the derived conflict graph
    /// (`logic:ConcurrentHistory`) is classified for serialization anomalies.
    Concurrent {
        node: String,
        left: Box<TransactionProgram>,
        right: Box<TransactionProgram>,
    },
}

impl TransactionProgram {
    /// The RDF node this program was parsed from — the transaction-program identity used
    /// to name conflict edges and the audit trail back to the authored sub-programs.
    fn node(&self) -> &str {
        match self {
            Self::Primitive { node, .. }
            | Self::Serial { node, .. }
            | Self::Choice { node, .. }
            | Self::Fallback { node, .. }
            | Self::Iteration { node, .. }
            | Self::Concurrent { node, .. } => node,
        }
    }
}

// ── The execution outcome ───────────────────────────────────────────────────────

/// One elementary step actually applied along the executed path: the situation-level
/// support to materialize as a supersession.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlannedStep {
    /// The predecessor state the step started from.
    pub from_state: String,
    /// The engine-minted successor state the step produced.
    pub to_state: String,
    /// The engine-minted runtime `logic:TransactionStep` node — UNIQUE per pass — that
    /// this step materializes and that the supersession quartet attributes to.
    pub attribution: String,
    /// The action schema whose effect this step applied (grounds the provenance).
    pub schema: String,
    /// The computed successor support (asserted + retired).
    pub support: SuccessorSupport,
}

/// The result of executing a transaction program from a start state — a first-class
/// **tri-state** verdict (Belnap-honest), never a success/failure boolean.
///
/// The three outcomes are kept distinct because they are genuinely distinct claims and the
/// design forbids collapsing them ("never silently succeeds or fails"; UNDETERMINED ≠ false):
///
/// - [`Succeeded`](Self::Succeeded) — a path from the start exists. `path` carries the executed
///   states (start..=end); a zero-move success (e.g. an iteration whose condition is false at
///   the start) carries the single start state. `sits_end` is the situation support obtaining
///   at the end state.
/// - [`Failed`](Self::Failed) — a genuine executional-entailment failure (a precondition does
///   not hold, or a sub-program failed): no path exists, nothing is emitted, the start is
///   untouched.
/// - [`Pending`](Self::Pending) — the program is **blocked awaiting an external signal**
///   ([`logic:awaitsSignal`](AWAITS_SIGNAL)) that has not obtained: the engine has not been
///   told the wait completed, so the path **halts at the wait** rather than fabricating an
///   un-signalled completion. This is UNDETERMINED, NOT a failure — the signal may still
///   arrive; `signal` names exactly which external fact the run is still waiting on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExecOutcome {
    /// A path from the start exists — the executed states, elementary steps, and end support.
    Succeeded {
        path: Vec<String>,
        steps: Vec<PlannedStep>,
        sits_end: BTreeSet<String>,
    },
    /// A genuine executional-entailment failure — nothing emitted, start untouched.
    Failed,
    /// Blocked awaiting an external signal that has not obtained (pending, not failed).
    Pending { signal: String },
}

/// The shared empty situation set returned by [`ExecOutcome::sits_end`] for a non-`Succeeded`
/// outcome, so the accessor can hand back a borrow without minting a fresh allocation.
static EMPTY_SITS: std::sync::LazyLock<BTreeSet<String>> = std::sync::LazyLock::new(BTreeSet::new);

impl ExecOutcome {
    /// Whether the program succeeded (a path from the start exists). A `Pending` outcome is
    /// NOT a success — the wait has not completed — and a `Failed` outcome is not either.
    pub(crate) fn succeeded(&self) -> bool {
        matches!(self, Self::Succeeded { .. })
    }

    /// The external signal this outcome is pending on, or `None` when it is not `Pending`.
    /// This is the load-bearing distinction between UNDETERMINED and a definite failure.
    pub(crate) fn pending_signal(&self) -> Option<&str> {
        match self {
            Self::Pending { signal } => Some(signal),
            _ => None,
        }
    }

    /// The situation support obtaining at the end state — the real set on `Succeeded`, a
    /// shared empty set otherwise (a `Pending` / `Failed` run reached no end state).
    pub(crate) fn sits_end(&self) -> &BTreeSet<String> {
        match self {
            Self::Succeeded { sits_end, .. } => sits_end,
            _ => &EMPTY_SITS,
        }
    }
}

/// A global work-unit governor that makes execution terminating: every elementary step
/// and every loop pass consumes one unit; exceeding [`MAX_TRANSACTION_STEPS`] is a hard
/// error.
pub(crate) struct StepCounter {
    count: usize,
}

impl StepCounter {
    pub(crate) fn new() -> Self {
        Self { count: 0 }
    }

    /// Consume one work unit; hard-fail on a non-terminating program.
    fn tick(&mut self) -> gmeow_errors::Result<()> {
        self.count += 1;
        if self.count > MAX_TRANSACTION_STEPS {
            return Err(transaction_err(format!(
                "transaction exceeds step bound {MAX_TRANSACTION_STEPS} \
                 (non-terminating program)"
            )));
        }
        Ok(())
    }
}

impl Default for StepCounter {
    fn default() -> Self {
        Self::new()
    }
}

// ── Parser ──────────────────────────────────────────────────────────────────────

/// Require exactly one object IRI for `(node, logic:<prop>)`; a missing or doubled
/// structural link is a HARD ERROR (never first-wins, which would hide a malformed
/// program).
fn require_one(facts: &WorldFacts, node: &str, prop: &str) -> gmeow_errors::Result<String> {
    let objs = facts.objects(node, &logic(prop));
    match objs.len() {
        1 => Ok(objs[0].to_owned()),
        0 => Err(transaction_err(format!(
            "transaction-program node {node:?} has no logic:{prop}"
        ))),
        n => Err(transaction_err(format!(
            "transaction-program node {node:?} has {n} logic:{prop} links (exactly one required)"
        ))),
    }
}

/// Parse the transaction program rooted at `node` from the world's facts.
///
/// Dispatch is on the node's `rdf:type`: a recognized combinator class, else a primitive
/// (a node carrying `logic:instantiatesSchema`).  A node with no recognized program type,
/// more than one combinator type, or a malformed operand set is a HARD ERROR.
///
/// # Errors
///
/// See module-level no-optionality contract.
pub(crate) fn parse_program(
    facts: &WorldFacts,
    node: &str,
    depth: usize,
) -> gmeow_errors::Result<TransactionProgram> {
    if depth > MAX_PROGRAM_DEPTH {
        return Err(transaction_err(format!(
            "transaction-program operand graph exceeds depth {MAX_PROGRAM_DEPTH} \
             (malformed cyclic operands?) at {node:?}"
        )));
    }
    // The recognized combinator classes among this node's rdf:type.
    let types: Vec<String> = facts
        .objects(node, RDF_TYPE)
        .into_iter()
        .filter_map(|t| t.strip_prefix(LOGIC_NAMESPACE).map(str::to_owned))
        .filter(|local| COMBINATOR_CLASSES.contains(&local.as_str()))
        .collect();
    if types.len() > 1 {
        return Err(transaction_err(format!(
            "transaction-program node {node:?} carries more than one combinator type: {types:?} \
             (a program node has exactly one operator type)"
        )));
    }

    match types.first().map(String::as_str) {
        Some(SERIAL_CONJUNCTION) => {
            let left = require_one(facts, node, LEFT_OPERAND)?;
            let right = require_one(facts, node, RIGHT_OPERAND)?;
            Ok(TransactionProgram::Serial {
                node: node.to_owned(),
                left: Box::new(parse_program(facts, &left, depth + 1)?),
                right: Box::new(parse_program(facts, &right, depth + 1)?),
            })
        }
        Some(CHOICE) => {
            let guard = require_one(facts, node, GUARD_SITUATION)?;
            let left = require_one(facts, node, LEFT_OPERAND)?;
            let right = require_one(facts, node, RIGHT_OPERAND)?;
            Ok(TransactionProgram::Choice {
                node: node.to_owned(),
                guard,
                left: Box::new(parse_program(facts, &left, depth + 1)?),
                right: Box::new(parse_program(facts, &right, depth + 1)?),
            })
        }
        Some(FALLBACK) => {
            let left = require_one(facts, node, LEFT_OPERAND)?;
            let right = require_one(facts, node, RIGHT_OPERAND)?;
            Ok(TransactionProgram::Fallback {
                node: node.to_owned(),
                left: Box::new(parse_program(facts, &left, depth + 1)?),
                right: Box::new(parse_program(facts, &right, depth + 1)?),
            })
        }
        Some(ITERATION) => {
            let condition = require_one(facts, node, ITERATION_CONDITION)?;
            let body = require_one(facts, node, ITERATION_BODY)?;
            Ok(TransactionProgram::Iteration {
                node: node.to_owned(),
                condition,
                body: Box::new(parse_program(facts, &body, depth + 1)?),
            })
        }
        Some(CONCURRENT_COMPOSITION) => {
            let left = require_one(facts, node, LEFT_OPERAND)?;
            let right = require_one(facts, node, RIGHT_OPERAND)?;
            Ok(TransactionProgram::Concurrent {
                node: node.to_owned(),
                left: Box::new(parse_program(facts, &left, depth + 1)?),
                right: Box::new(parse_program(facts, &right, depth + 1)?),
            })
        }
        Some(other) => Err(transaction_err(format!(
            "transaction-program node {node:?} has unhandled combinator type {other:?}"
        ))),
        None => {
            // A primitive leaf invokes an action schema.
            let schema = facts
                .object(node, &logic(INSTANTIATES_SCHEMA))
                .ok_or_else(|| {
                    transaction_err(format!(
                        "transaction-program node {node:?} is neither a recognized combinator nor \
                         a primitive (no logic:instantiatesSchema)"
                    ))
                })?;
            Ok(TransactionProgram::Primitive {
                node: node.to_owned(),
                schema: schema.to_owned(),
            })
        }
    }
}

// ── Pure executional-entailment planner ─────────────────────────────────────────

/// Mint the content-addressed IRI of a successor state, salted by the program ROOT so
/// two distinct roots that invoke a shared sub-program node from the same base state
/// never collide on state IRIs.
fn mint_state(root: &str, node: &str, base_state: &str) -> String {
    let digest = sha1_hex(&format!("{root}\n{node}\n{base_state}"));
    format!("{LOGIC_NAMESPACE}txstate/{digest}")
}

/// Mint the content-addressed IRI of a RUNTIME `logic:TransactionStep`, salted by the
/// program ROOT, the primitive node, and the state the step starts FROM.  The `from`
/// salt makes every pass of a `logic:Iteration` over the same primitive a DISTINCT step
/// (each pass starts from a different state), so the supersession quartet it attributes
/// (`logic:retiredByTransaction` / `logic:supersededBy`) never collapses two runtime
/// passes onto one node.  The `step` discriminator keeps step IRIs disjoint from the
/// `txstate` IRIs minted over the same salt.
fn mint_step(root: &str, node: &str, from_state: &str) -> String {
    let digest = sha1_hex(&format!("{root}\n{node}\n{from_state}\nstep"));
    format!("{LOGIC_NAMESPACE}step/{digest}")
}

/// Whether the schema's preconditions all hold in the current support set.
fn preconditions_hold(facts: &WorldFacts, schema: &str, sits: &BTreeSet<String>) -> bool {
    facts
        .objects(schema, &logic(PRECONDITION))
        .into_iter()
        .all(|p| sits.contains(p))
}

/// The FIRST external signal a notification-wait schema `logic:awaitsSignal` that has NOT
/// obtained in the current support set, or `None` when every awaited signal has arrived (or
/// the schema awaits none — an ordinary action).
///
/// An un-received signal makes the wait NOT executable, so a plan step blocks (PENDING) at it
/// rather than firing — the engine never fabricates an un-signalled completion (the
/// prescriptive↔descriptive epistemic boundary). The selection is DETERMINISTIC: the awaited
/// signals are sorted before the first missing one is picked, so the pending witness is stable
/// regardless of the underlying fact-index insertion order.
fn first_unmet_signal(facts: &WorldFacts, schema: &str, sits: &BTreeSet<String>) -> Option<String> {
    let mut signals: Vec<&str> = facts.objects(schema, &logic(AWAITS_SIGNAL));
    signals.sort_unstable();
    signals
        .into_iter()
        .find(|s| !sits.contains(*s))
        .map(ToOwned::to_owned)
}

/// Execute `program` from `state` (with support `sits`) under executional entailment.
///
/// Returns a tri-state [`ExecOutcome`] — [`Succeeded`](ExecOutcome::Succeeded) (a path from
/// the start exists), [`Failed`](ExecOutcome::Failed) (a genuine executional-entailment
/// failure), or [`Pending`](ExecOutcome::Pending) (blocked awaiting an external signal that
/// has not obtained). Pending is UNDETERMINED, never conflated with failure. Pure: no store is
/// mutated; the successor support is threaded via [`apply_effect_over`].
///
/// `root` salts minted state IRIs; `counter` bounds total work for termination.
///
/// # Errors
///
/// Returns `Err` only for a STRUCTURAL fault (a primitive schema with no effect, or a
/// non-terminating program beyond [`MAX_TRANSACTION_STEPS`]). A precondition that does
/// not hold is a normal [`Failed`](ExecOutcome::Failed), and an un-signalled wait a
/// [`Pending`](ExecOutcome::Pending) — neither is an error.
pub(crate) fn plan_path(
    facts: &WorldFacts,
    program: &TransactionProgram,
    state: &str,
    sits: &BTreeSet<String>,
    root: &str,
    counter: &mut StepCounter,
) -> gmeow_errors::Result<ExecOutcome> {
    match program {
        TransactionProgram::Primitive { node, schema } => {
            // Executability gate — three distinct outcomes, never collapsed:
            //   * a precondition that does not hold is a genuine FAILURE (Fallback/Choice route
            //     on it);
            //   * a notification-wait schema whose awaited external signal has NOT obtained is
            //     PENDING (UNDETERMINED), not failed — the path halts at the wait rather than
            //     fabricating an un-signalled completion, and names the signal it waits on;
            //   * only when both hold does the step fire.
            if !preconditions_hold(facts, schema, sits) {
                return Ok(ExecOutcome::Failed);
            }
            if let Some(signal) = first_unmet_signal(facts, schema, sits) {
                return Ok(ExecOutcome::Pending { signal });
            }
            counter.tick()?;
            // Effect as ins/del supersession over the THREADED support (a malformed
            // schema with no effect node is a hard error).
            let support = apply_effect_over(facts, schema, sits)?;
            let succ = mint_state(root, node, state);
            let sits_end = support.asserted.clone();
            Ok(ExecOutcome::Succeeded {
                path: vec![state.to_owned(), succ.clone()],
                steps: vec![PlannedStep {
                    from_state: state.to_owned(),
                    to_state: succ,
                    attribution: mint_step(root, node, state),
                    schema: schema.clone(),
                    support,
                }],
                sits_end,
            })
        }
        TransactionProgram::Serial { left, right, .. } => {
            // φ over a prefix, then ψ over the suffix — the split point is φ's end state. A
            // pending sub-path halts the whole conjunction pending; a failed sub-path fails it.
            let l = plan_path(facts, left, state, sits, root, counter)?;
            let (l_path, l_steps, l_sits) = match l {
                ExecOutcome::Succeeded {
                    path,
                    steps,
                    sits_end,
                } => (path, steps, sits_end),
                ExecOutcome::Pending { signal } => return Ok(ExecOutcome::Pending { signal }),
                ExecOutcome::Failed => return Ok(ExecOutcome::Failed),
            };
            let mid = l_path.last().expect("non-empty success path").clone();
            let r = plan_path(facts, right, &mid, &l_sits, root, counter)?;
            let (r_path, r_steps, r_sits) = match r {
                ExecOutcome::Succeeded {
                    path,
                    steps,
                    sits_end,
                } => (path, steps, sits_end),
                ExecOutcome::Pending { signal } => return Ok(ExecOutcome::Pending { signal }),
                ExecOutcome::Failed => return Ok(ExecOutcome::Failed),
            };
            let mut path = l_path;
            path.extend_from_slice(&r_path[1..]); // drop the duplicated mid state
            let mut steps = l_steps;
            steps.extend(r_steps);
            Ok(ExecOutcome::Succeeded {
                path,
                steps,
                sits_end: r_sits,
            })
        }
        TransactionProgram::Choice {
            guard, left, right, ..
        } => {
            // Dispatch on the guard at the CURRENT support; the chosen branch's outcome is
            // returned AS-IS — success, failure, OR pending all forward through unchanged (a
            // guard-false dispatch that itself fails/pends makes Choice fail/pend).
            let branch = if sits.contains(guard) { left } else { right };
            plan_path(facts, branch, state, sits, root, counter)
        }
        TransactionProgram::Fallback { left, right, .. } => {
            // Try the primary. On SUCCESS return it. On PENDING the primary HALTS the fallback
            // pending — it does NOT fall through to the alternate: a pending primary may still
            // complete, so trying the alternate would fabricate a decision the engine has not
            // earned. Only a genuine FAILURE routes to the alternate (nothing was emitted, pure).
            match plan_path(facts, left, state, sits, root, counter)? {
                l @ ExecOutcome::Succeeded { .. } => Ok(l),
                p @ ExecOutcome::Pending { .. } => Ok(p),
                ExecOutcome::Failed => plan_path(facts, right, state, sits, root, counter),
            }
        }
        TransactionProgram::Iteration {
            condition, body, ..
        } => {
            let mut cur = state.to_owned();
            let mut cur_sits = sits.clone();
            let mut path = vec![state.to_owned()];
            let mut steps: Vec<PlannedStep> = Vec::new();
            while cur_sits.contains(condition) {
                // Tick once per pass so a no-progress loop hits the step bound rather than
                // spinning forever (a body of zero primitives would not otherwise tick).
                counter.tick()?;
                match plan_path(facts, body, &cur, &cur_sits, root, counter)? {
                    ExecOutcome::Succeeded {
                        path: b_path,
                        steps: b_steps,
                        sits_end: b_sits,
                    } => {
                        path.extend_from_slice(&b_path[1..]);
                        steps.extend(b_steps);
                        cur = b_path.last().expect("non-empty success path").clone();
                        cur_sits = b_sits;
                    }
                    // A pending body halts the loop pending (the wait may still complete); a
                    // failed body mid-loop is a hard stop, not a silent break.
                    ExecOutcome::Pending { signal } => return Ok(ExecOutcome::Pending { signal }),
                    ExecOutcome::Failed => return Ok(ExecOutcome::Failed),
                }
            }
            // Condition false (possibly at entry → zero passes, path == [state]) — success.
            Ok(ExecOutcome::Succeeded {
                path,
                steps,
                sits_end: cur_sits,
            })
        }
        TransactionProgram::Concurrent { left, right, .. } => {
            // Both legs advance over the shared start; the verdict is "both legs find a
            // path from here". A FAILED leg fails the whole composition; else a PENDING leg
            // (a wait not yet signalled) makes the composition pending. The conflict graph +
            // serialization classification are DERIVED at materialization
            // ([`emit_concurrent_history`]), so `plan_path` stays a pure path computation and
            // never produces a single merged linear chain that would silently linearize the
            // schedule (forbidden by the design).
            let l = plan_path(facts, left, state, sits, root, counter)?;
            let r = plan_path(facts, right, state, sits, root, counter)?;
            // Failure of either leg dominates (a genuine failure is definite); pending is the
            // fallback verdict when neither leg failed but at least one is still waiting.
            if matches!(l, ExecOutcome::Failed) || matches!(r, ExecOutcome::Failed) {
                return Ok(ExecOutcome::Failed);
            }
            let (l_path, l_steps, l_sits) = match l {
                ExecOutcome::Succeeded {
                    path,
                    steps,
                    sits_end,
                } => (path, steps, sits_end),
                ExecOutcome::Pending { signal } => return Ok(ExecOutcome::Pending { signal }),
                ExecOutcome::Failed => unreachable!("failure handled above"),
            };
            let (r_path, r_steps, r_sits) = match r {
                ExecOutcome::Succeeded {
                    path,
                    steps,
                    sits_end,
                } => (path, steps, sits_end),
                ExecOutcome::Pending { signal } => return Ok(ExecOutcome::Pending { signal }),
                ExecOutcome::Failed => unreachable!("failure handled above"),
            };
            // A merged outcome for the verdict and for any ENCLOSING combinator only: the
            // union of both legs' end supports and an index-interleaved step list. It is
            // NOT presented as an authoritative serial path — the load-bearing concurrency
            // result is the derived `logic:ConcurrentHistory`, not this merged support.
            let mut path = vec![state.to_owned()];
            path.extend(l_path.into_iter().skip(1));
            path.extend(r_path.into_iter().skip(1));
            let steps = interleave_steps(l_steps, r_steps);
            let mut sits_end = l_sits;
            sits_end.extend(r_sits);
            Ok(ExecOutcome::Succeeded {
                path,
                steps,
                sits_end,
            })
        }
    }
}

/// Index-order interleaving of two legs' elementary steps (left wins ties at equal index):
/// `left[0], right[0], left[1], right[1], …`. This is the single deterministic schedule the
/// conflict-edge derivation reads its operation order from.
fn interleave_steps(left: Vec<PlannedStep>, right: Vec<PlannedStep>) -> Vec<PlannedStep> {
    let mut out = Vec::with_capacity(left.len() + right.len());
    let n = left.len().max(right.len());
    let mut left_iter = left.into_iter();
    let mut right_iter = right.into_iter();
    for _ in 0..n {
        if let Some(s) = left_iter.next() {
            out.push(s);
        }
        if let Some(s) = right_iter.next() {
            out.push(s);
        }
    }
    out
}

// ── Root discovery ──────────────────────────────────────────────────────────────

/// The EXECUTABLE transaction-program ROOTS of a world: combinator-typed nodes that
///
/// 1. are not used as an operand/body of another program, AND
/// 2. carry a `logic:transitionFromState` — the explicit marker of an executable program
///    (the state it starts from).
///
/// Requirement (2) is what makes the engine evaluate exactly the programs an author
/// declared runnable: a combinator node without a start is structural data (a
/// sub-program fragment or a bare vocabulary declaration), not a transaction to execute.
/// (`ConcurrentComposition` roots marked executable are included so the engine executes
/// their interleaving and derives the concurrent history.)  Sorted, deduped.
pub(crate) fn program_roots(facts: &WorldFacts) -> Vec<String> {
    let mut typed: BTreeSet<String> = BTreeSet::new();
    for class in COMBINATOR_CLASSES {
        let class_iri = logic(class);
        for t in facts.subjects_with_type(&class_iri) {
            typed.insert(t);
        }
    }
    let mut used: BTreeSet<String> = BTreeSet::new();
    for prop in [LEFT_OPERAND, RIGHT_OPERAND, ITERATION_BODY] {
        for (_subj, obj) in facts.subject_objects(&logic(prop)) {
            used.insert(obj);
        }
    }
    typed
        .difference(&used)
        .filter(|&n| facts.object(n, &logic(TRANSITION_FROM_STATE)).is_some())
        .cloned()
        .collect()
}

/// The start state of a program root (`logic:transitionFromState`) and the situation
/// support obtaining there, read from the input facts.
///
/// # Errors
///
/// Hard-fails if the root has no (or more than one) `logic:transitionFromState`.
pub(crate) fn root_start(
    facts: &WorldFacts,
    root: &str,
) -> gmeow_errors::Result<(String, BTreeSet<String>)> {
    let start = require_one(facts, root, TRANSITION_FROM_STATE)?;
    let sits: BTreeSet<String> = facts
        .objects(&start, &logic(SITUATION_OBTAINS))
        .into_iter()
        .map(ToOwned::to_owned)
        .collect();
    Ok((start, sits))
}

// ── Execution-commitment facet: the hypothetical/sandbox operator ─────────────────

/// The execution-commitment mode a transaction run is evaluated under — the value of the
/// `logic:ExecutionMode` facet, reached from a program root through its governing
/// `logic:ReasoningContract` (`logic:executedUnderContract` → `logic:executionMode`).
///
/// Orthogonal to the program structure: [`plan_path`] computes the **verdict** identically
/// under both modes — the path-existence question is the same whether or not the effects are
/// kept. Only emission differs (see [`emit_transaction_outcome`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExecutionMode {
    /// `logic:CommittedExecution` — the effect substrate (path, steps, supersession) is
    /// materialized; the default.
    Committed,
    /// `logic:HypotheticalExecution` — the sandbox operator: the verdict is recorded and a
    /// content-addressed witness is emitted, but the effect substrate is discarded.
    Hypothetical,
}

/// The execution mode a program `root` runs under.
///
/// Resolves `root --logic:executedUnderContract--> contract --logic:executionMode--> value`.
/// Absence of either link resolves to the constitutionally-named default
/// [`ExecutionMode::Committed`] (`logic:CommittedExecution` is documented as the default), so an
/// unannotated program commits exactly as before — this is a named default, NOT optionality.
///
/// # Errors
///
/// A MALFORMED declaration is a HARD ERROR: a root naming more than one governing contract, a
/// non-IRI (literal) `logic:executedUnderContract` or `logic:executionMode` value, a contract
/// carrying more than one `logic:executionMode` value, or an `executionMode` value that is
/// neither `logic:CommittedExecution` nor `logic:HypotheticalExecution`.
pub(crate) fn root_execution_mode(
    facts: &WorldFacts,
    root: &str,
) -> gmeow_errors::Result<ExecutionMode> {
    let contracts = facts.objects(root, &logic(EXECUTED_UNDER_CONTRACT));
    let contract = match contracts.len() {
        // `WorldFacts::objects` returns only IRI-valued objects, so a present-but-non-IRI link
        // is invisible here. That is malformed sandbox input — NOT an absent contract — and must
        // hard-fail rather than silently default to committed (which would commit a run authored
        // to be discarded).
        0 => {
            if facts
                .object_n3(root, &logic(EXECUTED_UNDER_CONTRACT))
                .is_some()
            {
                return Err(transaction_err(format!(
                    "transaction-program node {root:?} names a non-IRI logic:executedUnderContract value (a governing contract must be an IRI)"
                )));
            }
            return Ok(ExecutionMode::Committed);
        }
        1 => contracts[0],
        n => {
            return Err(transaction_err(format!(
                "transaction-program node {root:?} has {n} logic:executedUnderContract links (at most one governing contract allowed)"
            )));
        }
    };
    let modes = facts.objects(contract, &logic(EXECUTION_MODE));
    match modes.len() {
        // Same fail-closed discipline for the mode value: a non-IRI literal is malformed, not absent.
        0 => {
            if let Some(value) = facts.object_n3(contract, &logic(EXECUTION_MODE)) {
                return Err(transaction_err(format!(
                    "logic:ReasoningContract {contract:?} names a non-IRI logic:executionMode value {value:?} (expected logic:CommittedExecution or logic:HypotheticalExecution)"
                )));
            }
            Ok(ExecutionMode::Committed)
        }
        1 => {
            let value = modes[0];
            if value == logic(COMMITTED_EXECUTION) {
                Ok(ExecutionMode::Committed)
            } else if value == logic(HYPOTHETICAL_EXECUTION) {
                Ok(ExecutionMode::Hypothetical)
            } else {
                Err(transaction_err(format!(
                    "logic:ReasoningContract {contract:?} names an unknown logic:executionMode {value:?} (expected logic:CommittedExecution or logic:HypotheticalExecution)"
                )))
            }
        }
        n => Err(transaction_err(format!(
            "logic:ReasoningContract {contract:?} has {n} logic:executionMode values (exactly one required)"
        ))),
    }
}

/// BLAKE3 digest (32 raw bytes) of a string, for content-addressing a hypothetical run.
fn blake3_32(s: &str) -> [u8; 32] {
    *purrdf_hash::blake3::hash(s.as_bytes()).as_bytes()
}

/// A canonical, layout-independent serialization of a transaction program — the stable
/// content-address input for the hypothetical-run key.
///
/// Unlike `format!("{program:?}")`, this encoding is a committed contract: each combinator is
/// named and every operand is length-prefixed, so a refactor of the IR's field order or its
/// `Debug` impl cannot silently renumber persisted witnesses. This mirrors the canonical-
/// serialization discipline the counterfactual keys use (never `Debug`).
fn canonical_program(program: &TransactionProgram) -> String {
    /// Length-prefix a leaf string so no concatenation boundary can collide.
    fn field(out: &mut String, s: &str) {
        out.push_str(&s.len().to_string());
        out.push(':');
        out.push_str(s);
        out.push(';');
    }
    fn encode(out: &mut String, program: &TransactionProgram) {
        match program {
            TransactionProgram::Primitive { node, schema } => {
                out.push_str("(primitive ");
                field(out, node);
                field(out, schema);
                out.push(')');
            }
            TransactionProgram::Serial { node, left, right } => {
                out.push_str("(serial ");
                field(out, node);
                encode(out, left);
                encode(out, right);
                out.push(')');
            }
            TransactionProgram::Choice {
                node,
                guard,
                left,
                right,
            } => {
                out.push_str("(choice ");
                field(out, node);
                field(out, guard);
                encode(out, left);
                encode(out, right);
                out.push(')');
            }
            TransactionProgram::Fallback { node, left, right } => {
                out.push_str("(fallback ");
                field(out, node);
                encode(out, left);
                encode(out, right);
                out.push(')');
            }
            TransactionProgram::Iteration {
                node,
                condition,
                body,
            } => {
                out.push_str("(iteration ");
                field(out, node);
                field(out, condition);
                encode(out, body);
                out.push(')');
            }
            TransactionProgram::Concurrent { node, left, right } => {
                out.push_str("(concurrent ");
                field(out, node);
                encode(out, left);
                encode(out, right);
                out.push(')');
            }
        }
    }
    let mut out = String::new();
    encode(&mut out, program);
    out
}

// ── Materialization: the executional-entailment outcome surface ──────────────────

// Outcome-surface vocabulary local names (declared in slices/grounding/logic/module.ttl).
const TRANSACTION_OUTCOME: &str = "TransactionOutcome";
const TRANSACTION_STEP: &str = "TransactionStep";
const OUTCOME_OF_PROGRAM: &str = "outcomeOfProgram";
const TRANSACTION_START: &str = "transactionStart";
const TRANSACTION_SUCCEEDS: &str = "transactionSucceeds";
const TEMPORALLY_SUCCEEDS: &str = "temporallySucceeds";
const EXECUTED_ALONG_PATH: &str = "executedAlongPath";
const PATH_CLASS: &str = "Path";
const EXECUTED_HYPOTHETICALLY_AS: &str = "executedHypotheticallyAs";
// Concurrent-history surface local names (the derived conflict graph + its links).
const CONCURRENT_HISTORY: &str = "ConcurrentHistory";
const PRECEDES: &str = "precedes";
const SERIALIZABILITY_CRITERION_PROP: &str = "serializabilityCriterion";
const DERIVED_HISTORY: &str = "derivedHistory";
const CONCURRENT_COMPOSED_FROM: &str = "concurrentComposedFrom";
/// The default history criterion when a `logic:ConcurrentHistory` declares none — the
/// engine decides conflict-serializability (mirrors `teleology::DEFAULT_SERIALIZABILITY_CRITERION`).
const CONFLICT_SERIALIZABILITY: &str = "ConflictSerializability";
// View-serializability surface local names (the second serializability criterion the
// concurrent evaluator classifies, plus the read-from / happens-before edges it rests on).
const VIEW_SERIALIZABILITY: &str = "ViewSerializability";
const SATISFIES_CRITERION: &str = "satisfiesCriterion";
const READS_FROM: &str = "readsFrom";
const HAPPENS_BEFORE: &str = "happensBefore";
// Protocol-soundness surface local names: the declared control mechanism, its recorded
// events (timestamps + lock acquire/release), and the enforcement verdict.
const DECLARED_PROTOCOL: &str = "declaredProtocol";
const TRANSACTION_TIMESTAMP: &str = "transactionTimestamp";
const LOCK_ACQUIRED: &str = "lockAcquired";
const LOCK_RELEASED: &str = "lockReleased";
const PROTOCOL_ENFORCED: &str = "protocolEnforced";
const PROTOCOL_VIOLATION_REASON: &str = "protocolViolationReason";
// The closed set of concurrency-control-protocol individuals (module.ttl).
const STRICT_TWO_PHASE_LOCKING: &str = "StrictTwoPhaseLocking";
const STRONG_STRICT_TWO_PHASE_LOCKING: &str = "StrongStrictTwoPhaseLocking";
const TIMESTAMP_ORDERING: &str = "TimestampOrdering";
const OPTIMISTIC_VALIDATION: &str = "OptimisticValidation";
const MULTIVERSION_CONCURRENCY_CONTROL: &str = "MultiversionConcurrencyControl";
const CONCURRENCY_CONTROL_PROTOCOLS: &[&str] = &[
    STRICT_TWO_PHASE_LOCKING,
    STRONG_STRICT_TWO_PHASE_LOCKING,
    TIMESTAMP_ORDERING,
    OPTIMISTIC_VALIDATION,
    MULTIVERSION_CONCURRENCY_CONTROL,
];
// Protocol -> isolation-level adequacy surface: does the declared mechanism reach the declared
// strength? Emitted only when a run declares BOTH a protocol and a level.
const PROTOCOL_LEVEL_ADEQUACY: &str = "protocolLevelAdequacy";
const PROTOCOL_LEVEL_INADEQUACY_REASON: &str = "protocolLevelInadequacyReason";
// Isolation-level-adequacy surface local names: the declared guarantee strength + verdict.
const DECLARED_ISOLATION_LEVEL: &str = "declaredIsolationLevel";
const ISOLATION_LEVEL_ADEQUACY: &str = "isolationLevelAdequacy";
const ISOLATION_INADEQUACY_REASON: &str = "isolationInadequacyReason";
// The closed set of isolation-level individuals (module.ttl). The concurrent evaluator realizes
// snapshot isolation, so every level up to SNAPSHOT is met by construction; SERIALIZABLE and
// OPACITY are met only when the schedule is conflict-serializable.
const READ_UNCOMMITTED_ISOLATION: &str = "ReadUncommittedIsolation";
const READ_COMMITTED_ISOLATION: &str = "ReadCommittedIsolation";
const REPEATABLE_READ_ISOLATION: &str = "RepeatableReadIsolation";
const SNAPSHOT_ISOLATION: &str = "SnapshotIsolation";
const SERIALIZABLE_ISOLATION: &str = "SerializableIsolation";
const OPACITY_ISOLATION: &str = "OpacityIsolation";
const ISOLATION_LEVELS: &[&str] = &[
    READ_UNCOMMITTED_ISOLATION,
    READ_COMMITTED_ISOLATION,
    REPEATABLE_READ_ISOLATION,
    SNAPSHOT_ISOLATION,
    SERIALIZABLE_ISOLATION,
    OPACITY_ISOLATION,
];

/// The `xsd:boolean` N3 literal form.
fn xsd_bool(v: bool) -> String {
    format!("\"{v}\"^^<http://www.w3.org/2001/XMLSchema#boolean>")
}

/// Execute every transaction-program root of `world` and materialize its
/// executional-entailment outcome as derivation-graph quads.
///
/// For each root: parse, execute from the declared start state, then emit a
/// `logic:TransactionOutcome` carrying `logic:outcomeOfProgram`, `logic:transactionStart`,
/// and `logic:transactionSucceeds` (`true` iff the run SUCCEEDED — a completing path exists)
/// — emitted in BOTH execution modes.  A run that halted PENDING at an un-signalled
/// notification-wait additionally carries a `logic:awaitingSignal <signal>` witness on the
/// outcome node, the load-bearing RDF distinction between an UNDETERMINED pending outcome and
/// a definite failure (both read `transactionSucceeds false`, but only the pending one names
/// the signal it still awaits).  Under `logic:CommittedExecution` (the default) a successful
/// run also emits the executed path (`logic:temporallySucceeds` edges + a minted `logic:Path`
/// linked by the reused `logic:executedAlongPath`) and, per elementary step, the situation-level
/// supersession substrate via [`crate::teleology::effect_quads`].  On failure OR pending ONLY
/// the outcome node (plus, for pending, its `logic:awaitingSignal` witness) is emitted — the
/// start state is untouched.
///
/// Under `logic:HypotheticalExecution` (the sandbox operator, [`root_execution_mode`]) that
/// effect substrate is the discarded effect: it is SUPPRESSED, and only a content-addressed
/// witness (`logic:executedHypotheticallyAs`) is emitted alongside the verdict.  Hypothetical
/// success is, at the emission layer, isomorphic to committed failure — verdict present,
/// substrate absent, start state untouched — so suppression-never-erasure (Principle 10) holds
/// for the same reason it already holds for failure: nothing is asserted, so nothing is erased.
///
/// Pure over `facts` (no store mutation).  Every quad is stamped with
/// [`TRANSACTION_RULE_IRI`]; provenance reuses the shared content-addressed minters.
///
/// # Errors
///
/// Propagates any STRUCTURAL fault from [`parse_program`] / [`plan_path`] / [`root_start`] /
/// [`root_execution_mode`] (a malformed program, a primitive schema with no effect, a
/// non-terminating program, or a malformed execution-mode declaration) as a hard error.
///
/// A `logic:ConcurrentComposition` root additionally emits a DERIVED `logic:ConcurrentHistory`
/// (its conflict edges + serializability classification) — see [`emit_concurrent_history`].
pub(crate) fn emit_transaction_outcome(
    facts: &WorldFacts,
    world: &str,
    root: &str,
) -> gmeow_errors::Result<Vec<crate::teleology::TeleologyQuad>> {
    let (start, sits) = root_start(facts, root)?;
    let program = parse_program(facts, root, 0)?;
    // The execution-commitment mode is read from the program's governing contract; the
    // verdict (plan_path) is computed identically under both modes — only emission differs.
    let mode = root_execution_mode(facts, root)?;
    // An authored program's outcome rests on its own `rdf:type` assertion — a real input quad.
    let source = crate::teleology::triple_reifier(root, RDF_TYPE, &program_type_iri(&program))?;
    emit_program_outcome(facts, world, root, &program, mode, &start, &sits, &source)
}

/// Emit the outcome substrate for an ALREADY-PARSED program from a resolved start state —
/// the single committed / hypothetical / concurrent emission path.
///
/// Factored out of [`emit_transaction_outcome`] so a SYNTHESIZED program (a recorded
/// `gmeow:ToolCall` trajectory mapped to a serial conjunction by
/// [`trajectory::emit_trajectory_audits`]) runs through the SAME emission as an authored
/// program — one path, no duplicated branches. `root` is the program-identity IRI that salts
/// every minted state/step and the content-addressed outcome node.
///
/// Pure over `facts` (no store mutation); every quad is stamped with [`TRANSACTION_RULE_IRI`].
///
/// # Errors
///
/// Propagates any STRUCTURAL fault from [`plan_path`] (a primitive schema with no effect, or a
/// non-terminating program) as a hard error.
#[expect(
    clippy::too_many_arguments,
    reason = "emitting a program outcome needs the world facts, world, root, program, execution mode, start state, situations and source, all read from different parts of the transaction run"
)]
pub(crate) fn emit_program_outcome(
    facts: &WorldFacts,
    world: &str,
    root: &str,
    program: &TransactionProgram,
    mode: ExecutionMode,
    start: &str,
    sits: &BTreeSet<String>,
    source: &str,
) -> gmeow_errors::Result<Vec<crate::teleology::TeleologyQuad>> {
    use crate::provenance::mint_derivation_id;
    use crate::teleology::{TeleologyQuad, n3};

    let mut counter = StepCounter::new();
    let outcome = plan_path(facts, program, start, sits, root, &mut counter)?;

    // Content-addressed outcome node, salted by (root, start, world).
    let outcome_iri = format!(
        "{LOGIC_NAMESPACE}outcome/{}",
        sha1_hex(&format!("{root}\n{start}\n{world}"))
    );
    // Grounding provenance: `source` is the reifier of a REAL input quad the outcome rests on
    // (an authored program's `rdf:type` assertion; a synthesized trajectory's
    // `logic:transitionFromState` anchor). It MUST resolve to a materialized quad — the explain
    // engine refuses a dangling reifier — so the caller passes a quad that genuinely exists.
    let deriv = mint_derivation_id(TRANSACTION_RULE_IRI, &[source]);

    let mut out: Vec<TeleologyQuad> = Vec::new();
    let mut emit = |subject: &str, predicate: String, object: String| {
        out.push(TeleologyQuad {
            graph: world.to_owned(),
            subject: subject.to_owned(),
            predicate,
            object,
            rule_iri: TRANSACTION_RULE_IRI.to_owned(),
            source_quad_ids: vec![source.to_owned()],
            derivation_id: deriv.clone(),
        });
    };

    // The outcome node + its verdict (always emitted).
    emit(
        &outcome_iri,
        RDF_TYPE.to_owned(),
        n3(&logic(TRANSACTION_OUTCOME)),
    );
    emit(&outcome_iri, logic(OUTCOME_OF_PROGRAM), n3(root));
    emit(&outcome_iri, logic(TRANSACTION_START), n3(start));
    emit(
        &outcome_iri,
        logic(TRANSACTION_SUCCEEDS),
        xsd_bool(outcome.succeeded()),
    );

    // Hypothetical (sandbox) run: emit the content-addressed witness — the sole standing trace
    // of a run whose effect substrate is deliberately never emitted (suppression-never-erasure
    // for free). The verdict above is observable in BOTH modes; the substrate below is the
    // committed effect that the sandbox operator discards.
    if mode == ExecutionMode::Hypothetical {
        // `sits` is a BTreeSet, so iteration is already lexically ordered — the hash input is
        // deterministic without an explicit sort; borrow the elements rather than cloning them.
        let key =
            crate::versioning::hypothetical_run_key(&crate::versioning::HypotheticalRunKeyInputs {
                start_state_hash: blake3_32(
                    &sits
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
                program_hash: blake3_32(&canonical_program(program)),
                world: world.to_owned(),
                solver_version: crate::counterfactual::SOLVER_VERSION.to_owned(),
            });
        emit(
            &outcome_iri,
            logic(EXECUTED_HYPOTHETICALLY_AS),
            format!("\"{key}\""),
        );
    }

    // PENDING witness: a run whose path halted at an un-signalled notification-wait is neither
    // a definite success nor a definite failure — it is UNDETERMINED. Its `transactionSucceeds`
    // reads `false` (no path exists YET), so a `logic:awaitingSignal <signal>` witness on the
    // outcome node is the load-bearing distinction from a plain failure in the materialized RDF:
    // it names exactly which external fact the run is still waiting on, mirroring the gate-probe
    // pending witness. No success substrate is emitted (the run did not complete).
    if let Some(signal) = outcome.pending_signal() {
        emit(&outcome_iri, logic(AWAITING_SIGNAL), n3(signal));
    }

    // The committed effect substrate is emitted ONLY for a genuine success under committed
    // execution — a pending or failed outcome executed no completing path, so it emits no
    // success substrate (the start state is untouched).
    if outcome.succeeded() && mode == ExecutionMode::Committed {
        // Destructure the succeeded run's path/steps (moved out — `outcome` is not used again).
        let ExecOutcome::Succeeded { path, steps, .. } = outcome else {
            unreachable!("succeeded() is true only for ExecOutcome::Succeeded");
        };
        // `emit` (the verdict closure) is no longer used past here, so its borrow of `out`
        // has ended (NLL) and the helpers below may extend `out`.
        if let TransactionProgram::Concurrent { left, right, .. } = program {
            // A concurrent root materializes EACH leg's path faithfully (no merged linear
            // chain) plus the DERIVED concurrent history + serialization classification.
            out.extend(emit_concurrent_history(
                facts,
                world,
                &outcome_iri,
                root,
                start,
                sits,
                left,
                right,
                source,
                &deriv,
            )?);
        } else {
            // The executed path: temporallySucceeds edges + a minted logic:Path linked by the
            // reused logic:executedAlongPath, plus the per-step supersession substrate.
            let path_iri = format!(
                "{LOGIC_NAMESPACE}path/{}",
                sha1_hex(&format!("{root}\n{start}\n{world}\npath"))
            );
            out.extend(emit_committed_run(
                facts,
                world,
                root,
                &outcome_iri,
                &path_iri,
                &path,
                &steps,
                source,
                &deriv,
            )?);
        }
    }
    Ok(out)
}

/// Emit the committed effect substrate of ONE executed run: a `logic:Path` (typed and
/// linked from `link_subject` by `logic:executedAlongPath`), the `logic:temporallySucceeds`
/// edges over `path` (oldest → newest), and per elementary `step` the first-class
/// `logic:TransactionStep` record + its situation-level supersession via
/// [`crate::teleology::effect_quads`].
///
/// Shared by the sequential outcome block and the concurrent per-leg emission so a
/// concurrent run materializes each leg's real path WITHOUT a merged cross-leg linear chain
/// (which would silently linearize the schedule). Path/edge quads carry the run's grounding
/// (`source`/`deriv`); each step's substrate is grounded PER STEP on the schema's own
/// `logic:effect` triple.
///
/// # Errors
///
/// Hard-fails if a step's action schema names no `logic:effect` node.
#[expect(
    clippy::too_many_arguments,
    reason = "a committed run is emitted from the world facts, world, root, link subject, path IRI and steps, source and derivation; the path and step lists come from the planner, the rest from the run record"
)]
fn emit_committed_run(
    facts: &WorldFacts,
    world: &str,
    root: &str,
    link_subject: &str,
    path_iri: &str,
    path: &[String],
    steps: &[PlannedStep],
    source: &str,
    deriv: &str,
) -> gmeow_errors::Result<Vec<crate::teleology::TeleologyQuad>> {
    use crate::provenance::mint_derivation_id;
    use crate::teleology::{TeleologyQuad, effect_quads, n3, triple_reifier};

    let mut out: Vec<TeleologyQuad> = Vec::new();
    let mk = |subject: &str, predicate: String, object: String| TeleologyQuad {
        graph: world.to_owned(),
        subject: subject.to_owned(),
        predicate,
        object,
        rule_iri: TRANSACTION_RULE_IRI.to_owned(),
        source_quad_ids: vec![source.to_owned()],
        derivation_id: deriv.to_owned(),
    };
    out.push(mk(path_iri, RDF_TYPE.to_owned(), n3(&logic(PATH_CLASS))));
    out.push(mk(link_subject, logic(EXECUTED_ALONG_PATH), n3(path_iri)));
    for pair in path.windows(2) {
        // temporallySucceeds(successor, predecessor): "b succeeds a".
        out.push(mk(&pair[1], logic(TEMPORALLY_SUCCEEDS), n3(&pair[0])));
    }
    for step in steps {
        let effect = facts.object(&step.schema, &logic(EFFECT)).ok_or_else(|| {
            transaction_err(format!(
                "logic:ActionSchema {:?} names no logic:effect node",
                step.schema
            ))
        })?;
        let step_source = triple_reifier(&step.schema, &logic(EFFECT), effect)?;
        let step_deriv = mint_derivation_id(TRANSACTION_RULE_IRI, &[step_source.as_str()]);
        for (predicate, object) in [
            (RDF_TYPE.to_owned(), n3(&logic(TRANSACTION_STEP))),
            (logic(INSTANTIATES_SCHEMA), n3(&step.schema)),
            (logic(INSTANTIATES_PLAN), n3(root)),
            (logic(TRANSITION_FROM_STATE), n3(&step.from_state)),
            (logic(TRANSITION_TO_STATE), n3(&step.to_state)),
        ] {
            out.push(TeleologyQuad {
                graph: world.to_owned(),
                subject: step.attribution.clone(),
                predicate,
                object,
                rule_iri: TRANSACTION_RULE_IRI.to_owned(),
                source_quad_ids: vec![step_source.clone()],
                derivation_id: step_deriv.clone(),
            });
        }
        out.extend(effect_quads(
            world,
            &step.support,
            &step.from_state,
            &step.to_state,
            &step.attribution,
            &step_source,
            &step_deriv,
            TRANSACTION_RULE_IRI,
        ));
    }
    Ok(out)
}

/// The (read, write) situation footprint of one elementary step: `read` is the schema's
/// `logic:precondition` situations (what the step depended on), `write` is the effect's
/// `logic:ins ∪ logic:del` situations (what the step changed). The write set is read from
/// the effect node — NOT from `step.support.retired`, which omits pure inserts and dels of
/// not-yet-present situations and would under-count write-write / read-write conflicts.
///
/// # Errors
///
/// Hard-fails if the step's action schema names no `logic:effect` node.
fn step_footprint(
    facts: &WorldFacts,
    step: &PlannedStep,
) -> gmeow_errors::Result<(BTreeSet<String>, BTreeSet<String>)> {
    let read: BTreeSet<String> = facts
        .objects(&step.schema, &logic(PRECONDITION))
        .into_iter()
        .map(ToOwned::to_owned)
        .collect();
    let effect = facts.object(&step.schema, &logic(EFFECT)).ok_or_else(|| {
        transaction_err(format!(
            "logic:ActionSchema {:?} names no logic:effect node",
            step.schema
        ))
    })?;
    let mut write: BTreeSet<String> = BTreeSet::new();
    for s in facts.objects(effect, &logic(INS)) {
        write.insert(s.to_owned());
    }
    for s in facts.objects(effect, &logic(DEL)) {
        write.insert(s.to_owned());
    }
    Ok((read, write))
}

/// Derive the conflict (precedence) edges between the two legs of a concurrent composition
/// from their executed step sequences, under the deterministic index-order interleaving
/// (`left[i]` at schedule position `2i`, `right[j]` at `2j+1` — left wins ties).
///
/// Two steps CONFLICT when their footprints share a situation that at least one of them
/// WRITES (read-write, write-read, or write-write). The edge points from the earlier to the
/// later transaction in that interleaving: `i <= j` orders the left step first (left
/// precedes right), `i > j` orders the right step first (right precedes left). Conflicts at
/// different situations may therefore point in OPPOSITE directions — the two-transaction
/// cycle (write-skew / lost-update) [`crate::teleology::detect_serialization_anomaly`]
/// classifies as a serialization anomaly. Result is sorted + deduped.
///
/// # Errors
///
/// Propagates a [`step_footprint`] hard-fail (a schema with no effect node).
fn derive_conflict_edges(
    facts: &WorldFacts,
    left_tx: &str,
    left: &[PlannedStep],
    right_tx: &str,
    right: &[PlannedStep],
) -> gmeow_errors::Result<Vec<crate::teleology::ConflictEdge>> {
    use crate::teleology::ConflictEdge;
    let left_fp: Vec<(BTreeSet<String>, BTreeSet<String>)> = left
        .iter()
        .map(|s| step_footprint(facts, s))
        .collect::<Result<_, _>>()?;
    let right_fp: Vec<(BTreeSet<String>, BTreeSet<String>)> = right
        .iter()
        .map(|s| step_footprint(facts, s))
        .collect::<Result<_, _>>()?;
    let mut edges: Vec<ConflictEdge> = Vec::new();
    for (i, (lr, lw)) in left_fp.iter().enumerate() {
        for (j, (rr, rw)) in right_fp.iter().enumerate() {
            // A conflict: a shared situation that at least one side writes.
            let conflict = lw.iter().any(|s| rr.contains(s) || rw.contains(s))
                || rw.iter().any(|s| lr.contains(s));
            if !conflict {
                continue;
            }
            if i <= j {
                edges.push(ConflictEdge {
                    from: left_tx.to_owned(),
                    to: right_tx.to_owned(),
                });
            } else {
                edges.push(ConflictEdge {
                    from: right_tx.to_owned(),
                    to: left_tx.to_owned(),
                });
            }
        }
    }
    edges.sort();
    edges.dedup();
    Ok(edges)
}

/// The read-from / happens-before edges and view-serializability verdict a
/// [`classify_view_serializability`] pass derives from the witnessed interleaving.
struct ViewClassification {
    /// `(reader_step_attribution, writer_step_attribution)` — cross-leg read dependencies of
    /// the witnessed schedule (`logic:readsFrom`).
    reads_from: Vec<(String, String)>,
    /// `(earlier_step_attribution, later_step_attribution)` — cross-leg conflicting pairs in
    /// witnessed-schedule order (`logic:happensBefore`).
    happens_before: Vec<(String, String)>,
    /// Whether the witnessed interleaving is view-serializable (view-equivalent to one of the
    /// two serial orders of its two legs).
    view_serializable: bool,
}

/// A schedule position: which leg (`false` = left, `true` = right) and the step's index WITHIN
/// that leg — an identity stable across every reordering, so read-from/final-write maps built
/// over different schedules key on the same operations.
type OpId = (bool, usize);

/// The read-from and final-write maps of one witnessed or serial schedule over the two legs'
/// operations. `reads_from` maps each read `(op, situation)` to the leg that last wrote that
/// situation before the reader (`None` = the initial state, before either leg). `final_write`
/// maps each written situation to the leg that wrote it last. Two schedules are view-equivalent
/// iff BOTH maps are equal — the classical read-from + final-write view-equivalence.
type ViewMaps = (
    std::collections::BTreeMap<(OpId, String), Option<bool>>,
    std::collections::BTreeMap<String, bool>,
);

/// Build the read-from + final-write maps of a schedule, given as an ordered list of operations
/// and each leg's per-step (read, write) footprints.
fn view_maps(
    schedule: &[OpId],
    left_fp: &[(BTreeSet<String>, BTreeSet<String>)],
    right_fp: &[(BTreeSet<String>, BTreeSet<String>)],
) -> ViewMaps {
    use std::collections::BTreeMap;
    let mut last_writer: BTreeMap<String, bool> = BTreeMap::new();
    let mut reads_from: BTreeMap<(OpId, String), Option<bool>> = BTreeMap::new();
    for &(side, idx) in schedule {
        let (read, write) = if side { &right_fp[idx] } else { &left_fp[idx] };
        for s in read {
            reads_from.insert(((side, idx), s.clone()), last_writer.get(s).copied());
        }
        for s in write {
            last_writer.insert(s.clone(), side);
        }
    }
    (reads_from, last_writer)
}

/// Classify the witnessed interleaving of a concurrent composition's two legs against
/// **view-serializability** and derive its read-from / happens-before edges.
///
/// View-serializability holds iff the witnessed schedule is view-equivalent — same read-from
/// and same final-write relations — to one of the two serial orders of its legs (left-then-right
/// or right-then-left). Because a `logic:ConcurrentComposition` is BINARY, there are exactly two
/// serial orders to test, so this is a polynomial CLASSIFICATION of the witnessed schedule, never
/// a search over the factorial schedule space (Principle 12). An n-ary extension must not fall
/// back to enumerating n! orders; the two distinct legs are enforced by the caller.
///
/// The witnessed schedule is the same deterministic index-order interleaving
/// [`interleave_steps`] / [`derive_conflict_edges`] use: `left[0], right[0], left[1], …`.
///
/// # Errors
///
/// Propagates a [`step_footprint`] hard-fail (a schema with no effect node).
fn classify_view_serializability(
    facts: &WorldFacts,
    left: &[PlannedStep],
    right: &[PlannedStep],
) -> gmeow_errors::Result<ViewClassification> {
    let left_fp: Vec<(BTreeSet<String>, BTreeSet<String>)> = left
        .iter()
        .map(|s| step_footprint(facts, s))
        .collect::<Result<_, _>>()?;
    let right_fp: Vec<(BTreeSet<String>, BTreeSet<String>)> = right
        .iter()
        .map(|s| step_footprint(facts, s))
        .collect::<Result<_, _>>()?;

    let (m, n) = (left.len(), right.len());

    // The witnessed index-order interleaving: left[k] at 2k, right[k] at 2k+1 (left wins ties).
    let mut witnessed: Vec<OpId> = Vec::with_capacity(m + n);
    for k in 0..m.max(n) {
        if k < m {
            witnessed.push((false, k));
        }
        if k < n {
            witnessed.push((true, k));
        }
    }
    // The two serial orders of the two legs.
    let serial_lr: Vec<OpId> = (0..m)
        .map(|i| (false, i))
        .chain((0..n).map(|j| (true, j)))
        .collect();
    let serial_rl: Vec<OpId> = (0..n)
        .map(|j| (true, j))
        .chain((0..m).map(|i| (false, i)))
        .collect();

    let w_maps = view_maps(&witnessed, &left_fp, &right_fp);
    let view_serializable = w_maps == view_maps(&serial_lr, &left_fp, &right_fp)
        || w_maps == view_maps(&serial_rl, &left_fp, &right_fp);

    // Derive the cross-leg read-from and happens-before edges of the WITNESSED schedule for
    // inspection. `pos[(side,idx)]` is the operation's witnessed-schedule position; a read/
    // conflict is cross-leg when the two operations belong to different legs.
    let mut pos: std::collections::BTreeMap<OpId, usize> = std::collections::BTreeMap::new();
    for (p, op) in witnessed.iter().enumerate() {
        pos.insert(*op, p);
    }
    let attribution = |op: OpId| -> &str {
        if op.0 {
            right[op.1].attribution.as_str()
        } else {
            left[op.1].attribution.as_str()
        }
    };
    let footprint = |op: OpId| -> &(BTreeSet<String>, BTreeSet<String>) {
        if op.0 {
            &right_fp[op.1]
        } else {
            &left_fp[op.1]
        }
    };

    let mut reads_from: Vec<(String, String)> = Vec::new();
    let mut happens_before: Vec<(String, String)> = Vec::new();
    // Iterate witnessed order; for each later operation, inspect every earlier CROSS-leg
    // operation: record a happens-before edge when the two conflict, and a read-from edge to
    // the closest earlier cross-leg writer of each situation the later operation reads.
    for (later_p, &later) in witnessed.iter().enumerate() {
        let (later_read, later_write) = footprint(later);
        for &earlier in witnessed.iter().take(later_p) {
            if earlier.0 == later.0 {
                continue; // intra-leg order is fixed; carries no cross-leg information
            }
            let (earlier_read, earlier_write) = footprint(earlier);
            // Conflict: a shared situation that at least one of the pair writes.
            let conflict = earlier_write
                .iter()
                .any(|s| later_read.contains(s) || later_write.contains(s))
                || later_write.iter().any(|s| earlier_read.contains(s));
            if conflict {
                happens_before.push((
                    attribution(earlier).to_owned(),
                    attribution(later).to_owned(),
                ));
            }
        }
        // read-from: the closest preceding cross-leg writer of each read situation.
        for s in later_read {
            if let Some(&writer) = witnessed
                .iter()
                .take(later_p)
                .rev()
                .find(|&&w| w.0 != later.0 && footprint(w).1.contains(s))
            {
                reads_from.push((
                    attribution(later).to_owned(),
                    attribution(writer).to_owned(),
                ));
            }
        }
    }
    reads_from.sort();
    reads_from.dedup();
    happens_before.sort();
    happens_before.dedup();

    Ok(ViewClassification {
        reads_from,
        happens_before,
        view_serializable,
    })
}

/// Resolve a closed-set value a program `root` declares on its governing contract:
/// `root --logic:executedUnderContract--> contract --logic:<prop>--> value`, validating that
/// `value`'s local name is in `closed_set`.
///
/// Returns `None` when nothing is declared (no governing contract, or a contract without the
/// property) — a run that makes no such claim. `what` names the expected value kind for errors.
///
/// # Errors
///
/// A MALFORMED declaration is a HARD ERROR: more than one governing contract, more than one
/// value, a non-IRI value, or a value whose local name is outside `closed_set`.
fn root_contract_value(
    facts: &WorldFacts,
    root: &str,
    prop: &str,
    closed_set: &[&str],
    what: &str,
) -> gmeow_errors::Result<Option<String>> {
    let contracts = facts.objects(root, &logic(EXECUTED_UNDER_CONTRACT));
    let contract = match contracts.len() {
        0 => return Ok(None),
        1 => contracts[0],
        n => {
            return Err(transaction_err(format!(
                "transaction-program node {root:?} has {n} logic:executedUnderContract links (at most one governing contract allowed)"
            )));
        }
    };
    let values = facts.objects(contract, &logic(prop));
    match values.len() {
        0 => {
            if let Some(value) = facts.object_n3(contract, &logic(prop)) {
                return Err(transaction_err(format!(
                    "logic:ReasoningContract {contract:?} names a non-IRI logic:{prop} value {value:?} (expected {what})"
                )));
            }
            Ok(None)
        }
        1 => {
            let value = values[0];
            match value.strip_prefix(LOGIC_NAMESPACE) {
                Some(local) if closed_set.contains(&local) => Ok(Some(value.to_owned())),
                _ => Err(transaction_err(format!(
                    "logic:ReasoningContract {contract:?} names an unknown logic:{prop} {value:?} (expected {what} from the closed set)"
                ))),
            }
        }
        n => Err(transaction_err(format!(
            "logic:ReasoningContract {contract:?} has {n} logic:{prop} values (at most one required)"
        ))),
    }
}

/// The concurrency-control protocol a program `root` DECLARES (`logic:declaredProtocol`), or
/// `None` when it declares none. Hard-fails on a malformed declaration ([`root_contract_value`]).
fn root_declared_protocol(facts: &WorldFacts, root: &str) -> gmeow_errors::Result<Option<String>> {
    root_contract_value(
        facts,
        root,
        DECLARED_PROTOCOL,
        CONCURRENCY_CONTROL_PROTOCOLS,
        "a logic:ConcurrencyControlProtocol individual",
    )
}

/// The isolation-level guarantee a program `root` DECLARES (`logic:declaredIsolationLevel`), or
/// `None` when it declares none. Hard-fails on a malformed declaration ([`root_contract_value`]).
fn root_declared_isolation_level(
    facts: &WorldFacts,
    root: &str,
) -> gmeow_errors::Result<Option<String>> {
    root_contract_value(
        facts,
        root,
        DECLARED_ISOLATION_LEVEL,
        ISOLATION_LEVELS,
        "a logic:IsolationLevel individual",
    )
}

/// Classify whether the witnessed schedule MEETS the isolation-level strength the run DECLARES
/// (`logic:declaredIsolationLevel`), and emit the verdict (`logic:isolationLevelAdequacy` + a
/// `logic:isolationInadequacyReason` when inadequate). Returns an EMPTY vec when no level is
/// declared.
///
/// The concurrent evaluator realizes SNAPSHOT ISOLATION (each leg reads a consistent start
/// snapshot and writes independently), so every level up to and including snapshot is met by
/// construction; serializable and opacity are met iff the schedule is conflict-serializable —
/// a write-skew cycle (which snapshot admits) is adequate for snapshot yet inadequate for
/// serializability. P12: a per-schedule classification over the already-derived conflict verdict.
///
/// # Errors
///
/// Propagates a malformed-declaration hard-fail from [`root_declared_isolation_level`].
fn check_isolation_adequacy(
    facts: &WorldFacts,
    world: &str,
    history_iri: &str,
    root: &str,
    conflict_serializable: bool,
    source: &str,
    deriv: &str,
) -> gmeow_errors::Result<Vec<crate::teleology::TeleologyQuad>> {
    use crate::teleology::TeleologyQuad;

    let Some(level) = root_declared_isolation_level(facts, root)? else {
        return Ok(Vec::new());
    };
    let local = level
        .strip_prefix(LOGIC_NAMESPACE)
        .expect("declared isolation level is a logic: IRI");

    let (adequate, reason): (bool, Option<String>) = match local {
        // The engine realizes snapshot isolation, which is at least as strong as these.
        READ_UNCOMMITTED_ISOLATION
        | READ_COMMITTED_ISOLATION
        | REPEATABLE_READ_ISOLATION
        | SNAPSHOT_ISOLATION => (true, None),
        // Stronger than snapshot: met iff conflict-serializable (no write-skew / cycle).
        // Opacity is folded with serializable here because this engine produces only committed
        // histories (monotonic, suppression-never-erasure): no aborted or in-flight transactions
        // arise, so opacity's additional constraints are vacuously satisfied and opacity reduces
        // to serializable by construction — both levels fail exactly when the schedule is not
        // conflict-serializable.
        SERIALIZABLE_ISOLATION | OPACITY_ISOLATION => {
            if conflict_serializable {
                (true, None)
            } else {
                (
                    false,
                    Some("the witnessed schedule is not conflict-serializable (a write-skew or lost-update cycle), so it does not meet the declared serializable/opacity strength".to_owned()),
                )
            }
        }
        other => {
            // root_declared_isolation_level already gates the closed set; be total.
            return Err(transaction_err(format!(
                "unhandled isolation level {other:?}"
            )));
        }
    };

    let mut out = Vec::new();
    let mut push = |predicate: String, object: String| {
        out.push(TeleologyQuad {
            graph: world.to_owned(),
            subject: history_iri.to_owned(),
            predicate,
            object,
            rule_iri: TRANSACTION_RULE_IRI.to_owned(),
            source_quad_ids: vec![source.to_owned()],
            derivation_id: deriv.to_owned(),
        });
    };
    push(logic(ISOLATION_LEVEL_ADEQUACY), xsd_bool(adequate));
    if let Some(reason) = reason {
        push(
            logic(ISOLATION_INADEQUACY_REASON),
            format!("\"{}\"", reason.replace('\\', "\\\\").replace('"', "\\\"")),
        );
    }
    Ok(out)
}

/// The ladder rank of a `logic:IsolationLevel` local name (RU < RC < RR < Snapshot <
/// Serializable = Opacity). Opacity folds to the serializable rank because this committed-only
/// engine produces no aborted/in-flight transactions, so opacity's extra constraints are vacuous
/// (mirroring [`check_isolation_adequacy`]). Total over the closed `ISOLATION_LEVELS` set.
fn isolation_rank(level_local: &str) -> u8 {
    match level_local {
        READ_UNCOMMITTED_ISOLATION => 0,
        READ_COMMITTED_ISOLATION => 1,
        REPEATABLE_READ_ISOLATION => 2,
        SNAPSHOT_ISOLATION => 3,
        SERIALIZABLE_ISOLATION | OPACITY_ISOLATION => 4,
        other => unreachable!("isolation_rank over a non-isolation-level local name {other:?}"),
    }
}

/// The strongest `logic:IsolationLevel` (as a local name) a `logic:ConcurrencyControlProtocol`
/// GUARANTEES when its discipline is respected. Multiversion concurrency control tops out at
/// snapshot isolation (it still admits write skew); the four serializability-strength protocols
/// reach serializable (coincident with opacity here). Total over `CONCURRENCY_CONTROL_PROTOCOLS`.
fn protocol_ceiling(protocol_local: &str) -> &'static str {
    match protocol_local {
        MULTIVERSION_CONCURRENCY_CONTROL => SNAPSHOT_ISOLATION,
        STRICT_TWO_PHASE_LOCKING
        | STRONG_STRICT_TWO_PHASE_LOCKING
        | TIMESTAMP_ORDERING
        | OPTIMISTIC_VALIDATION => SERIALIZABLE_ISOLATION,
        other => unreachable!("protocol_ceiling over a non-protocol local name {other:?}"),
    }
}

/// Classify whether the `logic:ConcurrencyControlProtocol` a run DECLARES is strong enough to
/// guarantee the `logic:IsolationLevel` it also declares — a static consistency cross-check
/// between two separately-declared contract facts, INDEPENDENT of any one witnessed schedule
/// (P12). Emits `logic:protocolLevelAdequacy` (+ a `logic:protocolLevelInadequacyReason` when
/// false) on the history node.
///
/// Returns an EMPTY vec unless the run declares BOTH a protocol and a level: with only one (or
/// neither) there is no pairing to judge — the ABSENCE of a cross-claim, not a degraded fallback.
/// It never infers the level from the protocol nor the protocol from the level; the three
/// concurrency concerns stay distinct.
///
/// # Errors
///
/// Propagates a malformed declared protocol/level (a value outside its closed set) from the
/// underlying `root_declared_*` readers, or a declared protocol/level value that is not a
/// `logic:`-namespaced IRI.
fn check_protocol_level_adequacy(
    facts: &WorldFacts,
    world: &str,
    history_iri: &str,
    root: &str,
    source: &str,
    deriv: &str,
) -> gmeow_errors::Result<Vec<crate::teleology::TeleologyQuad>> {
    use crate::teleology::TeleologyQuad;

    let (Some(protocol), Some(level)) = (
        root_declared_protocol(facts, root)?,
        root_declared_isolation_level(facts, root)?,
    ) else {
        return Ok(Vec::new());
    };
    let protocol_local = protocol.strip_prefix(LOGIC_NAMESPACE).ok_or_else(|| {
        transaction_err(format!(
            "declared protocol {protocol:?} is not a logic: IRI"
        ))
    })?;
    let level_local = level.strip_prefix(LOGIC_NAMESPACE).ok_or_else(|| {
        transaction_err(format!(
            "declared isolation level {level:?} is not a logic: IRI"
        ))
    })?;

    let ceiling = protocol_ceiling(protocol_local);
    let adequate = isolation_rank(ceiling) >= isolation_rank(level_local);
    let reason = if adequate {
        None
    } else {
        let skew_note = if ceiling == SNAPSHOT_ISOLATION {
            " (its snapshot ceiling still admits the write skew that serializability forbids)"
        } else {
            ""
        };
        Some(format!(
            "the declared protocol logic:{protocol_local} guarantees at most logic:{ceiling}, which \
             is weaker than the declared logic:{level_local}{skew_note}"
        ))
    };

    let mut out = Vec::new();
    let mut push = |predicate: String, object: String| {
        out.push(TeleologyQuad {
            graph: world.to_owned(),
            subject: history_iri.to_owned(),
            predicate,
            object,
            rule_iri: TRANSACTION_RULE_IRI.to_owned(),
            source_quad_ids: vec![source.to_owned()],
            derivation_id: deriv.to_owned(),
        });
    };
    push(logic(PROTOCOL_LEVEL_ADEQUACY), xsd_bool(adequate));
    if let Some(reason) = reason {
        push(
            logic(PROTOCOL_LEVEL_INADEQUACY_REASON),
            format!("\"{}\"", reason.replace('\\', "\\\\").replace('"', "\\\"")),
        );
    }
    Ok(out)
}

/// The integer value of an N3 literal like `"5"^^<…#integer>` (the text between the first
/// pair of quotes, parsed as `i64`).
fn parse_int_literal(n3: &str) -> Option<i64> {
    let start = n3.find('"')? + 1;
    let end = n3[start..].find('"')? + start;
    n3[start..end].parse::<i64>().ok()
}

/// The unioned (read, write) situation footprint of a whole leg: the union of every step's
/// `logic:precondition` (read) and `logic:ins ∪ logic:del` (write) situations.
///
/// # Errors
///
/// Propagates a [`step_footprint`] hard-fail (a schema with no effect node).
fn leg_footprint(
    facts: &WorldFacts,
    steps: &[PlannedStep],
) -> gmeow_errors::Result<(BTreeSet<String>, BTreeSet<String>)> {
    let mut read = BTreeSet::new();
    let mut write = BTreeSet::new();
    for step in steps {
        let (r, w) = step_footprint(facts, step)?;
        read.extend(r);
        write.extend(w);
    }
    Ok((read, write))
}

/// Classify one leg's lock discipline over its recorded `logic:lockAcquired` / `logic:lockReleased`
/// events (read from each step's schema in step order). Returns `(two_phase, held_to_commit,
/// event_count)`: `two_phase` is false once any acquire follows a release; `held_to_commit` is
/// false once any lock is released before the leg's FINAL step.
fn leg_lock_discipline(facts: &WorldFacts, steps: &[PlannedStep]) -> (bool, bool, usize) {
    let mut two_phase = true;
    let mut held_to_commit = true;
    let mut seen_release = false;
    let mut events = 0usize;
    let last = steps.len().saturating_sub(1);
    for (i, step) in steps.iter().enumerate() {
        // Within a step, acquires happen before releases.
        for _ in facts.objects(&step.schema, &logic(LOCK_ACQUIRED)) {
            events += 1;
            if seen_release {
                two_phase = false; // an acquire after a release breaks the two-phase discipline
            }
        }
        for _ in facts.objects(&step.schema, &logic(LOCK_RELEASED)) {
            events += 1;
            seen_release = true;
            if i != last {
                held_to_commit = false; // a release before the commit (final) step
            }
        }
    }
    (two_phase, held_to_commit, events)
}

/// Classify whether the witnessed schedule respects the concurrency-control protocol the run
/// DECLARES (`root_declared_protocol`), over the run's recorded protocol events, and emit the
/// verdict (`logic:protocolEnforced` + a `logic:protocolViolationReason` when false). Returns an
/// EMPTY vec when no protocol is declared (no protocol claim to verify).
///
/// P12 — a per-schedule WELL-FORMEDNESS classification over recorded events (timestamps, lock
/// acquire/release, footprints); it never searches for a legal schedule.
///
/// # Errors
///
/// A declared protocol whose required events are ABSENT is a HARD ERROR (no-optionality): a
/// two-phase-locking protocol with no lock events, or a timestamp-ordering protocol with a leg
/// missing its `logic:transactionTimestamp`. Also propagates a [`leg_footprint`] fault.
#[expect(
    clippy::too_many_arguments,
    reason = "protocol enforcement compares two transactions, each with its own identifier and planned steps, against the conflict edges in one history; the paired inputs and identifiers are all required"
)]
fn verify_protocol_enforcement(
    facts: &WorldFacts,
    world: &str,
    history_iri: &str,
    root: &str,
    left_tx: &str,
    left: &[PlannedStep],
    right_tx: &str,
    right: &[PlannedStep],
    edges: &[crate::teleology::ConflictEdge],
    source: &str,
    deriv: &str,
) -> gmeow_errors::Result<Vec<crate::teleology::TeleologyQuad>> {
    use crate::teleology::TeleologyQuad;

    let Some(protocol) = root_declared_protocol(facts, root)? else {
        return Ok(Vec::new());
    };
    let local = protocol
        .strip_prefix(LOGIC_NAMESPACE)
        .expect("declared protocol is a logic: IRI");

    // Classify the witnessed schedule against the declared protocol's discipline.
    let (enforced, reason): (bool, Option<String>) = match local {
        STRICT_TWO_PHASE_LOCKING | STRONG_STRICT_TWO_PHASE_LOCKING => {
            let (l_two, l_commit, l_events) = leg_lock_discipline(facts, left);
            let (r_two, r_commit, r_events) = leg_lock_discipline(facts, right);
            if l_events + r_events == 0 {
                return Err(transaction_err(format!(
                    "logic:ConcurrentComposition {root:?} declares {protocol:?} but the run records \
                     no logic:lockAcquired / logic:lockReleased events to verify the lock discipline against"
                )));
            }
            let two_phase = l_two && r_two;
            let strong = local == STRONG_STRICT_TWO_PHASE_LOCKING;
            let held = l_commit && r_commit;
            if !two_phase {
                (false, Some("a lock is acquired after another is released within a leg (the schedule is not two-phase)".to_owned()))
            } else if strong && !held {
                (false, Some("a lock is released before its leg's final (commit) step (strong-strict two-phase locking holds all locks to commit)".to_owned()))
            } else {
                (true, None)
            }
        }
        TIMESTAMP_ORDERING => {
            let ts = |tx: &str| -> Option<i64> {
                facts
                    .object_n3(tx, &logic(TRANSACTION_TIMESTAMP))
                    .and_then(parse_int_literal)
            };
            let (Some(l_ts), Some(r_ts)) = (ts(left_tx), ts(right_tx)) else {
                return Err(transaction_err(format!(
                    "logic:ConcurrentComposition {root:?} declares {protocol:?} but a leg is missing its \
                     logic:transactionTimestamp (timestamp ordering is verified against per-transaction timestamps)"
                )));
            };
            let stamp = |tx: &str| if tx == left_tx { l_ts } else { r_ts };
            // Every conflict edge must run from the earlier timestamp to the later one.
            let violation = edges.iter().find(|e| stamp(&e.from) >= stamp(&e.to));
            match violation {
                Some(_) => (
                    false,
                    Some("a logic:precedes conflict edge runs against the transaction-timestamp order".to_owned()),
                ),
                None => (true, None),
            }
        }
        OPTIMISTIC_VALIDATION => {
            // Backward validation passes iff neither leg observed the other's writes: no
            // cross-leg read-write conflict.
            let (l_read, l_write) = leg_footprint(facts, left)?;
            let (r_read, r_write) = leg_footprint(facts, right)?;
            let rw_conflict = l_write.iter().any(|s| r_read.contains(s))
                || r_write.iter().any(|s| l_read.contains(s));
            if rw_conflict {
                (
                    false,
                    Some("a cross-leg read-write conflict would fail optimistic validation (a transaction read a situation the other wrote)".to_owned()),
                )
            } else {
                (true, None)
            }
        }
        MULTIVERSION_CONCURRENCY_CONTROL => {
            // The engine realizes snapshot isolation BY CONSTRUCTION (each leg reads a consistent
            // start snapshot and writes new versions independently), which IS the multiversion
            // discipline — so it requires no lock or timestamp events and its schedule respects the
            // protocol structurally. Absence of events is therefore not a fault here (unlike the
            // locking / timestamp protocols); the meaningful signal for multiversion runs is the
            // protocol -> level adequacy pairing, not this enforcement verdict.
            (true, None)
        }
        other => {
            // root_declared_protocol already gates the closed set; be total.
            return Err(transaction_err(format!(
                "unhandled concurrency-control protocol {other:?}"
            )));
        }
    };

    let mut out = Vec::new();
    let mut push = |predicate: String, object: String| {
        out.push(TeleologyQuad {
            graph: world.to_owned(),
            subject: history_iri.to_owned(),
            predicate,
            object,
            rule_iri: TRANSACTION_RULE_IRI.to_owned(),
            source_quad_ids: vec![source.to_owned()],
            derivation_id: deriv.to_owned(),
        });
    };
    push(logic(PROTOCOL_ENFORCED), xsd_bool(enforced));
    if let Some(reason) = reason {
        push(
            logic(PROTOCOL_VIOLATION_REASON),
            format!("\"{}\"", reason.replace('\\', "\\\\").replace('"', "\\\"")),
        );
    }
    Ok(out)
}

/// Emit the DERIVED `logic:ConcurrentHistory` of a succeeded concurrent composition: each
/// leg's committed path substrate (via [`emit_committed_run`], so neither leg is collapsed
/// into a bogus merged chain), the history node + its `logic:derivedHistory` link from the
/// outcome, the `logic:concurrentComposedFrom` audit edges to the two operands, the derived
/// `logic:precedes` conflict edges + the `logic:serializabilityCriterion`, and — when the
/// conflict graph cycles — the `logic:SerializationAnomaly` finding via the reused
/// [`crate::teleology::emit_serialization_anomaly`].
///
/// Re-executes each leg with a fresh [`StepCounter`] to capture the per-leg outcomes; the
/// caller's `outcome.succeeded()` already established both legs succeed. A serializable
/// (acyclic) history emits no anomaly — there is nothing to record.
///
/// # Errors
///
/// Propagates a structural fault from [`plan_path`] / [`emit_committed_run`] /
/// [`derive_conflict_edges`] / [`crate::teleology::emit_serialization_anomaly`].
#[expect(
    clippy::too_many_arguments,
    reason = "a concurrent history is emitted from the facts, world, outcome, root, start, situations, both programs, source and derivation; the left and right programs are symmetric inputs"
)]
fn emit_concurrent_history(
    facts: &WorldFacts,
    world: &str,
    outcome_iri: &str,
    root: &str,
    start: &str,
    sits: &BTreeSet<String>,
    left: &TransactionProgram,
    right: &TransactionProgram,
    source: &str,
    deriv: &str,
) -> gmeow_errors::Result<Vec<crate::teleology::TeleologyQuad>> {
    use crate::teleology::{
        SerializationVerdict, TeleologyQuad, detect_serialization_anomaly,
        emit_serialization_anomaly, mint_anomaly_finding_iri, n3,
    };

    // Re-run each leg independently from the shared start (fresh counter — the verdict run
    // already proved termination); capture per-leg outcomes for substrate + footprints.
    let mut counter = StepCounter::new();
    let l = plan_path(facts, left, start, sits, root, &mut counter)?;
    let r = plan_path(facts, right, start, sits, root, &mut counter)?;
    // Defensive: the caller only invokes this on a succeeded outcome (both legs succeed). A
    // failed OR pending leg has no committed path/steps to materialize, so bail cleanly.
    let (
        ExecOutcome::Succeeded {
            path: l_path,
            steps: l_steps,
            ..
        },
        ExecOutcome::Succeeded {
            path: r_path,
            steps: r_steps,
            ..
        },
    ) = (l, r)
    else {
        return Ok(Vec::new());
    };

    let left_tx = left.node();
    let right_tx = right.node();
    // Serializability analysis is over exactly TWO distinct transactions (the two legs). A
    // composition of a program with itself (a shared operand node) is malformed for this
    // analysis — a hard error, never a silent self-conflict. This is also the binary invariant
    // that makes view-serializability decidable by checking exactly two serial orders (P12): an
    // n-ary extension would have to revisit it rather than enumerate n! orders.
    if left_tx == right_tx {
        return Err(transaction_err(format!(
            "logic:ConcurrentComposition {root:?} composes a program with itself \
             (both legs are {left_tx:?}); the two legs must be distinct transaction-program \
             nodes for serializability analysis"
        )));
    }

    let mut out: Vec<TeleologyQuad> = Vec::new();

    // Each leg's path materializes faithfully (its own start→… chain), linked from the
    // outcome by logic:executedAlongPath — two paths, never one linearized merge.
    let left_path_iri = format!(
        "{LOGIC_NAMESPACE}path/{}",
        sha1_hex(&format!("{root}\n{start}\n{world}\n{left_tx}\npath"))
    );
    out.extend(emit_committed_run(
        facts,
        world,
        root,
        outcome_iri,
        &left_path_iri,
        &l_path,
        &l_steps,
        source,
        deriv,
    )?);
    let right_path_iri = format!(
        "{LOGIC_NAMESPACE}path/{}",
        sha1_hex(&format!("{root}\n{start}\n{world}\n{right_tx}\npath"))
    );
    out.extend(emit_committed_run(
        facts,
        world,
        root,
        outcome_iri,
        &right_path_iri,
        &r_path,
        &r_steps,
        source,
        deriv,
    )?);

    // The derived history node + its links, content-addressed by (root, start, world).
    let history_iri = format!(
        "{LOGIC_NAMESPACE}history/{}",
        sha1_hex(&format!("{root}\n{start}\n{world}"))
    );
    let criterion = logic(CONFLICT_SERIALIZABILITY);
    {
        let mut push = |subject: &str, predicate: String, object: String| {
            out.push(TeleologyQuad {
                graph: world.to_owned(),
                subject: subject.to_owned(),
                predicate,
                object,
                rule_iri: TRANSACTION_RULE_IRI.to_owned(),
                source_quad_ids: vec![source.to_owned()],
                derivation_id: deriv.to_owned(),
            });
        };
        push(
            &history_iri,
            RDF_TYPE.to_owned(),
            n3(&logic(CONCURRENT_HISTORY)),
        );
        push(outcome_iri, logic(DERIVED_HISTORY), n3(&history_iri));
        push(&history_iri, logic(CONCURRENT_COMPOSED_FROM), n3(left_tx));
        push(&history_iri, logic(CONCURRENT_COMPOSED_FROM), n3(right_tx));
        push(
            &history_iri,
            logic(SERIALIZABILITY_CRITERION_PROP),
            n3(&criterion),
        );
    }

    // The DERIVED conflict edges (the novel content: a conflict graph from execution, not an
    // authored one) — emitted so the anomaly finding's reifiers resolve in the explanation
    // index, and so a consumer can inspect the precedence structure.
    let edges = derive_conflict_edges(facts, left_tx, &l_steps, right_tx, &r_steps)?;
    {
        let mut push = |subject: &str, predicate: String, object: String| {
            out.push(TeleologyQuad {
                graph: world.to_owned(),
                subject: subject.to_owned(),
                predicate,
                object,
                rule_iri: TRANSACTION_RULE_IRI.to_owned(),
                source_quad_ids: vec![source.to_owned()],
                derivation_id: deriv.to_owned(),
            });
        };
        for e in &edges {
            push(&e.from, logic(PRECEDES), n3(&e.to));
        }
    }

    // Classify view-serializability over the SAME witnessed interleaving (the two legs' steps),
    // deriving the read-from / happens-before edges it rests on. This is the second, weaker
    // serializability criterion — a conflict-cyclic schedule may still be view-serializable.
    let view = classify_view_serializability(facts, &l_steps, &r_steps)?;

    // Classify the derived conflict graph once: acyclic ⇒ conflict-serializable.
    let conflict_verdict = detect_serialization_anomaly(&edges);
    let conflict_serializable = matches!(&conflict_verdict, SerializationVerdict::Serializable);

    // Record the classification RESULT: which criteria the witnessed schedule SATISFIES
    // (logic:satisfiesCriterion), plus the derived read-from / happens-before edges. Conflict-
    // serializability is strictly stronger, so it implies view-serializability.
    {
        let mut push = |subject: &str, predicate: String, object: String| {
            out.push(TeleologyQuad {
                graph: world.to_owned(),
                subject: subject.to_owned(),
                predicate,
                object,
                rule_iri: TRANSACTION_RULE_IRI.to_owned(),
                source_quad_ids: vec![source.to_owned()],
                derivation_id: deriv.to_owned(),
            });
        };
        if conflict_serializable {
            push(
                &history_iri,
                logic(SATISFIES_CRITERION),
                n3(&logic(CONFLICT_SERIALIZABILITY)),
            );
        }
        if view.view_serializable {
            push(
                &history_iri,
                logic(SATISFIES_CRITERION),
                n3(&logic(VIEW_SERIALIZABILITY)),
            );
        }
        for (reader, writer) in &view.reads_from {
            push(reader, logic(READS_FROM), n3(writer));
        }
        for (earlier, later) in &view.happens_before {
            push(earlier, logic(HAPPENS_BEFORE), n3(later));
        }
    }

    // Classify whether the witnessed schedule respects the concurrency-control PROTOCOL the run
    // declares (if any), over the run's recorded protocol events (timestamps / lock events /
    // footprints) — a per-schedule well-formedness check, never a schedule search (P12).
    out.extend(verify_protocol_enforcement(
        facts,
        world,
        &history_iri,
        root,
        left_tx,
        &l_steps,
        right_tx,
        &r_steps,
        &edges,
        source,
        deriv,
    )?);

    // Classify whether the witnessed schedule MEETS the isolation-level strength the run
    // declares (if any). The engine realizes snapshot isolation, so serializable/opacity are the
    // only levels a schedule can fail — and only by not being conflict-serializable.
    out.extend(check_isolation_adequacy(
        facts,
        world,
        &history_iri,
        root,
        conflict_serializable,
        source,
        deriv,
    )?);

    // Cross-check whether the declared PROTOCOL is strong enough to guarantee the declared LEVEL
    // (a static pairing consistency check between two contract facts, independent of the witnessed
    // schedule) — e.g. multiversion concurrency control declared under serializable is inadequate.
    out.extend(check_protocol_level_adequacy(
        facts,
        world,
        &history_iri,
        root,
        source,
        deriv,
    )?);

    // A conflict cycle is surfaced as a SerializationAnomaly finding (reusing the shipped
    // emitter), NEVER a contradiction witness and never linearized.
    if let SerializationVerdict::Anomaly(cycle) = conflict_verdict {
        let finding_iri = mint_anomaly_finding_iri(&history_iri, &cycle);
        out.extend(emit_serialization_anomaly(
            world,
            &finding_iri,
            &cycle,
            &criterion,
            &edges,
        )?);
    }
    Ok(out)
}

/// The combinator/primitive class IRI a program node was parsed as — the grounding the
/// outcome's provenance reifies.
fn program_type_iri(program: &TransactionProgram) -> String {
    match program {
        TransactionProgram::Serial { .. } => logic(SERIAL_CONJUNCTION),
        TransactionProgram::Choice { .. } => logic(CHOICE),
        TransactionProgram::Fallback { .. } => logic(FALLBACK),
        TransactionProgram::Iteration { .. } => logic(ITERATION),
        TransactionProgram::Concurrent { .. } => logic(CONCURRENT_COMPOSITION),
        // A bare primitive is never a root (roots are combinator-typed), but be total.
        TransactionProgram::Primitive { .. } => logic(INSTANTIATES_SCHEMA),
    }
}

// T6 — read-only audit of recorded `gmeow:ToolCall` trajectories.  A child
// module so it reaches the engine's private emission helpers through ONE shared path
// (`emit_program_outcome`); it mints no RDF vocabulary of its own.
pub(crate) mod trajectory;

// The live execution façade the MCP memory triad drives — a child module so it reaches the
// same `emit_program_outcome` path the authored cases and the trajectory audit use; it
// encodes no action theory of its own.
pub mod execute;

#[cfg(test)]
mod tests;
