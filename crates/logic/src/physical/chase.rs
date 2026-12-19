// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Native restricted (standard) existential-rule chase.
//!
//! The forward semi-naive core ([`crate::physical::seminaive`]) is a pure Datalog
//! engine: [`ground_head`] hard-errors on a head variable the body does not bind.
//! This module adds the missing capability — **value invention** for existential head
//! variables — as the Datalog± *restricted (standard) chase*.
//!
//! # Restricted, not oblivious
//!
//! An [`ExistentialRule`] `∃ȳ. H(x̄, ȳ) ← B(x̄)` fires on a frontier binding of the body
//! ONLY when the head is not *already* satisfied: if the store already contains an
//! extension of the frontier to witnesses making every head atom true, the firing is
//! **skipped** (the restricted-chase satisfaction check).  This is what distinguishes
//! the restricted chase from the oblivious chase, and — together with weak acyclicity
//! of the rule set — is what makes it terminate.
//!
//! # The witness is a Skolem function of the frontier
//!
//! When a firing does invent, each existential variable is bound to a deterministic
//! [`crate::physical::store::SkolemTerm`] witness addressed on the bound frontier
//! VALUES (never lexical variable names) — a genuine Skolem function `f(x̄)`.  Two
//! distinct frontier bindings mint two distinct witnesses. Re-firing on the same
//! frontier recovers the same witness (the registry is idempotent), so a converging
//! program reaches its fixpoint.
//!
//! # Termination is a certificate, not a hope
//!
//! This engine does NOT decide termination — it assumes the caller has certified the
//! program terminating (weak acyclicity) via `ChaseAdmission` and refuses/​budgets the
//! rest.  The [`StepGovernor`] budget is the backstop: an unbudgeted run of a
//! non-terminating program would loop, so the router only calls this unbudgeted on a
//! certified-terminating program, and budgeted otherwise (incomplete-never-wrong).
//!
//! # Routing
//!
//! [`chase_materialize`] is the native forward entry for a value-inventing program
//! (a rule with an existential head variable).

mod execution_cbor;

use std::collections::{BTreeMap, BTreeSet};

use gmeow_errors::{Finding, Severity};

use crate::physical::seminaive::{
    Budgeted, NativeOutcome, StepGovernor, StrataProgress, UnsupportedKind,
};
use crate::physical::store::{
    RelationStore, SkolemRegistry, SkolemTerm, WitnessContract, WitnessScope, metadata_identity,
};
use crate::provenance::{
    MinProofHeightSemiring, ProofHeight, mint_derivation_id, mint_nary_reifier, term_display,
};
use crate::rule_ir::{
    DerivedRow, EvalAtom, EvalTerm, Fact, FactKey, Solution, distinct_pairs_satisfied,
    echo_asserted, ground_head, sort_rows,
};
use crate::seam::BudgetStatus;

pub(super) mod join;

/// Shared DL witness materialization backstop, including dynamic native families.
/// A finite termination proof does not bound the size of its witness model.
pub(crate) const DL_CHASE_STEP_BACKSTOP: u64 = 20_000;

/// Wrap a physical-chase condition message as a typed diagnostic on the shared
/// substrate, preserving the authored text verbatim.
fn physical_err(detail: String) -> gmeow_errors::Diag {
    gmeow_errors::Diag::of_kind(crate::error::Physical { detail })
}

/// A chase attempt's outcome: a decided budgeted derivation, or a declared gap.
pub(crate) type ChaseOutcome = NativeOutcome<Budgeted<Vec<DerivedRow>>>;

/// How an existential rule addresses witnesses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum WitnessPolicy {
    /// Standard frontier-Skolem witnesses for general existential TGDs.
    FrontierSkolem,
    /// DL tableau blocking: preserve a distinct witness per root binding, then
    /// close recursive same-rule/ordinal obligations on the nearest ancestor.
    DlAncestorBlocking,
}

/// One not-yet-committed chase row and the provenance needed to publish it.
struct PendingRow {
    fact: Fact,
    source_quad_ids: Vec<String>,
    antecedents: Vec<Fact>,
    rule_iri: String,
}

/// One firing's borrowed premises. Standalone publication computes their reifiers
/// lazily once; joint publication uses its own shared provenance builder directly.
pub(super) struct ChasePremises<'a> {
    pub(super) rule_iri: &'a str,
    pub(super) source_facts: &'a [Fact],
    source_quad_ids: Option<Vec<String>>,
}

impl ChasePremises<'_> {
    fn source_quad_ids(&mut self) -> gmeow_errors::Result<&[String]> {
        if self.source_quad_ids.is_none() {
            self.source_quad_ids = Some(
                self.source_facts
                    .iter()
                    .map(Fact::reifier)
                    .collect::<gmeow_errors::Result<_>>()?,
            );
        }
        Ok(self
            .source_quad_ids
            .as_deref()
            .expect("initialized source reifiers"))
    }
}

/// A single existential (tuple-generating) rule: a conjunctive body implies a
/// conjunctive head that may quantify fresh existential variables.
///
/// The head is a conjunction so a `∃y. p(x,y) ∧ D(y)` obligation is ONE rule sharing
/// the invented witness `y` across its atoms.  `distinct` carries the pairwise
/// inequalities of a `≥n p.D` obligation (its `n` witnesses must be distinct), read
/// both by the satisfaction check and — since distinct existential ordinals already
/// mint distinct witnesses — honored by construction on a firing.
///
/// `distinct` is populated directly from the typed IR so witness distinctness is
/// preserved without an intermediate rule-language projection.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ExistentialRule {
    /// Canonical finite numeric bindings evaluated before witness allocation.
    pub(crate) numeric: Vec<gmeow_logic_compile::relational_core::RcNumeric>,
    /// The content-addressed firing rule IRI.
    pub(crate) rule_iri: String,
    /// The body atoms (positive; the DL-safe fragment binds every frontier var here).
    pub(crate) body: Vec<EvalAtom>,
    /// The conjunctive head atoms.
    pub(crate) head: Vec<EvalAtom>,
    /// Pairwise inequality guards over head/existential variables.
    pub(crate) distinct: Vec<(String, String)>,
    /// Optional explicit witness-address frontier. `None` derives the standard
    /// head/body intersection; `Some([])` gives a rule-scoped shared witness.
    pub(crate) witness_frontier: Option<Vec<String>>,
    /// Witness addressing policy for this rule family.
    pub(crate) witness_policy: WitnessPolicy,
}

impl ExistentialRule {
    /// Every variable occurring in the body (subject/object positions).
    fn body_vars(&self) -> BTreeSet<String> {
        let mut vars = BTreeSet::new();
        for atom in &self.body {
            collect_var(&atom.subject, &mut vars);
            collect_var(&atom.object, &mut vars);
        }
        vars.extend(
            self.numeric
                .iter()
                .filter_map(|call| call.output_var())
                .map(str::to_owned),
        );
        vars
    }

    /// Every variable occurring in the head.
    fn head_vars(&self) -> BTreeSet<String> {
        let mut vars = BTreeSet::new();
        for atom in &self.head {
            collect_var(&atom.subject, &mut vars);
            collect_var(&atom.object, &mut vars);
        }
        vars
    }

    /// The existential head variables: head vars the body does not bind, sorted.
    ///
    /// Sorted so the ordinal assigned to each (its index here) is deterministic —
    /// the ordinal disambiguates the `n` witnesses of a `≥n` head.
    pub(crate) fn existentials(&self) -> Vec<String> {
        let body = self.body_vars();
        self.head_vars()
            .into_iter()
            .filter(|v| !body.contains(v))
            .collect()
    }

    /// The frontier variables: head vars the body DOES bind, sorted.  These are the
    /// Skolem function's arguments — the witness depends on their bound values.
    fn frontier_vars(&self) -> Vec<String> {
        if let Some(explicit) = &self.witness_frontier {
            return explicit.clone();
        }
        self.copied_vars()
    }

    /// Values copied from body to head, independently of witness addressing.
    /// A reduced witness frontier cannot erase these ordinary data-flow edges.
    fn copied_vars(&self) -> Vec<String> {
        let body = self.body_vars();
        self.head_vars()
            .into_iter()
            .filter(|v| body.contains(v))
            .collect()
    }

    /// Whether this rule invents (has at least one existential head variable).
    pub(crate) fn is_existential(&self) -> bool {
        !self.existentials().is_empty()
    }
}

/// Push `term`'s variable name into `vars` if it is a variable.
fn collect_var(term: &EvalTerm, vars: &mut BTreeSet<String>) {
    if let EvalTerm::Var(name) = term {
        vars.insert(name.clone());
    }
}

/// Decide restricted-head satisfaction with one native witness search. A complete
/// extension proves existence immediately; only a complete traversal proves absence.
/// Exhaustion without a witness withholds, so it can never mint a redundant witness
/// based on an unfinished blocking probe. Native distinct guards prune partial paths
/// once both operands are bound, without building a cardinality cross-product.
fn head_satisfied(
    rule: &ExistentialRule,
    sol: &Solution,
    rel: &RelationStore,
    max_solutions: usize,
) -> gmeow_errors::Result<(bool, bool)> {
    let outcome = join::walk(
        &rule.head,
        rel,
        sol,
        &join::Policy {
            max_matches: max_solutions,
            distinct: &rule.distinct,
            retain_sources: false,
        },
        |candidate| Ok(!distinct_pairs_satisfied(&rule.distinct, &candidate)?),
    )?;
    Ok((
        outcome == join::Outcome::Stopped,
        outcome == join::Outcome::Exhausted,
    ))
}

/// Exact source ownership for the selected native EDB record grammar. Evidence
/// retains original native terms; premises use the admitted execution term view.
#[derive(Debug, Clone)]
pub(crate) struct SourceExistentialRule {
    pub(crate) profile: String,
    pub(crate) world: String,
    pub(crate) graph: Option<purrdf::TermValue>,
    pub(crate) source: purrdf::TermValue,
    pub(crate) evidence: Vec<Fact>,
    pub(crate) premises: Vec<Fact>,
    pub(crate) rule: ExistentialRule,
}

#[derive(Debug)]
enum ChaseOwnership {
    Template,
    Source(Box<SourceExistentialRule>),
    Domain(crate::physical::SelectedLogicalWorld),
}

impl ChaseOwnership {
    fn owns_world(&self, world: &str) -> gmeow_errors::Result<bool> {
        Ok(match self {
            Self::Template => true,
            Self::Source(source) => source.world == world,
            Self::Domain(domain) => domain.world()? == world,
        })
    }
}

/// Immutable witness and tuple layout, shared across admitted execution schedules.
#[derive(Debug)]
pub(super) struct PreparedChaseRule {
    numeric: super::numeric::Plan,
    pub(super) rule: ExistentialRule,
    existentials: Vec<String>,
    frontier_vars: Vec<String>,
    reifier_groups: Vec<(String, String, Vec<EvalTerm>)>,
    source_identity: [u8; 32],
    ownership: ChaseOwnership,
}

impl PreparedChaseRule {
    /// Whether firing this rule mints a value: an existential witness or an n-ary
    /// reifier node. Datalog-first scheduling defers exactly these rules.
    pub(super) fn mints(&self) -> bool {
        !self.existentials.is_empty() || !self.reifier_groups.is_empty()
    }

    /// List ownership requires every invented cell to use its frontier address.
    /// Tuple reifiers instead share relation/argument identity across firings.
    pub(super) fn uses_only_frontier_skolems(&self) -> bool {
        self.rule.witness_policy == WitnessPolicy::FrontierSkolem && self.reifier_groups.is_empty()
    }

    /// Exact execution ownership also governs source/effect admission.
    pub(super) fn owns_world(&self, world: &str) -> gmeow_errors::Result<bool> {
        self.ownership.owns_world(world)
    }

    pub(super) fn new(rule: ExistentialRule) -> gmeow_errors::Result<Self> {
        Ok(Self {
            numeric: super::numeric::Plan::for_body(&rule.numeric, &rule.body)
                .map_err(|diagnostic| super::numeric::with_rule(&rule.rule_iri, diagnostic))?,
            existentials: rule.existentials(),
            frontier_vars: rule.frontier_vars(),
            reifier_groups: reified_nary_head_groups(&rule)?,
            source_identity: metadata_identity("gmeow-existential-source-v1", &rule),
            rule,
            ownership: ChaseOwnership::Template,
        })
    }

    pub(super) fn from_source(source: SourceExistentialRule) -> gmeow_errors::Result<Self> {
        let mut prepared = Self::new(source.rule.clone())?;
        prepared.source_identity = metadata_identity(
            "gmeow-owned-existential-source-v1",
            &(
                &source.profile,
                &source.world,
                &source.graph,
                &source.source,
                &source.evidence,
                &source.rule,
            ),
        );
        prepared.ownership = ChaseOwnership::Source(Box::new(source));
        Ok(prepared)
    }

    pub(super) fn from_domain(
        domain: crate::physical::SelectedLogicalWorld,
    ) -> gmeow_errors::Result<Self> {
        domain.validate()?;
        let mut prepared = Self::new(domain.rule())?;
        prepared.source_identity = domain.identity();
        prepared.ownership = ChaseOwnership::Domain(domain);
        Ok(prepared)
    }
}

/// Stream a restricted-chase breadth layer against the caller's indexed store.
/// No fact is committed here; the caller merges candidates and charges one shared
/// governor. The same witness recipes serve standalone and joint native execution.
/// The callback borrows the firing's premises, so joint publication never creates
/// a second pending-row buffer or hashes premise reifiers before discarding them.
pub(super) fn chase_round<'a>(
    prepared: impl IntoIterator<Item = &'a PreparedChaseRule>,
    store: &RelationStore,
    solution_cap: usize,
    registry: &mut SkolemRegistry,
    context: (&str, WitnessContract),
    changed: Option<&BTreeSet<String>>,
    mut emit: impl FnMut(Fact, &mut ChasePremises<'_>) -> gmeow_errors::Result<()>,
) -> gmeow_errors::Result<bool> {
    let (world, contract) = context;
    let mut candidate_count = 0usize;
    let mut round_truncated = false;
    for prepared_rule in prepared {
        if !prepared_rule.ownership.owns_world(world)? {
            continue;
        }
        // Positive triggers can only appear when a body relation gains a row.
        // Head growth can only block a prior trigger. Bodyless rules run once.
        if let Some(changed) = changed
            && !prepared_rule.rule.body.iter().any(|atom| {
                changed.contains(&atom.predicate)
                    || store
                        .semantics
                        .alternate_predicate(&atom.predicate)
                        .is_some_and(|alternate| changed.contains(alternate))
            })
        {
            continue;
        }
        let PreparedChaseRule {
            numeric,
            rule,
            existentials,
            frontier_vars,
            reifier_groups,
            source_identity,
            ownership,
        } = prepared_rule;
        let outcome = join::walk(
            &rule.body,
            store,
            &empty_solution(),
            &join::Policy {
                max_matches: solution_cap,
                distinct: &[],
                retain_sources: true,
            },
            |mut sol| {
                if !numeric.apply(&rule.rule_iri, &mut sol)? {
                    return Ok(true);
                }
                // The rule's `distinct` guards range over the EXISTENTIAL head vars
                // (the `≥n` distinctness), which are unbound in the body solution.  They
                // are enforced two ways: `head_satisfied` applies them to store
                // candidates (so `≥n` blocks only on n distinct existing witnesses), and
                // distinct existential ordinals mint distinct witnesses on a firing (so
                // the invented facts satisfy them by construction).
                //
                // Restricted-chase satisfaction: skip if the head already holds. A
                // blocking probe that exhausts without a witness withholds. A witnessed
                // extension needs no enumeration of alternative blockers.
                let (already_satisfied, block_truncated) =
                    head_satisfied(rule, &sol, store, solution_cap)?;
                if block_truncated {
                    round_truncated = true;
                    return Ok(false);
                }
                if already_satisfied {
                    return Ok(true);
                }
                let mut scope = contract.scope(world, *source_identity);
                if let ChaseOwnership::Domain(domain) = ownership {
                    scope.origin = crate::physical::WitnessOrigin::NonemptyDomain(domain.clone());
                }
                // Invent one witness per existential var (distinct ordinals ⇒ distinct
                // witnesses), addressed on the bound frontier values.
                let frontier: Vec<_> = frontier_vars
                    .iter()
                    .map(|v| bound_value(&sol, v))
                    .collect::<Result<_, _>>()?;
                let mut extended = sol.clone();
                let mut introduced = Vec::with_capacity(existentials.len());
                // A REIFIED n-ary head reifies each invented tuple `Rel(a₀,…,aₙ)` as
                // `instanceOf(R, Rel) ∧ naryArg{i}(R, aᵢ)` over its OWN existential reifier
                // subject `R`, and mints `R` by TUPLE IDENTITY via `mint_nary_reifier` —
                // content-addressed on the relation + ordered argument VALUES — so the same
                // derived tuple gets the same node regardless of derivation (parity with a
                // pre-reified ground fact). A MULTI-HEAD rule inventing two or more n-ary
                // tuples has two or more reifier subjects, each its own group and its own
                // tuple-identity mint. Every OTHER existential — a DL `some_values_from`
                // witness, or a SHARED value null that occurs as a tuple *argument* (never a
                // reifier subject) — keeps the default frontier-addressed `SkolemTerm` witness.
                // A head may also carry ordinary atoms beside its tuples; they are
                // grounded below with this same solution, so one that mentions a
                // reifier receives the minted node.
                if reifier_groups.is_empty() {
                    // No reified n-ary tuple in the head: every existential is a genuine value
                    // witness (DL `∃p.D`, `≥n p.D`, …), frontier-addressed `SkolemTerm`.
                    for (ordinal, evar) in existentials.iter().enumerate() {
                        let witness = mint_witness(rule, &scope, registry, ordinal, &frontier);
                        introduced.push(witness.clone());
                        extended.bindings.push((evar.clone(), witness));
                    }
                } else {
                    // Mint the VALUE-null existentials FIRST (a shared null that is a tuple
                    // ARGUMENT, not a reifier subject) — frontier-addressed `SkolemTerm` — so a
                    // reifier whose ordered argument list references such a null resolves it
                    // BEFORE the tuple-identity mint. Then mint each reifier group by
                    // content-addressed tuple identity over the (now fully bound) argument
                    // values, in the recognizer's mint order: a tuple that takes another
                    // tuple's node as an argument is minted after it.
                    // The tuple mint reads only the relation and those values, so
                    // ordinary atoms in the same head never change a reifier's identity.
                    let reifier_vars: BTreeSet<&str> =
                        reifier_groups.iter().map(|(v, _, _)| v.as_str()).collect();
                    let mut ordinal = 0usize;
                    for evar in existentials.iter() {
                        if reifier_vars.contains(evar.as_str()) {
                            continue;
                        }
                        let witness = mint_witness(rule, &scope, registry, ordinal, &frontier);
                        introduced.push(witness.clone());
                        extended.bindings.push((evar.clone(), witness));
                        ordinal += 1;
                    }
                    for (reifier_var, rel, arg_terms) in reifier_groups {
                        let mut arg_values = Vec::with_capacity(arg_terms.len());
                        for t in arg_terms {
                            arg_values.push(eval_term_value(t, &extended)?);
                        }
                        let witness_iri = mint_nary_reifier(rel, &arg_values)?;
                        extended
                            .bindings
                            .push((reifier_var.clone(), purrdf::TermValue::iri(witness_iri)));
                    }
                }
                // Definition evidence belongs to this exact source/world and is
                // committed alongside the actual matched premises, never invented.
                if let ChaseOwnership::Source(source) = ownership {
                    sol.source_facts.extend(source.premises.iter().cloned());
                    sol.source_facts.sort_by_key(Fact::key);
                    sol.source_facts.dedup_by_key(|fact| fact.key());
                }
                // Ground every head atom; each becomes a candidate new fact.
                let mut premises = ChasePremises {
                    rule_iri: &rule.rule_iri,
                    source_facts: &sol.source_facts,
                    source_quad_ids: None,
                };
                for hatom in &rule.head {
                    let fact = ground_head(hatom, &extended)?;
                    registry.record_head(&scope, &introduced, &fact, &sol.source_facts)?;
                    emit(fact, &mut premises)?;
                    candidate_count = candidate_count.saturating_add(1);
                }
                // Preserve the selected raw-candidate ceiling even when the caller
                // deduplicates rows immediately. Finish the conjunction before checking
                // this ceiling, exactly as buffered publication does.
                Ok(candidate_count < solution_cap)
            },
        )?;
        if outcome != join::Outcome::Complete {
            round_truncated = true;
            break;
        }
    }
    Ok(round_truncated)
}

/// Run the restricted chase for one world's EDB under `rules`.
///
/// Returns the derived rows (the asserted-EDB echo plus every chase-invented head fact),
/// budget status, and completion frontier — the same [`Budgeted`] surface the
/// semi-naive forward core returns, so the router treats a chase result identically.
///
/// # Errors
///
/// Propagates provenance/​grounding failures from the shared `rule_ir` helpers.
pub(crate) fn chase_world(
    world: &str,
    edb_facts: &[Fact],
    rules: &[ExistentialRule],
    max_steps: Option<u64>,
) -> gmeow_errors::Result<ChaseOutcome> {
    let (outcome, _registry) = chase_world_explained(world, edb_facts, rules, max_steps)?;
    Ok(outcome)
}

/// Run the restricted chase for one world like [`chase_world`], but ALSO return the
/// [`SkolemRegistry`] of invented witnesses so a caller can EXPLAIN an invented null —
/// recover its decomposable Skolem-function recipe (rule, ordinal, frontier binding) via
/// [`SkolemRegistry::explain`].  [`chase_world`] delegates here and discards the registry;
/// the "explain invented individual" surface keeps it.
///
/// # Errors
///
/// Propagates provenance/​grounding failures from the shared `rule_ir` helpers.
pub(crate) fn chase_world_explained(
    world: &str,
    edb_facts: &[Fact],
    rules: &[ExistentialRule],
    max_steps: Option<u64>,
) -> gmeow_errors::Result<(ChaseOutcome, SkolemRegistry)> {
    let mut registry = SkolemRegistry::new();
    let outcome = chase_world_with_registry(world, edb_facts, rules, max_steps, &mut registry)?;
    Ok((outcome, registry))
}

/// Run one world while retaining witness recipes across repeated outer fixed-point
/// invocations. The DL reasoner uses this to make ancestor blocking span its
/// alternating ordinary-rule/chase rounds; general chase entry points use a fresh
/// registry and therefore keep standard one-shot behavior.
pub(crate) fn chase_world_with_registry(
    world: &str,
    edb_facts: &[Fact],
    rules: &[ExistentialRule],
    max_steps: Option<u64>,
    registry: &mut SkolemRegistry,
) -> gmeow_errors::Result<ChaseOutcome> {
    let mut governor = StepGovernor::new(max_steps);
    let mut out: Vec<DerivedRow> = Vec::new();
    let status = chase_world_into(world, edb_facts, rules, &mut governor, registry, &mut out)?;
    sort_rows(&mut out);
    let progress = StrataProgress {
        completed: usize::from(status == BudgetStatus::Ok),
        total: 1,
        saturated_preds: BTreeSet::new(),
    };
    Ok(NativeOutcome::Decided(Budgeted {
        rows: out,
        status,
        progress,
        consumed_steps: governor.consumed,
    }))
}

/// Chase ONE world into a shared output buffer under a shared step governor.
///
/// Factored out of [`chase_world`] so [`chase_materialize`] can run a single global
/// budget across the sorted worlds (matching `materialize_native`'s discipline).  Echoes
/// the world's asserted EDB, runs the restricted-chase fixpoint, and appends the derived
/// rows (each stamped with `world`) to `out`.  Returns the world's budget status.
///
/// The caller owns the [`SkolemRegistry`] so the invented witnesses survive the run and
/// can be EXPLAINED afterward (and, in [`chase_materialize`], so ONE registry spans the
/// sorted worlds. Witness IRIs bind world, native contract, source rule and frontier;
/// sharing the registry never identifies witnesses from independent worlds).
///
/// Both callers ([`chase_world_explained`] and [`chase_materialize`]) RETAIN the derived
/// rows — the existential chase has no closure-only, provenance-discarding lane (the backward
/// leg uses [`crate::physical::seminaive::evaluate`], not the chase). If a discarding caller
/// is ever added here, thread a
/// [`ProvenanceMode`](crate::physical::seminaive::ProvenanceMode)-style skip through the round
/// loop rather than accumulating `out` it will throw away.
fn chase_world_into(
    world: &str,
    edb_facts: &[Fact],
    rules: &[ExistentialRule],
    governor: &mut StepGovernor,
    registry: &mut SkolemRegistry,
    out: &mut Vec<DerivedRow>,
) -> gmeow_errors::Result<BudgetStatus> {
    // Seed the columnar store from the EDB; echo the asserted facts as derived rows so
    // the native fact set is directly comparable to an oracle's closure (which includes
    // the EDB).
    let mut store = RelationStore::new();
    for f in edb_facts {
        store.insert(&f.predicate, &f.subject, &f.object);
    }
    out.extend(echo_asserted(world, edb_facts)?);

    let mut committed: BTreeSet<FactKey> = edb_facts.iter().map(Fact::key).collect();
    let mut status = BudgetStatus::Ok;
    let mut prior_round_height = ProofHeight::ASSERTED;

    // A rule's existential/frontier variable sets are loop-invariant (they depend only on
    // the rule's shape, not the store), so compute them ONCE rather than re-deriving —
    // with their allocations and string clones — every fixpoint round.
    let prepared = rules
        .iter()
        .cloned()
        .map(PreparedChaseRule::new)
        .collect::<gmeow_errors::Result<Vec<_>>>()?;
    let has_minting = prepared.iter().any(PreparedChaseRule::mints);

    let contract = WitnessContract::native(crate::native_semantics::SemanticVocabulary::Exact);

    // Naive restricted-chase fixpoint: each round re-derives against the full store,
    // the restricted-satisfaction check skips already-witnessed obligations, and the
    // SkolemRegistry collapses repeat firings — so a weakly-acyclic program converges.
    // (Incrementality is out of scope: the perf ledger flags the chase non-incremental.)
    // Datalog-first: minting rules fire only in a round that follows a Datalog-only
    // round with nothing left to add, so every trigger sees the Datalog closure of
    // what exists (the order restricted-chase certificates assume).
    let mut generative = false;
    'fixpoint: loop {
        // The restricted chase commits one breadth layer per round. The first
        // appearance of a fact is therefore its minimal proof-height layer.
        let round_height = MinProofHeightSemiring.derive([prior_round_height])?;
        // Gather this round's new facts with their provenance, keyed for deterministic
        // FactKey-sorted commit (the columnar-store determinism doctrine).
        // A budgeted run bounds every intermediate to the same ceiling as the whole
        // derivation (it can never commit more), so a single super-polynomial round
        // becomes a sound `Exhausted` withhold instead of an OOM. Unbudgeted ⇒ `usize::MAX`.
        let mut round = BTreeMap::new();
        let round_truncated = chase_round(
            prepared.iter().filter(|rule| generative || !rule.mints()),
            &store,
            governor.solution_cap(),
            registry,
            (world, contract),
            None,
            |fact, premises| {
                let key = fact.key();
                if !committed.contains(&key)
                    && let std::collections::btree_map::Entry::Vacant(entry) = round.entry(key)
                {
                    entry.insert(PendingRow {
                        fact,
                        source_quad_ids: premises.source_quad_ids()?.to_vec(),
                        antecedents: premises.source_facts.to_vec(),
                        rule_iri: premises.rule_iri.to_owned(),
                    });
                }
                Ok(())
            },
        )?;

        // Ordered vacant-entry insertion retains the former stable-sort winner:
        // the first candidate for each new FactKey, with its actual provenance.
        let mut progressed = false;
        for (
            key,
            PendingRow {
                fact,
                source_quad_ids,
                antecedents,
                rule_iri,
            },
        ) in round
        {
            if governor.spent() {
                status = BudgetStatus::Exhausted;
                break;
            }
            let src_refs: Vec<&str> = source_quad_ids.iter().map(String::as_str).collect();
            let derivation_id = mint_derivation_id(&rule_iri, &src_refs);
            store.insert(&fact.predicate, &fact.subject, &fact.object);
            out.push(DerivedRow {
                // Restricted chase heads retain their witness receipt in the registry.
                cross_world: None,
                graph: world.to_owned(),
                subject: fact.subject,
                predicate: fact.predicate,
                object: fact.object,
                rule_iri,
                source_quad_ids,
                derivation_id,
                proof_height: round_height,
                antecedents,
            });
            committed.insert(key);
            governor.charge();
            progressed = true;
        }
        registry.commit_heads(world, &store);
        if status == BudgetStatus::Exhausted {
            break;
        }
        // A round whose working set was capped is an incomplete layer: the chase cannot
        // certify a fixpoint, so it withholds as `Exhausted` (incomplete-never-wrong)
        // rather than looping on a super-polynomial materialization.
        if round_truncated {
            status = BudgetStatus::Exhausted;
            break 'fixpoint;
        }
        if !progressed {
            if !generative && has_minting {
                // Datalog has reached its fixpoint: let the minting rules fire.
                generative = true;
                continue;
            }
            break; // natural fixpoint — the chase terminated
        }
        generative = false;
        prior_round_height = round_height;
    }

    Ok(status)
}

/// Materialize an existential-rule program over a multi-world store: certify termination,
/// then run the restricted chase world-by-world under ONE global step budget.
///
/// This is the forward entry `materialize::materialize_routed` calls for a value-inventing
/// program, mirroring `materialize_native`'s shape (sorted worlds, a single shared
/// governor, cross-world under-claiming frontier) so the router treats a chase result
/// identically to the Datalog one.
///
/// - Certified (`WeaklyAcyclic`) ⇒ run the chase (a declared budget still applies).
/// - Uncertified WITH a budget ⇒ budgeted-partial (incomplete-never-wrong).
/// - Uncertified with NO budget ⇒ `Unsupported(NonTerminatingExistential)` — the router
///   demotes it to the oracle rather than looping.
///
/// # Errors
///
/// Propagates grounding/​provenance failures and EDB extraction errors.
pub(crate) fn chase_materialize(
    store: &crate::store::WorldStore,
    rules: &[ExistentialRule],
    max_steps: Option<u64>,
) -> gmeow_errors::Result<(ChaseAdmission, ChaseOutcome)> {
    let admission = ChaseAdmission::certify(rules);
    if !admits_or_budgeted(&admission, max_steps) {
        // Surface the certificate alongside the refusal rather than discarding it: the
        // caller reads its `Uncertified` violations off the returned admission (as a
        // counted `reason::ledger` capability-gap via `ChaseAdmission::capability_gap_rows`
        // and as a `gmeow:Finding` via `ChaseAdmission::to_finding`).
        return Ok((
            admission,
            NativeOutcome::Unsupported(UnsupportedKind::NonTerminatingExistential),
        ));
    }

    let mut worlds = store.worlds();
    worlds.sort();

    let mut governor = StepGovernor::new(max_steps);
    // ONE registry spans the sorted worlds with explicit world-scoped addresses, so any
    // invented witness stays explainable across the whole materialization.
    let mut registry = SkolemRegistry::new();
    let mut out: Vec<DerivedRow> = Vec::new();
    let mut status = BudgetStatus::Ok;
    for world in &worlds {
        let edb_facts = crate::rule_ir::world_edb_facts(store, world)?;
        // The budget governs DERIVED steps, not the input: once it is spent, later worlds
        // run no derivations, but their ASSERTED (EDB) facts are already known and must
        // still be echoed — dropping them would silently lose input, not just derivations.
        if status == BudgetStatus::Exhausted {
            out.extend(echo_asserted(world, &edb_facts)?);
            continue;
        }
        let world_status = chase_world_into(
            world,
            &edb_facts,
            rules,
            &mut governor,
            &mut registry,
            &mut out,
        )?;
        if world_status == BudgetStatus::Exhausted {
            status = BudgetStatus::Exhausted;
        }
    }

    sort_rows(&mut out);
    let progress = StrataProgress {
        // The chase has no strata; a value-inventing round can always, in principle,
        // extend any head predicate, so saturate none (under-claim, never over).
        completed: usize::from(status == BudgetStatus::Ok),
        total: 1,
        saturated_preds: BTreeSet::new(),
    };
    Ok((
        admission,
        NativeOutcome::Decided(Budgeted {
            rows: out,
            status,
            progress,
            consumed_steps: governor.consumed,
        }),
    ))
}

/// The firing IRI stamped/// The firing IRI stamped on a chase-derived row.
const CHASE_RULE_IRI: &str = "https://blackcatinformatics.ca/gmeow/logic/chase/exists";

/// The empty seed solution.
fn empty_solution() -> Solution {
    Solution {
        bindings: Vec::new(),
        source_facts: Vec::new(),
    }
}

/// The `TermValue` a frontier variable is bound to under `sol` (a hard error if
/// unbound — a frontier var is bound by the body by construction).
fn bound_value(sol: &Solution, var: &str) -> gmeow_errors::Result<purrdf::TermValue> {
    let value = sol.get(var).ok_or_else(|| {
        physical_err(format!(
            "chase: frontier variable {var:?} unbound after body join"
        ))
    })?;
    Ok(value.clone())
}

fn mint_witness(
    rule: &ExistentialRule,
    scope: &WitnessScope,
    registry: &mut SkolemRegistry,
    ordinal: usize,
    frontier: &[purrdf::TermValue],
) -> purrdf::TermValue {
    let recipe = SkolemTerm {
        scope: scope.clone(),
        rule_iri: rule.rule_iri.clone(),
        ordinal,
        frontier: frontier.to_vec(),
    };
    match rule.witness_policy {
        WitnessPolicy::FrontierSkolem => registry.mint(recipe),
        WitnessPolicy::DlAncestorBlocking => registry.mint_dl_blocked(recipe),
    }
}

/// The LOGIC `instanceOf` predicate IRI (the reified-n-ary typing atom) — the single
/// canonical surface in [`crate::provenance`], shared with the n-ary ingestion path so
/// pre-reified EDB tuples and chase-derived tuples agree on the exact predicate IRIs.
fn instance_of_iri() -> String {
    crate::provenance::instance_of_iri()
}

/// Parse a `logic:naryArg{i}` predicate IRI to its positional index, or `None` if the
/// predicate is not a positional n-ary argument predicate (the shared canonical parser).
fn nary_arg_index(predicate: &str) -> Option<usize> {
    crate::provenance::nary_arg_index(predicate)
}

/// The relations a rule's head writes, as every report names them: the relation of each
/// reified tuple (not its `instanceOf` and `naryArg` encoding), the class of a typing
/// atom, and the predicate of every other atom; sorted and de-duplicated.
fn head_relations(rule: &ExistentialRule) -> Vec<String> {
    let instance_of = instance_of_iri();
    // A typing atom names its relation in the object slot. A positional argument atom
    // is named by the typing atom on its subject; without one its own predicate is the
    // only relation the author wrote. Every other atom names its predicate.
    let typed: Vec<&EvalTerm> = rule
        .head
        .iter()
        .filter(|atom| atom.predicate == instance_of)
        .map(|atom| &atom.subject)
        .collect();
    rule.head
        .iter()
        .filter(|atom| nary_arg_index(&atom.predicate).is_none() || !typed.contains(&&atom.subject))
        .map(|atom| match &atom.object {
            EvalTerm::ConstNamed(relation) if atom.predicate == instance_of => relation.clone(),
            _ => atom.predicate.clone(),
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// A refused rule head, as a typed diagnostic whose payload names the rule and the
/// head relations, so an author can find the formula the engine could not carry.
fn refused_head(rule: &ExistentialRule, detail: String) -> gmeow_errors::Diag {
    let payload = crate::error::RefusedRuleHead {
        rule: rule.rule_iri.clone(),
        head_relations: head_relations(rule),
        detail,
    };
    let mut diagnostic = physical_err(payload.to_string());
    diagnostic.inner_mut().source = Some(Box::new(payload));
    diagnostic
}

/// The one head-shape check of the restricted chase. Formula lowering calls it so a
/// head the chase would refuse is named residue before execution; the chase runs the
/// same recognizer when it prepares the rule.
///
/// # Errors
///
/// Refuses a malformed reified tuple with a [`crate::error::RefusedRuleHead`] payload.
pub(crate) fn validate_head_shape(rule: &ExistentialRule) -> gmeow_errors::Result<()> {
    reified_nary_head_groups(rule).map(drop)
}

/// Recognize the invented n-ary tuples of a head, returning one
/// `(reifier_var, relation, args_by_index)` group per tuple.
///
/// A head atom of arity three or more is reified as `logic:instanceOf(R, Rel)` (one
/// typing atom, `Rel` a constant relation IRI) plus `logic:naryArg{i}(R, aᵢ)` with the
/// contiguous index set `{0..n-1}`, over its own existential reifier subject `R`. The
/// reifiers are exactly the subjects of the `naryArg{i}` atoms. A multi-head rule
/// `m1(?a,?e,?c) ∧ m2(?e,?d) ← …` has one group per tuple, and each is minted by tuple
/// identity (`mint_nary_reifier`), not by the frontier-addressed Skolem witness.
///
/// Groups are returned in mint order, a pure function of the head: a tuple that takes
/// another tuple's reifier as an argument follows that tuple, and tuples with no such
/// constraint between them keep sorted reifier-variable order. The firing mints in this
/// order, after the value nulls, so every argument is bound when its tuple is minted.
///
/// Every other head atom is an ordinary head atom of the same dependency, whatever its
/// subject: a frontier variable, an existential value null, a constant, or a reifier
/// used under another predicate. The firing grounds the head only after every value
/// null and every reifier is bound, so such an atom receives the minted node. An
/// `instanceOf` atom is a typing atom only when its subject is a reifier; on any other
/// subject it types an ordinary individual or witness.
///
/// Returns `Ok(vec![])` for a head with no `naryArg{i}` atom (a plain DL
/// `some_values_from` / `≥n` head), which keeps every existential on the default
/// `SkolemTerm` witness.
///
/// Refuses a malformed tuple, naming the rule and its head relations: a non-variable
/// reifier subject, a reifier the body binds (an invented reifier is always fresh), a
/// typing atom whose relation is not a constant IRI, a tuple with no typing atom or
/// with more than one, non-contiguous or duplicate positional indices (which would
/// mint a wrong reifier), or tuples that take each other's reifier as an argument, a
/// tuple that takes its own included (no mint order exists for a cycle).
fn reified_nary_head_groups(
    rule: &ExistentialRule,
) -> gmeow_errors::Result<Vec<(String, String, Vec<EvalTerm>)>> {
    // Positional `naryArg{i}` is the discriminant for a reified tuple. `instanceOf`
    // alone cannot be one: ordinary DL existential heads legitimately type an invented
    // witness (for example `domain(P,C) -> instanceOf(P,Thing)`).
    if !rule
        .head
        .iter()
        .any(|atom| nary_arg_index(&atom.predicate).is_some())
    {
        return Ok(Vec::new());
    }

    let existentials: BTreeSet<String> = rule.existentials().into_iter().collect();
    // reifier subject var → (relation from its `instanceOf` typing atom, positional args).
    type ReifierAcc = (Option<String>, Vec<(usize, EvalTerm)>);
    let mut groups: BTreeMap<String, ReifierAcc> = BTreeMap::new();
    for atom in &rule.head {
        let Some(index) = nary_arg_index(&atom.predicate) else {
            continue;
        };
        let EvalTerm::Var(subj) = &atom.subject else {
            return Err(refused_head(
                rule,
                format!(
                    "reified n-ary head atom on predicate <{}> has a non-variable subject — a \
                     reified tuple's subject must be its existential reifier variable",
                    atom.predicate
                ),
            ));
        };
        if !existentials.contains(subj) {
            return Err(refused_head(
                rule,
                format!(
                    "reified n-ary head reifier {subj:?} is bound by the body (not existential) \
                     — an invented tuple's reifier node must be a fresh existential, never a \
                     frontier variable"
                ),
            ));
        }
        groups
            .entry(subj.clone())
            .or_default()
            .1
            .push((index, atom.object.clone()));
    }
    // A typing atom belongs to a tuple only when its subject is that tuple's reifier.
    let instance_of = instance_of_iri();
    for atom in &rule.head {
        if atom.predicate != instance_of {
            continue;
        }
        let EvalTerm::Var(subj) = &atom.subject else {
            continue;
        };
        let Some(entry) = groups.get_mut(subj) else {
            continue;
        };
        let EvalTerm::ConstNamed(relation) = &atom.object else {
            return Err(refused_head(
                rule,
                format!(
                    "reified n-ary typing atom instanceOf({subj:?}, …) has a non-IRI object — \
                     the typed relation must be a constant relation IRI"
                ),
            ));
        };
        if entry.0.is_some() {
            return Err(refused_head(
                rule,
                format!(
                    "reified n-ary reifier {subj:?} carries more than one instanceOf typing \
                     atom — a tuple reifies onto exactly one relation"
                ),
            ));
        }
        entry.0 = Some(relation.clone());
    }

    let mut out: Vec<(String, String, Vec<EvalTerm>)> = Vec::with_capacity(groups.len());
    for (reifier, (rel, mut args)) in groups {
        let Some(rel) = rel else {
            return Err(refused_head(
                rule,
                format!(
                    "reified n-ary reifier {reifier:?} has argument atoms but no instanceOf \
                     typing atom — the reified tuple's relation is unknown"
                ),
            ));
        };
        args.sort_by_key(|(i, _)| *i);
        // The ordered argument vector feeds `mint_nary_reifier`, so a gap or a duplicate
        // index would mint a wrong or colliding content-addressed reifier.
        for (position, (i, _)) in args.iter().enumerate() {
            if *i != position {
                return Err(refused_head(
                    rule,
                    format!(
                        "reified n-ary head for relation {rel:?} has non-contiguous or \
                         duplicate positional arguments (naryArg indices {:?}, expected 0..{})",
                        args.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
                        args.len()
                    ),
                ));
            }
        }
        let ordered: Vec<EvalTerm> = args.into_iter().map(|(_, t)| t).collect();
        out.push((reifier, rel, ordered));
    }
    mint_order(rule, out)
}

/// Order the tuples of a head so each follows every tuple whose reifier it takes as an
/// argument. Each step takes the first tuple, in sorted reifier-variable order, whose
/// arguments name no tuple still waiting; a head with no tuple inside another therefore
/// keeps sorted order. Tuples that wait on each other have no mint order and are refused.
fn mint_order(
    rule: &ExistentialRule,
    mut waiting: Vec<(String, String, Vec<EvalTerm>)>,
) -> gmeow_errors::Result<Vec<(String, String, Vec<EvalTerm>)>> {
    let mut ordered = Vec::with_capacity(waiting.len());
    while !waiting.is_empty() {
        let ready = waiting.iter().position(|(_, _, args)| {
            !args.iter().any(|arg| {
                matches!(arg, EvalTerm::Var(name)
                    if waiting.iter().any(|(reifier, _, _)| reifier == name))
            })
        });
        let Some(ready) = ready else {
            let relations: Vec<&str> = waiting.iter().map(|(_, rel, _)| rel.as_str()).collect();
            return Err(refused_head(
                rule,
                format!(
                    "reified n-ary tuples for relations {relations:?} take each other's reifier \
                     as an argument — a tuple's node is minted from its argument values, so a \
                     cycle of tuples has no node"
                ),
            ));
        };
        ordered.push(waiting.remove(ready));
    }
    Ok(ordered)
}

/// The [`purrdf::TermValue`] an [`EvalTerm`] denotes under solution `sol`: a named/literal
/// constant directly, or a variable's native bound value. An unbound variable is a
/// broken invariant, never a property of the head: a tuple argument is a body variable,
/// a value null minted before the tuples, or a reifier the mint order places earlier.
fn eval_term_value(term: &EvalTerm, sol: &Solution) -> gmeow_errors::Result<purrdf::TermValue> {
    match term {
        EvalTerm::ConstNamed(iri) => Ok(purrdf::TermValue::iri(iri)),
        EvalTerm::ConstLit(value) => Ok(value.clone()),
        EvalTerm::Var(name) => {
            let value = sol.get(name).ok_or_else(|| {
                physical_err(format!(
                    "chase: n-ary head argument variable {name:?} unbound after body join"
                ))
            })?;
            Ok(value.clone())
        }
    }
}

/// The firing rule IRI recorded for provenance — a fixed chase IRI (the chase is one
/// engine, not a per-rule reduct), kept separate from `CHASE_RULE_IRI` only so a future
/// per-rule attribution can refine it without touching the derivation-id recipe.
fn fact_rule_iri(_sources: &[String]) -> String {
    CHASE_RULE_IRI.to_owned()
}

// ── ChaseAdmission: the termination certificate (constant-refined weak acyclicity) ──
//
// The chase does not decide termination; the router certifies the program FIRST and
// only runs a certified-terminating program unbudgeted.  Termination of the restricted
// chase is decided by a **position dependency graph**: normal edges track how a
// frontier value flows body→head, special (existential) edges track where a fresh null
// is placed; the program terminates when no special edge lies inside a cycle (weak
// acyclicity).  This is the `ExistentialRule`-native port of `certify.rs`'s
// `certify_weak_acyclicity` — computed on the SAME rules the chase runs, so the
// existential head vars are actually visible (a text re-projection would hard-error on
// them and the certifier would stay vacuous).
//
// # Constant refinement (why plain positions are too coarse)
//
// The binary `type(individual, class)` encoding puts every class in ONE object slot, so
// plain weak acyclicity collapses `type(?x, C)` and `type(?y, D)` into the same subject
// position and spuriously reports the terminating `C ⊑ ∃p.D` as cyclic.  A position is
// therefore **refined by the constant co-occurring in the other slot**: a null typed `D`
// lives at `(type, S | D)` and can only be consumed by a body atom matching class `D`, so
// it never triggers the `type(?x, C)` rule — the refinement tracks class-typed null flow
// precisely.  The refinement is sound: it only SPLITS positions by a constant that
// genuinely partitions which body atoms can consume the null; a variable in the other
// slot stays the wildcard `*`, and where both a wildcard and constants occur for one
// `(predicate, slot)` they are conservatively connected (over-approximating reachability,
// never under — so a non-terminating program is never wrongly certified).
//
// # Fresh-null refinement (why a witness's partner slot is not a wildcard)
//
// A head atom whose OTHER slot is an existential of the same rule writes a fact whose
// other slot is a freshly minted null. That null never equals any constant: the chase
// mints Skolem terms that are distinct from every source/program constant, and no
// engine path rewrites a stored null (there is no `sameAs` substitution — the
// equality laws only DERIVE `sameAs` facts, symmetric/transitive closure and clashes,
// and the refutation families write only `instanceOf Nothing` heads). Such a fact can
// therefore only ever match a body atom whose other slot is a variable. Its position
// is keyed [`ClassKey::Null`], which feeds wildcard reads and never a constant read.
// A DL-blocked firing reuses an ancestor witness instead of minting, which is still a
// null, never a constant. Like every rung of the ladder, this models a minted witness
// IRI (a content address in the Skolem namespace) as fresh; an input that copies a
// minted witness IRI as a constant is outside that model for every rung, not just here.

/// The class refinement of a position: the constant co-occurring in the atom's other
/// slot, or the wildcard when that slot is a variable.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum ClassKey {
    /// The other slot is this constant surface.
    Const(String),
    /// The other slot is a variable — matches any class.
    Wildcard,
    /// Written only: the other slot is a fresh null of the writing rule, so the fact
    /// can be read only through a wildcard, never through a constant refinement.
    Null,
}

impl ClassKey {
    /// Whether a fact written at refinement `self` can match a body atom read at
    /// refinement `read` of the same `(relation, slot)`. Exact: a written variable
    /// may hold any constant, a written constant matches only itself, and a written
    /// fresh null matches only a variable.
    fn feeds(&self, read: &ClassKey) -> bool {
        match (self, read) {
            (_, ClassKey::Wildcard) | (ClassKey::Wildcard, _) => true,
            (ClassKey::Const(written), ClassKey::Const(read)) => written == read,
            (ClassKey::Null, _) | (_, ClassKey::Null) => false,
        }
    }
}

/// Which column of a binary atom a variable occupies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Slot {
    Subject,
    Object,
}

/// A node in the position dependency graph: a `(predicate, slot)` refined by the
/// co-occurring constant class.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Position {
    predicate: String,
    slot: Slot,
    class: ClassKey,
}

impl Position {
    fn render(&self) -> String {
        let slot = match self.slot {
            Slot::Subject => "S",
            Slot::Object => "O",
        };
        let class = match &self.class {
            ClassKey::Const(k) => k.as_str(),
            ClassKey::Wildcard => "*",
            ClassKey::Null => "null",
        };
        format!("{}[{slot}|{class}]", self.predicate)
    }
}

/// The refined positions at which `var` occurs across `atoms`.
fn refined_positions(atoms: &[EvalAtom], var: &str) -> Vec<Position> {
    let mut out = Vec::new();
    for atom in atoms {
        if matches!(&atom.subject, EvalTerm::Var(v) if v == var) {
            out.push(Position {
                predicate: atom.predicate.clone(),
                slot: Slot::Subject,
                class: class_key(&atom.object),
            });
        }
        if matches!(&atom.object, EvalTerm::Var(v) if v == var) {
            out.push(Position {
                predicate: atom.predicate.clone(),
                slot: Slot::Object,
                class: class_key(&atom.subject),
            });
        }
    }
    out
}

/// The refined positions at which `var` occurs across the HEAD `atoms` of a rule whose
/// existential variables are `existentials`: a position whose other slot is one of
/// those existentials is keyed [`ClassKey::Null`] (see "Fresh-null refinement").
fn refined_head_positions(
    atoms: &[EvalAtom],
    var: &str,
    existentials: &BTreeSet<String>,
) -> Vec<Position> {
    let key = |other: &EvalTerm| match other {
        EvalTerm::Var(name) if existentials.contains(name) => ClassKey::Null,
        other => class_key(other),
    };
    let mut out = Vec::new();
    for atom in atoms {
        if matches!(&atom.subject, EvalTerm::Var(v) if v == var) {
            out.push(Position {
                predicate: atom.predicate.clone(),
                slot: Slot::Subject,
                class: key(&atom.object),
            });
        }
        if matches!(&atom.object, EvalTerm::Var(v) if v == var) {
            out.push(Position {
                predicate: atom.predicate.clone(),
                slot: Slot::Object,
                class: key(&atom.subject),
            });
        }
    }
    out
}

/// The class key contributed by the OTHER slot's term.
fn class_key(other: &EvalTerm) -> ClassKey {
    match other {
        EvalTerm::ConstNamed(iri) => ClassKey::Const(format!("<{iri}>")),
        EvalTerm::ConstLit(t) => ClassKey::Const(term_display(t)),
        EvalTerm::Var(_) => ClassKey::Wildcard,
    }
}

/// The termination certificate for the restricted chase — a certified-terminating class
/// on an explicit **escalation order** ([`Self::rank`]):
///
/// ```text
/// Uncertified ⊏ WeaklyAcyclic ⊏ JointlyAcyclic ⊏ SuperWeaklyAcyclic ⊏ ModelSummarizingAcyclic
///             ⊏ RestrictedJointlyAcyclic
/// ```
///
/// This `⊏` is the escalation order [`Self::certify`] tries cheapest-first, NOT a subset
/// chain: weak acyclicity is strictly contained in each broader class, and
/// model-summarizing acyclicity strictly contains all, but **joint and super-weak
/// acyclicity are incomparable siblings** (Cuenca Grau et al., JAIR 47, 2013) — neither
/// certifies a superset of the other.  Joint acyclicity is a constant-refined
/// existential-dependency graph; super-weak acyclicity a Skolem place graph with
/// unification (its occurs-check catches nulls joint acyclicity's positions cannot, and
/// vice versa).  `certify` reports the **first (least-cost sufficient)** class that
/// holds; every certified class `admits_native`, and `Uncertified` refuses or budgets.
///
/// The broader classes prove termination of the **skolem/oblivious** chase, which
/// soundly bounds the **restricted** chase the engine runs (skolem-chase termination ⟹
/// restricted-chase termination), so the witness-addressing [`WitnessPolicy`] is
/// unchanged: the certificate selects the proof variant, the runtime keeps its
/// restricted chase.
///
/// [`Self::RestrictedJointlyAcyclic`] is the exception: it proves termination of the
/// restricted chase itself under a **Datalog-first** schedule (witness-minting rules fire
/// only once the non-generating rules reach a fixpoint), which every native executor
/// runs. It strictly contains joint acyclicity and is incomparable with super-weak and
/// model-summarizing acyclicity.
///
/// The order is implemented explicitly ([`Self::rank`]), never derived: a derived `Ord`
/// would order by declaration, not by the certified-strength meaning.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ChaseAdmission {
    /// Certified terminating by constant-refined **weak acyclicity**: no existential
    /// edge lies inside a cycle.  `evidence` records the proof shape (position /
    /// existential-edge counts).
    WeaklyAcyclic {
        /// Human-readable proof summary folded into the divergence ledger.
        evidence: String,
    },
    /// Certified terminating by **joint acyclicity** (strictly broader than weak):
    /// the existential-dependency graph over existential variables is acyclic.
    JointlyAcyclic {
        /// Human-readable proof summary folded into the divergence ledger.
        evidence: String,
    },
    /// Certified terminating by **super-weak acyclicity** (strictly broader than
    /// joint): the place/trigger moving relation over existentials is acyclic.
    SuperWeaklyAcyclic {
        /// Human-readable proof summary folded into the divergence ledger.
        evidence: String,
    },
    /// Certified terminating by **restricted joint acyclicity** (Carral, Dragoste &
    /// Krötzsch 2017): joint acyclicity's dependency graph without the edges whose
    /// trigger the Datalog-closed premise already satisfies. Valid for the Datalog-first
    /// restricted chase.
    RestrictedJointlyAcyclic {
        /// Human-readable proof summary folded into the divergence ledger.
        evidence: String,
    },
    /// Certified terminating by **model-summarizing acyclicity** (strictly broader
    /// than super-weak): the engine's own Datalog fixpoint over the critical instance
    /// derives no cyclic-null dependency.  The certifier is a self-hosted reasoning
    /// program — the engine dogfooding its fixpoint as its termination analysis.
    ModelSummarizingAcyclic {
        /// Human-readable proof summary folded into the divergence ledger.
        evidence: String,
    },
    /// Not certified terminating — the router refuses or budgets it. `violations` are the
    /// reasons, each a rule on a cycle with its head relations (the cycles the restricted
    /// rung computed lead, then the weak-acyclicity edges), preceded by any context or
    /// evidence note the caller prepends; `bounds` are the analysis bounds that kept a
    /// finer rung from deciding.
    Uncertified {
        /// The reasons the program is refused, in report order: grouped per rule and
        /// bounded in number (see [`REPORTED_RULES`]), not sorted as a whole.
        violations: Vec<String>,
        /// The analysis bounds that kept a finer certificate from being decided, each
        /// naming the bound and its measured size. A bound is not a cycle: it is reported
        /// apart from `violations`. It does not say whether the bound caused the refusal; with a
        /// bound present, `violations` are what the coarser analysis found and may be artifacts
        /// of it.
        bounds: Vec<String>,
    },
}

/// Native statement analysis only. Executable layouts are never rewritten by
/// source specialization or by the binary termination projection.
#[derive(Debug, Clone)]
pub(crate) struct StatementRule {
    pub(crate) name: String,
    pub(crate) body: Vec<[EvalTerm; 3]>,
    pub(crate) heads: Vec<[EvalTerm; 3]>,
    pub(crate) frontier: Option<Vec<String>>,
    /// The head represents positions of an arbitrary finite witness family,
    /// rather than a complete tuple-generating rule with fixed multiplicity.
    pub(crate) position_only: bool,
    /// `(list head, cell)` pairs: each body cell reads a member of that list.
    pub(crate) list_cells: Vec<(EvalTerm, EvalTerm)>,
    /// The minimum count of a witness family, when `heads` are its two-ordinal
    /// position summary. Specialization substitutes the count like any head term.
    pub(crate) witness_family: Option<WitnessFamily>,
    /// The source clause retains every runtime condition. Relaxed clauses bound
    /// Skolem value flow but cannot derive facts used to block restricted triggers.
    pub(crate) rja_exact: bool,
}

/// The count of a native minimum-witness family and the layout of its analysis heads.
#[derive(Debug, Clone)]
pub(crate) struct WitnessFamily {
    /// The family's minimum count term, possibly bound by specialization.
    pub(crate) count: EvalTerm,
    /// `heads[..single]` are exactly the heads ONE witness emits.
    pub(crate) single: usize,
}

impl StatementRule {
    pub(crate) fn from_ordinary(rule: &crate::rule_ir::EvalRule) -> Self {
        let statement = |atom: &EvalAtom| {
            [
                atom.subject.clone(),
                EvalTerm::named(&atom.predicate),
                atom.object.clone(),
            ]
        };
        Self {
            name: rule.rule_iri.clone(),
            body: rule
                .body
                .iter()
                .filter(|atom| !atom.negated)
                .map(statement)
                .collect(),
            heads: vec![statement(&rule.head)],
            frontier: (!rule.numeric.is_empty()).then(|| {
                super::numeric::input_variables(&rule.body)
                    .into_iter()
                    .collect()
            }),
            position_only: !rule.numeric.is_empty(),
            list_cells: Vec::new(),
            witness_family: None,
            rja_exact: rule.builtins.is_empty()
                && rule.numeric.is_empty()
                && rule.distinct_pairs.is_empty()
                && rule.body.iter().all(|atom| !atom.negated),
        }
    }

    /// The heads the termination proof analyses.
    ///
    /// A witness family is summarized by two symbolic ordinals and their
    /// `differentFrom` edge, which covers every finite count. When the count is the
    /// constant 1 — as execution parses it — execution mints exactly one witness,
    /// emits its property/type heads and NO inequality (it relates distinct witnesses
    /// only). The analysis then uses exactly those heads, and the rule is
    /// [`exact`](Self::exact).
    fn analysed_heads(&self) -> &[[EvalTerm; 3]] {
        match self.single_witness() {
            Some(single) => &self.heads[..single],
            None => &self.heads,
        }
    }

    /// The single-witness head count of a family whose count execution parses as 1.
    fn single_witness(&self) -> Option<usize> {
        match &self.witness_family {
            Some(WitnessFamily {
                count: EvalTerm::ConstLit(count),
                single,
            }) if crate::reason::value::NativeValues::parse_cardinality(count) == Some(1) => {
                Some(*single)
            }
            _ => None,
        }
    }

    /// Whether [`Self::analysed_heads`] state this rule's complete restricted-chase
    /// trigger. A count-1 family mints one witness only after its existing-witness
    /// probe finds no filler satisfying exactly those heads, so it is the ordinary
    /// existential rule `body → ∃w. heads` and every tuple rung may read it. Any
    /// other position-only family is a two-ordinal summary of an arbitrary count,
    /// which preserves positions but not tuple joins.
    fn exact(&self) -> bool {
        !self.position_only || self.single_witness().is_some()
    }

    pub(crate) fn from_binary(rule: &ExistentialRule) -> Self {
        let statement = |atom: &EvalAtom| {
            [
                atom.subject.clone(),
                EvalTerm::named(&atom.predicate),
                atom.object.clone(),
            ]
        };
        Self {
            name: rule.rule_iri.clone(),
            body: rule.body.iter().map(statement).collect(),
            heads: rule.head.iter().map(statement).collect(),
            frontier: if rule.numeric.is_empty() {
                rule.witness_frontier.clone()
            } else {
                Some(
                    super::numeric::input_variables(&rule.body)
                        .into_iter()
                        .collect(),
                )
            },
            position_only: !rule.numeric.is_empty(),
            list_cells: Vec::new(),
            witness_family: None,
            rja_exact: rule.numeric.is_empty()
                && rule.distinct.is_empty()
                && rule.body.iter().all(|atom| !atom.negated),
        }
    }

    pub(crate) fn from_property(property: &crate::physical::PreparedPropertyRule) -> Self {
        let minimum = match property.source.operation.as_ref() {
            Some(crate::physical::PropertyOperation::Minimum(pattern)) => Some(pattern),
            _ => None,
        };
        Self {
            name: property.source.rule_iri.clone(),
            body: property
                .analysis_body
                .iter()
                .map(|atom| atom.0.clone())
                .collect(),
            heads: property
                .analysis_heads
                .iter()
                .map(|atom| atom.0.clone())
                .collect(),
            frontier: property.witness_frontier.clone(),
            position_only: minimum.is_some(),
            list_cells: property.analysis_list_cells.clone(),
            witness_family: minimum.map(|pattern| WitnessFamily {
                count: pattern.minimum.clone(),
                single: pattern.single_witness_heads(),
            }),
            rja_exact: property.source.guards.is_empty()
                && matches!(
                    property.source.operation,
                    None | Some(crate::physical::PropertyOperation::Minimum(_))
                ),
        }
    }
}

/// The rules the EXPTIME model-summarizing rung may summarize. Its critical instance
/// spans every constant of the program, so larger programs are refused with that
/// reason rather than attempted.
const MODEL_SUMMARIZING_MAX_RULES: usize = 64;

/// Why model-summarizing acyclicity did not certify.
#[derive(Debug, Clone, PartialEq, Eq)]
enum MsaRefusal {
    /// An analysis bound stopped the check; the text names it and its measured size.
    Bound(String),
    /// The check does not apply or found a cycle: a refusal, not a bound.
    Refused,
}

/// The critical instance (`predicates × domain²` facts) model-summarizing acyclicity may
/// materialize.
const MSA_CRITICAL_INSTANCE_CAP: usize = 1 << 20;
/// Its fixpoint's step budget: this many steps per critical-instance fact, and at least
/// [`MSA_MIN_STEPS`].
const MSA_STEPS_PER_FACT: u64 = 16;
const MSA_MIN_STEPS: u64 = 1 << 20;

/// The offending rules a termination refusal lists with a reason of their own. Past this
/// many, the remaining rules are still all named, together in one further reason.
const REPORTED_RULES: usize = 16;
/// The edges or members one rule's reason lists before it counts the rest.
const REPORTED_DETAILS: usize = 4;

/// The marker an input-specific specialization appends to the name of the rule it
/// specializes, followed by its ordinal.
pub(crate) const SPECIALIZATION_MARK: &str = ":immutable-binding:";

/// The rule a specialization was made from; any other name is its own rule.
fn specialized_from(name: &str) -> &str {
    name.split_once(SPECIALIZATION_MARK)
        .map_or(name, |(rule, _)| rule)
}

/// Group a refusal's findings by rule, bounded in number: one reason for each of the
/// first [`REPORTED_RULES`] rules (sorted by rule identity) naming the rule, its head
/// relations and up to [`REPORTED_DETAILS`] of its findings, then at most one reason that
/// names every remaining rule with its head relations (their findings are not listed). No
/// rule that lies on a cycle goes unnamed.
fn grouped_rule_reasons(
    kind: &str,
    what: &str,
    groups: impl IntoIterator<Item = (String, Vec<String>, Vec<String>)>,
) -> Vec<String> {
    // Specializations of one rule are one rule to a reader.
    let mut merged: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)> = BTreeMap::new();
    for (rule, relations, details) in groups {
        let entry = merged
            .entry(specialized_from(&rule).to_owned())
            .or_default();
        entry.0.extend(relations);
        entry.1.extend(details);
    }
    let groups: Vec<(String, Vec<String>, Vec<String>)> = merged
        .into_iter()
        .map(|(rule, (relations, details))| {
            (
                rule,
                relations.into_iter().collect(),
                details.into_iter().collect(),
            )
        })
        .collect();
    let render = |relations: &[String]| {
        relations
            .iter()
            .map(|relation| format!("<{relation}>"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let identify = |rule: &str, relations: &[String]| {
        format!("<{rule}> with head relations [{}]", render(relations))
    };
    let mut reasons: Vec<String> = groups
        .iter()
        .take(REPORTED_RULES)
        .map(|(rule, relations, details)| {
            let listed = details
                .iter()
                .take(REPORTED_DETAILS)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ");
            let more = details.len().saturating_sub(REPORTED_DETAILS);
            let more = if more == 0 {
                String::new()
            } else {
                format!(" (and {more} more)")
            };
            format!(
                "{kind}: rule {} {what}: {listed}{more}",
                identify(rule, relations)
            )
        })
        .collect();
    if groups.len() > REPORTED_RULES {
        let rest: Vec<String> = groups[REPORTED_RULES..]
            .iter()
            .map(|(rule, relations, _)| identify(rule, relations))
            .collect();
        reasons.push(format!(
            "{kind}: {} further rule(s) {what}: {}",
            rest.len(),
            rest.join(", ")
        ));
    }
    reasons
}

/// Which rungs of the termination-class ladder a certification may climb.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ladder {
    /// Weak, joint and super-weak acyclicity: the polynomial structural rungs. A
    /// source-independent template uses these and defers model-summarizing
    /// acyclicity to its input-specific certification, which sees only the
    /// producers that can fire.
    Polynomial,
    /// Every rung, including the EXPTIME model-summarizing check.
    Complete,
}

/// The producers of `rules` that can fire on one admitted input.
///
/// `seeds` are the canonical predicates the input's present and possible statements
/// carry; `None` means some statement may carry any predicate, which keeps every
/// producer. A producer fires only once each fixed body predicate is present or
/// written by another firing producer (a variable body predicate needs any statement
/// at all), so this least fixpoint over-approximates the firing set. A producer
/// outside it never fires on this input, mints no witness, and cannot affect chase
/// termination here; a firing producer whose head predicate is a variable may write
/// any predicate and keeps every producer.
pub(crate) fn firing_statements(
    rules: &[StatementRule],
    seeds: Option<&BTreeSet<String>>,
    semantics: crate::native_semantics::SemanticVocabulary,
) -> Vec<StatementRule> {
    let Some(seeds) = seeds else {
        return rules.to_vec();
    };
    let fixed = |term: &EvalTerm| match term {
        EvalTerm::ConstNamed(iri) | EvalTerm::ConstLit(purrdf::TermValue::Iri(iri)) => {
            Some(semantics.predicate(iri).to_owned())
        }
        _ => None,
    };
    let mut reachable = seeds.clone();
    let mut fires = vec![false; rules.len()];
    loop {
        let mut changed = false;
        for (rule, fired) in rules.iter().zip(&mut fires) {
            if *fired {
                continue;
            }
            let ready = rule.body.iter().all(|atom| match fixed(&atom[1]) {
                Some(predicate) => reachable.contains(&predicate),
                None => !reachable.is_empty(),
            });
            if !ready {
                continue;
            }
            *fired = true;
            changed = true;
            for head in &rule.heads {
                let Some(predicate) = fixed(&head[1]) else {
                    return rules.to_vec();
                };
                reachable.insert(predicate);
            }
        }
        if !changed {
            break;
        }
    }
    rules
        .iter()
        .zip(fires)
        .filter(|(_, fired)| *fired)
        .map(|(rule, _)| rule.clone())
        .collect()
}

/// Exact premises for restricted blocking, separate from the value-flow quotient.
struct RjaProgram<'a> {
    rules: &'a [ExistentialRule],
    closure: &'a [ExistentialRule],
    nonblocking: &'a BTreeSet<&'a str>,
    nonseeding: &'a BTreeSet<&'a str>,
    families: &'a BTreeSet<&'a str>,
    semantics: crate::native_semantics::SemanticVocabulary,
}

impl ChaseAdmission {
    /// Certify the combined ordinary, existential and native schema producers.
    ///
    /// Each statement atom `(s, p, o)` is encoded by ITS OWN predicate. A constant
    /// predicate `P` keeps the binary relation `P(s, o)` and its class-refined
    /// positions. A variable predicate is projected into three fixed relations,
    /// `(s, p)`, `(s, o)` and `(p, o)`, so the predicate variable participates in the
    /// SAME value-flow proof as subject/object variables. This is a conservative
    /// analysis abstraction, never an execution rewrite: each concrete fact
    /// `(s, P, o)` is represented in BOTH encodings, so each concrete Skolem firing
    /// maps to a firing of the abstract rule with identical variables and witness
    /// frontier. Pair joins may admit additional combinations, but cannot remove a
    /// concrete firing. A finite abstract Skolem closure consequently bounds the
    /// concrete closure.
    ///
    /// The two encodings meet only along real flows. Weak acyclicity joins their
    /// positions directly ([`add_statement_links`]); the tuple rungs instead receive
    /// Datalog bridge rules that restate each concrete fact in the other encoding
    /// ([`statement_bridges`]). Choosing per atom matters: one variable-predicate
    /// statement used to project the WHOLE program into pairs, where every typed
    /// witness `?w instanceOf C` shares `subject-predicate[S|instanceOf]` with every
    /// typed trigger and so lies on a spurious cycle.
    ///
    /// Each head remains one conjunction and no reifier or fresh variable is added.
    /// Constants retain their typed identity. Abstract relation names cannot collide
    /// with authored predicates: ALL input predicates become terms in the analysis.
    /// The immutable joint plan retains the result, so no world data is projected.
    pub(crate) fn certify_with_properties(
        rules: &[ExistentialRule],
        properties: &[crate::physical::PreparedPropertyRule],
        semantics: crate::native_semantics::SemanticVocabulary,
    ) -> Self {
        if semantics == crate::native_semantics::SemanticVocabulary::Exact
            && properties.is_empty()
            && rules.iter().all(|rule| rule.numeric.is_empty())
        {
            return Self::certify(rules);
        }
        let analysis: Vec<_> = rules
            .iter()
            .map(StatementRule::from_binary)
            .chain(properties.iter().map(StatementRule::from_property))
            .collect();
        Self::certify_statements(&analysis, semantics, Ladder::Complete)
    }

    /// Certify a complete over-approximation of native producers. Source-bound
    /// specializations may use this only after proving every substituted relation
    /// immutable and enumerating all its bindings within the admitted input.
    pub(crate) fn certify_statements(
        rules: &[StatementRule],
        semantics: crate::native_semantics::SemanticVocabulary,
        ladder: Ladder,
    ) -> Self {
        // Abstract only the terms entering the termination proof. The executable
        // property layouts remain shared and retain their exact native spellings.
        let statement_atom =
            |terms: &[EvalTerm; 3], vocabulary: crate::native_semantics::SemanticVocabulary| {
                let terms = terms.each_ref().map(|term| {
                    let mut term = term.clone();
                    vocabulary.abstract_term(&mut term);
                    term
                });
                match &terms[1] {
                    // A fixed operator keeps its binary relation and class-refined
                    // positions. Dropping its predicate correlation into statement
                    // pairs would create spurious cycles.
                    EvalTerm::ConstNamed(predicate)
                    | EvalTerm::ConstLit(purrdf::TermValue::Iri(predicate)) => {
                        vec![EvalAtom::positive(
                            terms[0].clone(),
                            predicate,
                            terms[2].clone(),
                        )]
                    }
                    _ => [
                        (0, 1, SUBJECT_PREDICATE),
                        (0, 2, SUBJECT_OBJECT),
                        (1, 2, PREDICATE_OBJECT),
                    ]
                    .map(|(left, right, relation)| {
                        EvalAtom::positive(terms[left].clone(), relation, terms[right].clone())
                    })
                    .to_vec(),
                }
            };
        let program = |vocabulary| {
            rules
                .iter()
                .map(|rule| ExistentialRule {
                    numeric: Vec::new(),
                    rule_iri: rule.name.clone(),
                    body: rule
                        .body
                        .iter()
                        .flat_map(|atom| statement_atom(atom, vocabulary))
                        .collect(),
                    head: rule
                        .analysed_heads()
                        .iter()
                        .flat_map(|atom| statement_atom(atom, vocabulary))
                        .collect(),
                    // Dropping inequality guards only adds possible firings.
                    distinct: Vec::new(),
                    witness_frontier: rule.frontier.clone(),
                    witness_policy: WitnessPolicy::FrontierSkolem,
                })
                .collect::<Vec<_>>()
        };
        let analysis = program(semantics);
        // Identify only fixed operators in a blocking proof. Data-valued
        // vocabulary constants and variable bindings retain their exact values.
        let mut blocking = program(crate::native_semantics::SemanticVocabulary::Exact);
        for rule in &mut blocking {
            for atom in rule.body.iter_mut().chain(&mut rule.head) {
                atom.predicate = semantics.predicate(&atom.predicate).to_owned();
            }
        }
        // Two symbolic ordinals preserve position dependencies for arbitrary
        // finite counts. They do NOT preserve every nonlinear tuple join (e.g.
        // a triangle requiring three distinct siblings). Only the position
        // rungs may read this abstraction: weak and joint acyclicity, whose
        // graphs are identical over a summary and its real expansion, and
        // restricted joint acyclicity, which never blocks a summary's trigger.
        // Exact count-1 families are complete rules, but their critical instance
        // grows with every family, so they climb only the polynomial rungs.
        let mut bridged = analysis.clone();
        bridged.extend(statement_bridges(&analysis));
        // Blocking requires an under-approximation of the runtime closure. The
        // pair encoding and its reverse bridges can splice unrelated statements;
        // neither belongs in this proof. Retain only exact, fixed-predicate rules.
        let binary_exact = |rule: &StatementRule| {
            rule.rja_exact
                && rule.body.iter().chain(rule.analysed_heads()).all(|atom| {
                    matches!(
                        atom[1],
                        EvalTerm::ConstNamed(_) | EvalTerm::ConstLit(purrdf::TermValue::Iri(_))
                    )
                })
        };
        let closure: Vec<_> = rules
            .iter()
            .zip(&blocking)
            .filter(|(rule, _)| binary_exact(rule))
            .map(|(_, rule)| rule.clone())
            .collect();
        let summarized: BTreeSet<&str> = rules
            .iter()
            .filter(|rule| !rule.exact())
            .map(|rule| rule.name.as_str())
            .collect();
        let families: BTreeSet<&str> = rules
            .iter()
            .filter(|rule| rule.witness_family.is_some())
            .map(|rule| rule.name.as_str())
            .collect();
        let nonblocking: BTreeSet<&str> = rules
            .iter()
            .filter(|rule| !rule.exact() || !binary_exact(rule))
            .map(|rule| rule.name.as_str())
            .collect();
        let nonseeding: BTreeSet<&str> = rules
            .iter()
            .filter(|rule| {
                !binary_exact(rule)
                    || rule.witness_family.as_ref().is_some_and(|family| {
                        // A variable count can be zero or one: its two-ordinal
                        // summary is not a guaranteed premise of every firing.
                        !matches!(&family.count, EvalTerm::ConstLit(count)
                            if crate::reason::value::NativeValues::parse_cardinality(count)
                                .is_some_and(|count| count > 0))
                    })
            })
            .map(|rule| rule.name.as_str())
            .collect();
        let rja = RjaProgram {
            rules: &blocking,
            closure: &closure,
            nonblocking: &nonblocking,
            nonseeding: &nonseeding,
            families: &families,
            semantics,
        };
        let started = crate::timing::Instant::now();
        let mut admission = if summarized.is_empty() {
            let ladder = if rules.iter().any(|rule| rule.position_only) {
                Ladder::Polynomial
            } else {
                ladder
            };
            Self::certify_ladder(&analysis, &bridged, &rja, ladder)
        } else {
            let weak = Self::certify_weakly_acyclic(&analysis);
            tracing::info!(
                target: "termination_certificate",
                certified = weak.is_ok(),
                elapsed_ms = started.elapsed().as_millis(),
                "checked weak acyclicity"
            );
            match weak {
                Ok(admission) => admission,
                Err(violations) => {
                    let joint = Self::certify_joint_acyclic(&analysis);
                    tracing::info!(
                        target: "termination_certificate",
                        certified = joint.is_some(),
                        elapsed_ms = started.elapsed().as_millis(),
                        "checked joint acyclicity"
                    );
                    joint
                        .map(Ok)
                        .unwrap_or_else(|| Self::certify_restricted_joint_acyclic(&analysis, &rja))
                        .unwrap_or_else(|mut cycles| {
                            cycles.extend(violations);
                            Self::Uncertified {
                                violations: cycles,
                                bounds: Vec::new(),
                            }
                        })
                }
            }
        };
        tracing::info!(
            target: "termination_certificate",
            producers = rules.len(),
            summarized = summarized.len(),
            analysed_rules = bridged.len(),
            class = admission.to_finding().code,
            elapsed_ms = started.elapsed().as_millis(),
            "certified a joint statement program"
        );
        let context = format!(
            "joint statement value-flow abstraction of {} native producer(s)",
            rules.len()
        );
        match &mut admission {
            Self::WeaklyAcyclic { evidence }
            | Self::JointlyAcyclic { evidence }
            | Self::SuperWeaklyAcyclic { evidence }
            | Self::RestrictedJointlyAcyclic { evidence }
            | Self::ModelSummarizingAcyclic { evidence } => {
                *evidence = format!("{context}; {evidence}");
            }
            Self::Uncertified { violations, .. } => {
                violations.insert(0, format!("{context} has no joint termination certificate"));
            }
        }
        admission
    }

    /// Certify `rules` by the termination-class ladder: escalate cheapest-first
    /// (weak → joint → super-weak → model-summarizing → restricted joint acyclicity) and
    /// report the **least-cost sufficient** certificate. The polynomial rungs run before the
    /// EXPTIME model-summarizing check, which is reached only when the structural
    /// rungs all refuse. Restricted joint acyclicity runs last: it certifies only programs
    /// whose skolem chase may not terminate but whose Datalog-first restricted chase does,
    /// so every program the skolem-chase rungs certify keeps its class. When no class
    /// certifies, return `Uncertified` carrying the restricted rung's cycles, then the
    /// weak-acyclicity position-graph reasons, and the analysis bounds a rung reached.
    pub(crate) fn certify(rules: &[ExistentialRule]) -> Self {
        Self::certify_on(rules, Ladder::Complete)
    }

    /// [`Self::certify`] over the selected rungs of the ladder.
    pub(crate) fn certify_on(rules: &[ExistentialRule], ladder: Ladder) -> Self {
        if rules.iter().any(|rule| !rule.numeric.is_empty()) {
            // Arithmetic can collapse or reuse values. Only the conservative
            // position proof applies; critical-instance tuple proofs do not.
            let mut abstraction = rules.to_vec();
            for rule in &mut abstraction {
                if !rule.numeric.is_empty() {
                    rule.witness_frontier = Some(
                        super::numeric::input_variables(&rule.body)
                            .into_iter()
                            .collect(),
                    );
                }
                rule.numeric.clear();
            }
            return Self::certify_weakly_acyclic(&abstraction).unwrap_or_else(|violations| {
                Self::Uncertified {
                    violations,
                    bounds: Vec::new(),
                }
            });
        }
        let empty = BTreeSet::new();
        let guarded: BTreeSet<_> = rules
            .iter()
            .filter(|rule| !rule.distinct.is_empty())
            .map(|rule| rule.rule_iri.as_str())
            .collect();
        let rja = RjaProgram {
            rules,
            closure: rules,
            nonblocking: &guarded,
            nonseeding: &empty,
            families: &empty,
            semantics: crate::native_semantics::SemanticVocabulary::Exact,
        };
        Self::certify_ladder(rules, rules, &rja, ladder)
    }

    /// The ladder over one program in two equivalent presentations. The position
    /// rungs — weak, joint and restricted joint acyclicity — read `weak`, whose
    /// position graph joins the statement encodings itself along class-matched flows;
    /// the tuple rungs read `tuples`, the same program closed under its encoding
    /// bridges. Restricted blocking reads separately admitted exact premises.
    fn certify_ladder(
        weak: &[ExistentialRule],
        tuples: &[ExistentialRule],
        rja: &RjaProgram<'_>,
        ladder: Ladder,
    ) -> Self {
        match Self::certify_weakly_acyclic(weak) {
            Ok(admission) => admission,
            Err(violations) => {
                let mut bounds = Vec::new();
                let mut cycles = Vec::new();
                Self::certify_joint_acyclic(weak)
                    .or_else(|| Self::certify_super_weak_acyclic(tuples))
                    .or_else(|| match ladder {
                        Ladder::Complete if tuples.len() <= MODEL_SUMMARIZING_MAX_RULES => {
                            match Self::certify_model_summarizing(tuples) {
                                Ok(admission) => Some(admission),
                                Err(MsaRefusal::Bound(bound)) => {
                                    bounds.push(bound);
                                    None
                                }
                                Err(MsaRefusal::Refused) => None,
                            }
                        }
                        Ladder::Complete => {
                            bounds.push(format!(
                                "model-summarizing acyclicity not attempted: {} rules exceed \
                                 its {MODEL_SUMMARIZING_MAX_RULES}-rule bound",
                                tuples.len()
                            ));
                            None
                        }
                        Ladder::Polynomial => None,
                    })
                    .or_else(|| match Self::certify_restricted_joint_acyclic(weak, rja) {
                        Ok(admission) => Some(admission),
                        Err(found) => {
                            cycles = found;
                            None
                        }
                    })
                    .unwrap_or_else(|| {
                        // The restricted rung computes the sharpest cycle, so it leads.
                        cycles.extend(violations);
                        Self::Uncertified {
                            violations: cycles,
                            bounds,
                        }
                    })
            }
        }
    }

    /// Constant-refined **weak acyclicity** of the position graph: `Ok(WeaklyAcyclic)`
    /// when no existential edge lies in a cycle, else `Err(violations)`: one reason per
    /// rule that has an existential edge in a cycle (see [`grouped_rule_reasons`]), reused
    /// as the `Uncertified` fallback.
    fn certify_weakly_acyclic(rules: &[ExistentialRule]) -> Result<Self, Vec<String>> {
        // Adjacency (normal ∪ special) and the special-edge list.
        let mut adj: std::collections::BTreeMap<Position, BTreeSet<Position>> =
            std::collections::BTreeMap::new();
        let mut special: Vec<(Position, Position, usize)> = Vec::new();
        let mut all_nodes: BTreeSet<Position> = BTreeSet::new();
        // Positions a head writes and a body reads: cross-rule flow joins a written
        // position to every read position its values can match.
        let mut written: BTreeSet<Position> = BTreeSet::new();
        let mut read: BTreeSet<Position> = BTreeSet::new();

        for (rule_index, rule) in rules.iter().enumerate() {
            let body_vars = rule.body_vars();
            let existentials: BTreeSet<String> = rule.existentials().into_iter().collect();

            // Normal edges: a frontier var's body positions → its head positions.
            for hv in rule.head_vars() {
                if !body_vars.contains(&hv) {
                    continue;
                }
                let bpos = refined_positions(&rule.body, &hv);
                let hpos = refined_head_positions(&rule.head, &hv, &existentials);
                for b in &bpos {
                    for h in &hpos {
                        all_nodes.insert(b.clone());
                        all_nodes.insert(h.clone());
                        read.insert(b.clone());
                        written.insert(h.clone());
                        adj.entry(b.clone()).or_default().insert(h.clone());
                    }
                }
            }

            // Special edges: every frontier-var body position → every existential head
            // position (the fresh null depends on the frontier binding).
            if !existentials.is_empty() {
                let mut frontier_bpos: Vec<Position> = Vec::new();
                for fv in rule.frontier_vars() {
                    frontier_bpos.extend(refined_positions(&rule.body, &fv));
                }
                for e in &existentials {
                    for h in refined_head_positions(&rule.head, e, &existentials) {
                        for b in &frontier_bpos {
                            all_nodes.insert(b.clone());
                            all_nodes.insert(h.clone());
                            read.insert(b.clone());
                            written.insert(h.clone());
                            adj.entry(b.clone()).or_default().insert(h.clone());
                            special.push((b.clone(), h.clone(), rule_index));
                        }
                    }
                }
            }
        }

        add_wildcard_subsumption(&mut adj, &written, &read);
        add_statement_links(&mut adj, &written, &read);

        // A special edge (u → v) violates weak acyclicity iff v can reach u (the edge
        // lies in a cycle → the chase may not terminate). The edge itself is in the
        // graph, so that holds exactly when u and v share a strongly connected
        // component: one linear pass decides every edge.
        let component = position_components(&adj);
        // One reason per offending rule, never one per edge: a conflated position graph
        // can put hundreds of edges on a cycle, and the reader needs the rules.
        let mut offending: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
        for (u, v, rule) in &special {
            if component[u] == component[v] {
                offending.entry(*rule).or_default().insert(format!(
                    "{} -> {}",
                    u.render(),
                    v.render()
                ));
            }
        }
        let violations = grouped_rule_reasons(
            "weak-acyclicity",
            "has existential edge(s) in a cycle (the restricted chase may not terminate)",
            offending.into_iter().map(|(rule, edges)| {
                let rule = &rules[rule];
                (
                    rule.rule_iri.clone(),
                    head_relations(rule),
                    edges.into_iter().collect(),
                )
            }),
        );

        if violations.is_empty() {
            Ok(Self::WeaklyAcyclic {
                evidence: format!(
                    "weakly acyclic: {} refined position(s), {} existential edge(s), none in a cycle",
                    all_nodes.len(),
                    special.len()
                ),
            })
        } else {
            Err(violations)
        }
    }

    /// **Joint acyclicity** (Cuenca Grau et al., JAIR 47, 2013): strictly broader than
    /// weak acyclicity. `Some(JointlyAcyclic)` when the existential-dependency graph
    /// over existential variables is acyclic, else `None`.
    ///
    /// For each existential `e` of each rule, [`move_set`] computes the refined positions
    /// a null created for `e` can occupy (closing null-flow through frontier variables).
    /// The existential-dependency graph has an edge from `e1` to every existential of
    /// rule `r_j` when some frontier variable of `r_j` has *all* its refined body
    /// positions inside `Move(e1)` — i.e. `e1`'s null can bind that frontier and so
    /// trigger `r_j`'s invention.  JA holds iff that graph is acyclic (no existential
    /// transitively depends on itself).  Weak acyclicity conflates positions and so
    /// reports a spurious cycle whenever a null merely *touches* a position on a
    /// position-graph cycle; JA is exact about which frontier a null can actually bind.
    fn certify_joint_acyclic(rules: &[ExistentialRule]) -> Option<Self> {
        let graph = JointGraph::new(rules)?;
        let mut edges: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); graph.existentials.len()];
        for (a, covered) in graph.moves.iter().enumerate() {
            for (consumer, frontiers) in &graph.consumers {
                // Can a's null bind a frontier of the consumer (all that frontier's
                // body positions lie within Move)? Then it can trigger its invention.
                if frontiers
                    .iter()
                    .any(|(_, body)| body.iter().all(|p| covered.contains(p)))
                {
                    edges[a].extend(graph.owned(*consumer));
                }
            }
        }
        let edge_count = edges.iter().map(BTreeSet::len).sum::<usize>();
        // JA holds iff no existential node lies on a cycle (reaches itself).
        acyclic(&edges).then(|| Self::JointlyAcyclic {
            evidence: format!(
                "jointly acyclic: {} existential variable(s), {} dependency edge(s), no existential depends on itself",
                graph.existentials.len(),
                edge_count
            ),
        })
    }

    /// **Restricted joint acyclicity** (Carral, Dragoste & Krötzsch, IJCAI 2017,
    /// Definition 4 as corrected in the authors' extended version): joint acyclicity's
    /// existential-dependency graph, keeping an edge `v → w` only when the trigger it
    /// models can actually fire under the restricted chase.
    ///
    /// For a frontier variable `x` of `ρ_w` whose body positions all lie in `Ω_v` (joint
    /// acyclicity's move set), the edge is **blocked** when the Datalog closure of
    /// `F = (B_w σ′ ∪ H_v[v/σ′(x)] ∪ B_v)σ` already entails `(∃w.H_w)σ′σ`: `σ′` renames
    /// `ρ_w` apart, `σ` freezes every variable to a distinct constant, and the null `v` is
    /// identified with `ρ_w`'s frontier. A null introduced by `ρ_v` then never triggers
    /// `ρ_w`, because by the time witness-minting rules fire the Datalog-first schedule has
    /// already derived the facts satisfying `ρ_w`'s head (an inverse property's back edge,
    /// for instance). The graph acyclic means the Datalog-first restricted chase
    /// terminates on every instance.
    ///
    /// The closure uses only exact positive Datalog rules ([`rja_exact_datalog`]); every
    /// other rule is left out, so the closure under-approximates and can never block an
    /// edge the chase could fire.
    ///
    /// A summarized consumer is a two-ordinal summary of a witness family
    /// whose trigger check needs more fillers than its head states, so none of its
    /// triggers is ever blocked. As a producer, a summary's head is a subset of the
    /// facts its real expansion emits, so a closure over it still under-approximates.
    ///
    /// A consumer named in `program.families` is a native minimum family, whose existing-witness
    /// probe reads an `onClass` of Thing as the universal resource class: its trigger
    /// check omits the Thing typing its analysis head states (see
    /// [`universal_typing`]).
    fn certify_restricted_joint_acyclic(
        rules: &[ExistentialRule],
        program: &RjaProgram<'_>,
    ) -> Result<Self, Vec<String>> {
        let graph = JointGraph::new(rules).ok_or_else(Vec::new)?;
        // Joint acyclicity's edges, each with the frontiers that carry it. Every
        // restricted edge is one of these, so a restricted cycle lies inside one
        // strongly connected component of this graph: only an edge within a component
        // can close a cycle, and only those are worth a Datalog closure.
        let mut candidates: Vec<(usize, usize, Vec<&String>)> = Vec::new();
        let mut joint: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); graph.existentials.len()];
        for (a, covered) in graph.moves.iter().enumerate() {
            for (j, frontiers) in &graph.consumers {
                let carried: Vec<&String> = frontiers
                    .iter()
                    .filter(|(_, body)| body.iter().all(|p| covered.contains(p)))
                    .map(|(frontier, _)| frontier)
                    .collect();
                if !carried.is_empty() {
                    joint[a].extend(graph.owned(*j));
                    candidates.push((a, *j, carried));
                }
            }
        }
        let component = strongly_connected_components(&joint);
        let datalog = RjaDatalog::new(program.closure, program.semantics);
        let mut sizes: BTreeMap<usize, usize> = BTreeMap::new();
        for &c in &component {
            *sizes.entry(c).or_default() += 1;
        }
        tracing::info!(
            target: "termination_certificate",
            existentials = graph.existentials.len(),
            candidates = candidates.len(),
            cyclic_candidates = candidates
                .iter()
                .filter(|(a, j, _)| graph.owned(*j).any(|b| component[b] == component[*a]))
                .count(),
            largest_component = sizes.values().max().copied().unwrap_or(0),
            datalog_rules = datalog.rules.len(),
            "restricted joint acyclicity candidates"
        );
        let started = crate::timing::Instant::now();
        let mut closures = 0usize;
        let mut edges: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); graph.existentials.len()];
        let mut blocked = 0usize;
        for (a, j, carried) in candidates {
            let (producer, null) = &graph.existentials[a];
            let consumer = &program.rules[j];
            let cyclic = graph.owned(j).any(|b| component[b] == component[a]);
            let blockable = cyclic
                && !program.nonblocking.contains(consumer.rule_iri.as_str())
                && !program
                    .nonseeding
                    .contains(program.rules[*producer].rule_iri.as_str());
            let triggers = !blockable
                || carried.into_iter().any(|frontier| {
                    closures += 1;
                    let held = rja_trigger_blocked(
                        &program.rules[*producer],
                        null,
                        consumer,
                        frontier,
                        &datalog,
                        program.families.contains(consumer.rule_iri.as_str()),
                    );
                    blocked += usize::from(held);
                    !held
                });
            if triggers {
                edges[a].extend(graph.owned(j));
            }
        }
        let edge_count = edges.iter().map(BTreeSet::len).sum::<usize>();
        let acyclic = acyclic(&edges);
        // The surviving cycles, as reasons: the rules on them, with their relations.
        let mut cycles: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
        if !acyclic {
            let remaining = strongly_connected_components(&edges);
            let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            for (node, &c) in remaining.iter().enumerate() {
                members.entry(c).or_default().push(node);
            }
            let mut cycle = 0usize;
            for nodes in members.values() {
                let looped = nodes.len() > 1 || edges[nodes[0]].contains(&nodes[0]);
                if !looped {
                    continue;
                }
                cycle += 1;
                for &node in nodes {
                    let (rule, null) = &graph.existentials[node];
                    let mark = if program.nonblocking.contains(rules[*rule].rule_iri.as_str()) {
                        " (non-blockable)"
                    } else {
                        ""
                    };
                    cycles.entry(*rule).or_default().insert(format!(
                        "existential {null}{mark} lies on cycle {cycle} of {} existential(s)",
                        nodes.len()
                    ));
                }
            }
        }
        tracing::info!(
            target: "termination_certificate",
            existentials = graph.existentials.len(),
            datalog_rules = datalog.rules.len(),
            closures,
            blocked,
            elapsed_ms = started.elapsed().as_millis(),
            acyclic,
            "checked restricted joint acyclicity"
        );
        if acyclic {
            Ok(Self::RestrictedJointlyAcyclic {
                evidence: format!(
                    "restricted jointly acyclic: {} existential variable(s), {} dependency \
                     edge(s), {} trigger(s) blocked by the Datalog-closed premise, no \
                     existential depends on itself",
                    graph.existentials.len(),
                    edge_count,
                    blocked
                ),
            })
        } else {
            Err(grouped_rule_reasons(
                "restricted-joint-acyclicity",
                "invents a value that can trigger itself",
                cycles.into_iter().map(|(rule, details)| {
                    let rule = &rules[rule];
                    (
                        rule.rule_iri.clone(),
                        head_relations(rule),
                        details.into_iter().collect(),
                    )
                }),
            ))
        }
    }

    /// **Super-weak acyclicity** (Marnette, 2009): strictly broader than weak acyclicity,
    /// an incomparable sibling of joint acyclicity below model-summarizing acyclicity.
    ///
    /// Builds the **place graph** of the Skolemized program: within a rule, values flow
    /// body→head through frontier variables (and a frontier body place feeds each
    /// existential head place); across rules, a producer head place feeds a consumer body
    /// place ONLY when the Skolemized head atom **unifies** with the consumer body atom
    /// (most-general unifier with occurs-check).  That unification gate is the precision
    /// weak acyclicity lacks: a null minted at `R(x, f(x))` cannot flow into a diagonal
    /// body atom `R(x, x)` (the occurs-check `f(x) = x` fails), so a position-graph cycle
    /// that weak acyclicity reports is broken here.  SWA holds iff no existential head
    /// place lies on a cycle (a null never feeds back to re-mint itself).
    fn certify_super_weak_acyclic(rules: &[ExistentialRule]) -> Option<Self> {
        let (places, edges, existential_out) = build_swa_place_graph(rules);
        if existential_out.is_empty() {
            // No invented null — weak acyclicity already handled this shape.
            return None;
        }
        let acyclic = existential_out
            .iter()
            .all(|&p| !node_reaches_self(&edges, p));
        let cross_edges: usize = edges.values().map(|s| s.len()).sum();
        acyclic.then(|| Self::SuperWeaklyAcyclic {
            evidence: format!(
                "super-weakly acyclic: {} place(s), {} existential output place(s), {} flow edge(s), no null re-mints itself",
                places,
                existential_out.len(),
                cross_edges
            ),
        })
    }

    /// **Model-summarizing acyclicity** (Cuenca Grau et al., JAIR 47, 2013): strictly
    /// broader than joint and super-weak acyclicity, and **self-hosted** — the check *is*
    /// Datalog entailment over the critical instance, so the engine dogfoods its own
    /// fixpoint as its own termination analysis (doctrine: `LOGIC-PERFORMANCE.md`
    /// §"Chase doctrine").
    ///
    /// Each existential is *summarized* by a single fresh constant `n_{r,∃}`.  The rules
    /// become Datalog (existentials → their summarizing constants), a marker `isNull(n)`
    /// tags each, and a dependency rule fires `dep(v, n)` whenever a summarizing null `v`
    /// binds a **frontier** position of the rule minting `n`.  Running the engine's own
    /// [`seminaive::evaluate`] fixpoint over the critical instance (every predicate fully
    /// populated over the program's constants plus one special constant `*`) materializes
    /// the whole `dep` relation; MSA holds iff **no null depends on itself** (no cycle in
    /// `dep`) — a self-dependency is the summarized signature of an unbounded skolem term.
    ///
    /// `Err(MsaRefusal::Bound)` names the analysis bound that stopped it (the
    /// critical-instance cap, or the fixpoint's step budget); `Err(MsaRefusal::Refused)`
    /// is a refusal that is not a bound (negation, no nulls, or a found cycle). The
    /// check is positive and builtin-free, so a compile failure, an engine error or an
    /// unsupported outcome is an invariant break and panics rather than reading as a
    /// refusal.
    fn certify_model_summarizing(rules: &[ExistentialRule]) -> Result<Self, MsaRefusal> {
        Self::certify_model_summarizing_within(rules, MSA_STEPS_PER_FACT, MSA_MIN_STEPS)
    }

    /// [`Self::certify_model_summarizing`] under an explicit fixpoint budget of
    /// `max(critical facts × steps_per_fact, min_steps)` steps.
    fn certify_model_summarizing_within(
        rules: &[ExistentialRule],
        steps_per_fact: u64,
        min_steps: u64,
    ) -> Result<Self, MsaRefusal> {
        const STAR: &str = "https://blackcatinformatics.ca/gmeow/msa#star";
        const IS_NULL: &str = "https://blackcatinformatics.ca/gmeow/msa#isNull";
        const MSA_TRUE: &str = "https://blackcatinformatics.ca/gmeow/msa#true";
        const DEP: &str = "https://blackcatinformatics.ca/gmeow/msa#dep";
        let null_iri =
            |i: usize, e: &str| format!("https://blackcatinformatics.ca/gmeow/msa#null/{i}/{e}");

        // Negation is outside the summarizable positive-existential fragment.
        if rules.iter().any(|r| r.body.iter().any(|a| a.negated)) {
            return Err(MsaRefusal::Refused);
        }

        // Summarizing null constants, one per (rule, existential).
        let mut nulls: Vec<String> = Vec::new();
        for (i, r) in rules.iter().enumerate() {
            for e in r.existentials() {
                nulls.push(null_iri(i, &e));
            }
        }
        if nulls.is_empty() {
            return Err(MsaRefusal::Refused);
        }

        // Predicates and the constant domain (constants of Σ ∪ the special constant `*`).
        // Dedup the constant domain directly on `TermValue` (no `term_display` String
        // allocation per term), keeping `domain_terms` in deterministic first-seen order.
        let mut predicates: BTreeSet<String> = BTreeSet::new();
        let mut seen: std::collections::HashSet<purrdf::TermValue, purrdf_hash::fixed::FixedState> =
            std::collections::HashSet::with_hasher(purrdf_hash::fixed::FixedState::new());
        let mut domain_terms: Vec<purrdf::TermValue> = Vec::new();
        {
            let star = purrdf::TermValue::iri(STAR);
            seen.insert(star.clone());
            domain_terms.push(star);
        }
        for r in rules {
            for atom in r.body.iter().chain(r.head.iter()) {
                predicates.insert(atom.predicate.clone());
                for term in [&atom.subject, &atom.object] {
                    let tv = match term {
                        EvalTerm::ConstNamed(iri) => Some(purrdf::TermValue::iri(iri)),
                        EvalTerm::ConstLit(v) => Some(v.clone()),
                        EvalTerm::Var(_) => None,
                    };
                    if let Some(tv) = tv
                        && seen.insert(tv.clone())
                    {
                        domain_terms.push(tv);
                    }
                }
            }
        }

        // Transform Σ into the MSA Datalog program.
        let mut program: Vec<crate::rule_ir::EvalRule> = Vec::new();
        for (i, r) in rules.iter().enumerate() {
            let existentials: BTreeSet<String> = r.existentials().into_iter().collect();
            // Production: one Datalog rule per head atom, existentials → summarizing nulls.
            for (k, h) in r.head.iter().enumerate() {
                let msa_term = |t: &EvalTerm| -> EvalTerm {
                    match t {
                        EvalTerm::Var(v) if existentials.contains(v) => {
                            EvalTerm::ConstNamed(null_iri(i, v))
                        }
                        other => other.clone(),
                    }
                };
                let head_atom =
                    EvalAtom::positive(msa_term(&h.subject), &h.predicate, msa_term(&h.object));
                program.push(crate::rule_ir::EvalRule::positive(
                    &format!("urn:gmeow:msa:rule:{i}:head:{k}"),
                    head_atom,
                    r.body.clone(),
                ));
            }
            // Dependency: a summarizing null binding a frontier position of `r` depends
            // into every null `r` mints.
            for (frontier_index, v) in r.frontier_vars().into_iter().enumerate() {
                for (existential_index, e) in r.existentials().into_iter().enumerate() {
                    let mut body = r.body.clone();
                    body.push(EvalAtom::positive(
                        EvalTerm::Var(v.clone()),
                        IS_NULL,
                        EvalTerm::ConstNamed(MSA_TRUE.to_owned()),
                    ));
                    let head_atom = EvalAtom::positive(
                        EvalTerm::Var(v.clone()),
                        DEP,
                        EvalTerm::ConstNamed(null_iri(i, &e)),
                    );
                    program.push(crate::rule_ir::EvalRule::positive(
                        &format!(
                            "urn:gmeow:msa:rule:{i}:dependency:{frontier_index}:{existential_index}"
                        ),
                        head_atom,
                        body,
                    ));
                }
            }
        }

        // Bound the analysis BEFORE materializing the critical instance. The critical
        // instance is `predicates × domain²` facts, and BOTH counts are controlled entirely
        // by the authored program, so a pathological (and typically *rejected*) program
        // could allocate an enormous store — exhausting memory or hanging certification —
        // before the fixpoint step budget below ever applies. If the projected size exceeds
        // the cap we conservatively refuse, naming the bound (the ladder falls through to
        // `Uncertified` → budget) WITHOUT allocating: a HARD refusal, never a silent admit
        // and never an OOM. The cap is generous for real authored programs (a handful of
        // predicates over a handful of constants) and only trips on pathological blow-ups.
        let projected_facts = predicates
            .len()
            .saturating_mul(domain_terms.len())
            .saturating_mul(domain_terms.len());
        if projected_facts > MSA_CRITICAL_INSTANCE_CAP {
            return Err(MsaRefusal::Bound(format!(
                "model-summarizing acyclicity not attempted: its critical instance of \
                 {projected_facts} facts ({} predicates over {} constants) exceeds the \
                 {MSA_CRITICAL_INSTANCE_CAP}-fact bound",
                predicates.len(),
                domain_terms.len()
            )));
        }

        let executable = crate::physical::plan::compile_cached("gmeow-msa-critical-v1", program)
            .executable
            .expect("INVARIANT: the positive builtin-free model-summarizing program stratifies");

        // Seek a concrete obstruction on a small SUBSET of the critical instance first.
        // Each original body atom is seeded with all variables bound to STAR; authored
        // constants stay distinct and typed. These are actual critical-instance facts.
        // Positive Datalog is monotone, so a null-dependency cycle derived here also
        // exists in the full model and conclusively defeats MSA. Absence of a cycle,
        // exhaustion, or any execution gap NEVER admits: the full check below remains
        // mandatory. This probe cannot turn bounded-corpus evidence into a certificate.
        let mut probe = RelationStore::new();
        let probe_term = |term: &EvalTerm| match term {
            EvalTerm::Var(_) => purrdf::TermValue::iri(STAR),
            EvalTerm::ConstNamed(iri) => purrdf::TermValue::iri(iri),
            EvalTerm::ConstLit(value) => value.clone(),
        };
        for atom in rules.iter().flat_map(|rule| &rule.body) {
            probe.insert(
                &atom.predicate,
                &probe_term(&atom.subject),
                &probe_term(&atom.object),
            );
        }
        let msa_true = purrdf::TermValue::iri(MSA_TRUE);
        for null in &nulls {
            probe.insert(IS_NULL, &purrdf::TermValue::iri(null), &msa_true);
        }
        const MSA_OBSTRUCTION_PROBE_STEPS: u64 = 4096;
        if let Ok(NativeOutcome::Decided(result)) = crate::physical::seminaive::evaluate(
            &probe,
            executable.as_ref(),
            Some(MSA_OBSTRUCTION_PROBE_STEPS),
        ) && msa_dependency_summary(&result.rows, DEP).1
        {
            return Err(MsaRefusal::Refused);
        }

        // The critical instance: every predicate over the whole constant domain, plus the
        // null markers.
        let mut store = crate::physical::store::RelationStore::new();
        for p in &predicates {
            for s in &domain_terms {
                for o in &domain_terms {
                    store.insert(p, s, o);
                }
            }
        }
        let msa_true = purrdf::TermValue::iri(MSA_TRUE);
        for n in &nulls {
            store.insert(IS_NULL, &purrdf::TermValue::iri(n), &msa_true);
        }
        let critical_facts = store.row_count();

        // Run the engine's own fixpoint under an explicit step budget. The MSA Datalog
        // program is pure positive Datalog over a finite domain (the summarizing nulls are
        // constants, never invented), so its least model is finite; the budget bounds the
        // cost of a large authored program during `stage-reason`. A budget cut
        // refuses and names the budget (the ladder falls through to `Uncertified` →
        // budget) — never a silent admit. A compile failure or an engine error is an
        // invariant break and panics rather than reading as a refusal. Crucially, a
        // budget-`Exhausted` run leaves a PARTIAL least model: a `dep(n,n)` edge it never
        // reached would read as absent and MIS-certify, so `Exhausted` must REFUSE, never
        // certify on an incomplete fixpoint.
        let budget = (critical_facts as u64)
            .saturating_mul(steps_per_fact)
            .max(min_steps);
        let facts = match crate::physical::seminaive::evaluate(
            &store,
            executable.as_ref(),
            Some(budget),
        ) {
            Ok(crate::physical::NativeOutcome::Decided(budgeted))
                if matches!(budgeted.status, crate::seam::BudgetStatus::Ok) =>
            {
                budgeted.rows
            }
            Ok(crate::physical::NativeOutcome::Decided(_)) => {
                return Err(MsaRefusal::Bound(format!(
                    "model-summarizing acyclicity not decided: its fixpoint over \
                         {critical_facts} critical-instance facts did not finish within its \
                         {budget}-step budget"
                )));
            }
            Ok(crate::physical::NativeOutcome::Unsupported(kind)) => {
                panic!(
                    "INVARIANT: the builtin-free model-summarizing program is supported: {kind:?}"
                )
            }
            Err(error) => panic!(
                "INVARIANT: the model-summarizing fixpoint over a well-formed program does not fail: {error:?}"
            ),
        };

        // Only the complete full critical model may authorize this sufficient class.
        let (edge_count, cyclic) = msa_dependency_summary(&facts, DEP);
        if cyclic {
            return Err(MsaRefusal::Refused);
        }
        Ok(Self::ModelSummarizingAcyclic {
            evidence: format!(
                "model-summarizing acyclic: {critical_facts} critical-instance fact(s), {} summarizing null(s), {edge_count} dependency edge(s), no null re-mints itself",
                nulls.len()
            ),
        })
    }

    /// Whether the native chase may run this program unbudgeted (it terminates). Every
    /// certified class on the ladder admits; only `Uncertified` does not.
    pub(crate) fn admits_native(&self) -> bool {
        matches!(
            self,
            Self::WeaklyAcyclic { .. }
                | Self::JointlyAcyclic { .. }
                | Self::SuperWeaklyAcyclic { .. }
                | Self::RestrictedJointlyAcyclic { .. }
                | Self::ModelSummarizingAcyclic { .. }
        )
    }

    /// The reasons an uncertified program was refused: its per-rule cycle reasons and any
    /// context or evidence note prepended to them. Analysis bounds are [`Self::bounds`].
    pub(crate) fn violations(&self) -> &[String] {
        match self {
            Self::Uncertified { violations, .. } => violations,
            _ => &[],
        }
    }

    /// The analysis bounds that kept a finer certificate from being decided.
    pub(crate) fn bounds(&self) -> &[String] {
        match self {
            Self::Uncertified { bounds, .. } => bounds,
            _ => &[],
        }
    }

    /// The COUNTED capability-gap rows for this certificate: one
    /// [`crate::reason::ledger::DivergenceKind::DlGap`] row per violation and per analysis
    /// bound when [`Self::Uncertified`], and NONE for a certified class (a certified
    /// program has no gap).
    ///
    /// A refused existential program is a native coverage defect, so its gap is routed to
    /// the counted `reason::ledger` DlGap surface (reusing the existing kind — never the
    /// uncounted `physical::parity::ParityLedger`) and categorized
    /// [`crate::reason::ledger::EXISTENTIAL_CHASE_CATEGORY`] so it stays out of the
    /// committed DL/EL crosscheck `gapCount == 0` gate.
    pub(crate) fn capability_gap_rows(&self) -> Vec<crate::reason::ledger::LedgerRow> {
        match self {
            Self::Uncertified { violations, bounds } => {
                crate::reason::ledger::existential_gap_rows(violations)
                    .into_iter()
                    .chain(crate::reason::ledger::existential_gap_rows(bounds))
                    .collect()
            }
            Self::WeaklyAcyclic { .. }
            | Self::JointlyAcyclic { .. }
            | Self::SuperWeaklyAcyclic { .. }
            | Self::RestrictedJointlyAcyclic { .. }
            | Self::ModelSummarizingAcyclic { .. } => Vec::new(),
        }
    }

    /// Project this termination certificate into a [`gmeow_errors::Finding`] — the
    /// certificate class AND its evidence as a first-class surfaced diagnostic, reusing the
    /// canonical Finding machinery the divergence ledger uses, never an internal boolean.
    ///
    /// A [`Self::WeaklyAcyclic`] certificate is an informational finding carrying its proof
    /// evidence; an [`Self::Uncertified`] one is an error finding carrying its joined
    /// violations and analysis bounds.
    pub fn to_finding(&self) -> Finding {
        match self {
            Self::WeaklyAcyclic { evidence } => Finding::new(
                Severity::Info,
                "chase.certificate.weakly-acyclic".to_owned(),
                evidence.clone(),
            )
            .with_tool("chase"),
            Self::JointlyAcyclic { evidence } => Finding::new(
                Severity::Info,
                "chase.certificate.jointly-acyclic".to_owned(),
                evidence.clone(),
            )
            .with_tool("chase"),
            Self::SuperWeaklyAcyclic { evidence } => Finding::new(
                Severity::Info,
                "chase.certificate.super-weakly-acyclic".to_owned(),
                evidence.clone(),
            )
            .with_tool("chase"),
            Self::RestrictedJointlyAcyclic { evidence } => Finding::new(
                Severity::Info,
                "chase.certificate.restricted-jointly-acyclic".to_owned(),
                evidence.clone(),
            )
            .with_tool("chase"),
            Self::ModelSummarizingAcyclic { evidence } => Finding::new(
                Severity::Info,
                "chase.certificate.model-summarizing-acyclic".to_owned(),
                evidence.clone(),
            )
            .with_tool("chase"),
            Self::Uncertified { violations, bounds } => Finding::new(
                Severity::Error,
                "chase.certificate.uncertified".to_owned(),
                violations
                    .iter()
                    .chain(bounds)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("; "),
            )
            .with_tool("chase"),
        }
    }

    /// The **escalation-cost** rank — explicit, NOT a derived `Ord`, and NOT a
    /// certificate-*strength* total order: it is the cheapest-first probing order
    /// [`Self::certify`] escalates through (Uncertified < WA < JA < SWA < MSA by *cost*).
    /// Certificate strength is only a PARTIAL order — JA and SWA are incomparable siblings
    /// (neither certifies a superset of the other), so `rank` must not be used to decide
    /// which of two certificates is stronger; the certificate-strength meet lives in
    /// [`Self::meet_certified`] / [`Self::combine`].
    fn rank(&self) -> u8 {
        match self {
            Self::Uncertified { .. } => 0,
            Self::WeaklyAcyclic { .. } => 1,
            Self::JointlyAcyclic { .. } => 2,
            Self::SuperWeaklyAcyclic { .. } => 3,
            Self::ModelSummarizingAcyclic { .. } => 4,
            Self::RestrictedJointlyAcyclic { .. } => 5,
        }
    }

    /// The human-readable proof evidence a certified certificate carries (`None` for
    /// `Uncertified`, which carries violations instead).
    fn evidence(&self) -> Option<&str> {
        match self {
            Self::WeaklyAcyclic { evidence }
            | Self::JointlyAcyclic { evidence }
            | Self::SuperWeaklyAcyclic { evidence }
            | Self::RestrictedJointlyAcyclic { evidence }
            | Self::ModelSummarizingAcyclic { evidence } => Some(evidence),
            Self::Uncertified { .. } => None,
        }
    }

    /// The greatest lower bound of two **certified** classes in the certificate-strength
    /// poset with `WA ⊏ JA ⊏ RJA`, `WA ⊏ SWA ⊏ MSA` and `JA ⊏ MSA`. Incomparable pairs meet
    /// to their glb: JA with SWA and RJA with SWA to `WeaklyAcyclic`, RJA with MSA to
    /// `JointlyAcyclic` (the greatest class below both) — never a linearization to whichever
    /// the escalation probed first. Every other pair is comparable and meets to the lower
    /// (more conservative) class by escalation rank.
    fn meet_certified(lhs: Self, rhs: Self) -> Self {
        match (&lhs, &rhs) {
            (Self::JointlyAcyclic { .. }, Self::SuperWeaklyAcyclic { .. })
            | (Self::SuperWeaklyAcyclic { .. }, Self::JointlyAcyclic { .. })
            | (Self::RestrictedJointlyAcyclic { .. }, Self::SuperWeaklyAcyclic { .. })
            | (Self::SuperWeaklyAcyclic { .. }, Self::RestrictedJointlyAcyclic { .. }) => {
                Self::WeaklyAcyclic {
                    evidence: format!(
                        "meet of incomparable certificates [{}] and [{}] → greatest lower bound \
                     weakly-acyclic",
                        lhs.evidence().unwrap_or_default(),
                        rhs.evidence().unwrap_or_default()
                    ),
                }
            }
            (Self::RestrictedJointlyAcyclic { .. }, Self::ModelSummarizingAcyclic { .. })
            | (Self::ModelSummarizingAcyclic { .. }, Self::RestrictedJointlyAcyclic { .. }) => {
                Self::JointlyAcyclic {
                    evidence: format!(
                        "meet of incomparable certificates [{}] and [{}] → greatest lower bound \
                     jointly-acyclic",
                        lhs.evidence().unwrap_or_default(),
                        rhs.evidence().unwrap_or_default()
                    ),
                }
            }
            _ if lhs.rank() <= rhs.rank() => lhs,
            _ => rhs,
        }
    }

    /// The certificate-strength lattice **meet** — NOT a recertification of the rule-set
    /// union (chase termination is not compositional under union; a caller needing a union
    /// certificate must recertify the combined rules). A program is admitted only when
    /// every part is, so an `Uncertified` part forces the whole to `Uncertified` (keeping
    /// EVERY violation, merged/sorted/deduped, so no termination-failure diagnostic is lost
    /// to the meet); two certified parts meet to their greatest lower bound
    /// ([`Self::meet_certified`]) — in particular the incomparable JA∥SWA pair meets to
    /// `WeaklyAcyclic`, never to whichever sibling was probed first.
    pub(crate) fn combine(self, other: Self) -> Self {
        match (self, other) {
            (
                Self::Uncertified {
                    violations: mut merged,
                    bounds: mut merged_bounds,
                },
                Self::Uncertified {
                    violations: rhs,
                    bounds: rhs_bounds,
                },
            ) => {
                merged.extend(rhs);
                merged.sort();
                merged.dedup();
                merged_bounds.extend(rhs_bounds);
                merged_bounds.sort();
                merged_bounds.dedup();
                Self::Uncertified {
                    violations: merged,
                    bounds: merged_bounds,
                }
            }
            // Any Uncertified part forces the whole to Uncertified, keeping its violations.
            (u @ Self::Uncertified { .. }, _) | (_, u @ Self::Uncertified { .. }) => u,
            // Two certified classes: the greatest lower bound in the strength poset.
            (lhs, rhs) => Self::meet_certified(lhs, rhs),
        }
    }
}

/// The certify→(chase | refuse/budget) DECISION, authored ONCE and shared by both forward
/// entry points ([`route_chase`], single-world, and [`chase_materialize`], multi-world):
/// the native chase may run iff the program is certified terminating OR a step budget
/// bounds it (an uncertified program stays incomplete-never-wrong under the governor).
/// A certified-negative, unbudgeted program is `Unsupported` rather than looped. Only
/// this DECISION is unified; each entry point keeps its own chase scoping.
fn admits_or_budgeted(admission: &ChaseAdmission, max_steps: Option<u64>) -> bool {
    admission.admits_native() || max_steps.is_some()
}

/// Route an existential-rule program over ONE world: certify termination, then chase or
/// refuse.  The single-world sibling of [`chase_materialize`]; both share the
/// [`admits_or_budgeted`] decision, differing only in chase scope (one world here, a
/// governed sweep of all worlds there).
///
/// The decision is a deterministic function of the certificate and the declared budget
/// (never a runtime knob):
/// - **Certified** (`WeaklyAcyclic`) ⇒ run the native chase.  A declared budget still
///   applies (it just never trips on a terminating program).
/// - **Uncertified** with a budget ⇒ run the chase **budgeted-partial** — the budget
///   governor caps it, returning an incomplete-never-wrong prefix.
/// - **Uncertified** with no budget ⇒ `Unsupported(NonTerminatingExistential)`, refusing
///   the program rather than looping.
///
/// [`chase_materialize`] is the multi-world sibling used by the production forward
/// path; this router exposes the same admission decision for one-world callers.
///
/// # Errors
///
/// Propagates grounding/​provenance failures from [`chase_world`].
pub(crate) fn route_chase(
    world: &str,
    edb_facts: &[Fact],
    rules: &[ExistentialRule],
    max_steps: Option<u64>,
) -> gmeow_errors::Result<(ChaseAdmission, ChaseOutcome)> {
    let admission = ChaseAdmission::certify(rules);
    let outcome = if admits_or_budgeted(&admission, max_steps) {
        chase_world(world, edb_facts, rules, max_steps)?
    } else {
        NativeOutcome::Unsupported(UnsupportedKind::NonTerminatingExistential)
    };
    Ok((admission, outcome))
}

/// The production-DL sibling of [`route_chase`] that preserves one witness registry
/// across alternating fixed-point rounds.
pub(crate) fn route_chase_with_registry(
    world: &str,
    edb_facts: &[Fact],
    rules: &[ExistentialRule],
    max_steps: Option<u64>,
    registry: &mut SkolemRegistry,
) -> gmeow_errors::Result<(ChaseAdmission, ChaseOutcome)> {
    let admission = ChaseAdmission::certify(rules);
    let outcome = if admits_or_budgeted(&admission, max_steps) {
        chase_world_with_registry(world, edb_facts, rules, max_steps, registry)?
    } else {
        NativeOutcome::Unsupported(UnsupportedKind::NonTerminatingExistential)
    };
    Ok((admission, outcome))
}

/// The production-DL router that keeps [`route_chase_with_registry`]'s admission
/// decision but always caps a CERTIFIED program with a hard step **backstop**.
///
/// Weak/joint acyclicity certifies *termination*, not *tractable size*: a certified
/// program can still materialize a super-polynomial (up to double-exponential) model,
/// and running it unbudgeted exhausts memory rather than deciding. This sibling runs a
/// certified program under `backstop_steps` so such a case returns
/// [`BudgetStatus::Exhausted`] (incomplete-never-wrong) instead of OOMing. An
/// uncertified program still refuses with `Unsupported` exactly as
/// [`route_chase_with_registry`] does with no budget — the backstop is a memory
/// ceiling on the terminating path, never a licence to run a non-terminating one.
pub(crate) fn route_chase_with_registry_backstopped(
    world: &str,
    edb_facts: &[Fact],
    rules: &[ExistentialRule],
    backstop_steps: u64,
    registry: &mut SkolemRegistry,
) -> gmeow_errors::Result<(ChaseAdmission, ChaseOutcome)> {
    let admission = ChaseAdmission::certify(rules);
    let outcome = if admission.admits_native() {
        chase_world_with_registry(world, edb_facts, rules, Some(backstop_steps), registry)?
    } else {
        NativeOutcome::Unsupported(UnsupportedKind::NonTerminatingExistential)
    };
    Ok((admission, outcome))
}

/// Join wildcard and constant refinements of the same `(predicate, slot)` along the
/// flows a matching fact can actually take. A value written at the wildcard (any class)
/// can be read at every constant refinement, and a value written at a constant
/// refinement can be read at the wildcard. Shared nodes already carry same-class flow.
/// A wildcard that is only read never feeds a constant, so no edge leaves it toward
/// one: that edge would join two consumers and close cycles no chase can follow.
fn add_wildcard_subsumption(
    adj: &mut std::collections::BTreeMap<Position, BTreeSet<Position>>,
    written: &BTreeSet<Position>,
    read: &BTreeSet<Position>,
) {
    let wildcard = |position: &Position| Position {
        predicate: position.predicate.clone(),
        slot: position.slot,
        class: ClassKey::Wildcard,
    };
    for constant in read.iter().filter(|p| p.class != ClassKey::Wildcard) {
        let source = wildcard(constant);
        if written.contains(&source) {
            adj.entry(source).or_default().insert(constant.clone());
        }
    }
    for constant in written.iter().filter(|p| p.class != ClassKey::Wildcard) {
        let target = wildcard(constant);
        if read.contains(&target) {
            adj.entry(constant.clone()).or_default().insert(target);
        }
    }
}

/// The statement-pair relations a variable-predicate statement is projected into.
/// `(s, p, o)` becomes `subject-predicate(s, p)`, `subject-object(s, o)` and
/// `predicate-object(p, o)`; a constant-predicate statement keeps its binary relation.
const SUBJECT_PREDICATE: &str = "urn:gmeow:termination:subject-predicate";
const SUBJECT_OBJECT: &str = "urn:gmeow:termination:subject-object";
const PREDICATE_OBJECT: &str = "urn:gmeow:termination:predicate-object";

fn is_statement_pair(relation: &str) -> bool {
    matches!(
        relation,
        SUBJECT_PREDICATE | SUBJECT_OBJECT | PREDICATE_OBJECT
    )
}

/// Join the two statement encodings along the flows a concrete fact can take.
///
/// [`ChaseAdmission::certify_statements`] encodes each atom by its own predicate: a
/// constant predicate `P` keeps the binary relation `P(s, o)`; a variable predicate is
/// projected into the three statement-pair relations. One concrete fact `(s, P, o)` is
/// seen by BOTH encodings, so a value written by one can be read by the other:
///
/// * a value written at `P[S|k]` (a binary head) can bind the subject of every
///   variable-predicate body atom `(?s ?p X)`, whose subject reads
///   `subject-object[S|key(X)]` — joined when `k` feeds `key(X)`. Objects likewise
///   through `subject-object[O|·]`, whose key is the subject's, as in `P[O|·]`;
/// * a value written at `subject-object[S|k]` (a variable-predicate head) can be read
///   by every binary body atom `P(?s, X)` — at `P[S|key(X)]`, joined when `k` feeds
///   `key(X)`, for every `P`, since the head may write any predicate. Objects likewise.
///
/// Exactness: a subject/object value of a variable-predicate atom always occupies its
/// `subject-object` position (with the same refinement as the binary atom), so these
/// edges carry every subject/object flow. The `subject-predicate`/`predicate-object`
/// positions also hold the predicate VALUE; a binary atom has no predicate position to
/// read or write — its predicate is a constant and never a null — so no edge links
/// them. Keys follow [`ClassKey::feeds`]: a fresh null joins only a wildcard read.
fn add_statement_links(
    adj: &mut std::collections::BTreeMap<Position, BTreeSet<Position>>,
    written: &BTreeSet<Position>,
    read: &BTreeSet<Position>,
) {
    type Index<'a> = std::collections::BTreeMap<(Slot, &'a ClassKey), Vec<&'a Position>>;
    let mut binary_reads: Index<'_> = Index::new();
    let mut pair_reads: Index<'_> = Index::new();
    for position in read {
        let index = if position.predicate == SUBJECT_OBJECT {
            &mut pair_reads
        } else if !is_statement_pair(&position.predicate) {
            &mut binary_reads
        } else {
            continue;
        };
        index
            .entry((position.slot, &position.class))
            .or_default()
            .push(position);
    }
    for source in written {
        let reads = if source.predicate == SUBJECT_OBJECT {
            &binary_reads
        } else if !is_statement_pair(&source.predicate) {
            &pair_reads
        } else {
            continue;
        };
        // The read refinements this written refinement feeds: a written variable
        // feeds every refinement, a constant itself and the wildcard, a null only
        // the wildcard.
        let targets: Vec<&Position> = match &source.class {
            ClassKey::Wildcard => reads
                .iter()
                .filter(|((slot, _), _)| *slot == source.slot)
                .flat_map(|(_, positions)| positions.iter().copied())
                .collect(),
            class => [class, &ClassKey::Wildcard]
                .into_iter()
                .filter(|read| source.class.feeds(read))
                .flat_map(|read| reads.get(&(source.slot, read)).into_iter().flatten())
                .copied()
                .collect(),
        };
        if targets.is_empty() {
            continue;
        }
        adj.entry(source.clone())
            .or_default()
            .extend(targets.into_iter().cloned());
    }
}

/// Datalog rules restating each fact in the other statement encoding, for the tuple
/// rungs (joint, super-weak and model-summarizing acyclicity), which read the analysis
/// as a program rather than as a position graph.
///
/// A fact written in binary form `P(s, o)` is also the statement pairs `(s, P)`,
/// `(s, o)` and `(P, o)`; three pairs agreeing on `s`, `P` and `o` may be the fact
/// `P(s, o)`. A bridge invents nothing (no existential, so no special edge and no
/// Skolem term) and only adds facts a concrete statement already denotes in the other
/// encoding, so the bridged program's Skolem closure still contains the image of every
/// concrete firing. Empty when the program uses only the binary encoding.
fn statement_bridges(rules: &[ExistentialRule]) -> Vec<ExistentialRule> {
    let mut written = BTreeSet::new();
    let mut read = BTreeSet::new();
    let mut pairs = false;
    for rule in rules {
        for (atoms, binary) in [(&rule.head, &mut written), (&rule.body, &mut read)] {
            for atom in atoms {
                if is_statement_pair(&atom.predicate) {
                    pairs = true;
                } else {
                    binary.insert(atom.predicate.as_str());
                }
            }
        }
    }
    if !pairs {
        return Vec::new();
    }
    let subject = EvalTerm::var("?statement_subject");
    let object = EvalTerm::var("?statement_object");
    let binary = |predicate: &str| EvalAtom::positive(subject.clone(), predicate, object.clone());
    let projected = |predicate: &str| {
        vec![
            EvalAtom::positive(
                subject.clone(),
                SUBJECT_PREDICATE,
                EvalTerm::named(predicate),
            ),
            EvalAtom::positive(subject.clone(), SUBJECT_OBJECT, object.clone()),
            EvalAtom::positive(EvalTerm::named(predicate), PREDICATE_OBJECT, object.clone()),
        ]
    };
    let bridge = |name: String, body: Vec<EvalAtom>, head: Vec<EvalAtom>| ExistentialRule {
        numeric: Vec::new(),
        rule_iri: name,
        body,
        head,
        distinct: Vec::new(),
        witness_frontier: None,
        witness_policy: WitnessPolicy::FrontierSkolem,
    };
    let to_pairs = written.iter().map(|predicate| {
        bridge(
            format!("urn:gmeow:termination:bridge:pairs:{predicate}"),
            vec![binary(predicate)],
            projected(predicate),
        )
    });
    let to_binary = read.iter().map(|predicate| {
        bridge(
            format!("urn:gmeow:termination:bridge:binary:{predicate}"),
            projected(predicate),
            vec![binary(predicate)],
        )
    });
    to_pairs.chain(to_binary).collect()
}

/// The strongly connected component of every position in `adj`, by position.
fn position_components(
    adj: &std::collections::BTreeMap<Position, BTreeSet<Position>>,
) -> std::collections::BTreeMap<&Position, usize> {
    let nodes: BTreeSet<&Position> = adj
        .iter()
        .flat_map(|(from, to)| std::iter::once(from).chain(to))
        .collect();
    let index: std::collections::BTreeMap<&Position, usize> = nodes
        .iter()
        .enumerate()
        .map(|(index, node)| (*node, index))
        .collect();
    let rows: Vec<Vec<usize>> = nodes
        .iter()
        .map(|node| {
            adj.get(*node)
                .into_iter()
                .flatten()
                .map(|next| index[next])
                .collect()
        })
        .collect();
    let component = purrdf_core::graph::scc_component_index(&rows);
    index
        .into_iter()
        .map(|(node, position)| (node, component[position]))
        .collect()
}

// ── Joint-acyclicity support: null-flow `Move` sets over refined positions ──────────

/// Every refined position occurring anywhere in `rules` (body or head).  The universe
/// for conservative wildcard/const linkage in [`move_contains`].
fn all_program_positions(rules: &[ExistentialRule]) -> BTreeSet<Position> {
    let mut universe = BTreeSet::new();
    for r in rules {
        let vars: BTreeSet<String> = r.body_vars().into_iter().chain(r.head_vars()).collect();
        for v in &vars {
            universe.extend(refined_positions(&r.body, v));
            universe.extend(refined_positions(&r.head, v));
        }
    }
    universe
}

/// A frontier variable of an existential rule with its refined body positions.
type Frontier = (String, Vec<Position>);

/// The joint-acyclicity dependency structure of one program, built once: every
/// existential's `Move` set and every existential rule's frontier body positions.
struct JointGraph {
    /// Existential nodes: (rule index, existential variable).
    existentials: Vec<(usize, String)>,
    /// Per existential node, every refined position its null can occupy or be read
    /// at (see [`MoveIndex`]).
    moves: Vec<BTreeSet<Position>>,
    /// Per existential rule, each frontier variable with its non-empty refined body
    /// positions.
    consumers: Vec<(usize, Vec<Frontier>)>,
    /// Rule index → its existential node indices.
    owners: BTreeMap<usize, Vec<usize>>,
}

impl JointGraph {
    /// `None` when the program has no existential to certify.
    fn new(rules: &[ExistentialRule]) -> Option<Self> {
        let mut existentials: Vec<(usize, String)> = Vec::new();
        for (i, r) in rules.iter().enumerate() {
            for e in r.existentials() {
                existentials.push((i, e));
            }
        }
        if existentials.is_empty() {
            return None;
        }
        let index = MoveIndex::new(rules);
        let moves = existentials
            .iter()
            .map(|(i, e)| {
                let fresh: BTreeSet<String> = rules[*i].existentials().into_iter().collect();
                index.reach(refined_head_positions(&rules[*i].head, e, &fresh))
            })
            .collect();
        let consumers = rules
            .iter()
            .enumerate()
            .filter(|(_, rule)| rule.is_existential())
            .map(|(j, rule)| {
                let frontiers = rule
                    .frontier_vars()
                    .into_iter()
                    .map(|v| {
                        let body = refined_positions(&rule.body, &v);
                        (v, body)
                    })
                    .filter(|(_, body)| !body.is_empty())
                    .collect();
                (j, frontiers)
            })
            .collect();
        let mut owners: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (node, (rule, _)) in existentials.iter().enumerate() {
            owners.entry(*rule).or_default().push(node);
        }
        Some(Self {
            existentials,
            moves,
            consumers,
            owners,
        })
    }

    fn owned(&self, rule: usize) -> impl Iterator<Item = usize> + '_ {
        self.owners.get(&rule).into_iter().flatten().copied()
    }
}

/// The null-flow closure of a program as a Horn propagation network, so each `Move`
/// set is computed in time linear in the program (Dowling & Gallier, 1984) rather than
/// by re-scanning every flow until a fixpoint.
///
/// A flow — one copied variable of one rule — carries a null from all of its refined
/// body positions to its head positions. Each flow counts its uncovered body positions;
/// covering a position decrements the flows that read it, and a flow whose count
/// reaches zero fires once.
///
/// Across rules a written value reaches the read positions weak acyclicity joins it
/// to: the same position, the wildcard/constant subsumption of its `(predicate, slot)`
/// ([`add_wildcard_subsumption`]) and the statement-encoding links
/// ([`add_statement_links`]). Head positions carry [`ClassKey::Null`] where their
/// partner is a fresh null, so a null-keyed write feeds only wildcard reads. `Move` thus
/// over-approximates a null's reach exactly as far as the weak-acyclicity graph does,
/// never under — so a real existential cycle is never hidden.
struct MoveIndex {
    heads: Vec<Vec<Position>>,
    need: Vec<usize>,
    watch: BTreeMap<Position, Vec<usize>>,
    links: BTreeMap<Position, BTreeSet<Position>>,
}

impl MoveIndex {
    fn new(rules: &[ExistentialRule]) -> Self {
        let mut heads = Vec::new();
        let mut need = Vec::new();
        let mut watch: BTreeMap<Position, Vec<usize>> = BTreeMap::new();
        let mut written: BTreeSet<Position> = BTreeSet::new();
        let mut read: BTreeSet<Position> = BTreeSet::new();
        for rule in rules {
            let existentials: BTreeSet<String> = rule.existentials().into_iter().collect();
            for v in rule.head_vars() {
                written.extend(refined_head_positions(&rule.head, &v, &existentials));
            }
            for v in rule.body_vars() {
                read.extend(refined_positions(&rule.body, &v));
            }
            for v in rule.copied_vars() {
                let body: BTreeSet<Position> =
                    refined_positions(&rule.body, &v).into_iter().collect();
                if body.is_empty() {
                    continue;
                }
                let flow = heads.len();
                for position in &body {
                    watch.entry(position.clone()).or_default().push(flow);
                }
                need.push(body.len());
                heads.push(refined_head_positions(&rule.head, &v, &existentials));
            }
        }
        let mut links = BTreeMap::new();
        add_wildcard_subsumption(&mut links, &written, &read);
        add_statement_links(&mut links, &written, &read);
        // A flow here needs ALL of a variable's body positions, and a variable-predicate
        // atom also holds its subject in `subject-predicate[S|·]` and its object in
        // `predicate-object[O|·]`. Weak acyclicity needs one position per edge and
        // links only `subject-object`; a binary write reaches these too, at every
        // refinement.
        for source in written.iter().filter(|p| !is_statement_pair(&p.predicate)) {
            let pair = match source.slot {
                Slot::Subject => SUBJECT_PREDICATE,
                Slot::Object => PREDICATE_OBJECT,
            };
            let targets: Vec<Position> = read
                .iter()
                .filter(|r| r.predicate == pair && r.slot == source.slot)
                .cloned()
                .collect();
            if !targets.is_empty() {
                links
                    .entry(source.clone())
                    .or_insert_with(BTreeSet::new)
                    .extend(targets);
            }
        }
        Self {
            heads,
            need,
            watch,
            links,
        }
    }

    /// Every position a null first written at `start` can occupy or be read at.
    fn reach(&self, start: Vec<Position>) -> BTreeSet<Position> {
        let mut need = self.need.clone();
        let mut moved: BTreeSet<Position> = BTreeSet::new();
        let mut queue = start;
        while let Some(position) = queue.pop() {
            if !moved.insert(position.clone()) {
                continue;
            }
            for &flow in self.watch.get(&position).into_iter().flatten() {
                need[flow] -= 1;
                if need[flow] == 0 {
                    queue.extend(self.heads[flow].iter().cloned());
                }
            }
            queue.extend(self.links.get(&position).into_iter().flatten().cloned());
        }
        moved
    }
}

/// The strongly connected component of every node (Tarjan, 1972), iteratively, in
/// time linear in the graph. Two nodes share a component iff each reaches the other.
fn strongly_connected_components(edges: &[BTreeSet<usize>]) -> Vec<usize> {
    const UNVISITED: usize = usize::MAX;
    let n = edges.len();
    let mut index = vec![UNVISITED; n];
    let mut low = vec![0usize; n];
    let mut on_stack = vec![false; n];
    let mut component = vec![UNVISITED; n];
    let mut stack = Vec::new();
    let mut next = 0usize;
    let mut components = 0usize;
    for root in 0..n {
        if index[root] != UNVISITED {
            continue;
        }
        let mut frames: Vec<(usize, Vec<usize>)> =
            vec![(root, edges[root].iter().copied().collect())];
        index[root] = next;
        low[root] = next;
        next += 1;
        stack.push(root);
        on_stack[root] = true;
        while let Some((node, successors)) = frames.last_mut() {
            let node = *node;
            if let Some(successor) = successors.pop() {
                if index[successor] == UNVISITED {
                    index[successor] = next;
                    low[successor] = next;
                    next += 1;
                    stack.push(successor);
                    on_stack[successor] = true;
                    frames.push((successor, edges[successor].iter().copied().collect()));
                } else if on_stack[successor] {
                    low[node] = low[node].min(index[successor]);
                }
                continue;
            }
            frames.pop();
            if let Some((parent, _)) = frames.last() {
                low[*parent] = low[*parent].min(low[node]);
            }
            if low[node] == index[node] {
                while let Some(member) = stack.pop() {
                    on_stack[member] = false;
                    component[member] = components;
                    if member == node {
                        break;
                    }
                }
                components += 1;
            }
        }
    }
    component
}

/// Whether a dependency graph over `edges.len()` nodes is acyclic (a self-edge is a
/// cycle): Kahn's topological elimination, linear in the graph.
fn acyclic(edges: &[BTreeSet<usize>]) -> bool {
    let mut indegree = vec![0usize; edges.len()];
    for targets in edges {
        for &target in targets {
            indegree[target] += 1;
        }
    }
    let mut ready: Vec<usize> = (0..edges.len()).filter(|&n| indegree[n] == 0).collect();
    let mut removed = 0usize;
    while let Some(node) = ready.pop() {
        removed += 1;
        for &target in &edges[node] {
            indegree[target] -= 1;
            if indegree[target] == 0 {
                ready.push(target);
            }
        }
    }
    removed == edges.len()
}

/// Whether `node` lies on a cycle in the existential-dependency graph (reaches itself
/// over ≥1 edges; a self-edge therefore counts).
fn node_reaches_self(
    edges: &std::collections::BTreeMap<usize, BTreeSet<usize>>,
    node: usize,
) -> bool {
    let mut stack: Vec<usize> = edges.get(&node).into_iter().flatten().copied().collect();
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    while let Some(n) = stack.pop() {
        if n == node {
            return true;
        }
        if !seen.insert(n) {
            continue;
        }
        if let Some(succ) = edges.get(&n) {
            stack.extend(succ.iter().copied());
        }
    }
    false
}

/// Count native dependency edges and detect an MSA obstruction without rendering terms.
fn msa_dependency_summary(facts: &[Fact], predicate: &str) -> (usize, bool) {
    let mut dependency: std::collections::BTreeMap<purrdf::TermValue, BTreeSet<purrdf::TermValue>> =
        std::collections::BTreeMap::new();
    for fact in facts.iter().filter(|fact| fact.predicate == predicate) {
        dependency
            .entry(fact.subject.clone())
            .or_default()
            .insert(fact.object.clone());
    }
    let edges = dependency.values().map(BTreeSet::len).sum();
    let cyclic = dependency
        .keys()
        .any(|node| msa_null_reaches_self(&dependency, node));
    (edges, cyclic)
}

fn msa_null_reaches_self(
    dep: &std::collections::BTreeMap<purrdf::TermValue, BTreeSet<purrdf::TermValue>>,
    node: &purrdf::TermValue,
) -> bool {
    let mut stack: Vec<&purrdf::TermValue> = dep.get(node).into_iter().flatten().collect();
    let mut seen: BTreeSet<&purrdf::TermValue> = BTreeSet::new();
    while let Some(n) = stack.pop() {
        if n == node {
            return true;
        }
        if !seen.insert(n) {
            continue;
        }
        if let Some(succ) = dep.get(n) {
            stack.extend(succ.iter());
        }
    }
    false
}

// ── Super-weak-acyclicity support: the Skolemized place graph with unification ──────

/// A term in the super-weak-acyclicity analysis: a rule variable, a constant surface, or
/// a Skolem functional term `f_{rule,∃}(frontier…)` standing for an invented null.  The
/// functional structure is what lets the occurs-check refuse `f(x) = x`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SwaTerm {
    Var(String),
    Const(String),
    Skolem(String, Vec<SwaTerm>),
}

impl SwaTerm {
    /// Prefix every variable name (recursing through Skolem arguments) so a producer
    /// rule's variables and a consumer rule's variables live in disjoint scopes for one
    /// atom-pair unification.  Skolem function names already carry their rule IRI, so two
    /// distinct rules' nulls never share a function symbol.
    fn scoped(&self, tag: &str) -> SwaTerm {
        match self {
            SwaTerm::Var(v) => SwaTerm::Var(format!("{tag}{v}")),
            SwaTerm::Const(c) => SwaTerm::Const(c.clone()),
            SwaTerm::Skolem(f, args) => {
                SwaTerm::Skolem(f.clone(), args.iter().map(|a| a.scoped(tag)).collect())
            }
        }
    }
}

/// The Skolem-analysis view of an [`EvalTerm`]: existential head vars become Skolem
/// terms over the rule frontier; frontier vars stay variables; constants stay constants.
fn swa_term(
    t: &EvalTerm,
    rule_ordinal: usize,
    existentials: &BTreeSet<String>,
    frontier: &[SwaTerm],
) -> SwaTerm {
    match t {
        EvalTerm::Var(v) if existentials.contains(v) => {
            SwaTerm::Skolem(format!("{rule_ordinal}#{v}"), frontier.to_vec())
        }
        EvalTerm::Var(v) => SwaTerm::Var(v.clone()),
        EvalTerm::ConstNamed(iri) => SwaTerm::Const(format!("<{iri}>")),
        EvalTerm::ConstLit(t) => SwaTerm::Const(term_display(t)),
    }
}

/// Resolve `t` through the substitution to its current representative (walking variable
/// bindings).
fn swa_resolve(t: &SwaTerm, subst: &std::collections::BTreeMap<String, SwaTerm>) -> SwaTerm {
    let mut cur = t.clone();
    while let SwaTerm::Var(v) = &cur {
        match subst.get(v) {
            Some(next) => cur = next.clone(),
            None => break,
        }
    }
    cur
}

/// Occurs-check: does variable `v` occur inside `t` (after resolution)?  This is what
/// refuses `f(x) = x` — the heart of the unification precision.
fn swa_occurs(v: &str, t: &SwaTerm, subst: &std::collections::BTreeMap<String, SwaTerm>) -> bool {
    match swa_resolve(t, subst) {
        SwaTerm::Var(w) => w == v,
        SwaTerm::Const(_) => false,
        SwaTerm::Skolem(_, args) => args.iter().any(|a| swa_occurs(v, a, subst)),
    }
}

/// Most-general-unifier step for two terms under `subst`; returns `false` on clash.
fn swa_unify_term(
    a: &SwaTerm,
    b: &SwaTerm,
    subst: &mut std::collections::BTreeMap<String, SwaTerm>,
) -> bool {
    let a = swa_resolve(a, subst);
    let b = swa_resolve(b, subst);
    match (&a, &b) {
        (SwaTerm::Var(x), SwaTerm::Var(y)) if x == y => true,
        (SwaTerm::Var(x), other) | (other, SwaTerm::Var(x)) => {
            if swa_occurs(x, other, subst) {
                return false;
            }
            subst.insert(x.clone(), other.clone());
            true
        }
        (SwaTerm::Const(c1), SwaTerm::Const(c2)) => c1 == c2,
        (SwaTerm::Skolem(f1, a1), SwaTerm::Skolem(f2, a2)) => {
            f1 == f2
                && a1.len() == a2.len()
                && a1.iter().zip(a2).all(|(x, y)| swa_unify_term(x, y, subst))
        }
        _ => false,
    }
}

/// Whether the producer head atom (Skolemized, scoped `P!`) unifies with the consumer
/// body atom (scoped `C!`) — same predicate and a most-general unifier with occurs-check.
fn swa_atoms_unify(
    pred_p: &str,
    subj_p: &SwaTerm,
    obj_p: &SwaTerm,
    pred_c: &str,
    subj_c: &SwaTerm,
    obj_c: &SwaTerm,
) -> bool {
    if pred_p != pred_c {
        return false;
    }
    let mut subst = std::collections::BTreeMap::new();
    // Terms arrive PRE-SCOPED by role (`build_swa_place_graph` scopes producer heads `P!`
    // and consumer bodies `C!`), so the producer/consumer variable scopes are already
    // disjoint here — no per-attempt re-scoping.
    swa_unify_term(subj_p, subj_c, &mut subst) && swa_unify_term(obj_p, obj_c, &mut subst)
}

/// One (predicate, subject, object) atom in the Skolem-analysis view, tagged with the
/// place ids of its two slots for wiring the flow graph.
struct SwaAtom {
    predicate: String,
    subject: SwaTerm,
    object: SwaTerm,
    subject_place: usize,
    object_place: usize,
}

/// Build the Skolemized place graph.  Returns `(place_count, flow_edges, existential_out)`
/// where an edge `p → q` means a value at place `p` can flow to place `q`, and
/// `existential_out` are the head places holding an invented null.  SWA holds iff no
/// existential output place lies on a cycle.
fn build_swa_place_graph(
    rules: &[ExistentialRule],
) -> (
    usize,
    std::collections::BTreeMap<usize, BTreeSet<usize>>,
    Vec<usize>,
) {
    let mut next_place = 0usize;
    let mut edges: std::collections::BTreeMap<usize, BTreeSet<usize>> =
        std::collections::BTreeMap::new();
    let mut existential_out: Vec<usize> = Vec::new();
    // Per-rule Skolem-view atoms, split into body and head, for the cross-rule pass.
    let mut body_atoms: Vec<Vec<SwaAtom>> = Vec::with_capacity(rules.len());
    let mut head_atoms: Vec<Vec<SwaAtom>> = Vec::with_capacity(rules.len());

    for (rule_ordinal, rule) in rules.iter().enumerate() {
        let existentials: BTreeSet<String> = rule.existentials().into_iter().collect();
        let frontier: Vec<SwaTerm> = rule.frontier_vars().into_iter().map(SwaTerm::Var).collect();
        let frontier_set: BTreeSet<String> = rule.frontier_vars().into_iter().collect();
        // Variable → (body places, head places) for within-rule frontier flow.
        let mut var_body: std::collections::BTreeMap<String, Vec<usize>> =
            std::collections::BTreeMap::new();
        let mut var_head: std::collections::BTreeMap<String, Vec<usize>> =
            std::collections::BTreeMap::new();
        let mut frontier_body_places: Vec<usize> = Vec::new();

        let mut mk_atoms = |atoms: &[EvalAtom], is_head: bool| -> Vec<SwaAtom> {
            let mut out = Vec::with_capacity(atoms.len());
            for atom in atoms {
                let subj = swa_term(&atom.subject, rule_ordinal, &existentials, &frontier);
                let obj = swa_term(&atom.object, rule_ordinal, &existentials, &frontier);
                let sp = next_place;
                let op = next_place + 1;
                next_place += 2;
                for (term, place) in [(&subj, sp), (&obj, op)] {
                    match term {
                        SwaTerm::Var(v) => {
                            if is_head {
                                var_head.entry(v.clone()).or_default().push(place);
                            } else {
                                var_body.entry(v.clone()).or_default().push(place);
                                if frontier_set.contains(v) {
                                    frontier_body_places.push(place);
                                }
                            }
                        }
                        SwaTerm::Skolem(..) if is_head => existential_out.push(place),
                        _ => {}
                    }
                }
                // Pre-scope the stored terms by role ONCE (producer heads `P!`, consumer
                // bodies `C!`) so cross-rule unification never re-scopes per attempt. The
                // within-rule frontier flow above keys on the UNSCOPED `subj`/`obj`, so it
                // is unaffected.
                let tag = if is_head { "P!" } else { "C!" };
                out.push(SwaAtom {
                    predicate: atom.predicate.clone(),
                    subject: subj.scoped(tag),
                    object: obj.scoped(tag),
                    subject_place: sp,
                    object_place: op,
                });
            }
            out
        };

        let b = mk_atoms(&rule.body, false);
        let h = mk_atoms(&rule.head, true);

        // Within-rule frontier flow: a frontier variable carries its body value to its
        // head occurrences.
        for (v, body_places) in &var_body {
            if let Some(head_places) = var_head.get(v) {
                for &bp in body_places {
                    for &hp in head_places {
                        edges.entry(bp).or_default().insert(hp);
                    }
                }
            }
        }
        // Special flow: every frontier body place feeds every existential head place this
        // rule introduces (the fresh null depends on the frontier binding).
        let rule_existential_head_places: Vec<usize> = h
            .iter()
            .flat_map(|a| {
                let mut v = Vec::new();
                if matches!(a.subject, SwaTerm::Skolem(..)) {
                    v.push(a.subject_place);
                }
                if matches!(a.object, SwaTerm::Skolem(..)) {
                    v.push(a.object_place);
                }
                v
            })
            .collect();
        for &bp in &frontier_body_places {
            for &ep in &rule_existential_head_places {
                edges.entry(bp).or_default().insert(ep);
            }
        }

        body_atoms.push(b);
        head_atoms.push(h);
    }

    // Cross-rule flow: a producer head atom feeds a consumer body atom only when the
    // Skolemized atoms unify (MGU with occurs-check).  Group consumer body atoms by
    // predicate so each producer only probes same-predicate candidates — swa_atoms_unify
    // rejects a predicate mismatch immediately anyway, so this is O(H·B) → O(H·B_p) with
    // identical edges (edges is a set, so candidate order is irrelevant to the result).
    let mut body_by_pred: std::collections::BTreeMap<&str, Vec<&SwaAtom>> =
        std::collections::BTreeMap::new();
    for consumer in &body_atoms {
        for b in consumer {
            body_by_pred
                .entry(b.predicate.as_str())
                .or_default()
                .push(b);
        }
    }
    for producer in &head_atoms {
        for a in producer {
            let Some(candidates) = body_by_pred.get(a.predicate.as_str()) else {
                continue;
            };
            for b in candidates {
                if swa_atoms_unify(
                    &a.predicate,
                    &a.subject,
                    &a.object,
                    &b.predicate,
                    &b.subject,
                    &b.object,
                ) {
                    edges
                        .entry(a.subject_place)
                        .or_default()
                        .insert(b.subject_place);
                    edges
                        .entry(a.object_place)
                        .or_default()
                        .insert(b.object_place);
                }
            }
        }
    }

    (next_place, edges, existential_out)
}

#[path = "chase.tests.rs"]
#[cfg(test)]
mod tests;

/// Whether `rule` is an exact positive Datalog rule for the restricted-joint-acyclicity
/// closure: it mints nothing (no existential witness, no n-ary reifier node), and carries
/// no inequality guard, numeric constraint or negated atom. Dropping such a condition
/// would over-derive and could block an edge the chase fires, so those rules are left
/// out of the closure entirely instead.
fn rja_exact_datalog(rule: &ExistentialRule) -> bool {
    !rule.is_existential()
        && rule.numeric.is_empty()
        && rule.distinct.is_empty()
        && rule.body.iter().all(|atom| !atom.negated)
        && PreparedChaseRule::new(rule.clone()).is_ok_and(|prepared| !prepared.mints())
}

/// Whether `atom` types its subject Thing, in either declared spelling. A native
/// minimum family reads an `onClass` of Thing as the universal resource class: it
/// emits no such typing and its existing-witness probe accepts any successor.
fn universal_typing(atom: &EvalAtom) -> bool {
    const INSTANCE: [&str; 2] = [
        "http://www.w3.org/1999/02/22-rdf-syntax-ns#type",
        "https://blackcatinformatics.ca/logic/instanceOf",
    ];
    const THING: [&str; 2] = [
        "http://www.w3.org/2002/07/owl#Thing",
        "https://blackcatinformatics.ca/logic/Thing",
    ];
    INSTANCE.contains(&atom.predicate.as_str())
        && matches!(&atom.object,
            EvalTerm::ConstNamed(iri) | EvalTerm::ConstLit(purrdf::TermValue::Iri(iri))
                if THING.contains(&iri.as_str()))
}

/// The exact Datalog rules ([`rja_exact_datalog`]) of a program, indexed by the
/// predicates their bodies read, so a closure over a small premise visits only the
/// rules it can fire.
struct RjaDatalog<'a> {
    semantics: crate::native_semantics::SemanticVocabulary,
    rules: Vec<&'a ExistentialRule>,
    reads: Vec<BTreeSet<&'a str>>,
    writes: Vec<BTreeSet<&'a str>>,
    by_predicate: BTreeMap<&'a str, Vec<usize>>,
    /// Rules with an empty body, which fire on any premise.
    unconditional: Vec<usize>,
    /// [`Self::derivable`] per seed predicate set.
    derivable: std::cell::RefCell<BTreeMap<BTreeSet<String>, std::rc::Rc<BTreeSet<String>>>>,
}

impl<'a> RjaDatalog<'a> {
    fn new(
        rules: &'a [ExistentialRule],
        semantics: crate::native_semantics::SemanticVocabulary,
    ) -> Self {
        let rules: Vec<_> = rules
            .iter()
            .filter(|rule| rja_exact_datalog(rule))
            .collect();
        let reads: Vec<BTreeSet<&str>> = rules
            .iter()
            .map(|rule| {
                rule.body
                    .iter()
                    .map(|atom| atom.predicate.as_str())
                    .collect()
            })
            .collect();
        let writes = rules
            .iter()
            .map(|rule| {
                rule.head
                    .iter()
                    .map(|atom| atom.predicate.as_str())
                    .collect()
            })
            .collect();
        let mut by_predicate: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        let mut unconditional = Vec::new();
        for (index, predicates) in reads.iter().enumerate() {
            if predicates.is_empty() {
                unconditional.push(index);
            }
            for predicate in predicates {
                by_predicate.entry(predicate).or_default().push(index);
            }
        }
        Self {
            semantics,
            rules,
            reads,
            writes,
            by_predicate,
            unconditional,
            derivable: std::cell::RefCell::default(),
        }
    }

    /// The rules whose every body predicate is `present` and that read a predicate
    /// in `fresh`. The first round passes every present predicate as fresh and also
    /// fires the unconditional rules; later rounds pass only the predicates that just
    /// gained facts, since no other rule can derive anything new.
    fn candidates(
        &self,
        present: &BTreeSet<String>,
        fresh: &BTreeSet<String>,
        first: bool,
    ) -> Vec<&'a ExistentialRule> {
        let ready = |index: &usize| self.reads[*index].iter().all(|p| present.contains(*p));
        let indices: BTreeSet<usize> = fresh
            .iter()
            .filter_map(|predicate| self.by_predicate.get(predicate.as_str()))
            .flatten()
            .chain(first.then_some(&self.unconditional).into_iter().flatten())
            .copied()
            .filter(ready)
            .collect();
        indices.into_iter().map(|index| self.rules[index]).collect()
    }

    /// Every predicate the rules can derive from facts over `seed`, ignoring joins:
    /// a rule contributes its head predicates once all its body predicates are
    /// derivable. A necessary condition for any closure over such facts, computed by
    /// counter propagation once per distinct seed.
    fn derivable(&self, seed: &BTreeSet<String>) -> std::rc::Rc<BTreeSet<String>> {
        if let Some(known) = self.derivable.borrow().get(seed) {
            return std::rc::Rc::clone(known);
        }
        let mut need: Vec<usize> = self.reads.iter().map(BTreeSet::len).collect();
        let mut known: BTreeSet<String> = BTreeSet::new();
        let mut queue: Vec<String> = seed.iter().cloned().collect();
        for &index in &self.unconditional {
            queue.extend(self.writes[index].iter().map(|p| (*p).to_owned()));
        }
        while let Some(predicate) = queue.pop() {
            if !known.insert(predicate.clone()) {
                continue;
            }
            for &index in self
                .by_predicate
                .get(predicate.as_str())
                .into_iter()
                .flatten()
            {
                need[index] -= 1;
                if need[index] == 0 {
                    queue.extend(self.writes[index].iter().map(|p| (*p).to_owned()));
                }
            }
        }
        let known = std::rc::Rc::new(known);
        self.derivable
            .borrow_mut()
            .insert(seed.clone(), std::rc::Rc::clone(&known));
        known
    }
}

/// Condition (b) of restricted joint acyclicity: whether the Datalog closure of
/// `ρ_w`'s body (renamed apart), `ρ_v`'s head with `null` identified with `ρ_w`'s
/// `frontier`, and `ρ_v`'s body, all frozen to distinct constants, already satisfies
/// `ρ_w`'s head with its existentials free. Any evaluation failure answers `false`
/// (not blocked), which keeps the edge.
fn rja_trigger_blocked(
    producer: &ExistentialRule,
    null: &str,
    consumer: &ExistentialRule,
    frontier: &str,
    datalog: &RjaDatalog<'_>,
    universal_filler: bool,
) -> bool {
    const FROZEN: &str = "https://blackcatinformatics.ca/gmeow/termination/rja";
    let frozen = |side: &str, name: &str| {
        purrdf::TermValue::iri(format!("{FROZEN}/{side}/{}", name.trim_start_matches('?')))
    };
    let value = |term: &EvalTerm,
                 side: &str,
                 rename: &dyn Fn(&str) -> Option<purrdf::TermValue>| {
        match term {
            EvalTerm::Var(name) => rename(name).unwrap_or_else(|| frozen(side, name)),
            EvalTerm::ConstNamed(iri) => purrdf::TermValue::iri(iri),
            EvalTerm::ConstLit(literal) => literal.clone(),
        }
    };
    let none = |_: &str| None;
    let identify = |name: &str| (name == null).then(|| frozen("w", frontier));
    let mut facts: Vec<Fact> = Vec::new();
    let mut push =
        |atom: &EvalAtom, side: &str, rename: &dyn Fn(&str) -> Option<purrdf::TermValue>| {
            if !atom.negated {
                facts.push(Fact {
                    subject: value(&atom.subject, side, rename),
                    predicate: atom.predicate.clone(),
                    object: value(&atom.object, side, rename),
                });
            }
        };
    // A marker constant may match either stored spelling. Its exact value is
    // not guaranteed by that body match: omit the assumption instead of letting
    // unrelated data joins read one arbitrarily chosen spelling as a fact.
    let guaranteed_body = |atom: &&EvalAtom| match &atom.object {
        EvalTerm::ConstNamed(iri) | EvalTerm::ConstLit(purrdf::TermValue::Iri(iri)) => datalog
            .semantics
            .alternate_marker(&atom.predicate, iri)
            .is_none(),
        _ => true,
    };
    for atom in consumer.body.iter().filter(guaranteed_body) {
        push(atom, "w", &none);
    }
    // A Thing typing is a fact the chase need not emit (a minimum family with a Thing
    // filler emits none), so leaving it out keeps the premise an under-approximation.
    for atom in producer.head.iter().filter(|atom| !universal_typing(atom)) {
        push(atom, "v", &identify);
    }
    for atom in producer.body.iter().filter(guaranteed_body) {
        push(atom, "v", &none);
    }
    let mut rel = RelationStore::new();
    let mut seen: BTreeSet<FactKey> = BTreeSet::new();
    let mut present: BTreeSet<String> = BTreeSet::new();
    for fact in facts {
        if seen.insert(fact.key()) {
            rel.insert(&fact.predicate, &fact.subject, &fact.object);
            present.insert(fact.predicate);
        }
    }
    let empty = Solution {
        bindings: Vec::new(),
        source_facts: Vec::new(),
    };
    // The frozen premise is finite and the rules invent nothing, so this terminates.
    // A rule re-runs only when one of its body predicates gained facts, and only once
    // every body predicate is present: the premise is a handful of facts, so almost
    // no rule of a large program can ever match it.
    // Blocking needs every consumer head predicate; if even the join-free predicate
    // closure of the premise misses one, no Datalog closure can supply it.
    let derivable = datalog.derivable(&present);
    if !consumer
        .head
        .iter()
        .all(|atom| derivable.contains(&atom.predicate))
    {
        tracing::debug!(
            target: "termination_certificate",
            producer = producer.rule_iri.as_str(),
            consumer = consumer.rule_iri.as_str(),
            premise = ?present,
            missing = ?consumer
                .head
                .iter()
                .map(|atom| atom.predicate.as_str())
                .filter(|p| !derivable.contains(*p))
                .collect::<Vec<_>>(),
            "restricted trigger cannot derive the consumer head predicates"
        );
        return false;
    }
    let mut fresh = present.clone();
    let mut first = true;
    loop {
        let mut derived = Vec::new();
        for rule in datalog.candidates(&present, &fresh, first) {
            let walked = join::walk(
                &rule.body,
                &rel,
                &empty,
                &join::Policy {
                    max_matches: usize::MAX,
                    distinct: &[],
                    retain_sources: false,
                },
                |solution| {
                    for head in &rule.head {
                        let ground = |term: &EvalTerm| match term {
                            EvalTerm::Var(name) => solution.get(name).cloned(),
                            EvalTerm::ConstNamed(iri) => Some(purrdf::TermValue::iri(iri)),
                            EvalTerm::ConstLit(literal) => Some(literal.clone()),
                        };
                        if let (Some(subject), Some(object)) =
                            (ground(&head.subject), ground(&head.object))
                        {
                            derived.push(Fact {
                                subject,
                                predicate: head.predicate.clone(),
                                object,
                            });
                        }
                    }
                    Ok(true)
                },
            );
            if walked.is_err() {
                return false;
            }
        }
        let mut grown = BTreeSet::new();
        for fact in derived {
            if seen.insert(fact.key()) {
                rel.insert(&fact.predicate, &fact.subject, &fact.object);
                grown.insert(fact.predicate);
            }
        }
        if grown.is_empty() {
            break;
        }
        present.extend(grown.iter().cloned());
        fresh = grown;
        first = false;
    }
    let existential: BTreeSet<String> = consumer.existentials().into_iter().collect();
    let freeze_universal = |term: &EvalTerm| match term {
        EvalTerm::Var(name) if !existential.contains(name) => EvalTerm::ConstLit(frozen("w", name)),
        term => term.clone(),
    };
    let head: Vec<EvalAtom> = consumer
        .head
        .iter()
        .filter(|atom| !(universal_filler && universal_typing(atom)))
        .map(|atom| EvalAtom {
            subject: freeze_universal(&atom.subject),
            predicate: atom.predicate.clone(),
            object: freeze_universal(&atom.object),
            negated: false,
        })
        .collect();
    let mut satisfied = false;
    // Universal variables were frozen in the head atoms; retain their bindings
    // too so guards comparing a frontier with an existential see both operands.
    let frozen_bindings = Solution {
        bindings: consumer
            .body_vars()
            .into_iter()
            .map(|name| {
                let value = frozen("w", &name);
                (name, value)
            })
            .collect(),
        source_facts: Vec::new(),
    };
    let walked = join::walk(
        &head,
        &rel,
        &frozen_bindings,
        &join::Policy {
            max_matches: usize::MAX,
            distinct: &consumer.distinct,
            retain_sources: false,
        },
        |candidate| {
            if distinct_pairs_satisfied(&consumer.distinct, &candidate)? {
                satisfied = true;
                return Ok(false);
            }
            Ok(true)
        },
    );
    if !satisfied {
        tracing::debug!(
            target: "termination_certificate",
            producer = producer.rule_iri.as_str(),
            consumer = consumer.rule_iri.as_str(),
            closure = ?rel_debug(&seen),
            head = ?head,
            "restricted trigger closure misses the consumer head"
        );
    }
    walked.is_ok() && satisfied
}

fn rel_debug(seen: &BTreeSet<FactKey>) -> Vec<String> {
    seen.iter().take(60).map(|key| format!("{key:?}")).collect()
}
