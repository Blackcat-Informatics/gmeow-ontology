// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The relational-core lowering lane (`logic:RelationalCore`) — the engine-agnostic,
//! oxigraph-free Datalog±-with-stratified-negation waist between the typed logic IR and
//! the physical execution engines.
//!
//! # What this lowers
//!
//! This lane lowers a [`LogicProgram`]'s unscoped positive-head Horn rules and
//! binary ground axioms into a first-class dialect ([`RelationalCoreProgram`]).
//! Unsupported scope, negative heads and aggregation remain explicit residue;
//! the preservation claim is exact only for the admitted fragment.
//!
//! # Why the legalization / residue mechanism exists even when the residue is empty
//!
//! A lowering is a **total function** into `⟨ legal output ⊕ flagged residue ⟩`
//! (`slices/grounding/logic/design/LOGIC-IR.md` § IR commitments — "Lowering is legalization").
//! Any rule or axiom outside the binary-Horn fragment is **carried as flagged unsupported
//! residue** ([`RcResidue`]), never silently dropped, and the preservation claim drops to
//! `{sound-under}` naming what was carried. The original logic program remains
//! the authority for source contracts that this flat dialect cannot represent.
//!
//! The full-FOL Formula AST lowering plugs into THIS SAME lane. Its Horn-expressible
//! fragment produces the same binary [`RcRule`]s. **Fixed-arity n-ary predication** is
//! evaluable here too: at the lowering boundary a fixed-arity atom `Rel(a₀…aₙ)` is
//! **reified** into a conjunction of binary atoms over one reifier node —
//! `logic:instanceOf(R, Rel) ∧ logic:naryArg0(R, a₀) ∧ …` — so the relational core stays
//! **binary after reification**. A body atom binds a fresh reifier variable; a head atom
//! derives a new tuple over an existential reifier (carried in [`RcRule::head_conjuncts`]),
//! whose node the restricted chase mints by content identity. Positive existential
//! conjunctions `B(x) → ∃z. H(x,z)` share one dependency and one witness scope, with
//! capture-avoiding lexical binders. Termination is a separate native admission. What exceeds
//! the fragment (a disjunctive or negative head, further quantifier alternation, a
//! compound function term, an unbounded sequence marker, or a universal head variable
//! the body does not bind) is fed through
//! [`RelationalCoreProgram::push_residue`], so the carrier, the named-graph projection, and
//! the typed handle never change shape.
//!
//! # Dual carriage
//!
//! The dialect is carried BOTH as a typed handle payload (`Arc<RelationalCoreProgram>`)
//! and as a deterministic, byte-stable RDF projection into the `graph/relational-core`
//! named graph ([`project_relational_core`]); [`parse_relational_core`] is the inverse a
//! cache publication uses to validate the typed payload against its backing graph. The two faces
//! share one content identity ([`RelationalCoreProgram::content_key`]).

use std::collections::{BTreeMap, BTreeSet};

use gmeow_errors::Diag;
#[cfg(test)]
use purrdf::RdfLiteral;
use purrdf_hash::Domain;

use crate::graphutil::sha256_12;
use crate::ir::{
    ConstraintIr, Formula, LOGIC_NAMESPACE, LogicAxiom, LogicProgram, LogicRule, PreservationKind,
    Term, TermKindPredicate,
};

mod cbor;
pub mod formula_analysis;
mod json;
pub use json::read_signed_atom;

const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";

/// Reserved transient predicates for compiler-owned existential satisfaction rows.
/// Authored facts and rules may not populate this namespace.
pub const CONSTRAINT_SUPPORT_NAMESPACE: &str = "urn:gmeow:private:constraint-satisfied:";

/// Frozen domain of the framed source-law, position and typed satisfaction pattern.
const CONSTRAINT_SATISFACTION_DOMAIN: Domain = Domain::new(b"constraint-satisfaction-v1");

/// Whether an atom occupies the head or a body position of the clause being
/// lowered. n-ary reification differs by position: a body n-ary atom binds a fresh
/// join variable over its reified conjunction, whereas a head n-ary atom *derives*
/// a new tuple and needs a content-addressed existential reifier witness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AtomPosition {
    Head,
    Body,
}

/// The HiLog-reflection typing predicate: `logic:instanceOf(R, Rel)` types a
/// reified n-ary tuple `R` by its relation individual `Rel` (see the reified n-ary
/// vocabulary in the `logic:` module). Reused rather than `rdf:type` so the object
/// level stays first-order and the certifier treats it as an ordinary binary atom.
fn instance_of_iri() -> String {
    format!("{LOGIC_NAMESPACE}instanceOf")
}

/// The flat positional predicate `logic:naryArg{i}(R, aᵢ)` carrying argument `i` of
/// a reified n-ary tuple.
fn nary_arg_iri(i: usize) -> String {
    format!("{LOGIC_NAMESPACE}naryArg{i}")
}

// ── Vocabulary IRIs (the queryable `logic:` surface of the projection) ──────────

/// The singleton subject describing the whole lowered program.
fn program_iri() -> String {
    format!("{LOGIC_NAMESPACE}relational-core/program")
}
fn iri(local: &str) -> String {
    format!("{LOGIC_NAMESPACE}{local}")
}
fn class_program() -> String {
    format!("{LOGIC_NAMESPACE}RelationalCoreProgram")
}
fn class_fact() -> String {
    format!("{LOGIC_NAMESPACE}RelationalCoreFact")
}
fn class_rule() -> String {
    format!("{LOGIC_NAMESPACE}RelationalCoreRule")
}
fn class_atom() -> String {
    format!("{LOGIC_NAMESPACE}RelationalCoreAtom")
}
fn p_has_preservation() -> String {
    format!("{LOGIC_NAMESPACE}hasPreservation")
}
fn p_lossy_drop() -> String {
    format!("{LOGIC_NAMESPACE}lossyDrop")
}
fn p_has_fact() -> String {
    format!("{LOGIC_NAMESPACE}hasFact")
}
fn p_has_rule() -> String {
    format!("{LOGIC_NAMESPACE}hasRule")
}
fn p_rc_subject() -> String {
    format!("{LOGIC_NAMESPACE}rcSubject")
}
fn p_rc_predicate() -> String {
    format!("{LOGIC_NAMESPACE}rcPredicate")
}
fn p_rc_object() -> String {
    format!("{LOGIC_NAMESPACE}rcObject")
}
fn p_rc_negated() -> String {
    format!("{LOGIC_NAMESPACE}rcNegated")
}
fn p_rc_head() -> String {
    format!("{LOGIC_NAMESPACE}rcHead")
}
fn p_rc_head_conjunct() -> String {
    format!("{LOGIC_NAMESPACE}rcHeadConjunct")
}
fn p_rc_body() -> String {
    format!("{LOGIC_NAMESPACE}rcBody")
}
fn p_rc_index() -> String {
    format!("{LOGIC_NAMESPACE}rcIndex")
}
fn p_rc_distinct() -> String {
    format!("{LOGIC_NAMESPACE}rcDistinct")
}
fn p_rc_distinct_left() -> String {
    format!("{LOGIC_NAMESPACE}rcDistinctLeft")
}
fn p_rc_distinct_right() -> String {
    format!("{LOGIC_NAMESPACE}rcDistinctRight")
}
fn p_source_iri() -> String {
    format!("{LOGIC_NAMESPACE}sourceIri")
}

// --------------------------------------------------------------------------- //
// The dialect
// --------------------------------------------------------------------------- //

pub use crate::ir::AtomicTerm as RcTerm;

/// A binary relational-core atom (`subject predicate object`), optionally negated
/// (stratified negation-as-failure in a rule body).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct RcAtom {
    /// The subject term.
    pub subject: RcTerm,
    /// The predicate IRI.
    pub predicate: String,
    /// The object term.
    pub object: RcTerm,
    /// Atom sign. In a rule body this denotes NAF; signed facts retain explicit negation.
    /// Head admissibility is checked by the lowering and execution boundaries.
    pub negated: bool,
}

impl RcAtom {
    /// A deterministic content key for this atom (subject · predicate · object · negated),
    /// used by the projection, the parse inverse, and the engine adapter's rule-IRI minting.
    pub fn key(&self) -> String {
        identity::frame(
            "A",
            [
                self.subject.key(),
                self.predicate.clone(),
                self.object.key(),
                self.negated.to_string(),
            ],
        )
    }
}

/// A relational-core Horn rule: a single head atom derived from a conjunctive body of
/// atoms (positive or NAF-negated) plus inequality `!=` guards.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct RcRule {
    /// The derived head atom.
    pub head: RcAtom,
    /// Additional atoms in the SAME head conjunction. Variables absent from the body
    /// are existential witnesses shared across this entire conjunction. This includes
    /// both authored positive existential heads and reified fixed-arity tuples.
    pub head_conjuncts: Vec<RcAtom>,
    /// The body atoms in their recorded evaluation order.
    pub body: Vec<RcAtom>,
    /// Explicit finite RDF numeric relations in a validated binding schedule.
    pub numeric: Vec<RcNumeric>,
    /// Inequality guards (each pair internally sorted, the set sorted).
    pub distinct_pairs: Vec<(String, String)>,
}

mod head;
mod identity;
pub mod numeric;
pub use numeric::{NumericOperator, RcNumeric};
mod projection;
#[cfg(test)]
mod projection_tests;
mod reader;
mod term;

pub use projection::{project_relational_core, project_relational_core_dataset};
pub use reader::parse_relational_core;

impl RcRule {
    /// Whether this dependency invents a witness rather than merely copying body values.
    /// A single binary head can be existential; conjunction length is not an admission test.
    pub fn has_existential_head(&self) -> bool {
        let mut bound = body_bound_vars(&self.body);
        bound.extend(
            self.numeric
                .iter()
                .filter_map(RcNumeric::output_var)
                .map(str::to_owned),
        );
        std::iter::once(&self.head)
            .chain(&self.head_conjuncts)
            .flat_map(|atom| [&atom.subject, &atom.object])
            .any(|term| matches!(term, RcTerm::Var(name) if !bound.contains(name)))
    }

    /// A deterministic content key for this rule (head · body atoms · distinct guards),
    /// used by the projection, the parse inverse, and the engine adapter's rule-IRI minting.
    pub fn key(&self) -> String {
        let head = identity::frame(
            "H",
            std::iter::once(&self.head)
                .chain(&self.head_conjuncts)
                .map(RcAtom::key),
        );
        let body = identity::frame("B", self.body.iter().map(RcAtom::key));
        let distinct = identity::frame(
            "D",
            self.distinct_pairs
                .iter()
                .map(|(a, b)| identity::frame("P", [a.as_str(), b.as_str()])),
        );
        if self.numeric.is_empty() {
            return identity::frame("R", [head, body, distinct]);
        }
        let numeric = identity::frame("N", self.numeric.iter().map(RcNumeric::key));
        identity::frame("R", [head, body, distinct, numeric])
    }
}

/// One flagged unsupported residue entry: a construct outside the binary-Horn fragment,
/// carried with the reason it could not be legalized (never silently dropped).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct RcResidue {
    /// A stable, human-readable description of the carried-and-flagged construct.
    pub reason: String,
}

/// The lowered relational-core dialect: ground facts, Horn rules, and the honest
/// preservation claim (`{exact}` when the residue is empty, else `{sound-under}`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RelationalCoreProgram {
    /// Ground binary facts (the program's ground axioms).
    pub facts: Vec<RcAtom>,
    /// Horn rules in canonical order.
    pub rules: Vec<RcRule>,
    /// Flagged unsupported residue, sorted and deduplicated.
    pub residue: Vec<RcResidue>,
    /// The source-graph IRI of the program this was lowered from (provenance).
    pub source_iri: Option<String>,
}

impl RelationalCoreProgram {
    /// Carry a construct that fell outside the binary-Horn fragment as flagged residue
    /// (the legalization floor). This is the seam the full-FOL formula lowering will
    /// call for every non-Horn formula it cannot evaluate.
    pub fn push_residue(&mut self, reason: impl Into<String>) {
        self.residue.push(RcResidue {
            reason: reason.into(),
        });
    }

    /// The honest preservation kind: [`PreservationKind::Exact`] when nothing was
    /// carried as residue, else [`PreservationKind::SoundUnder`] — a lane that drops a
    /// derivation it cannot evaluate is a sound *under*-approximation, never a false
    /// `{exact}`.
    pub fn preservation(&self) -> PreservationKind {
        if self.residue.is_empty() {
            PreservationKind::Exact
        } else {
            PreservationKind::SoundUnder
        }
    }

    /// A deterministic identity for the complete lowered program. Native RDF
    /// canonicalization observes shared blank structure across facts and rules,
    /// fact polarity, complete literal values, residue and source provenance.
    ///
    /// # Errors
    /// Refuses malformed native terms or canonicalization exhaustion. There is
    /// no alternate key algorithm, rendering/parsing fallback, or partial key.
    pub fn content_key(&self) -> gmeow_errors::Result<String> {
        identity::program_key(self)
    }

    /// Complete projection identity, invariant under blank relabeling but sensitive
    /// to recorded body order and multiplicity. Cache binding uses this stricter
    /// identity; semantic reasoning may still identify reordered conjunctions.
    pub fn projection_key(&self) -> gmeow_errors::Result<String> {
        identity::projection_key(self)
    }
}

// --------------------------------------------------------------------------- //
// Lowering: LogicProgram → RelationalCoreProgram
// --------------------------------------------------------------------------- //

/// Lower a [`LogicProgram`]'s ground axioms and Horn `rules` into the relational core,
/// partial-converting anything outside the binary-Horn fragment to flagged unsupported
/// residue.
///
/// Unscoped positive-head Horn rules lower exactly. Context-bearing statements,
/// negative heads and unsupported aggregation remain explicit, source-identified
/// residue; they must never be strengthened into global positive assertions.
pub fn lower_program(program: &LogicProgram) -> RelationalCoreProgram {
    let mut facts: Vec<RcAtom> = Vec::new();
    let mut rules: Vec<RcRule> = Vec::new();
    let mut residue: BTreeSet<String> = BTreeSet::new();

    for axiom in &program.axioms {
        match lower_axiom(axiom) {
            Ok(atom) => facts.push(atom),
            Err(reason) => {
                residue.insert(reason.message().to_owned());
            }
        }
    }
    for rule in &program.rules {
        match lower_rule(rule) {
            Ok(rc) => rules.push(rc),
            Err(reason) => {
                residue.insert(reason.message().to_owned());
            }
        }
    }

    finalize(facts, rules, residue, program.source_iri.clone())
}

/// Lower a program AND fold in extra flagged residue from a richer (e.g. full-FOL)
/// lowering whose non-Horn formulas were carried-and-flagged. This is the exact seam
/// the formula AST will feed: the Horn fragment lowers via [`lower_program`], the rest
/// arrives here as `extra_residue`, and the preservation claim drops to `{sound-under}`.
pub fn lower_with_residue<I, S>(program: &LogicProgram, extra_residue: I) -> RelationalCoreProgram
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut lowered = lower_program(program);
    for r in extra_residue {
        lowered.push_residue(r);
    }
    // Re-canonicalize the residue (sorted + deduplicated).
    let set: BTreeSet<String> = lowered.residue.into_iter().map(|r| r.reason).collect();
    lowered.residue = set.into_iter().map(|reason| RcResidue { reason }).collect();
    lowered
}

fn finalize(
    mut facts: Vec<RcAtom>,
    mut rules: Vec<RcRule>,
    residue: BTreeSet<String>,
    source_iri: Option<String>,
) -> RelationalCoreProgram {
    facts.sort();
    facts.dedup();
    rules.sort();
    rules.dedup();
    RelationalCoreProgram {
        facts,
        rules,
        residue: residue
            .into_iter()
            .map(|reason| RcResidue { reason })
            .collect(),
        source_iri,
    }
}

/// Lower one axiom to a ground binary fact, or flag it as residue when it is not a
/// ground binary atom (the relational core is binary; an axiom whose subject or object
/// is itself a variable-free non-IRI/non-literal would be unsupported).
fn lower_axiom(axiom: &LogicAxiom) -> gmeow_errors::Result<RcAtom> {
    if axiom.predicate.starts_with(CONSTRAINT_SUPPORT_NAMESPACE) {
        return Err(term::error(
            "compiler-private constraint support predicates cannot be authored",
        ));
    }

    if NumericOperator::from_iri(&axiom.predicate).is_some() {
        return Err(term::error(
            "interpreted numeric relation cannot be an asserted relational fact",
        ));
    }
    if axiom.scope != crate::ir::ContextualScope::default() {
        return Err(term::error(format!(
            "axiom {} has contextual scope outside the flat relational dialect; retained in the canonical logic program",
            sha256_hex(&axiom.content_key())
        )));
    }
    let subject = RcTerm::resource(&axiom.subject);
    let object = axiom.obj.clone();
    Ok(RcAtom {
        subject,
        predicate: axiom.predicate.clone(),
        object,
        negated: axiom.negated,
    })
}

/// Lower an admitted unscoped positive-head Horn rule. Other source contracts
/// remain explicit residue in this flat dialect instead of being silently erased.
fn lower_rule(rule: &LogicRule) -> gmeow_errors::Result<RcRule> {
    if std::iter::once(&rule.head)
        .chain(&rule.body)
        .any(|atom| atom.predicate.starts_with(CONSTRAINT_SUPPORT_NAMESPACE))
    {
        return Err(term::error(
            "compiler-private constraint support predicates cannot be authored",
        ));
    }

    if std::iter::once(&rule.head)
        .chain(&rule.body)
        .any(|atom| NumericOperator::from_iri(&atom.predicate).is_some())
    {
        return Err(term::error(
            "interpreted numeric operands require the canonical Formula AST, not a compact binary rule",
        ));
    }
    if rule.scope != crate::ir::ContextualScope::default()
        || std::iter::once(&rule.head)
            .chain(&rule.body)
            .any(|atom| atom.scope != crate::ir::ContextualScope::default())
    {
        return Err(term::error(format!(
            "rule {} has contextual scope outside the flat relational dialect; retained in the canonical logic program",
            sha256_hex(&rule.content_key())
        )));
    }
    if rule.head.negated {
        return Err(term::error(format!(
            "rule {} has a negative head outside the positive-head Horn fragment; retained in the canonical logic program",
            sha256_hex(&rule.content_key())
        )));
    }
    // A stratified aggregation (reduce) rule is outside the binary-Horn fragment the relational
    // core models: it is carried as flagged residue (never silently dropped, never mis-lowered to
    // a plain Horn rule), and projections that can express it emit it from the
    // LogicProgram directly.
    if let Some(agg) = &rule.aggregation {
        return Err(Diag::of_kind(crate::error::RelationalCore::new(format!(
            "rule deriving <{}> uses aggregation ({} of {} over {}), outside the binary-Horn \
             relational core; carried in the logic: canon for aggregation-capable surfaces",
            rule.head.predicate,
            agg.function,
            agg.aggregate_var,
            if agg.group_keys.is_empty() {
                "the whole relation".to_owned()
            } else {
                agg.group_keys.join(", ")
            }
        ))));
    }
    let head = lower_body_atom(&rule.head);
    let mut body: Vec<RcAtom> = rule.body.iter().map(lower_body_atom).collect();
    body.sort_unstable();
    let distinct_pairs = rule.distinct_pairs.clone();
    Ok(RcRule {
        numeric: Vec::new(),
        head,
        head_conjuncts: Vec::new(),
        body,
        distinct_pairs,
    })
}

fn lower_body_atom(axiom: &LogicAxiom) -> RcAtom {
    RcAtom {
        subject: RcTerm::resource(&axiom.subject),
        predicate: axiom.predicate.clone(),
        object: axiom.obj.clone(),
        negated: axiom.negated,
    }
}

// --------------------------------------------------------------------------- //
// Full-FOL formula lowering: Formula → RcRule + flagged residue
// --------------------------------------------------------------------------- //
//
// The seam the lane's module doc reserves: a [`LogicProgram::formulas`] entry is
// negation-normal-form rewritten, its leading existential prefix Skolemized to constants,
// and the Horn-expressible clauses extracted as [`RcRule`]s the engines run; everything
// outside the positive existential-Horn fragment (a disjunctive head, further quantifier
// alternation, an unbounded sequence marker, or a non-literal strong negation)
// is carried as flagged residue ([`RcResidue`]) tagged with the closed [`FormulaShape`] set,
// never silently dropped (the legalization rule of `design/LOGIC-IR.md`). This is the ONE
// place a `Formula` becomes Horn — the physical engines map these `RcRule`s onward, never
// re-clausifying.

/// Lower a program with its full-FOL formulas: the Horn-expressible formula fragment joins
/// the lane's rules, the non-Horn remainder is carried via [`RelationalCoreProgram::push_residue`]
/// so the preservation claim drops to `{sound-under}` naming what was carried. A formula-free
/// program is identical to [`lower_program`], so the historical Horn corpus is byte-unchanged.
pub fn lower_program_with_formulas(program: &LogicProgram) -> RelationalCoreProgram {
    let base = lower_program(program);
    let (formula_rules, formula_residue) = lower_formulas_to_rc(program);

    let mut rules = base.rules;
    rules.extend(formula_rules);
    let mut residue: BTreeSet<String> = base.residue.into_iter().map(|r| r.reason).collect();
    residue.extend(formula_residue);

    finalize(base.facts, rules, residue, base.source_iri)
}

/// Lower ONLY a program's full-FOL formulas to the relational core, returning the
/// Horn-expressible fragment as [`RcRule`]s and the non-Horn remainder as flagged residue
/// reason strings. The physical-engine adapter uses this to evaluate the formula layer
/// without re-lowering the program's already-Horn `rules`.
pub fn lower_formulas_to_rc(program: &LogicProgram) -> (Vec<RcRule>, Vec<String>) {
    let (rules, residue) = lower_formulas_to_rc_attributed(program);
    (rules.into_iter().map(|(rule, _)| rule).collect(), residue)
}

/// [`lower_formulas_to_rc`] with each rule's origin: the indices into `program.formulas`
/// of every formula that clausified to it. A rule two formulas share keeps both.
pub fn lower_formulas_to_rc_attributed(
    program: &LogicProgram,
) -> (Vec<(RcRule, BTreeSet<usize>)>, Vec<String>) {
    let lowering = lower_indexed_formulas_to_rc_attributed(program.formulas.iter().enumerate());
    (lowering.rules, lowering.residue.into_iter().collect())
}

/// Relational lowering and residue with original formula indices.
pub struct AttributedFormulaLowering {
    pub rules: Vec<(RcRule, BTreeSet<usize>)>,
    pub residue: BTreeSet<String>,
    pub incomplete_formulas: BTreeSet<usize>,
}

/// Lower admitted formulas while retaining their original compilation indices.
#[must_use]
pub fn lower_indexed_formulas_to_rc_attributed<'a>(
    formulas: impl IntoIterator<Item = (usize, &'a Formula)>,
) -> AttributedFormulaLowering {
    let mut rules: Vec<(RcRule, usize)> = Vec::new();
    let mut residue = BTreeSet::new();
    let mut incomplete_formulas = BTreeSet::new();
    for (index, formula) in formulas {
        let analysis = formula_analysis::analyze(formula);
        rules.extend(analysis.rules.iter().cloned().map(|rule| (rule, index)));
        if !analysis.residue.is_empty() {
            incomplete_formulas.insert(index);
            residue.extend(analysis.residue.iter().cloned());
        }
    }
    // Dedup by content key (stable first-wins, preserving canonical formula-source order).
    // Authored Horn rules use the same relational atom order and rule key. Must NOT use `rules.sort(); rules.dedup()` — derived `Ord` orders
    // by `RcTerm` variant-declaration order (not lexically), which would reorder rules.
    let mut seen: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let mut kept: Vec<(RcRule, BTreeSet<usize>)> = Vec::new();
    for (rule, index) in rules {
        match seen.entry(rule.key()) {
            std::collections::btree_map::Entry::Occupied(entry) => {
                kept[*entry.get()].1.insert(index);
            }
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(kept.len());
                kept.push((rule, BTreeSet::from([index])));
            }
        }
    }
    AttributedFormulaLowering {
        rules: kept,
        residue,
        incomplete_formulas,
    }
}

// --------------------------------------------------------------------------- //
// Constraint violation-rule lowering: logic:Constraint → RcConstraintRule
// --------------------------------------------------------------------------- //
//
// A GENERAL lowering, distinct from the ordinary Horn-clause formula lowering above: a
// `logic:Constraint` whose `logic:integrity` formula is `∀ vars. antecedent →
// consequent`, where `consequent`'s relation is registered as BUILTIN-BOUND (never an
// ordinary derivable predicate — its truth is decided by exact-rational arithmetic, not
// stored data), lowers to a VIOLATION-EMITTING rule shape: the antecedent becomes an
// ordinary positive Horn body (reusing the same per-atom reification the formula lane
// uses), and the consequent's relation + argument terms are carried STRUCTURALLY (never
// reified as stored triples — the builtin call has no fact-table home) for the engine
// adapter to bind to the registered builtin and materialize the constraint's
// `gmeow:enforcesFailureClass` marker when the builtin's law fails to hold.

/// One `logic:Constraint` lowered to a violation-emitting rule shape: an ordinary
/// positive Horn body plus the STRUCTURAL (unreified) consequent the engine adapter
/// binds to a registered builtin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RcConstraintRule {
    /// The source `logic:Constraint` individual's IRI (provenance / rule-tag identity).
    pub constraint_iri: String,
    /// The antecedent, lowered to ordinary positive [`RcAtom`]s (the same per-atom Horn
    /// reification an ordinary formula's body uses).
    pub body: Vec<RcAtom>,
    /// The consequent's relation IRI — always a member of the caller-supplied
    /// `builtin_relations` registry that selected this constraint for this lowering.
    pub consequent_relation: String,
    /// The consequent's argument terms, in authored order (arity-agnostic; the two
    /// currently-registered `math:` relations are arity 2 and 3 respectively).
    pub consequent_args: Vec<RcTerm>,
    /// The constraint's `∀` focus variable (`vars[0]` of the integrity formula) as an
    /// [`RcTerm::Var`] — the violation marker's subject.
    pub subject: RcTerm,
    /// The constraint's `gmeow:enforcesFailureClass` IRI — the violation marker's
    /// `rdf:type` object.
    pub failure_class: String,
}

/// Lower every `program.constraints` whose integrity formula's consequent relation is
/// registered in `builtin_relations` into a [`RcConstraintRule`]. A constraint whose
/// consequent is NOT builtin-bound is silently out of scope for this lowering — it is
/// handled by whatever OTHER projection owns ordinary constraints (this is an ADDITIVE
/// lowering, never the total-legalization one [`lower_formulas_to_rc`] is, so it never
/// pushes residue).
///
/// Returns the matched rules in `program.constraints`' canonical (IRI-sorted) order.
#[must_use]
pub fn lower_constraints_to_rc(
    program: &LogicProgram,
    builtin_relations: &BTreeSet<String>,
) -> Vec<RcConstraintRule> {
    program
        .constraints
        .iter()
        .filter_map(|constraint| lower_one_constraint(constraint, builtin_relations))
        .collect()
}

/// Lower one constraint, or `None` when its consequent is not builtin-bound (out of
/// scope for this lowering) or its `gmeow:enforcesFailureClass` is absent (a
/// builtin-bound-consequent constraint the dimension-gate laws never author without one,
/// but this lowering never fabricates a failure class).
fn lower_one_constraint(
    constraint: &ConstraintIr,
    builtin_relations: &BTreeSet<String>,
) -> Option<RcConstraintRule> {
    let Formula::Forall { vars, body } = &constraint.integrity else {
        return None;
    };
    let focus = vars.first()?;
    let Formula::Implies(antecedent, consequent) = body.as_ref() else {
        return None;
    };
    let Formula::Atom {
        relation: Term::Iri(rel),
        args: cons_args,
    } = consequent.as_ref()
    else {
        return None;
    };
    if !builtin_relations.contains(rel) {
        return None;
    }
    let failure_class = constraint.failure_class.clone()?;

    let mut ante_atoms: Vec<&Formula> = Vec::new();
    flatten_and(antecedent, &mut ante_atoms);
    let mut body_rc: Vec<RcAtom> = Vec::with_capacity(ante_atoms.len());
    for atom in &ante_atoms {
        body_rc.extend(formula_atom_to_rc_atoms(atom, AtomPosition::Body).ok()?);
    }
    body_rc.sort_unstable();

    let consequent_args: Vec<RcTerm> = cons_args
        .iter()
        .map(|t| formula_term_to_rc(t, true))
        .collect::<Result<_, _>>()
        .ok()?;

    Some(RcConstraintRule {
        constraint_iri: constraint.iri.clone(),
        body: body_rc,
        consequent_relation: rel.clone(),
        consequent_args,
        subject: RcTerm::Var(format!("?{focus}")),
        failure_class,
    })
}

/// Flatten a (possibly nested) conjunction into its flat list of conjuncts. A bare
/// (non-`And`) formula is a one-element flattening.
fn flatten_and<'a>(f: &'a Formula, out: &mut Vec<&'a Formula>) {
    match f {
        Formula::And(fs) => fs.iter().for_each(|x| flatten_and(x, out)),
        other => out.push(other),
    }
}

// --------------------------------------------------------------------------- //
// Obligation / prohibition violation-rule lowering: logic:Constraint → RcViolationRule
// --------------------------------------------------------------------------- //
//
// The GENERAL sibling of the builtin-bound lowering above, and the one that carries the
// ordinary authored corpus: a `logic:Constraint` whose `logic:integrity` formula is
// `∀ vars. antecedent → consequent`, lowers each way of falsifying its consequent
// to a violation-emitting rule. Stored-relation literals use stratified negation;
// intrinsic kind, membership and numeric tests inspect the original RDF operands.
// The positive antecedent binds the focus and every intrinsic operand. A body
// whose literals and filters ALL hold satisfies the guard and breaks the obligation.
//
// One rule per conjunct, never one rule per constraint: `φ → (ψ₁ ∧ ψ₂)` is violated by
// breaking EITHER conjunct, and a single rule carrying `¬ψ₁ ∧ ¬ψ₂` would only fire when
// BOTH are broken — a strictly weaker gate that would pass a record missing one mandatory
// field. The conjuncts share the constraint's one failure class, exactly as the two
// `math:` dimension laws share `math:DimensionalInhomogeneity`.
// A disjunction fails only when every arm fails together; nested conjunctions
// distribute those alternatives without dropping any branch or binding check.
//
// Negation is negation-as-failure against the stratified store, which is the right reading
// here and only here: a `logic:Constraint` is a CLOSED-WORLD well-formedness assertion
// about the recorded graph ("this record does not carry a fencing identity"), not an
// open-world entailment. The engine's existential NAF (`negated_atom_satisfied`) decides
// `¬p(x, ?y)` with `?y` free as "no `p` row for `x`", which is the obligation's meaning.

/// One conjunct of a `logic:Constraint`'s consequent, lowered to a violation-emitting
/// rule shape: an ordinary positive/NAF Horn body whose joint satisfaction MEANS the law
/// is broken, plus the focus subject and failure class the marker head is built from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RcViolationRule {
    /// The source `logic:Constraint` individual's IRI (provenance / rule-tag identity).
    pub constraint_iri: String,
    /// This conjunct's index in the (flattened) consequent conjunction — the tie-breaker
    /// that keeps two conjuncts of one constraint distinct rules with distinct identities.
    pub conjunct_index: usize,
    /// The antecedent's positive [`RcAtom`]s PLUS the negation-flipped consequent
    /// literal(s), canonically sorted. Satisfying every literal is the violation.
    pub body: Vec<RcAtom>,
    /// Intrinsic consequent predicates; these are not stored class memberships.
    pub term_kinds: Vec<RcTermKindTest>,
    /// Native equality filters on joined operands, never asserted relations.
    pub term_equalities: Vec<RcTermEqualityTest>,
    /// Bound RDF component identity filters, never stored relations.
    pub term_identities: Vec<RcTermIdentityTest>,
    /// Exact native numeric filters over original RDF operands.
    pub term_comparisons: Vec<RcTermComparisonTest>,
    /// The constraint's `∀` focus variable (`vars[0]`) as an [`RcTerm::Var`] — the
    /// violation marker's subject.
    pub subject: RcTerm,
    /// The constraint's `gmeow:enforcesFailureClass` IRI — the violation marker's
    /// `rdf:type` object.
    pub failure_class: String,
    /// Positive support joins executed before this final rule's negated probe.
    pub supports: Vec<RcExistentialSupport>,
}

/// A correlated positive join proving that an existential obligation holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RcExistentialSupport {
    /// Stable compiler-private predicate, scoped to source law and formula position.
    pub predicate: String,
    /// Positive stored matches; these supply every native operand binding.
    pub body: Vec<RcAtom>,
    /// Bound component identity conditions on those joined values.
    pub term_identities: Vec<RcTermIdentityTest>,
    /// The first correlate: a variable of the enclosing law, bound by the support body.
    pub subject: RcTerm,
    /// The second correlate when there are two; otherwise the source law's IRI.
    pub object: RcTerm,
}

/// A required intrinsic predicate over a bound native value or typed constant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RcTermKindTest {
    /// Original typed operand; a variable must be bound by a positive body atom.
    pub term: RcTerm,
    /// The canonical predicate to evaluate.
    pub predicate: TermKindPredicate,
    /// Whether the consequent requires the predicate to hold or not to hold.
    pub expected: bool,
}

/// Equality truth required by a violation body's intrinsic filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RcTermEqualityTest {
    /// Original left operand.
    pub left: RcTerm,
    /// Original right operand.
    pub right: RcTerm,
    /// True for equality, false for distinctness after literal negation.
    pub expected: bool,
}

/// A bound identity predicate over selected components of original RDF operands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RcTermIdentityTest {
    /// Original left RDF operand.
    pub left: RcTerm,
    /// Component selected from the left operand.
    pub left_component: crate::ir::TermComponent,
    /// Original right RDF operand.
    pub right: RcTerm,
    /// Component selected from the right operand.
    pub right_component: crate::ir::TermComponent,
    /// Truth required to retain the violation candidate.
    pub expected: bool,
}

/// Numeric ordering predicates supported by native integrity laws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RcComparison {
    /// Strictly less than.
    Less,
    /// Less than or equal.
    LessEqual,
    /// Strictly greater than.
    Greater,
    /// Greater than or equal.
    GreaterEqual,
}

impl RcComparison {
    /// Stable canonical predicate name for rule identity and diagnostics.
    #[must_use]
    pub const fn local_name(self) -> &'static str {
        match self {
            Self::Less => "termLess",
            Self::LessEqual => "termLessEqual",
            Self::Greater => "termGreater",
            Self::GreaterEqual => "termGreaterEqual",
        }
    }
}

/// Numeric comparison truth required by a violation-body filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RcTermComparisonTest {
    /// Original left operand.
    pub left: RcTerm,
    /// Original right operand.
    pub right: RcTerm,
    /// Numeric value-space ordering, independent of RDF identity.
    pub comparison: RcComparison,
    /// Required truth after negating the obligation.
    pub expected: bool,
}

/// Why this lowering declined a `logic:Constraint` — the closed disclosure set that keeps
/// the lowering a total function into `⟨ rules ⊕ flagged residue ⟩` rather than a silent
/// filter. A caller that reports "N laws compiled" without also reporting this residue is
/// reporting a number it cannot justify.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum RcViolationGap {
    /// The `logic:integrity` formula is not `∀ vars. antecedent → consequent` with at
    /// least one quantified variable — there is no focus subject to type.
    NotUniversalImplication,
    /// The constraint carries no `gmeow:enforcesFailureClass`, so there is no authored
    /// class to mark the violation with. This lowering never fabricates one: a marker
    /// class invented in Rust would be a second, unauthored source of ontology truth.
    ///
    /// Checked BEFORE any shape analysis, so this gap means "the constraint does not ask
    /// to be enforced as a marker" and never doubles as a shape complaint.
    NoFailureClass,
    /// The consequent binds a registered native builtin — owned by
    /// [`lower_constraints_to_rc`], which decides it by arithmetic rather than by NAF.
    BuiltinBoundConsequent,
    /// An antecedent conjunct is not a lowerable atom (a disjunction, a quantifier
    /// alternation, a sequence-marker atom, a non-IRI relation).
    UnsupportedAntecedent,
    /// A consequent conjunct is not a single stored-relation literal or a negation of
    /// one (a disjunction, a nested implication, a negated n-ary reification whose
    /// De Morgan dual leaves the Horn+NAF fragment).
    UnsupportedConsequent,
    /// The focus variable is not bound by any POSITIVE body literal, so the rule is
    /// unsafe: its head could not be grounded and a NAF literal cannot bind it.
    UnsafeFocusVariable,
    /// A term-kind operand variable has no positive body binding.
    UnsafeTermKindVariable,
    /// An equality operand is not bound by a positive stored-relation atom.
    UnsafeEqualityVariable,
    /// A universal variable has no positive stored-relation binding.
    UnsafeUniversalVariable,
    /// A support join correlates with something other than its law's focus.
    UnsupportedExistentialCorrelation,
    /// A support binder reuses an enclosing or sibling source name.
    UnsafeExistentialBinder,
}

impl RcViolationGap {
    /// The byte-stable disclosure token for this gap.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotUniversalImplication => "not-universal-implication",
            Self::NoFailureClass => "no-enforces-failure-class",
            Self::BuiltinBoundConsequent => "builtin-bound-consequent",
            Self::UnsupportedAntecedent => "unsupported-antecedent",
            Self::UnsupportedConsequent => "unsupported-consequent",
            Self::UnsafeFocusVariable => "unsafe-focus-variable",
            Self::UnsafeTermKindVariable => "unsafe-term-kind-variable",
            Self::UnsafeEqualityVariable => "unsafe-equality-variable",
            Self::UnsafeUniversalVariable => "unsafe-universal-variable",
            Self::UnsupportedExistentialCorrelation => {
                "existential-support-requires-at-most-two-correlates"
            }
            Self::UnsafeExistentialBinder => "existential-support-requires-fresh-binder-names",
        }
    }
}

/// One `logic:Constraint` this lowering declined, paired with the reason.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RcViolationResidue {
    /// The declined constraint's IRI.
    pub constraint_iri: String,
    /// Why it was declined.
    pub gap: RcViolationGap,
}

/// Lower every `program.constraints` whose integrity formula is a universally-quantified
/// implication over stored relations into violation-emitting [`RcViolationRule`]s —
/// returning BOTH the compiled rules and the flagged residue for every constraint that
/// did not compile.
///
/// `builtin_relations` names the consequent relations owned by [`lower_constraints_to_rc`]
/// (the arithmetic-decided dimension laws); a constraint whose consequent is one of them
/// is residue here rather than double-lowered by two different semantics.
///
/// The lowering is ALL-OR-NOTHING per constraint: if any conjunct of the consequent (or
/// any antecedent conjunct) is outside the fragment, the whole constraint becomes residue
/// and NO rule is emitted for it. Emitting the lowerable half would ship a law that gates
/// some of what it says it gates while reading, to a caller counting rules, as though it
/// gated all of it.
///
/// Returns the rules in `program.constraints`' canonical (IRI-sorted) order, each
/// constraint's conjuncts in authored order.
#[must_use]
pub fn lower_violation_constraints_to_rc(
    program: &LogicProgram,
    builtin_relations: &BTreeSet<String>,
) -> (Vec<RcViolationRule>, Vec<RcViolationResidue>) {
    let mut rules: Vec<RcViolationRule> = Vec::new();
    let mut residue: Vec<RcViolationResidue> = Vec::new();
    for constraint in &program.constraints {
        match lower_one_violation_constraint(constraint, builtin_relations) {
            Ok(mut lowered) => rules.append(&mut lowered),
            Err(gap) => residue.push(RcViolationResidue {
                constraint_iri: constraint.iri.clone(),
                gap,
            }),
        }
    }
    (rules, residue)
}

/// Lower one constraint into its per-conjunct violation rules, or name the gap that
/// stopped it.
fn lower_one_violation_constraint(
    constraint: &ConstraintIr,
    builtin_relations: &BTreeSet<String>,
) -> Result<Vec<RcViolationRule>, RcViolationGap> {
    // Authored failure ownership is required before native marker production.
    let failure_class = constraint
        .failure_class
        .clone()
        .ok_or(RcViolationGap::NoFailureClass)?;
    Ok(lower_violation_bodies(constraint, builtin_relations)?
        .into_iter()
        .enumerate()
        .map(|(conjunct_index, body)| RcViolationRule {
            constraint_iri: constraint.iri.clone(),
            conjunct_index,
            body: body.body,
            term_kinds: body.term_kinds,
            term_equalities: body.term_equalities,
            term_identities: body.term_identities,
            term_comparisons: body.term_comparisons,
            subject: body.subject,
            failure_class: failure_class.clone(),
            supports: body.supports,
        })
        .collect())
}

/// A fully admitted violation body, independent of marker publication metadata.
struct RcViolationBody {
    supports: Vec<RcExistentialSupport>,
    body: Vec<RcAtom>,
    term_kinds: Vec<RcTermKindTest>,
    term_equalities: Vec<RcTermEqualityTest>,
    term_identities: Vec<RcTermIdentityTest>,
    term_comparisons: Vec<RcTermComparisonTest>,
    subject: RcTerm,
}

/// Apply native binding/scope admission before projecting component filters or support joins.
/// No failure-class requirement or marker is fabricated for a projection-only law.
pub(crate) fn admit_component_constraint(constraint: &ConstraintIr) -> Result<(), RcViolationGap> {
    if !contains_component_identity(&constraint.integrity) {
        return Ok(());
    }
    lower_violation_bodies(constraint, &BTreeSet::new()).map(|_| ())
}

fn contains_component_identity(formula: &Formula) -> bool {
    match formula {
        Formula::Atom { relation, .. } => matches!(relation,
            Term::Iri(iri) if iri == &format!("{LOGIC_NAMESPACE}termSameComponent")),
        Formula::Not(body) | Formula::Forall { body, .. } | Formula::Exists { body, .. } => {
            contains_component_identity(body)
        }
        Formula::And(parts) | Formula::Or(parts) => parts.iter().any(contains_component_identity),
        Formula::Implies(left, right) | Formula::Iff(left, right) => {
            contains_component_identity(left) || contains_component_identity(right)
        }
    }
}

/// Only positive joined obligations select the new support preparation profile.
fn contains_positive_existential_join(formula: &Formula) -> bool {
    match formula {
        Formula::Exists { .. } => matches!(strip_quantifier(formula), Formula::And(_)),
        Formula::Forall { body, .. } => contains_positive_existential_join(body),
        Formula::And(parts) | Formula::Or(parts) => {
            parts.iter().any(contains_positive_existential_join)
        }
        Formula::Implies(_, consequent) => contains_positive_existential_join(consequent),
        Formula::Atom { .. } | Formula::Not(_) | Formula::Iff(_, _) => false,
    }
}

/// Admit a positive existential conjunction correlated with the enclosing law through
/// one or two variables the law binds outside it. One correlate keys the support row by
/// that variable and the source law; two key it by the ordered pair of variables.
fn lower_existential_join(
    formula: &Formula,
    constraint: &ConstraintIr,
    position: [usize; 3],
) -> Result<Option<RcExistentialSupport>, RcViolationGap> {
    if !matches!(formula, Formula::Exists { .. }) {
        return Ok(None);
    }
    let mut inner = formula;
    while let Formula::Exists { body, .. } = inner {
        inner = body;
    }
    if !matches!(inner, Formula::And(parts) if parts.len() >= 2) {
        return Ok(None);
    }
    positive_existential_pattern(formula)?;
    let mut free = BTreeSet::new();
    pattern_free_variables(formula, &BTreeSet::new(), &mut free)?;
    let correlates: Vec<RcTerm> = free
        .iter()
        .map(|name| RcTerm::Var(format!("?{name}")))
        .collect();
    let (subject, object) = match correlates.as_slice() {
        [only] => (only.clone(), RcTerm::Iri(constraint.iri.clone())),
        [first, second] => (first.clone(), second.clone()),
        _ => return Err(RcViolationGap::UnsupportedExistentialCorrelation),
    };
    let (mut body, term_identities) = GuardLowering::new(&constraint.integrity).lower(formula)?;
    if correlates
        .iter()
        .any(|correlate| !positive_binding(&body, correlate))
    {
        return Err(RcViolationGap::UnsafeFocusVariable);
    }
    for test in &term_identities {
        for operand in [&test.left, &test.right] {
            if matches!(operand, RcTerm::Var(_)) && !positive_binding(&body, operand) {
                return Err(RcViolationGap::UnsafeEqualityVariable);
            }
        }
    }
    body.sort_unstable();
    body.dedup();
    let key = crate::ir::atomic::frame(
        CONSTRAINT_SATISFACTION_DOMAIN.as_str(),
        [
            constraint.iri.clone(),
            format!("{}:{}:{}", position[0], position[1], position[2]),
            formula.content_key().as_str().to_owned(),
        ],
    );
    Ok(Some(RcExistentialSupport {
        predicate: format!("{CONSTRAINT_SUPPORT_NAMESPACE}{}", sha256_hex(&key)),
        body,
        term_identities,
        subject,
        object,
    }))
}

/// Every existential in the selected law must be fresh, including enclosing guards.
/// This shares the source-name census and binder admission with native collectors.
fn admit_joined_profile_binders(root: &Formula, formula: &Formula) -> Result<(), RcViolationGap> {
    match formula {
        Formula::Exists { vars, body } => {
            let mut enclosing = BTreeSet::new();
            collect_names(root, &mut enclosing, Some(formula));
            let mut occupied: BTreeSet<String> = enclosing
                .into_iter()
                .map(|name| name.trim_start_matches('?').to_owned())
                .collect();
            bind_violation_existentials(vars, &mut occupied)
                .map_err(|_| RcViolationGap::UnsafeExistentialBinder)?;
            admit_joined_profile_binders(root, body)
        }
        Formula::Forall { body, .. } | Formula::Not(body) => {
            admit_joined_profile_binders(root, body)
        }
        Formula::And(parts) | Formula::Or(parts) => {
            for part in parts {
                admit_joined_profile_binders(root, part)?;
            }
            Ok(())
        }
        Formula::Implies(left, right) | Formula::Iff(left, right) => {
            admit_joined_profile_binders(root, left)?;
            admit_joined_profile_binders(root, right)
        }
        Formula::Atom { .. } => Ok(()),
    }
}

/// This support lane has positive stored binary joins and bound identity filters only.
fn positive_existential_pattern(formula: &Formula) -> Result<(), RcViolationGap> {
    if term_identity_literal(formula)?.is_some() {
        return Ok(());
    }
    match formula {
        Formula::Exists { body, .. } => positive_existential_pattern(body),
        Formula::And(parts) if !parts.is_empty() => {
            for part in parts {
                positive_existential_pattern(part)?;
            }
            Ok(())
        }
        Formula::Atom {
            relation: Term::Iri(relation),
            args,
        } if args.len() == 2 => {
            if crate::datalog::is_interpreted(relation) {
                return Err(RcViolationGap::UnsupportedConsequent);
            }
            Ok(())
        }
        _ => Err(RcViolationGap::UnsupportedConsequent),
    }
}

/// Shared body lowering enforces positive binding in every admitted branch/scope.
fn lower_violation_bodies(
    constraint: &ConstraintIr,
    builtin_relations: &BTreeSet<String>,
) -> Result<Vec<RcViolationBody>, RcViolationGap> {
    let Formula::Forall { vars, body } = &constraint.integrity else {
        return Err(RcViolationGap::NotUniversalImplication);
    };
    let focus = vars
        .first()
        .ok_or(RcViolationGap::NotUniversalImplication)?;
    let Formula::Implies(antecedent, consequent) = body.as_ref() else {
        return Err(RcViolationGap::NotUniversalImplication);
    };
    if contains_positive_existential_join(consequent) {
        admit_joined_profile_binders(&constraint.integrity, &constraint.integrity)?;
    }
    if let Formula::Atom {
        relation: Term::Iri(rel),
        ..
    } = strip_quantifier(consequent)
        && builtin_relations.contains(rel)
    {
        return Err(RcViolationGap::BuiltinBoundConsequent);
    }

    // The antecedent: ordinary positive body atoms, the same per-atom reification the
    // formula lane uses. These are what BIND the focus variable.
    let mut guard_lowering = GuardLowering::new(&constraint.integrity);
    let (ante_atoms, ante_identities) = guard_lowering.lower(antecedent)?;
    let subject = RcTerm::Var(format!("?{focus}"));
    // Safety: only a POSITIVE literal can bind the head's subject. A NAF literal is a
    // membership test over already-bound terms, never a generator.
    if !positive_binding(&ante_atoms, &subject) {
        return Err(RcViolationGap::UnsafeFocusVariable);
    }

    // The consequent: one violation rule per conjunct, each carrying the antecedent plus
    // that conjunct's NEGATION.
    let mut cons_conjuncts = Vec::new();
    guarded_consequences(
        consequent,
        &mut Vec::new(),
        &vars.iter().cloned().collect(),
        &mut cons_conjuncts,
    )?;
    let mut out = Vec::with_capacity(cons_conjuncts.len());
    for (consequent_index, (guards, universals, consequent)) in
        cons_conjuncts.into_iter().enumerate()
    {
        for (branch_index, conjuncts) in violation_branches(consequent)?.into_iter().enumerate() {
            let mut supports = Vec::new();
            let mut body = ante_atoms.clone();
            let mut term_identities = ante_identities.clone();
            for guard in &guards {
                let (atoms, identities) = guard_lowering.lower(guard)?;
                body.extend(atoms);
                term_identities.extend(identities);
            }
            let mut term_kinds = Vec::new();
            let mut term_equalities = Vec::new();
            let mut term_comparisons = Vec::new();
            let mut occupied = universals.clone();
            for atom in &body {
                for term in [&atom.subject, &atom.object] {
                    if let RcTerm::Var(name) = term {
                        occupied.insert(name.trim_start_matches('?').to_owned());
                    }
                }
            }
            for (literal_index, conjunct) in conjuncts.into_iter().enumerate() {
                if let Formula::Atom {
                    relation: Term::Iri(relation),
                    ..
                } = strip_quantifier(conjunct)
                    && builtin_relations.contains(relation)
                {
                    return Err(RcViolationGap::BuiltinBoundConsequent);
                }
                if let Some(support) = lower_existential_join(
                    conjunct,
                    constraint,
                    [consequent_index, branch_index, literal_index],
                )? {
                    body.push(RcAtom {
                        subject: support.subject.clone(),
                        predicate: support.predicate.clone(),
                        object: support.object.clone(),
                        negated: true,
                    });
                    supports.push(support);
                } else if let Some(mut test) = term_identity_literal(conjunct)? {
                    test.expected = !test.expected;
                    term_identities.push(test);
                } else if let Some(test) = term_kind_consequent(conjunct)? {
                    term_kinds.push(test);
                } else if let Some(test) = comparison_consequent(conjunct)? {
                    term_comparisons.push(test);
                } else if let Formula::Atom {
                    relation: Term::Iri(relation),
                    args,
                } = conjunct
                    && relation == &format!("{LOGIC_NAMESPACE}termIn")
                {
                    let [term, members @ ..] = args.as_slice() else {
                        return Err(RcViolationGap::UnsupportedConsequent);
                    };
                    if members.is_empty() {
                        return Err(RcViolationGap::UnsupportedConsequent);
                    }
                    for member in members {
                        term_equalities.push(RcTermEqualityTest {
                            left: formula_term_to_rc(term, true)
                                .map_err(|_| RcViolationGap::UnsupportedConsequent)?,
                            right: formula_term_to_rc(member, true)
                                .map_err(|_| RcViolationGap::UnsupportedConsequent)?,
                            expected: false,
                        });
                    }
                } else {
                    body.extend(negate_consequent_conjunct(
                        conjunct,
                        &mut occupied,
                        &mut term_identities,
                    )?);
                }
            }
            body.retain(|atom| {
                let equal = match atom.predicate.strip_prefix(LOGIC_NAMESPACE) {
                    Some("termEqual") => true,
                    Some("termDistinct") => false,
                    _ => return true,
                };
                term_equalities.push(RcTermEqualityTest {
                    left: atom.subject.clone(),
                    right: atom.object.clone(),
                    expected: equal != atom.negated,
                });
                false
            });
            if !positive_binding(&body, &subject) {
                return Err(RcViolationGap::UnsafeFocusVariable);
            }
            for support in &supports {
                for correlate in [&support.subject, &support.object] {
                    if matches!(correlate, RcTerm::Var(_)) && !positive_binding(&body, correlate) {
                        return Err(RcViolationGap::UnsupportedExistentialCorrelation);
                    }
                }
            }
            for variable in &universals {
                if !positive_binding(&body, &RcTerm::Var(format!("?{variable}"))) {
                    return Err(RcViolationGap::UnsafeUniversalVariable);
                }
            }
            for test in &term_kinds {
                if matches!(test.term, RcTerm::Var(_)) && !positive_binding(&body, &test.term) {
                    return Err(RcViolationGap::UnsafeTermKindVariable);
                }
            }
            for test in &term_equalities {
                for operand in [&test.left, &test.right] {
                    if matches!(operand, RcTerm::Var(_)) && !positive_binding(&body, operand) {
                        return Err(RcViolationGap::UnsafeEqualityVariable);
                    }
                }
            }
            for test in &term_identities {
                for operand in [&test.left, &test.right] {
                    if matches!(operand, RcTerm::Var(_)) && !positive_binding(&body, operand) {
                        return Err(RcViolationGap::UnsafeEqualityVariable);
                    }
                }
            }
            for test in &term_comparisons {
                for operand in [&test.left, &test.right] {
                    if matches!(operand, RcTerm::Var(_)) && !positive_binding(&body, operand) {
                        return Err(RcViolationGap::UnsafeEqualityVariable);
                    }
                }
            }
            body.sort_unstable();
            body.dedup();
            out.push(RcViolationBody {
                supports,
                body,
                term_kinds,
                term_equalities,
                term_identities,
                term_comparisons,
                subject: subject.clone(),
            });
        }
    }
    Ok(out)
}

/// De Morgan expansion: a failed conjunction contributes alternatives, while a
/// failed disjunction requires every arm to fail in the same joined candidate.
fn violation_branches(formula: &Formula) -> Result<Vec<Vec<&Formula>>, RcViolationGap> {
    match formula {
        Formula::And(parts) if !parts.is_empty() => {
            let mut branches = Vec::new();
            for part in parts {
                branches.extend(violation_branches(part)?);
            }
            Ok(branches)
        }
        Formula::Or(parts) if !parts.is_empty() => {
            let mut branches = vec![Vec::new()];
            for part in parts {
                let alternatives = violation_branches(part)?;
                branches = branches
                    .into_iter()
                    .flat_map(|prefix| {
                        alternatives.iter().map(move |suffix| {
                            let mut branch = prefix.clone();
                            branch.extend(suffix);
                            branch
                        })
                    })
                    .collect();
            }
            Ok(branches)
        }
        Formula::And(_) | Formula::Or(_) => Err(RcViolationGap::UnsupportedConsequent),
        other => Ok(vec![vec![other]]),
    }
}

/// Comparisons retain typed operands; failed or nonnumeric comparisons are false.
fn comparison_consequent(
    formula: &Formula,
) -> Result<Option<RcTermComparisonTest>, RcViolationGap> {
    let (atom, expected) = match formula {
        Formula::Not(inner) => (inner.as_ref(), true),
        other => (other, false),
    };
    let Formula::Atom {
        relation: Term::Iri(relation),
        args,
    } = atom
    else {
        return Ok(None);
    };
    let comparison = match relation.strip_prefix(LOGIC_NAMESPACE) {
        Some("termLess") => RcComparison::Less,
        Some("termLessEqual") => RcComparison::LessEqual,
        Some("termGreater") => RcComparison::Greater,
        Some("termGreaterEqual") => RcComparison::GreaterEqual,
        _ => return Ok(None),
    };
    let [left, right] = args.as_slice() else {
        return Err(RcViolationGap::UnsupportedConsequent);
    };
    Ok(Some(RcTermComparisonTest {
        left: formula_term_to_rc(left, true).map_err(|_| RcViolationGap::UnsupportedConsequent)?,
        right: formula_term_to_rc(right, true)
            .map_err(|_| RcViolationGap::UnsupportedConsequent)?,
        comparison,
        expected,
    }))
}

/// Reserve every authored variable and binder before inventing fresh names.
fn collect_names(formula: &Formula, names: &mut BTreeSet<String>, excluded: Option<&Formula>) {
    if excluded.is_some_and(|excluded| std::ptr::eq(formula, excluded)) {
        return;
    }
    match formula {
        Formula::Atom { relation, args } => {
            collect_term_names(relation, names);
            for arg in args {
                collect_term_names(arg, names);
            }
        }
        Formula::Exists { vars, body } | Formula::Forall { vars, body } => {
            names.extend(vars.iter().map(|name| format!("?{name}")));
            collect_names(body, names, excluded);
        }
        Formula::And(parts) | Formula::Or(parts) => {
            for part in parts {
                collect_names(part, names, excluded);
            }
        }
        Formula::Not(body) => collect_names(body, names, excluded),
        Formula::Implies(left, right) | Formula::Iff(left, right) => {
            collect_names(left, names, excluded);
            collect_names(right, names, excluded);
        }
    }
}

fn collect_term_names(term: &Term, names: &mut BTreeSet<String>) {
    match term {
        Term::Var(name) | Term::SequenceMarker(name) => {
            names.insert(format!("?{name}"));
        }
        Term::App { args, .. } => {
            for arg in args {
                collect_term_names(arg, names);
            }
        }
        Term::Iri(_) | Term::Literal(_) => {}
    }
}

/// Rename a term through its innermost lexical binder, preserving native constants.
fn rename_scoped_term(term: &Term, scope: &[(String, String)]) -> Term {
    match term {
        Term::Var(name) => scope
            .iter()
            .rev()
            .find(|(authored, _)| authored == name)
            .map_or_else(|| term.clone(), |(_, fresh)| Term::Var(fresh.clone())),
        Term::App { symbol, args } => Term::App {
            symbol: symbol.clone(),
            args: args
                .iter()
                .map(|arg| rename_scoped_term(arg, scope))
                .collect(),
        },
        _ => term.clone(),
    }
}

/// Positive guard matches use fresh lexical bindings, never head witnesses.
struct GuardLowering {
    used: BTreeSet<String>,
    scope: Vec<(String, String)>,
    next: usize,
}

impl GuardLowering {
    fn new(integrity: &Formula) -> Self {
        let mut used = BTreeSet::new();
        collect_names(integrity, &mut used, None);
        Self {
            used,
            scope: Vec::new(),
            next: 0,
        }
    }

    fn lower(
        &mut self,
        formula: &Formula,
    ) -> Result<(Vec<RcAtom>, Vec<RcTermIdentityTest>), RcViolationGap> {
        let mut atoms = Vec::new();
        let mut identities = Vec::new();
        self.visit(formula, &mut atoms, &mut identities)?;
        Ok((atoms, identities))
    }

    fn visit(
        &mut self,
        formula: &Formula,
        atoms: &mut Vec<RcAtom>,
        identities: &mut Vec<RcTermIdentityTest>,
    ) -> Result<(), RcViolationGap> {
        match formula {
            Formula::And(parts) => {
                for part in parts {
                    self.visit(part, atoms, identities)?;
                }
                Ok(())
            }
            Formula::Exists { vars, body } => {
                let depth = self.scope.len();
                for name in vars {
                    let fresh = loop {
                        let candidate = format!("existG{}", self.next);
                        self.next += 1;
                        if self.used.insert(format!("?{candidate}")) {
                            break candidate;
                        }
                    };
                    self.scope.push((name.clone(), fresh));
                }
                let result = self.visit(body, atoms, identities);
                self.scope.truncate(depth);
                result
            }
            Formula::Atom { relation, args } => {
                let atom = Formula::Atom {
                    relation: relation.clone(),
                    args: args
                        .iter()
                        .map(|term| rename_scoped_term(term, &self.scope))
                        .collect(),
                };
                if let Some(test) = term_identity_literal(&atom)? {
                    identities.push(test);
                } else {
                    atoms.extend(
                        formula_atom_to_rc_atoms(&atom, AtomPosition::Body)
                            .map_err(|_| RcViolationGap::UnsupportedAntecedent)?,
                    );
                }
                Ok(())
            }
            Formula::Not(inner) => {
                let Formula::Atom { relation, args } = inner.as_ref() else {
                    return Err(RcViolationGap::UnsupportedAntecedent);
                };
                let atom = Formula::Not(Box::new(Formula::Atom {
                    relation: relation.clone(),
                    args: args
                        .iter()
                        .map(|term| rename_scoped_term(term, &self.scope))
                        .collect(),
                }));
                let Some(test) = term_identity_literal(&atom)? else {
                    return Err(RcViolationGap::UnsupportedAntecedent);
                };
                identities.push(test);
                Ok(())
            }
            _ => Err(RcViolationGap::UnsupportedAntecedent),
        }
    }
}

/// Only a positive stored relation can generate an operand binding.
fn positive_binding(body: &[RcAtom], term: &RcTerm) -> bool {
    body.iter()
        .any(|atom| !atom.negated && (&atom.subject == term || &atom.object == term))
}

/// Distribute guarded consequences while retaining each leaf's universal scope.
/// Shadowed binders remain residue rather than capturing an outer variable.
fn guarded_consequences<'a>(
    formula: &'a Formula,
    guards: &mut Vec<&'a Formula>,
    bound: &BTreeSet<String>,
    out: &mut Vec<(Vec<&'a Formula>, BTreeSet<String>, &'a Formula)>,
) -> Result<(), RcViolationGap> {
    match formula {
        Formula::And(conjuncts) => {
            for conjunct in conjuncts {
                guarded_consequences(conjunct, guards, bound, out)?;
            }
        }
        Formula::Forall { vars, body } => {
            let mut nested = bound.clone();
            for variable in vars {
                if !nested.insert(variable.clone()) {
                    return Err(RcViolationGap::UnsupportedConsequent);
                }
            }
            guarded_consequences(body, guards, &nested, out)?;
        }
        Formula::Implies(antecedent, consequent) => {
            let previous = guards.len();
            flatten_and(antecedent, guards);
            guarded_consequences(consequent, guards, bound, out)?;
            guards.truncate(previous);
        }
        other => out.push((guards.clone(), bound.clone(), other)),
    }
    Ok(())
}

/// Decode one signed component-identity literal before stored-relation lowering.
fn term_identity_literal(formula: &Formula) -> Result<Option<RcTermIdentityTest>, RcViolationGap> {
    let (atom, expected) = match formula {
        Formula::Not(inner) => (inner.as_ref(), false),
        other => (other, true),
    };
    let Formula::Atom {
        relation: Term::Iri(relation),
        args,
    } = atom
    else {
        return Ok(None);
    };
    if relation != &format!("{LOGIC_NAMESPACE}termSameComponent") {
        return Ok(None);
    }
    let [
        left,
        Term::Iri(left_selector),
        right,
        Term::Iri(right_selector),
    ] = args.as_slice()
    else {
        return Err(RcViolationGap::UnsupportedConsequent);
    };
    let left_component = crate::ir::TermComponent::from_iri(left_selector)
        .ok_or(RcViolationGap::UnsupportedConsequent)?;
    let right_component = crate::ir::TermComponent::from_iri(right_selector)
        .ok_or(RcViolationGap::UnsupportedConsequent)?;
    Ok(Some(RcTermIdentityTest {
        left: formula_term_to_rc(left, true).map_err(|_| RcViolationGap::UnsupportedConsequent)?,
        left_component,
        right: formula_term_to_rc(right, true)
            .map_err(|_| RcViolationGap::UnsupportedConsequent)?,
        right_component,
        expected,
    }))
}

fn term_kind_consequent(formula: &Formula) -> Result<Option<RcTermKindTest>, RcViolationGap> {
    let (atom, expected) = match formula {
        Formula::Not(inner) => (inner.as_ref(), false),
        other => (other, true),
    };
    let Formula::Atom {
        relation: Term::Iri(relation),
        args,
    } = atom
    else {
        return Ok(None);
    };
    let Some(predicate) = TermKindPredicate::from_relation(relation) else {
        return Ok(None);
    };
    let [argument] = args.as_slice() else {
        return Err(RcViolationGap::UnsupportedConsequent);
    };
    Ok(Some(RcTermKindTest {
        term: formula_term_to_rc(argument, true)
            .map_err(|_| RcViolationGap::UnsupportedConsequent)?,
        predicate,
        expected,
    }))
}

/// Inspect the underlying relation for an early builtin refusal only.
/// Lowering must handle binders explicitly; removing them is not scope-preserving.
fn strip_quantifier(f: &Formula) -> &Formula {
    match f {
        Formula::Exists { body, .. } | Formula::Forall { body, .. } => strip_quantifier(body),
        other => other,
    }
}

/// Register fresh existential binders without capturing any outer or sibling scope.
fn bind_violation_existentials(
    variables: &[String],
    occupied: &mut BTreeSet<String>,
) -> Result<(), RcViolationGap> {
    for variable in variables {
        if !occupied.insert(variable.clone()) {
            return Err(RcViolationGap::UnsupportedConsequent);
        }
    }
    Ok(())
}

/// Reserve free variables before flattening a positive pattern, including names
/// used outside a sibling existential's lexical scope.
fn pattern_free_variables(
    formula: &Formula,
    bound: &BTreeSet<String>,
    free: &mut BTreeSet<String>,
) -> Result<(), RcViolationGap> {
    match formula {
        Formula::Atom { args, .. } => {
            for term in args {
                if let Term::Var(name) = term
                    && !bound.contains(name)
                {
                    free.insert(name.clone());
                }
            }
        }
        Formula::Not(inner) if term_identity_literal(formula)?.is_some() => {
            pattern_free_variables(inner, bound, free)?;
        }
        Formula::And(parts) => {
            for part in parts {
                pattern_free_variables(part, bound, free)?;
            }
        }
        Formula::Exists { vars, body } => {
            let mut nested = bound.clone();
            nested.extend(vars.iter().cloned());
            pattern_free_variables(body, &nested, free)?;
        }
        _ => return Err(RcViolationGap::UnsupportedConsequent),
    }
    Ok(())
}

/// A prohibited positive pattern admits atoms, conjunctions and fresh existentials.
/// Universal quantifiers and scope collisions remain explicit residue.
fn prohibited_pattern_atoms(
    formula: &Formula,
    occupied: &mut BTreeSet<String>,
    atoms: &mut Vec<RcAtom>,
    identities: &mut Vec<RcTermIdentityTest>,
) -> Result<(), RcViolationGap> {
    if let Some(test) = term_identity_literal(formula)? {
        identities.push(test);
        return Ok(());
    }
    match formula {
        Formula::And(conjuncts) => {
            for conjunct in conjuncts {
                prohibited_pattern_atoms(conjunct, occupied, atoms, identities)?;
            }
        }
        Formula::Exists { vars, body } => {
            bind_violation_existentials(vars, occupied)?;
            prohibited_pattern_atoms(body, occupied, atoms, identities)?;
        }
        atom @ Formula::Atom { .. } => atoms.extend(
            formula_atom_to_rc_atoms(atom, AtomPosition::Body)
                .map_err(|_| RcViolationGap::UnsupportedConsequent)?,
        ),
        _ => return Err(RcViolationGap::UnsupportedConsequent),
    }
    Ok(())
}

/// Negate an obligation atom (possibly existentially quantified) into one NAF
/// probe, or a prohibited positive pattern into positive body atoms. Quantifier
/// alternation and shadowing are refused rather than flattened into a different law.
/// N-ary obligations are refused because negating their reified conjunction would
/// require a disjunction, which this Horn body cannot represent.
fn negate_consequent_conjunct(
    conjunct: &Formula,
    occupied: &mut BTreeSet<String>,
    identities: &mut Vec<RcTermIdentityTest>,
) -> Result<Vec<RcAtom>, RcViolationGap> {
    if let Some(mut test) = term_identity_literal(conjunct)? {
        test.expected = !test.expected;
        identities.push(test);
        return Ok(Vec::new());
    }
    match conjunct {
        Formula::Not(inner) => {
            pattern_free_variables(inner, &BTreeSet::new(), occupied)?;
            let mut atoms = Vec::new();
            prohibited_pattern_atoms(inner, occupied, &mut atoms, identities)?;
            Ok(atoms)
        }
        Formula::Exists { .. } => {
            pattern_free_variables(conjunct, &BTreeSet::new(), occupied)?;
            let mut inner = conjunct;
            while let Formula::Exists { vars, body } = inner {
                bind_violation_existentials(vars, occupied)?;
                inner = body;
            }
            if !matches!(inner, Formula::Atom { .. }) {
                return Err(RcViolationGap::UnsupportedConsequent);
            }
            negate_consequent_conjunct(inner, occupied, identities)
        }
        atom @ Formula::Atom { .. } => {
            let mut atoms = formula_atom_to_rc_atoms(atom, AtomPosition::Body)
                .map_err(|_| RcViolationGap::UnsupportedConsequent)?;
            let [single] = atoms.as_mut_slice() else {
                return Err(RcViolationGap::UnsupportedConsequent);
            };
            single.negated = true;
            Ok(atoms)
        }
        _ => Err(RcViolationGap::UnsupportedConsequent),
    }
}

/// Lower a top-level (already NNF + Skolemized) formula: peel the universal closure, flatten
/// a top-level conjunction into independent clauses, and lower each clause — pushing an
/// [`RcRule`] when it is a Horn clause of binary atoms, else recording an honest residue
/// entry keyed on the ORIGINAL `source` formula (so the disclosure is stable and names the
/// `FormulaShape` constructs that exceeded the fragment).
fn lower_formula_top(
    normalized: &Formula,
    source: &Formula,
    rules: &mut Vec<RcRule>,
    residue: &mut BTreeSet<String>,
) {
    match normalized {
        // A universal binder merely closes the rule's variables.
        Formula::Forall { body, .. } => lower_formula_top(body, source, rules, residue),
        // A conjunction at the top is independent clauses / assertions.
        Formula::And(fs) => {
            for f in fs {
                lower_formula_top(f, source, rules, residue);
            }
        }
        // A clause (disjunction of literals) or a bare atom.
        clause => match lower_formula_clause(clause) {
            Ok(rule) => rules.push(rule),
            Err(reason) => {
                residue.insert(formula_residue_reason(source, reason));
            }
        },
    }
}

/// The stable, self-describing residue note for a carried (non-Horn) formula: the specific
/// reason, the closed [`FormulaShape`] tag set naming *which* first-order constructs exceed
/// the fragment, and the formula's alpha-normalized content-key digest (so two
/// alpha-equivalent formulas disclose identically and the goldens stay byte-stable).
fn formula_residue_reason(source: &Formula, reason: &str) -> String {
    let tags = source
        .shape_tags()
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join("+");
    format!(
        "{reason} [{tags}] [{}]",
        sha256_12(source.content_key().as_str())
    )
}

/// Flatten a (possibly nested) disjunction into its flat list of clause literals. NNF
/// leaves an implication body as a nested `Or` tree, so `Or[Or[a,b],c]` must read as the
/// flat clause `a ∨ b ∨ c` for the Horn check to see one head + N body literals.
fn flatten_or<'a>(f: &'a Formula, out: &mut Vec<&'a Formula>) {
    match f {
        Formula::Or(fs) => fs.iter().for_each(|x| flatten_or(x, out)),
        other => out.push(other),
    }
}

/// Lower one Horn clause or positive existential dependency. Exactly one positive
/// head group is allowed; it may contain conjuncts and existential binders. Negative
/// atomic clause literals become positive body atoms (`H ∨ ¬B` ≡ `B → H`).
fn lower_formula_clause(clause: &Formula) -> Result<RcRule, &'static str> {
    // A clause may be a nested Or tree after NNF; flatten it into a flat literal list
    // before the Horn check so one head + N negated body literals are seen correctly.
    let mut literals: Vec<&Formula> = Vec::new();
    flatten_or(clause, &mut literals);

    let mut head: Option<&Formula> = None;
    let mut body_atoms: Vec<&Formula> = Vec::new();
    for lit in literals {
        match lit {
            Formula::Atom { .. } | Formula::And(_) | Formula::Exists { .. } => {
                if head.is_some() {
                    // Two positive literals → not Horn (a disjunctive head).
                    return Err("disjunctive head: clause is not Horn (>1 positive literal)");
                }
                head = Some(lit);
            }
            // `¬B` in the clause becomes a positive body atom `B` in the rule.
            Formula::Not(inner) if matches!(**inner, Formula::Atom { .. }) => {
                body_atoms.push(inner);
            }
            _ => return Err("non-relational-core formula (not a Horn clause of binary atoms)"),
        }
    }

    let head = head.ok_or("headless clause (no positive literal; an integrity constraint)")?;
    // Build the reified body FIRST — a head n-ary atom's range-restriction check needs the
    // set of variables the body binds. Each body atom lowers to one (binary/unary) or
    // several (reified n-ary) atoms.
    let mut body: Vec<RcAtom> = Vec::with_capacity(body_atoms.len());
    let mut numeric = Vec::new();
    for a in &body_atoms {
        if let Some(call) = numeric::lower(a)? {
            numeric.push(call);
        } else {
            body.extend(formula_atom_to_rc_atoms(a, AtomPosition::Body)?);
        }
    }
    let numeric = numeric::schedule(numeric, body_bound_vars(&body))?;
    // Every entry path uses the relational core's typed total order. No lexical
    // sort-key reconstruction or source-IR metadata participates in this order.
    body.sort_unstable();

    head::lower(head, body, numeric)
}

/// The set of variable names the body binds (either subject or object position of any body
/// atom) — the frontier available to a head atom's range-restriction check.
fn body_bound_vars(body: &[RcAtom]) -> BTreeSet<String> {
    let mut vars = BTreeSet::new();
    for atom in body.iter().filter(|atom| !atom.negated) {
        if let RcTerm::Var(v) = &atom.subject {
            vars.insert(v.clone());
        }
        if let RcTerm::Var(v) = &atom.object {
            vars.insert(v.clone());
        }
    }
    vars
}

/// Lower a [`Formula::Atom`] to one or more binary [`RcAtom`]s. A binary atom is a
/// direct triple; every other fixed arity is **reified** into a conjunction of
/// ordinary binary atoms over a single reifier node `R` (the flat-binary n-ary
/// encoding): `logic:instanceOf(R, Rel) ∧ logic:naryArg0(R, a₀) ∧ …`. A clause
/// literal is always positive in the rule (strong negation `¬B` was peeled into a
/// positive body atom by [`lower_formula_clause`]).
///
/// - arity 2 → the direct `subject predicate object` triple (unchanged binary path).
/// - arity 1 → `logic:instanceOf(a₀, Rel)` — unary predication under the HiLog reflection.
/// - arity ≥ 3, **body** → the reified conjunction over a fresh join variable `R`.
///   `R` is keyed on the atom's *raw syntactic form* (relation + ordered argument
///   term keys, with authored variable names intact) via [`sha256_12`], so distinct
///   atoms `rel(?x,?y,?z)` and `rel(?u,?v,?w)` get distinct reifier vars (their raw
///   keys differ) while two occurrences of the *same* atom share one `R`. This keying
///   is order-independent of body position, so the canonical body sort in
///   [`lower_formula_clause`] keeps rule identity stable regardless of authored order —
///   and it is NOT the alpha-normalized `content_key`, which would unsoundly collapse
///   `rel(?x,?y,?z)` and `rel(?u,?v,?w)` into one variable.
/// - arity ≥ 3, **head** → deriving a new n-ary tuple; handled by the head-derivation
///   lowering (a conjunctive existential rule), not this per-atom converter.
fn formula_atom_to_rc_atoms(
    atom: &Formula,
    pos: AtomPosition,
) -> Result<Vec<RcAtom>, &'static str> {
    let Formula::Atom { relation, args } = atom else {
        return Err("clause literal is not an atom");
    };
    let Term::Iri(rel) = relation else {
        return Err("non-IRI relation in atom");
    };
    if rel.starts_with(CONSTRAINT_SUPPORT_NAMESPACE) {
        return Err("compiler-private constraint support predicates cannot be authored");
    }
    if rel == &format!("{LOGIC_NAMESPACE}termSameComponent") {
        return Err("component identity is supported only as a bound integrity filter");
    }
    if NumericOperator::from_iri(rel).is_some() {
        return Err("interpreted numeric relation is legal only in a positive rule antecedent");
    }
    if TermKindPredicate::from_relation(rel).is_some() {
        return Err("intrinsic term-kind relations require their native filter lowering");
    }
    if matches!(
        rel.strip_prefix(LOGIC_NAMESPACE),
        Some("termEqual" | "termDistinct")
    ) {
        let [left, right] = args.as_slice() else {
            return Err("native equality requires exactly two operands");
        };
        return Ok(vec![RcAtom {
            subject: formula_term_to_rc(left, true)?,
            predicate: rel.clone(),
            object: formula_term_to_rc(right, true)?,
            negated: false,
        }]);
    }
    match args.len() {
        2 => {
            let subject = formula_term_to_rc(&args[0], false)?;
            let object = formula_term_to_rc(&args[1], true)?;
            Ok(vec![RcAtom {
                subject,
                predicate: rel.clone(),
                object,
                negated: false,
            }])
        }
        1 => {
            // Unary predication Rel(a) ≡ instanceOf(a, Rel) under the HiLog reflection.
            let subject = formula_term_to_rc(&args[0], false)?;
            Ok(vec![RcAtom {
                subject,
                predicate: instance_of_iri(),
                object: RcTerm::Iri(rel.clone()),
                negated: false,
            }])
        }
        0 => {
            Err("nullary atom (a proposition constant is not representable in the relational core)")
        }
        _ => match pos {
            AtomPosition::Body => {
                // Reified argument terms (object position: variables, IRIs, literals
                // are all legal). A sequence-marker argument rejects here, keeping a
                // genuinely-variadic atom as residue.
                let arg_terms: Vec<RcTerm> = args
                    .iter()
                    .map(|a| formula_term_to_rc(a, true))
                    .collect::<Result<_, _>>()?;
                // Reifier join variable keyed on the raw syntactic atom (relation +
                // ordered argument term keys). Order-independent of body position;
                // distinct atoms → distinct vars; identical atoms → shared var.
                let mut syntactic_key = rel.clone();
                for t in &arg_terms {
                    syntactic_key.push('\u{1f}');
                    syntactic_key.push_str(&t.key());
                }
                // The reifier name is deliberately underscore-free and letter-first for
                // portability across text projections. `naryB` = the reified BODY join reifier
                // (distinct namespace from the `naryH` head reifier).
                let reifier = RcTerm::Var(format!("?naryB{}", sha256_12(&syntactic_key)));
                let mut out = Vec::with_capacity(arg_terms.len() + 1);
                out.push(RcAtom {
                    subject: reifier.clone(),
                    predicate: instance_of_iri(),
                    object: RcTerm::Iri(rel.clone()),
                    negated: false,
                });
                for (i, obj) in arg_terms.into_iter().enumerate() {
                    out.push(RcAtom {
                        subject: reifier.clone(),
                        predicate: nary_arg_iri(i),
                        object: obj,
                        negated: false,
                    });
                }
                Ok(out)
            }
            // An n-ary atom deriving a new tuple in the head is handled by the
            // head-derivation lowering, which [`lower_formula_clause`] dispatches
            // before reaching this per-atom converter.
            AtomPosition::Head => Err("n-ary atom in rule head (deriving a new tuple)"),
        },
    }
}

/// Convert an IR [`Term`] to an [`RcTerm`]. `is_object` gates a literal to the object slot.
/// Literal terms carry the complete native RDF value, without datatype or language loss.
fn formula_term_to_rc(term: &Term, is_object: bool) -> Result<RcTerm, &'static str> {
    match term {
        // RcTerm::Var carries the `?` sigil (the surface convention Term drops).
        Term::Var(name) => Ok(RcTerm::Var(format!("?{name}"))),
        Term::Iri(iri) => Ok(RcTerm::Iri(iri.clone())),
        Term::Literal(literal) => {
            if !is_object {
                return Err("literal in subject position (only an object may be a literal)");
            }
            Ok(RcTerm::Literal(literal.clone()))
        }
        Term::SequenceMarker(_) => {
            Err("sequence marker (variadic) is not representable in the relational core")
        }
        // The relational core is function-free (flat Datalog): a compound function term has no
        // subject/predicate/object slot. This is the seam where a later step lowers an
        // application — e.g. by flattening `cons(H, T)` to a reifier individual with functional
        // argument predicates — rather than silently dropping structure here.
        Term::App { .. } => Err(
            "compound function term (application) is not representable in the function-free \
                 relational core",
        ),
    }
}

// --------------------------------------------------------------------------- //
// Negation-normal form
// --------------------------------------------------------------------------- //

/// Rewrite a formula into negation-normal form: eliminate `→` and `↔`, then push every
/// negation inward (De Morgan + quantifier duality) until it sits only on atoms.
fn nnf(formula: &Formula) -> Formula {
    nnf_inner(formula, false)
}

/// `neg` = an odd number of negations encloses this node; carry it inward.
fn nnf_inner(f: &Formula, neg: bool) -> Formula {
    match f {
        Formula::Atom { .. } => {
            if neg {
                Formula::Not(Box::new(f.clone()))
            } else {
                f.clone()
            }
        }
        Formula::Not(inner) => nnf_inner(inner, !neg),
        Formula::And(fs) => {
            let parts: Vec<Formula> = fs.iter().map(|x| nnf_inner(x, neg)).collect();
            if neg {
                Formula::Or(parts) // ¬(φ ∧ ψ) ≡ ¬φ ∨ ¬ψ
            } else {
                Formula::And(parts)
            }
        }
        Formula::Or(fs) => {
            let parts: Vec<Formula> = fs.iter().map(|x| nnf_inner(x, neg)).collect();
            if neg {
                Formula::And(parts) // ¬(φ ∨ ψ) ≡ ¬φ ∧ ¬ψ
            } else {
                Formula::Or(parts)
            }
        }
        Formula::Implies(a, b) => {
            // φ → ψ ≡ ¬φ ∨ ψ
            let rewritten = Formula::Or(vec![Formula::Not(a.clone()), (**b).clone()]);
            nnf_inner(&rewritten, neg)
        }
        Formula::Iff(a, b) => {
            // φ ↔ ψ ≡ (φ → ψ) ∧ (ψ → φ)
            let rewritten = Formula::And(vec![
                Formula::Implies(a.clone(), b.clone()),
                Formula::Implies(b.clone(), a.clone()),
            ]);
            nnf_inner(&rewritten, neg)
        }
        Formula::Forall { vars, body } => {
            let inner = Box::new(nnf_inner(body, neg));
            if neg {
                Formula::Exists {
                    vars: vars.clone(),
                    body: inner, // ¬∀x.φ ≡ ∃x.¬φ
                }
            } else {
                Formula::Forall {
                    vars: vars.clone(),
                    body: inner,
                }
            }
        }
        Formula::Exists { vars, body } => {
            let inner = Box::new(nnf_inner(body, neg));
            if neg {
                Formula::Forall {
                    vars: vars.clone(),
                    body: inner, // ¬∃x.φ ≡ ∀x.¬φ
                }
            } else {
                Formula::Exists {
                    vars: vars.clone(),
                    body: inner,
                }
            }
        }
    }
}

// --------------------------------------------------------------------------- //
// Existential Skolemization (constants only)
// --------------------------------------------------------------------------- //

/// Skolemize a leading existential prefix over a quantifier-free matrix, replacing each
/// `∃`-bound variable with a fresh Skolem-constant IRI derived deterministically from the
/// formula's alpha-normalized content key (so two alpha-equivalent formulas, however
/// constructed, get identical witnesses). A formula with no leading `∃`, or whose matrix
/// still holds a quantifier (`∃` under `∀` ⇒ a Skolem *function*; or an inner binder ⇒ a
/// capture hazard), is returned unchanged — the lowering then flags the surviving `∃`.
fn skolemize(formula: Formula) -> Formula {
    if !matches!(formula, Formula::Exists { .. }) {
        return formula;
    }
    let seed = sha256_12(formula.content_key().as_str());
    let mut names: Vec<String> = Vec::new();
    let matrix = peel_exists(formula.clone(), &mut names);
    if has_quantifier(&matrix) {
        return formula;
    }
    let subs: Vec<(String, String)> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.clone(), format!("{LOGIC_NAMESPACE}skolem/{seed}-{i}")))
        .collect();
    subst_formula(matrix, &subs)
}

/// Peel a leading existential prefix, collecting its bound-variable names in order.
fn peel_exists(f: Formula, names: &mut Vec<String>) -> Formula {
    match f {
        Formula::Exists { vars, body } => {
            names.extend(vars);
            peel_exists(*body, names)
        }
        other => other,
    }
}

/// `true` if any quantifier appears anywhere in `f`.
fn has_quantifier(f: &Formula) -> bool {
    match f {
        Formula::Forall { .. } | Formula::Exists { .. } => true,
        Formula::Atom { .. } => false,
        Formula::Not(b) => has_quantifier(b),
        Formula::Implies(a, b) | Formula::Iff(a, b) => has_quantifier(a) || has_quantifier(b),
        Formula::And(fs) | Formula::Or(fs) => fs.iter().any(has_quantifier),
    }
}

/// Substitute each `(var → IRI)` binding into every atom term of a quantifier-free matrix.
fn subst_formula(f: Formula, subs: &[(String, String)]) -> Formula {
    match f {
        Formula::Atom { relation, args } => Formula::Atom {
            relation,
            args: args.into_iter().map(|t| subst_term(t, subs)).collect(),
        },
        Formula::Not(b) => Formula::Not(Box::new(subst_formula(*b, subs))),
        Formula::And(fs) => Formula::And(fs.into_iter().map(|x| subst_formula(x, subs)).collect()),
        Formula::Or(fs) => Formula::Or(fs.into_iter().map(|x| subst_formula(x, subs)).collect()),
        Formula::Implies(a, b) => Formula::Implies(
            Box::new(subst_formula(*a, subs)),
            Box::new(subst_formula(*b, subs)),
        ),
        Formula::Iff(a, b) => Formula::Iff(
            Box::new(subst_formula(*a, subs)),
            Box::new(subst_formula(*b, subs)),
        ),
        // Unreachable for a quantifier-free matrix, but total for safety.
        other => other,
    }
}

/// Replace a variable term with its Skolem IRI if bound by `subs`; else leave it. A shadowed
/// name appears more than once in `subs`; the matrix occurrence is bound by the *innermost*
/// enclosing quantifier, so the search runs in reverse — innermost binding wins.
fn subst_term(t: Term, subs: &[(String, String)]) -> Term {
    if let Term::Var(name) = &t {
        for (var, iri) in subs.iter().rev() {
            if var == name {
                return Term::Iri(iri.clone());
            }
        }
    }
    t
}

/// The full SHA-256 digest of a framed structural key, used for projection record IRIs.
fn sha256_hex(s: &str) -> String {
    use sha2::{Digest, Sha256};
    purrdf_hash::hex::encode(&Sha256::digest(s.as_bytes()))
}

fn fact_iri(atom: &RcAtom) -> String {
    format!(
        "{LOGIC_NAMESPACE}relational-core/fact/{}",
        sha256_hex(&atom.key())
    )
}
fn atom_node_iri(prefix: &str, key: &str) -> String {
    format!(
        "{LOGIC_NAMESPACE}relational-core/{prefix}/{}",
        sha256_hex(key)
    )
}

#[path = "relational_core.tests.rs"]
#[cfg(test)]
mod tests;
