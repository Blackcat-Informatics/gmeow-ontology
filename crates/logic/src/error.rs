// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Reasoning-core diagnostic kinds.
//!
//! The reasoning core loads the RDF 1.2 carrier into world-indexed stores,
//! lowers the compiled intermediate representation into the runtime rule form,
//! drives the forward and backward engines, and derives the teleology,
//! transaction, transition, obligation, counterfactual, and probabilistic
//! consequences — each a HARD failure surface (no-optionality): a malformed
//! carrier node, an ill-formed query program, an engine that refuses, or a
//! derivation precondition that does not hold must surface as a typed diagnostic
//! rather than a bare string. Each defect is a
//! [`gmeow_errors::DiagKind`] declared through the shared diagnostic
//! macros under the `logic.*` code
//! namespace, so the reasoning core reports on the shared substrate.
//!
//! Conditions preserve authored details; source-capability refusals additionally
//! identify their selected profile, source and world. The area codes track the
//! core's subsystem boundaries so a downstream reader can key on the defect.

use gmeow_errors::{Code, FindingCategory, Grade, Severity, Standpoint, define_diag_kind};

/// Construct a reasoning-result refusal for an explicitly selected profile.
/// Shared math and its admitted financial caller preserve the same diagnostic
/// kind while supplying their distinct profile identity as data.
pub(crate) fn profile_result(profile: &str, detail: impl Into<String>) -> gmeow_errors::Diag {
    gmeow_errors::Diag::of_kind(Result::new(format!("{profile}: {}", detail.into())))
}

/// All evaluated builtin refusals retained at the production chase boundary.
#[derive(Debug)]
pub struct BuiltinRefusal {
    /// Original diagnostics, including every downcastable native cause.
    pub failures: Vec<gmeow_errors::Diag>,
}

impl std::fmt::Display for BuiltinRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "native engine refused the selected operation on a moded-builtin gap"
        )?;
        for failure in &self.failures {
            write!(formatter, "; {failure}")?;
        }
        Ok(())
    }
}

impl std::error::Error for BuiltinRefusal {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.failures
            .first()?
            .inner()
            .source
            .as_deref()
            .map(|source| source as &(dyn std::error::Error + 'static))
    }
}

/// The grade every reasoning-core diagnostic carries: a hard modeling-discipline
/// violation at the binding standpoint. The core admits no degraded fallback, so
/// each condition is an `Error`.
macro_rules! logic_grade {
    () => {
        Grade::new(
            Severity::Error,
            FindingCategory::ModelingDisciplineViolation,
            Standpoint::Binding,
        )
    };
}

gmeow_errors::impl_diag_kind! {
    BuiltinRefusal;
    code = "logic.builtin-refusal";
    grade = logic_grade!();
}

define_diag_kind! {
    native_cause;
    /// A caller's embedded-canon proof request is outside the native request profile.
    pub struct CanonProofRequest { detail: String }
    code = "logic.canon-proof-request";
    grade = logic_grade!();
    message = "{}", detail;
    failure_class = "https://blackcatinformatics.ca/logic/CanonProofRequestRefusal";
}

define_diag_kind! {
    /// A unit-price multiplication used a different counted asset or count frame.
    pub struct UnitPriceUnitMismatch { price: String, quantity: String, detail: String }
    code = "logic.finance.unit-price-unit-mismatch";
    grade = logic_grade!();
    message = "unit price {} and counted quantity {} have incompatible units: {}", price, quantity, detail;
    failure_class = "https://blackcatinformatics.ca/gmeow/UnitPriceUnitMismatch";
}

define_diag_kind! {
    /// A unit-price multiplication requested a currency other than its numerator frame.
    pub struct UnitPriceCurrencyMismatch { price: String, quoted: String, requested: String }
    code = "logic.finance.unit-price-currency-mismatch";
    grade = logic_grade!();
    message = "unit price {} uses currency frame {}, but the calculation requests {}", price, quoted, requested;
    failure_class = "https://blackcatinformatics.ca/gmeow/UnitPriceCurrencyMismatch";
}

define_diag_kind! {
    /// A runtime intermediate-representation constructor rejected its input: a
    /// malformed rule/query IR node, an empty term name, or a well-formedness
    /// precondition on the runtime AST that does not hold.
    pub struct Ir { detail: String }
    code = "logic.ir";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// The query-program frontend failed: an unparsable directive, atom, term, or
    /// rule clause, an unresolved prefix, or a goal that is not well formed.
    pub struct Query { detail: String }
    code = "logic.query";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// The reasoning driver failed to assemble or fold a closure: a premise/row it
    /// could not decode, a term it could not re-materialize into an RDF term, or a
    /// contract it could not resolve.
    pub struct Reason { detail: String }
    code = "logic.reason";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// The native engine declined to execute a program for a reason it names. It did
    /// not fail and it decided nothing: `reason` says what was declined, `gaps` are
    /// the particulars the refusing step reported, and `bounds` are the analysis bounds
    /// that coarsened or stopped part of the analysis, so a finer one might have decided (each
    /// names the bound and its measured size). A bound is not itself a gap in the program: it
    /// says the analysis was coarser, so with a bound present the gaps are the cycles the
    /// coarser analysis found, not proof that the program is at fault.
    pub struct NativeRefusal { reason: String, gaps: Vec<String>, bounds: Vec<String> }
    code = "logic.reason.native-refusal";
    grade = logic_grade!();
    message = "{}: {:?}; analysis bounds: {:?}", reason, gaps, bounds;
    failure_class = "https://blackcatinformatics.ca/logic/NativeEngineRefusal";
}

define_diag_kind! {
    /// A selected native source profile cannot certify its required capability.
    /// Refusal precedes execution and cannot become a complete logical verdict.
    pub struct NativeCoverage { profile: String, source: String, world: String, detail: String }
    code = "logic.native-coverage";
    grade = logic_grade!();
    message = "profile {} source {} world {}: {}", profile, source, world, detail;
    failure_class = "https://blackcatinformatics.ca/logic/NativeSourceCoverageRefusal";
}

define_diag_kind! {
    /// A native entailment service refused its selected operation. The typed
    /// disposition and original upstream cause remain attached to the shared Diag.
    pub struct DlService {
        kind: crate::reasoner_services::DlServiceFailureKind,
        cause: std::sync::Arc<dyn std::error::Error + Send + Sync>
    }
    code = "logic.dl-service";
    grade = logic_grade!();
    message = "purrdf entail service refused: {}", cause;
    failure_class = "https://blackcatinformatics.ca/logic/DirectSemanticsServiceRefusal";
    source = failure => Some(failure.cause.as_ref());
}

define_diag_kind! {
    /// A native integrity builtin refused; preserve its original typed cause.
    pub struct NativeBuiltin {
        operation: String,
        cause: std::sync::Arc<purrdf::sparql::EvalError>
    }
    code = "logic.native-builtin";
    grade = logic_grade!();
    message = "native builtin {} refused: {}", operation, cause;
    failure_class = "https://blackcatinformatics.ca/logic/NativeBuiltinEvaluationRefusal";
    source = failure => Some(failure.cause.as_ref());
}

define_diag_kind! {
    /// The exact original native source admission refuses the selected operation
    /// before any writer runs. Typed boundaries distinguish malformed grammar
    /// from a valid unsupported semantic profile; neither becomes consistency.
    pub struct NativeSourceAdmission {
        input_contract: [u8; 32],
        admission: crate::reason::refute::ClassAdmissionObservation
    }
    code = "logic.native-source-admission";
    grade = logic_grade!();
    message = "selected native source admission refused before execution";
    failure_class = "https://blackcatinformatics.ca/logic/NativeSourceAdmissionRefusal";
}

define_diag_kind! {
    /// A retained comparison engine refused a program or dataset: a load/parse
    /// failure or a chase that could not close.
    pub struct Engine { detail: String }
    code = "logic.engine";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// The runtime pin's typed refusal when a live [`EngineContract`]
    /// descriptor differs from the descriptor a consumer pinned: answers minted
    /// under the pinned contract must not be trusted against a drifted engine, so
    /// the mismatch is a distinct hard failure rather than the generic reasoning
    /// [`Reason`] kind.
    ///
    /// [`EngineContract`]: crate::runtime::EngineContract
    pub struct ContractDrift { detail: String }
    code = "logic.contract-drift";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// The native physical execution core failed: a chase, semi-naive, magic-sets,
    /// or parity step that could not evaluate.
    pub struct Physical { detail: String }
    code = "logic.physical";
    grade = logic_grade!();
    message = "{}", detail;
}

/// Typed evidence for a numeric physical-execution failure.
///
/// This value is the downcastable source payload of the existing
/// [`Physical`] diagnostic kind. It is never used as a function error type:
/// every failing boundary returns [`gmeow_errors::Diag`], while cached plan
/// preparation retains a clone solely to mint a fresh diagnostic per caller.
#[derive(Debug, Clone)]
pub struct Numeric {
    pub rule: String,
    pub operation: String,
    pub operands: String,
    pub datatype: String,
    pub detail: String,
}

impl std::fmt::Display for Numeric {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "numeric rule {} operation {} operands {} datatype {}: {}; selected operation is incomplete",
            self.rule, self.operation, self.operands, self.datatype, self.detail
        )
    }
}

impl std::error::Error for Numeric {}

/// Typed evidence for a rule head the restricted chase refuses.
///
/// This value is the downcastable source payload of the [`Physical`] diagnostic the
/// head-shape check returns, at formula lowering and at rule preparation alike. It
/// names the rule and its head relations, so an author can find the formula.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedRuleHead {
    /// The content-addressed firing identity of the refused rule.
    pub rule: String,
    /// The relation IRIs of the head: the predicate of each plain atom, the typed
    /// relation of each reified tuple, and the predicate of a positional argument atom
    /// whose subject has no typing atom; sorted and de-duplicated.
    pub head_relations: Vec<String>,
    /// Which requirement of a reified tuple the head does not meet.
    pub detail: String,
}

impl std::fmt::Display for RefusedRuleHead {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "rule <{}> with head relations [", self.rule)?;
        for (index, relation) in self.head_relations.iter().enumerate() {
            if index > 0 {
                formatter.write_str(", ")?;
            }
            write!(formatter, "<{relation}>")?;
        }
        write!(formatter, "]: {}", self.detail)
    }
}

impl std::error::Error for RefusedRuleHead {}

define_diag_kind! {
    /// A teleology derivation precondition does not hold: a goal, plan, outcome,
    /// action-schema, gate-probe, or deontic node missing a required property, an
    /// unrenderable reifier, or a malformed duration/instant.
    pub struct Teleology { detail: String }
    code = "logic.teleology";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// A transaction derivation precondition does not hold: a malformed transaction
    /// program, an unresolved step/protocol/isolation node, a view classification
    /// that could not close, or a conflict edge that could not be assembled.
    pub struct Transaction { detail: String }
    code = "logic.transaction";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// A transition derivation precondition does not hold: an elementary update
    /// that is not well formed, a transition fact that could not be keyed or
    /// reified, or a world-quad sort that could not close.
    pub struct Transition { detail: String }
    code = "logic.transition";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// The native reasoning oracle / cross-check failed: an EL/DL entailment run or
    /// a divergence fold that could not complete.
    pub struct Oracle { detail: String }
    code = "logic.oracle";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// A certificate/certifier step failed: a proof obligation that could not be
    /// assembled or a certificate that could not be emitted.
    pub struct Certify { detail: String }
    code = "logic.certify";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// A provenance derivation failed: a derivation-graph edge or attribution that
    /// could not be assembled.
    pub struct Provenance { detail: String }
    code = "logic.provenance";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// An obligation derivation precondition does not hold: a deontic obligation or
    /// entrenchment node missing a required property, or a verdict that could not
    /// close.
    pub struct Obligation { detail: String }
    code = "logic.obligation";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// A counterfactual derivation failed: an intervention world that could not be
    /// built, or a counterfactual query that could not be evaluated.
    pub struct Counterfactual { detail: String }
    code = "logic.counterfactual";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// A probabilistic derivation failed: a probability/confidence fact that could
    /// not be lowered, or a probabilistic model that could not be evaluated.
    pub struct Probabilistic { detail: String }
    code = "logic.probabilistic";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// The world-indexed store failed to load, index, or query the carrier: a
    /// malformed quad, an absent world, or a select that could not be evaluated.
    pub struct Store { detail: String }
    code = "logic.store";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// The compiler-IR → runtime lowering failed: an axiom/rule that could not be
    /// bridged into the runtime rule form.
    pub struct Lower { detail: String }
    code = "logic.lower";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// A verify-lane step failed: a governance/verify query or gap-finding fold
    /// that could not close.
    pub struct Verify { detail: String }
    code = "logic.verify";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// A foundation multi-world chase step failed: a world that could not be chased
    /// or a foundation quad that could not be assembled.
    pub struct Foundation { detail: String }
    code = "logic.foundation";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// The relational-core waist failed: a formula/rule that could not be lowered
    /// into the relational core, or a core term that could not be read.
    pub struct RelationalCore { detail: String }
    code = "logic.relational-core";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    native_cause;
    /// A result-family projection failed: a result shape or result-RDF row that
    /// could not be assembled or rendered.
    pub struct Result { detail: String }
    code = "logic.result";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// A reference-resolution step failed: a reference that could not be resolved
    /// to a known node or contract.
    pub struct Reference { detail: String }
    code = "logic.reference";
    grade = logic_grade!();
    message = "{}", detail;
}

define_diag_kind! {
    /// A valid contextual formula has no procedure in the selected finite
    /// fragment. This is capability refusal, never a syntax or truth judgment.
    pub struct ContextualFragment { detail: String }
    code = "logic.contextual-fragment";
    grade = Grade::new(Severity::Error, FindingCategory::UnsupportedSemanticFeature, Standpoint::Binding);
    message = "{}", detail;
    failure_class = "https://blackcatinformatics.ca/logic/ContextualFragmentRefusal";
}

define_diag_kind! {
    /// Journal admission stopped at its declared finite input envelope. This
    /// records an incomplete check, never an invalid chain or a false formula.
    pub struct TemporalJournalAdmission { detail: String }
    code = "logic.temporal-journal-admission";
    grade = Grade::new(Severity::Error, FindingCategory::IncompleteCheck, Standpoint::Binding);
    message = "{}", detail;
    failure_class = "https://blackcatinformatics.ca/logic/TemporalJournalAdmissionExhaustion";
}

/// The complete reasoning-core diagnostic-code catalog, in registration order.
/// Every [`gmeow_errors::DiagKind`] minted in the crate appears here
/// exactly once — [`register_all`] seeds them and the collision test proves the
/// code strings are distinct.
pub const LOGIC_DIAG_CODES: &[&str] = &[
    BuiltinRefusal::CODE,
    Ir::CODE,
    Query::CODE,
    Reason::CODE,
    CanonProofRequest::CODE,
    NativeRefusal::CODE,
    DlService::CODE,
    NativeBuiltin::CODE,
    NativeCoverage::CODE,
    NativeSourceAdmission::CODE,
    Engine::CODE,
    ContractDrift::CODE,
    Physical::CODE,
    Teleology::CODE,
    Transaction::CODE,
    Transition::CODE,
    Oracle::CODE,
    Certify::CODE,
    Provenance::CODE,
    Obligation::CODE,
    Counterfactual::CODE,
    Probabilistic::CODE,
    Store::CODE,
    Lower::CODE,
    Verify::CODE,
    Foundation::CODE,
    RelationalCore::CODE,
    Result::CODE,
    Reference::CODE,
    ContextualFragment::CODE,
    TemporalJournalAdmission::CODE,
];

/// Eagerly intern every reasoning-core diagnostic code (idempotent).
pub fn register_all() -> Vec<Code> {
    vec![
        BuiltinRefusal::register(),
        Ir::register(),
        Query::register(),
        Reason::register(),
        CanonProofRequest::register(),
        NativeRefusal::register(),
        DlService::register(),
        NativeBuiltin::register(),
        NativeCoverage::register(),
        NativeSourceAdmission::register(),
        Engine::register(),
        ContractDrift::register(),
        Physical::register(),
        Teleology::register(),
        Transaction::register(),
        Transition::register(),
        Oracle::register(),
        Certify::register(),
        Provenance::register(),
        Obligation::register(),
        Counterfactual::register(),
        Probabilistic::register(),
        Store::register(),
        Lower::register(),
        Verify::register(),
        Foundation::register(),
        RelationalCore::register(),
        Result::register(),
        Reference::register(),
        ContextualFragment::register(),
        TemporalJournalAdmission::register(),
    ]
}

#[path = "error.tests.rs"]
#[cfg(test)]
mod tests;
