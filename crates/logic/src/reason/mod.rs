// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Native, ontology-independent OWL-2 reasoning.
//!
//! This module hosts fixed, built-in entailment rule sets — an intrinsic
//! entailment calculus — that run over an arbitrary TBox/ABox through the world-scoped
//! ternary gmeow encoding. Unlike the user-authored `logic:` programs the
//! the compiler pipeline projects, these rule sets are intrinsic to the
//! reasoner: they encode the OWL semantics themselves, not a domain ontology.
//!
//! Provides the EL subsumption closure ([`el`]), the predicate-as-DATA RL/DL
//! native closure ([`rl`] + [`dl`]), and the divergence ledger ([`ledger`])
//! comparing native results against captured external corpora.

pub mod artifacts;
pub(crate) mod builtin_gap;
pub(crate) mod dataset;
mod execution_cbor;
mod session;
pub(crate) use session::NativeReasoningSession;
pub mod dl;
pub mod el;
pub(crate) mod enactment;
pub use enactment::{ConstraintFinding, grade_constraints};
mod leave_one_out;
pub mod ledger;
pub mod math_gate;
pub mod perf_ledger;
mod program;
pub use program::{PreparedReasoningInput, prepare_reasoning_input};
mod claims;
pub mod prepared_canon;
mod source_admission;
pub use claims::{
    ClaimIngress, ReadClaim, UnreadClaim, UnreadReason, prepare_selected_theory_input,
};
pub(crate) use source_admission::selected_denials;
pub use source_admission::{
    NativeSourceAdmission, NativeSourceDisposition, NativeSourceDrop, NonEntailmentSourceBoundary,
    SelectedNonEntailment, SelectedNonEntailmentDisposition, SelectedNonEntailmentObligation,
    reason_admitted_theory_within,
};
pub mod refute;
pub mod rl;
mod schema;
pub(crate) use schema::laws as schema_laws;
pub(crate) mod source_existentials;
#[cfg(test)]
mod test_support;
#[cfg(test)]
pub(crate) use test_support::reason_closure;
pub(crate) mod value;

pub use dl::{DlGap, DlVerdict, InconsistencyWitness, UnsatClass, dl_consistency};
pub use el::{ElClosure, InferredAxiom, el_closure};
pub use ledger::{
    DivergenceKind, DivergenceLedger, ExternalComparison, LedgerRow, LedgerVerdict, build_ledger,
    compare_external_corpus, divergence_diag_ledger, divergence_findings, dl_gap_rows, enforce,
};
pub use refute::{NativeFragmentRegistry, native_fragment_registry};
pub use rl::{RlClosure, RlTriple, rl_closure};

use crate::facts::TypedFactSet;
use crate::modal::ModalFact;
use crate::oracle::TypedRow;
use crate::query_ir::Budget;
use crate::result::{BudgetLimit, BudgetUsage, ReasoningResult};
use crate::seam::BudgetStatus;
use purrdf::{
    RdfDataset, RdfDatasetBuilder, RdfLiteral, RdfQuad, RdfTerm, RdfTriple, TermRef, TermValue,
};

/// A termination certificate published for an RDF world. When that world's
/// authored rules certify on their own, the certificate covers only those rules,
/// excluding schema laws and other worlds' rules. Otherwise, it records the
/// joint admission that authorized execution.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChaseCertificate {
    /// Named-graph world associated with this certificate.
    pub world: String,
    /// Native input-shape and immutable-definition contract used by a joint
    /// source-bound plan. This is admission scope, never an unrestricted rewrite
    /// certificate or a digest of an entire corpus.
    pub input_contract: [u8; 32],
    /// Termination proof for this world's authored rules when independently
    /// admitted, or the joint execution admission otherwise.
    pub admission: crate::materialize::ChaseAdmission,
}

impl ChaseCertificate {
    /// Project this world-scoped certificate onto the shared diagnostic model.
    #[must_use]
    pub fn to_finding(&self) -> gmeow_errors::Finding {
        let mut finding = self.admission.to_finding();
        finding.message = format!("world <{}>: {}", self.world, finding.message);
        finding.message = format!(
            "input contract {}: {}",
            purrdf_hash::hex::Digest32::new(self.input_contract).to_hex(),
            finding.message,
        );
        finding
    }
}

/// Exact finite capacity of an intrinsic datatype, using the same native authority
/// as compiled datatype plans. Infinite or incompletely bounded spaces return None.
/// Authenticated math observations compare their authored counts with this result.
#[must_use]
pub fn finite_named_datatype_capacity(iri: &str) -> Option<u128> {
    crate::physical::finite_named_capacity(iri)
}

/// The decomposable derivation of one chase-invented null, re-exported so a
/// consumer of [`ReasoningResult`] can explain an invented individual without
/// re-running the chase.
pub use crate::physical::{
    DomainProfile, LogicalGraph, SelectedDomains, SelectedLogicalWorld, WitnessDerivation,
    WitnessHead, WitnessPosition, WitnessScope, WitnessStatement,
};

/// The content-addressed standard-RDF-reification node IRI for a head quad
/// `⟨subject predicate obj⟩`.
///
/// A thin `pub` shim over the crate-internal reifier recipe
/// ([`crate::provenance::reifier_from_strings`]) so a downstream projector (the
/// pipeline's chase-witness diagnostics fold) can address the SAME reifier node the
/// explanation plane already mints — without widening the internal helper.
/// `subject` and `predicate` are bare IRI strings (this wraps them in `<…>`);
/// `obj_n3` is the object already in canonical N3 form (`<iri>` for an IRI object,
/// `"lex"^^<dt>` for a literal) and is used verbatim.
#[must_use]
pub fn reifier_iri(subject: &str, predicate: &str, obj_n3: &str) -> String {
    crate::provenance::reifier_from_strings(subject, predicate, obj_n3)
}

/// Wrap a reasoning-driver condition message as a typed diagnostic on the shared
/// substrate, preserving the authored text verbatim.
fn reason_err(detail: String) -> gmeow_errors::Diag {
    gmeow_errors::Diag::of_kind(crate::error::Reason { detail })
}

/// Complete whole-file commitments of the canonical native kernel. The shared
/// module owner follows production declarations across the logic, compiler,
/// namespace and term-arena crates, independent of host/profile. External tests
/// and doc-only modules never participate. PurRDF's own substrate identity is
/// folded separately by [`native_contract_hash`].
const NATIVE_CONTRACT_COMPONENTS: &[(&str, &str)] = crate::runtime::NATIVE_SOURCE_FILES;

/// The framed concatenation of every native source component, BEFORE the purrdf
/// substrate identity is folded in.
///
/// Split out from [`native_contract_hash`] so the participation test
/// (`native_contract_hash_folds_the_purrdf_substrate_identity`) can prove the purrdf
/// identity genuinely moves the final hash: it recomputes the digest from this base
/// alone and asserts it differs from the folded value.
fn framed_native_component_source() -> String {
    // Contract source is immutable for the lifetime of a compiled binary. Frame
    // every component by name and byte length so neither path/content boundaries
    // nor concatenation ambiguity can produce the same semantic identity.
    let source_contract = crate::runtime::NATIVE_SOURCE_CONTRACT;
    let mut contract = format!(
        "native-semantic-kernel-v1:{}:{source_contract}:",
        source_contract.len()
    );
    for (name, source) in NATIVE_CONTRACT_COMPONENTS {
        use std::fmt::Write as _;
        write!(&mut contract, "{}:{name}:{}:", name.len(), source.len())
            .expect("String writes cannot fail");
        contract.push_str(source);
    }
    contract
}

/// Portable semantic identity supplied by the pinned PurRDF substrate.
///
/// Fold the evaluator's `CALCULUS_VERSION` and its canonical ordered OWL-RL and
/// datatype rule hashes, together with the immutable upstream source identity.
/// Datatype implementation changes need not alter rule syntax, so rule hashes
/// alone cannot bind the delegated semantics. All inputs are target independent.
///
/// PurRDF's execution `contract_hash` additionally commits the selected evaluation
/// limits, which gmeow states per target (`crate::purrdf_limits`): the stored-fact
/// ceiling differs between native and WebAssembly. Those contracts belong to
/// operation receipts; folding them here makes the same semantic kernel mint
/// different domain witnesses and verdict identities on different targets. No
/// execution limit is selected, changed or discarded by this semantic identity.
fn purrdf_substrate_identity() -> String {
    let owl_rl = purrdf_hash::hex::Digest32::new(purrdf::datalog::cache::canonical_rule_hash(
        &purrdf::entail::calculus_program(purrdf::entail::Regime::OwlRl),
    ));
    let datatype = purrdf_hash::hex::Digest32::new(purrdf::datalog::cache::canonical_rule_hash(
        &purrdf::entail::calculus_program(purrdf::entail::Regime::D),
    ));
    format!(
        "purrdf-substrate-semantics-v3|source:{}|calculus:{}|owl-rl:{}|datatype:{}",
        crate::runtime::NATIVE_SUBSTRATE_SOURCE,
        purrdf::datalog::cache::CALCULUS_VERSION,
        owl_rl.to_hex(),
        datatype.to_hex(),
    )
}

pub fn native_contract_hash() -> String {
    static HASH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    HASH.get_or_init(|| {
        let mut contract = framed_native_component_source();
        // Fold the purrdf substrate identity under its OWN framing tag, length-prefixed
        // the same way as a source component so it cannot alias any file boundary. A
        // purrdf pin bump that changes the moved lanes (RL chase, DL services, datatype
        // value space) moves this segment and therefore the native contract hash.
        let purrdf = purrdf_substrate_identity();
        const PURRDF_TAG: &str = "purrdf-substrate";
        use std::fmt::Write as _;
        write!(
            &mut contract,
            "{}:{PURRDF_TAG}:{}:",
            PURRDF_TAG.len(),
            purrdf.len()
        )
        .expect("String writes cannot fail");
        contract.push_str(&purrdf);
        crate::provenance::sha1_hex(&contract)
    })
    .clone()
}

/// Return the complete native closure under the caller's explicit world selection.
/// All selected producers execute together; this projection never runs a second
/// DL or modal engine.
///
/// # Errors
/// Returns the same admission and execution failures as [`reason_all`].
pub fn reason_closure_axioms(
    input: PreparedReasoningInput,
    domains: &SelectedDomains,
) -> gmeow_errors::Result<Vec<InferredAxiom>> {
    Ok(reason_all(input, domains)?.inferred().to_vec())
}

/// Execute the selected native operation and project its exact graph identities.
///
/// # Errors
/// Returns source admission, execution, evidence, or RDF construction failures.
pub fn reason_closure_dataset(
    input: PreparedReasoningInput,
    domains: &SelectedDomains,
) -> gmeow_errors::Result<std::sync::Arc<RdfDataset>> {
    native_closure_to_dataset(&reason_all(input, domains)?)
}

/// Project an admitted native closure without re-running any producer.
/// Retained graph identities preserve scoped blanks and declared empty worlds;
/// world-key strings are never reinterpreted as RDF graph names.
///
/// # Errors
/// Rejects missing or invalid execution evidence, unknown row contexts, or RDF
/// terms that violate the output dataset's structural contract.
pub fn native_closure_to_dataset(
    result: &ReasoningResult,
) -> gmeow_errors::Result<std::sync::Arc<RdfDataset>> {
    result.validate_native_closure()?;
    let execution = result.native_execution()?;
    let mut builder = RdfDatasetBuilder::new();
    let mut graphs = std::collections::BTreeMap::new();
    for (world, graph) in &execution.worlds {
        let term = graph.graph().map(term_value_to_rdf_term).transpose()?;
        if let Some(term) = &term {
            let id = builder.intern_owned_term(term)?;
            builder.declare_named_graph(id)?;
        }
        graphs.insert(world.clone(), term);
    }
    for axiom in result.inferred() {
        let graph = graphs.get(&axiom.world).ok_or_else(|| {
            reason_err(format!(
                "native closure row has no retained context {:?}",
                axiom.world
            ))
        })?;
        let mut quad = RdfQuad::new(
            RdfTerm::iri(&axiom.subject),
            &axiom.predicate,
            term_value_to_rdf_term(&axiom.object)?,
        );
        quad.graph_name = graph.clone();
        builder.push_owned_quad(&quad)?;
    }
    builder.freeze().map_err(gmeow_errors::Diag::from)
}

/// Materialize an already-computed closure ([`InferredAxiom`]s) into a frozen
/// [`RdfDataset`] of the inferred triples.
///
/// Split out of [`reason_closure_dataset`] because there are two ways to GET a closure and
/// only one right way to lower it to RDF. [`reason_closure_dataset`] runs the UNBUDGETED
/// chase, which is correct for an in-process caller that owns its own input; the agent-facing
/// MCP `reason_graph` tool must run [`reason_all_budgeted`] instead (R4 forbids exposing an
/// unbudgeted Turing-complete evaluation to an agent loop) and then lower
/// [`ReasoningResult::inferred`](crate::result::ReasoningResult::inferred). Both lower through
/// THIS function, so a budgeted closure and an unbudgeted one of the same size serialize to
/// byte-identical RDF — which is what lets the browser's live entailment panel and the native
/// reasoner be compared byte-for-byte.
///
/// # Errors
///
/// Returns `Err` if an inferred term cannot be lowered to RDF or the dataset cannot freeze.
pub fn inferred_axioms_to_dataset<'a>(
    inferred: impl IntoIterator<Item = &'a InferredAxiom>,
) -> gmeow_errors::Result<std::sync::Arc<RdfDataset>> {
    let mut builder = RdfDatasetBuilder::new();
    for ax in inferred {
        let subject = RdfTerm::iri(ax.subject.clone());
        let object = term_value_to_rdf_term(&ax.object)?;
        let mut quad = RdfQuad::new(subject, ax.predicate.clone(), object);
        if ax.world != rl::DEFAULT_WORLD && ax.world != "default" && !ax.world.is_empty() {
            let graph = if let Some(label) = ax.world.strip_prefix("_:") {
                RdfTerm::blank_node(label)
            } else if is_absolute_iri(&ax.world) {
                RdfTerm::iri(ax.world.clone())
            } else {
                return Err(reason_err(format!(
                    "invalid contextual closure world {:?}",
                    ax.world
                )));
            };
            quad = quad.in_graph(graph);
        }
        builder.push_owned_quad(&quad)?;
    }
    builder.freeze().map_err(gmeow_errors::Diag::from)
}

/// One IRI-object axiom to probe through exact leave-one-out reasoning.
///
/// The probe removes every occurrence of the triple from every RDF world, matching
/// the ontology-quality scorer's authored-axiom semantics. The result reports
/// whether the same triple is derivable in at least one world after that removal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaveOneOutAxiom {
    pub subject: String,
    pub predicate: String,
    pub object: String,
}

impl LeaveOneOutAxiom {
    #[must_use]
    pub fn new(
        subject: impl Into<String>,
        predicate: impl Into<String>,
        object: impl Into<String>,
    ) -> Self {
        Self {
            subject: subject.into(),
            predicate: predicate.into(),
            object: object.into(),
        }
    }
}

fn inferred_matches_axiom(row: &InferredAxiom, axiom: &LeaveOneOutAxiom) -> bool {
    const OWL_DISJOINT: &str = "http://www.w3.org/2002/07/owl#disjointWith";

    let predicate = calculus_term(&row.predicate);
    if predicate != calculus_term(&axiom.predicate) {
        return false;
    }
    let Some(object) = row.object.as_iri().map(calculus_term) else {
        return false;
    };
    let subject = calculus_term(&row.subject);
    let wanted_subject = calculus_term(&axiom.subject);
    let wanted_object = calculus_term(&axiom.object);
    (subject == wanted_subject && object == wanted_object)
        || (predicate == OWL_DISJOINT && subject == wanted_object && object == wanted_subject)
}

/// Determine which authored axioms remain derivable after exact source retraction.
/// One native theory is prepared and settled for the batch. Every isolated probe
/// shares that preparation and the immutable base proof state; affected completed
/// reads and unsupported proof paths are invalidated by the native producer graph.
/// No fixed-DL side engine or dataset reconstruction participates.
///
/// # Errors
/// Returns native source admission, execution, or evidence failures.
pub fn leave_one_out_rederived(
    input: PreparedReasoningInput,
    domains: &SelectedDomains,
    axioms: &[LeaveOneOutAxiom],
) -> gmeow_errors::Result<Vec<bool>> {
    Ok(leave_one_out_rederived_observed(input, domains, axioms)?.rederived)
}

/// Exact answers and work classification for one leave-one-out batch.
///
/// The counts are observational only. They disclose how many probes the immutable
/// certified analysis closed and how many retained the complete native transaction;
/// they never participate in a reasoning result or cache identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaveOneOutBatch {
    /// One exact re-derivation answer per input axiom, in input order.
    pub rederived: Vec<bool>,
    /// Probes decided by the proof-backed immutable batch analysis.
    pub certified_probes: usize,
    /// Probes executed through complete native source retraction.
    pub native_probes: usize,
}

/// Execute [`leave_one_out_rederived`] and retain its certified/native work counts.
///
/// # Errors
/// Returns native source admission, execution, or evidence failures.
pub fn leave_one_out_rederived_observed(
    input: PreparedReasoningInput,
    domains: &SelectedDomains,
    axioms: &[LeaveOneOutAxiom],
) -> gmeow_errors::Result<LeaveOneOutBatch> {
    use rayon::prelude::*;
    if axioms.is_empty() {
        return Ok(LeaveOneOutBatch {
            rederived: Vec::new(),
            certified_probes: 0,
            native_probes: 0,
        });
    }
    let analysis = leave_one_out::BatchAnalysis::new(&input);
    let mut answers = vec![false; axioms.len()];
    let slow = axioms
        .iter()
        .enumerate()
        .filter_map(|(index, axiom)| match analysis.answer(axiom) {
            Some(answer) => {
                answers[index] = answer;
                None
            }
            None => Some((index, axiom)),
        })
        .collect::<Vec<_>>();
    if slow.is_empty() {
        return Ok(LeaveOneOutBatch {
            rederived: answers,
            certified_probes: axioms.len(),
            native_probes: 0,
        });
    }
    let potential = input
        .facts
        .iter()
        .flat_map(|(world, facts)| facts.iter().cloned().map(|fact| (world.clone(), fact)))
        .collect();
    let session = NativeReasoningSession::new(input, domains, potential)?;
    let resolved = slow
        .par_iter()
        .map(|(index, axiom)| {
            let result = session.retract(axiom)?;
            let answer = result
                .inferred()
                .iter()
                .any(|row| inferred_matches_axiom(row, axiom));
            Ok((*index, answer))
        })
        .collect::<gmeow_errors::Result<Vec<_>>>()?;
    for (index, answer) in resolved {
        answers[index] = answer;
    }
    Ok(LeaveOneOutBatch {
        rederived: answers,
        certified_probes: axioms.len() - slow.len(),
        native_probes: slow.len(),
    })
}

/// Execute the complete selected native calculus over the caller's logical worlds.
/// Rule, class, datatype and modal producers share the same admitted input,
/// governor and completed-read dependencies. Every actual witness and source
/// boundary is retained on the returned result.
///
/// # Errors
/// Returns source-role admission, native execution, or evidence validation failures.
pub fn reason_all(
    input: PreparedReasoningInput,
    domains: &crate::physical::SelectedDomains,
) -> gmeow_errors::Result<ReasoningResult> {
    reason_program(
        &gmeow_logic_compile::ir::LogicProgram::new(vec![], vec![], vec![], None),
        input,
        domains,
    )
}

/// Execute the same complete operation under the explicit derivation allowance.
/// A cut retains committed facts and supported conflict evidence while withholding
/// completeness-dependent consumers. Answer-count caps are query-only contracts.
///
/// # Errors
/// Returns the same admission and execution failures as [`reason_all`].
pub fn reason_all_budgeted(
    input: PreparedReasoningInput,
    domains: &crate::physical::SelectedDomains,
    budget: &Budget,
) -> gmeow_errors::Result<ReasoningResult> {
    Ok(reason_program_budgeted(
        &gmeow_logic_compile::ir::LogicProgram::new(vec![], vec![], vec![], None),
        input,
        domains,
        budget.max_steps,
    )?
    .0)
}

impl ModalFact for InferredAxiom {
    fn graph(&self) -> &str {
        &self.world
    }

    fn subject(&self) -> &str {
        &self.subject
    }

    fn predicate(&self) -> &str {
        &self.predicate
    }

    fn object(&self) -> std::borrow::Cow<'_, str> {
        modal_object(&self.object)
    }
}

/// Modal frames name resource atoms. Borrow their IRIs directly; render a
/// non-resource only at the diagnostic admission boundary that rejects it.
fn modal_object(value: &TermValue) -> std::borrow::Cow<'_, str> {
    match value.as_iri() {
        Some(iri) => std::borrow::Cow::Borrowed(iri),
        None => std::borrow::Cow::Owned(crate::provenance::term_display(value)),
    }
}

/// Result of applying one ground conjecture candidate to a cached fixed-rule
/// reasoning state.
pub(crate) struct IncrementalReasoningResult {
    pub(crate) result: ReasoningResult,
    pub(crate) status: crate::seam::BudgetStatus,
    pub(crate) consumed_steps: u64,
}

pub(crate) fn ground_object_value(object: &RdfTerm) -> gmeow_errors::Result<TermValue> {
    match object {
        RdfTerm::Iri(_) | RdfTerm::Literal(_) => Ok(dataset::value(object)),
        other => Err(reason_err(format!(
            "incremental ground candidate object must be an IRI or literal, got {other:?}"
        ))),
    }
}

/// Execute the selected canonical rules and formulas together with the complete
/// native calculus. Lowering happens once, and every unimplemented construct
/// remains explicit in the result's preservation and completion evidence.
///
/// The caller supplies logical-domain authority independently of transport graph
/// presence. The borrowed source and all native statement tables stay intact.
///
/// # Errors
/// Returns lowering, source-role admission, native execution, or evidence failures.
pub fn reason_program(
    program: &gmeow_logic_compile::ir::LogicProgram,
    input: PreparedReasoningInput,
    domains: &crate::physical::SelectedDomains,
) -> gmeow_errors::Result<ReasoningResult> {
    Ok(reason_program_budgeted(program, input, domains, None)?.0)
}

/// Execute the selected canonical program under the explicit derivation allowance.
/// A cut retains committed facts and supported conflict evidence while the
/// result's evaluation, completeness and preservation axes record the exhausted
/// frontier, so an allowance can never turn a partial closure into a completed one.
///
/// # Errors
/// Returns the same lowering, admission and execution failures as [`reason_program`].
pub fn reason_program_within(
    program: &gmeow_logic_compile::ir::LogicProgram,
    input: PreparedReasoningInput,
    domains: &crate::physical::SelectedDomains,
    budget: &Budget,
) -> gmeow_errors::Result<ReasoningResult> {
    Ok(reason_program_budgeted(program, input, domains, budget.max_steps)?.0)
}

/// Execute one selected theory: the compiled program over the input prepared by
/// [`prepare_selected_theory_input`], whose ledger accounts for every scoped axiom.
///
/// The bare-program entries refuse a program whose axioms carry a context
/// coordinate, because they never read a source axiom. Here each scoped axiom was
/// already read into the selected world or recorded as unread, so an axiom's scope
/// does not refuse the program. A rule, head or body atom scoped outside the
/// selected theory still does.
///
/// # Errors
/// Returns a refusal when `ingress` does not account for exactly this input, this
/// program and its own selection, and otherwise the same lowering, admission and
/// execution failures as [`reason_program_within`].
pub fn reason_selected_theory_within(
    inventory: &gmeow_logic_compile::source_inventory::SourceInventory<'_>,
    input: PreparedReasoningInput,
    domains: &crate::physical::SelectedDomains,
    ingress: &ClaimIngress,
    budget: &Budget,
) -> gmeow_errors::Result<ReasoningResult> {
    let selected = prepare_selected_theory(inventory, ingress)?;
    reason_prepared_theory_within(inventory, &selected, input, domains, ingress, budget)
}

/// A selected theory's native lowering, prepared once. A caller that holds it can name
/// what the lowering left out and which authored formula a compiled rule came from
/// whether the run that follows completes or is refused.
#[derive(Debug, Clone)]
pub struct SelectedProgram {
    prepared: std::sync::Arc<crate::program_analysis::PreparedProgram>,
    selection: gmeow_logic_compile::source_inventory::ResolvedTheorySelection,
    authored: std::collections::BTreeMap<usize, std::collections::BTreeSet<String>>,
}

impl SelectedProgram {
    /// Recover the authored owner of a denial rule from this exact native preparation.
    #[must_use]
    pub fn authored_denial_owner(&self, rule: &str) -> Option<&str> {
        self.prepared.denial_owners.get(rule).map(String::as_str)
    }

    /// The constructs the lowering could not carry, each named exactly once. A completed
    /// run folds these into its preservation claim; a refused run reports the same set.
    #[must_use]
    pub fn lowering_residue(&self) -> &std::collections::BTreeSet<String> {
        &self.prepared.preservation.unsupported_constructs
    }

    /// Each compiler-produced rule identity with the IRIs of the authored formulas it was
    /// clausified from. A formula without an IRI of its own (a blank node) contributes
    /// none, and a rule with no named formula is omitted: its identity stands alone.
    ///
    /// # Errors
    /// Refuses a foreign source, even when its formula content matches.
    pub fn authored_rule_formulas(
        &self,
        theory: &gmeow_logic_compile::frontend::CompiledTheory,
    ) -> gmeow_errors::Result<std::collections::BTreeMap<String, Vec<String>>> {
        self.selection.authorize_source(theory)?;
        Ok(self
            .prepared
            .formula_rules
            .iter()
            .filter_map(|(rule, origins)| {
                let iris: std::collections::BTreeSet<String> = origins
                    .iter()
                    .flat_map(|index| self.authored.get(index).into_iter().flatten().cloned())
                    .collect();
                (!iris.is_empty()).then(|| (rule.clone(), iris.into_iter().collect()))
            })
            .collect())
    }
}

/// Lower one selected theory for native execution, under the source admission of the
/// selection `ingress` records. It does not check the ingress against an input; that is
/// [`reason_prepared_theory_within`].
///
/// # Errors
/// Returns the lowering failures of [`reason_program_within`].
pub fn prepare_selected_theory(
    inventory: &gmeow_logic_compile::source_inventory::SourceInventory<'_>,
    ingress: &ClaimIngress,
) -> gmeow_errors::Result<SelectedProgram> {
    prepare_selected_with_profile(
        inventory,
        ingress.resolved_selection(),
        crate::program_analysis::selected_profile(ingress.resolved_selection()),
    )
}

/// Prepare the selected theory's classical source-proof rules and their provenance.
///
/// # Errors
/// Refuses source mismatches and native lowering failures.
pub fn prepare_selected_source_proof(
    inventory: &gmeow_logic_compile::source_inventory::SourceInventory<'_>,
    ingress: &ClaimIngress,
) -> gmeow_errors::Result<SelectedProgram> {
    prepare_selected_with_profile(
        inventory,
        ingress.resolved_selection(),
        crate::program_analysis::selected_source_proof_profile(
            inventory,
            ingress.resolved_selection(),
        ),
    )
}

fn prepare_selected_with_profile(
    inventory: &gmeow_logic_compile::source_inventory::SourceInventory<'_>,
    selection: &gmeow_logic_compile::source_inventory::ResolvedTheorySelection,
    profile: crate::native_semantics::SourceAdmissionProfile,
) -> gmeow_errors::Result<SelectedProgram> {
    let theory = inventory.theory();
    let view = selection.program_view(inventory)?;
    let mut authored: std::collections::BTreeMap<usize, std::collections::BTreeSet<String>> =
        Default::default();
    for (_, lowering) in view.formula_lowerings() {
        if let gmeow_logic_compile::frontend::FormulaDisposition::Formula(index) =
            lowering.disposition
            && let purrdf::TermRef::Iri(iri) =
                theory.source().dataset().resolve(lowering.source.term)
        {
            authored.entry(index).or_default().insert(iri.to_owned());
        }
    }
    let prepared =
        crate::program_analysis::prepare_selected_program(inventory, selection, profile)?;
    Ok(SelectedProgram {
        prepared,
        selection: selection.clone(),
        authored,
    })
}

/// Execute a selected theory whose lowering [`prepare_selected_theory`] already made.
///
/// # Errors
/// Refuses a `selected` that was not made from this `theory` under the selection
/// `ingress` records, and otherwise returns the failures of
/// [`reason_selected_theory_within`].
pub fn reason_prepared_theory_within(
    inventory: &gmeow_logic_compile::source_inventory::SourceInventory<'_>,
    selected: &SelectedProgram,
    input: PreparedReasoningInput,
    domains: &crate::physical::SelectedDomains,
    ingress: &ClaimIngress,
    budget: &Budget,
) -> gmeow_errors::Result<ReasoningResult> {
    let theory = inventory.theory();
    ingress.authorize_source(theory)?;
    selected.selection.authorize_source(theory)?;
    ingress.authorize(theory.program(), &input)?;
    let expected = crate::program_analysis::preparation_identity(
        theory.program(),
        &crate::program_analysis::selected_profile(ingress.resolved_selection()),
    )?;
    if selected.prepared.identity != expected {
        return Err(reason_err(
            "the prepared program was not made from this theory under this selection".to_owned(),
        ));
    }
    admit_selected_source_rules(
        inventory,
        ingress.resolved_selection(),
        &SelectedRuleProfile::Procedural,
    )?;
    let closure = program::execute(&selected.prepared, input, domains, budget.max_steps)?;
    Ok(result_from_closure(&selected.prepared, closure, budget.max_steps)?.0)
}

enum SelectedRuleProfile {
    Procedural,
    SourceProof,
}

/// Procedural execution requires every nonexcluded rule's source contract.
/// Source proof searches the admitted positive fragment while its source account
/// retains blocked owners; procedural absence remains a refusal before execution.
fn admit_selected_source_rules(
    inventory: &gmeow_logic_compile::source_inventory::SourceInventory<'_>,
    selection: &gmeow_logic_compile::source_inventory::ResolvedTheorySelection,
    profile: &SelectedRuleProfile,
) -> gmeow_errors::Result<()> {
    use gmeow_logic_compile::frontend::{OwnerDisposition, OwnerFamily};
    use gmeow_logic_compile::source_inventory::{SourceObligationOrigin, TheoryUnitSelection};
    selection.authorize_inventory(inventory)?;
    let mut gaps = Vec::new();
    for unit in inventory.obligations() {
        let SourceObligationOrigin::Owner(ordinal) = unit.origin() else {
            continue;
        };
        let owner = &inventory.theory().owner_lowerings()[ordinal];
        if owner.family != OwnerFamily::Rule {
            continue;
        }
        let OwnerDisposition::Emitted { index } = owner.disposition else {
            continue;
        };
        let membership = selection.unit_selection(unit)?;
        if matches!(membership, TheoryUnitSelection::OutsideRequestedTheory) {
            continue;
        }
        if matches!(profile, SelectedRuleProfile::SourceProof)
            && inventory.theory().program().rules[index]
                .body
                .iter()
                .any(|atom| atom.negated)
        {
            gaps.push(format!("{}: program:rule:{index}: NEGATION_AS_FAILURE_IS_NOT_CLASSICAL_NEGATION: selected source rule uses procedural absence", unit.anchor()));
        } else if matches!(profile, SelectedRuleProfile::Procedural)
            && let TheoryUnitSelection::Blocked { code, reason } = membership
        {
            gaps.push(format!(
                "rule/{index}: {}: {code}: {reason}; source scope {:?}",
                unit.anchor(),
                inventory.theory().program().rules[index].scope
            ));
        }
    }
    if gaps.is_empty() {
        return Ok(());
    }
    Err(gmeow_errors::Diag::of_kind(crate::error::NativeRefusal {
        reason: format!(
            "selected-theory admission refuses unexecuted source scope, syntax or procedural negation from {:?}",
            inventory.theory().program().source_iri
        ),
        gaps,
        bounds: Vec::new(),
    }))
}

/// The sole producer-to-result fold for the governed native operation. The typed
/// result consumes its execution evidence; no parallel certificate or witness
/// vectors survive under a second owner.
///
/// # Errors
/// Returns preparation, execution, scope, proof, or budget admission failures.
pub(crate) fn reason_program_budgeted(
    program: &gmeow_logic_compile::ir::LogicProgram,
    input: PreparedReasoningInput,
    domains: &crate::physical::SelectedDomains,
    max_steps: Option<u64>,
) -> gmeow_errors::Result<(ReasoningResult, BudgetStatus, u64)> {
    let prepared = crate::program_analysis::prepare_program(program)?;
    reason_prepared_program(&prepared, input, domains, max_steps)
}

/// Execute one native preparation over `input`: the single forward path every
/// program-driven reasoning entry shares, whether the preparation was lowered from a
/// [`gmeow_logic_compile::ir::LogicProgram`] or carries gate rules hydrated from an
/// authenticated law record.
pub(crate) fn reason_prepared_program(
    prepared: &crate::program_analysis::PreparedProgram,
    input: PreparedReasoningInput,
    domains: &crate::physical::SelectedDomains,
    max_steps: Option<u64>,
) -> gmeow_errors::Result<(ReasoningResult, BudgetStatus, u64)> {
    let closure = program::execute(prepared, input, domains, max_steps)?;
    result_from_closure(prepared, closure, max_steps)
}

fn result_from_closure(
    prepared: &crate::program_analysis::PreparedProgram,
    closure: program::ProgramClosure,
    max_steps: Option<u64>,
) -> gmeow_errors::Result<(ReasoningResult, BudgetStatus, u64)> {
    let consumed = closure.consumed_steps;
    let status = closure.status;
    let budget = BudgetUsage {
        consumed,
        allowance: max_steps,
        limit: closure
            .inference_exhausted
            .then_some(BudgetLimit::Inference),
    };
    let evidence = crate::result::NativeExecutionEvidence {
        input_contract: closure.input_contract,
        reachability: closure.reachability,
        worlds: closure
            .graphs
            .into_iter()
            .map(|(world, graph)| (world, crate::physical::LogicalGraph::from_graph(graph)))
            .collect(),
        selected_domains: closure.selected_domains,
        frontier: closure.frontier,
        status: closure.native_status,
        families: closure.native_families,
        class_admission: closure.class_admission,
        source_coverage: closure.source_coverage,
        classes: closure.classes,
        chase_certificates: closure.certificates,
        witness_derivations: closure.witnesses,
        goal_assessments: closure.goal_assessments,
    };
    let result = ReasoningResult::from_native_closure(
        closure.inferred,
        evidence,
        &prepared.preservation,
        budget,
    )?;
    Ok((result, status, consumed))
}

/// Whether `value` is an absolute IRI (carries a `scheme:` prefix per RFC 3986). Used to
/// decide whether a reasoned axiom's non-default `world` is a genuine named graph. A robust
/// scheme check — NOT `contains("://")`, which silently misses schemeless-authority worlds
/// (`urn:`, `did:`, `tag:`, `mailto:`) and would demote them to the default graph (a
/// world-scoping / information-loss defect).
fn is_absolute_iri(value: &str) -> bool {
    match value.find(':') {
        Some(0) => false,
        Some(idx) => {
            let scheme = &value[..idx];
            scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        }
        None => false,
    }
}

/// Execute the selected canonical program and project its complete native closure.
/// Original context bindings, scoped blanks and empty named worlds come from the
/// retained execution evidence, without re-parsing or running another producer.
///
/// # Errors
/// Returns execution, native evidence validation, or RDF construction failures.
pub fn reason_program_closure_dataset(
    program: &gmeow_logic_compile::ir::LogicProgram,
    input: PreparedReasoningInput,
    domains: &SelectedDomains,
) -> gmeow_errors::Result<std::sync::Arc<RdfDataset>> {
    native_closure_to_dataset(&reason_program(program, input, domains)?)
}

/// Project a native [`TermValue`] into an owned [`RdfTerm`] at an RDF output boundary.
///
/// Preserve scoped blanks, complete literal identity and recursive triple terms.
/// A non-IRI triple predicate fails rather than weakening the statement.
pub(crate) fn term_value_to_rdf_term(value: &TermValue) -> gmeow_errors::Result<RdfTerm> {
    Ok(match value {
        TermValue::Iri(iri) => {
            let parsed = purrdf::iri::parse(iri)
                .map_err(|error| reason_err(format!("closure RDF IRI: {error}")))?;
            if !parsed.has_scheme() {
                return Err(reason_err("closure RDF IRI must be absolute".into()));
            }
            RdfTerm::iri(iri.clone())
        }
        TermValue::Blank { label, scope } => RdfTerm::blank_node(scope.qualify_label(label)),
        TermValue::Literal {
            lexical_form,
            datatype,
            language,
            direction,
        } => RdfTerm::literal(RdfLiteral {
            lexical_form: lexical_form.clone(),
            datatype: Some(datatype.clone()),
            language: language.clone(),
            direction: *direction,
        }),
        TermValue::Triple { s, p, o } => {
            let predicate = match term_value_to_rdf_term(p)? {
                RdfTerm::Iri(iri) => iri.as_str().to_owned(),
                other => {
                    return Err(reason_err(format!(
                        "closure→RDF: triple-term predicate must be an IRI, got {other:?}"
                    )));
                }
            };
            RdfTerm::triple(RdfTriple::new(
                term_value_to_rdf_term(s)?,
                predicate,
                term_value_to_rdf_term(o)?,
            ))
        }
    })
}

/// Reason over a user-supplied data graph MERGED with the bundle's axioms, returning
/// the same shared typed [`ReasoningResult`] as [`reason_all`].
///
/// The merge is the cross-dataset re-intern
/// ([`RdfDatasetBuilder::push_dataset`](purrdf::RdfDatasetBuilder::push_dataset)),
/// so it carries the FULL RDF 1.2 statement layer of both inputs — the user's
/// reifier bindings and annotations are not dropped. The chase then runs over the
/// single merged dataset, so an inconsistency entailed only by the user's data
/// against the bundled TBox surfaces as `information=both` with its contradiction
/// witnesses, exactly as a same-graph inconsistency would.
///
/// # Errors
///
/// Returns `Err` if the merged dataset fails the freeze-time structural
/// contract, or if the chase fails to parse/validate/evaluate/decode.
pub fn reason_all_with_data(
    bundle: &RdfDataset,
    user: &RdfDataset,
    domains: &SelectedDomains,
) -> gmeow_errors::Result<ReasoningResult> {
    let mut builder = RdfDatasetBuilder::new();
    builder.push_dataset(bundle)?;
    builder.push_dataset(user)?;
    let merged = builder.freeze().map_err(gmeow_errors::Diag::from)?;
    reason_all(prepare_reasoning_input(&merged)?, domains)
}

/// The bare IRI string of a typed subject term.
///
/// A world-scoped reasoning fact never carries a literal (or triple-term)
/// subject — blanks were Skolemized to IRIs before the chase — so any other
/// shape is a hard error.
fn subject_iri(term: &TermValue) -> gmeow_errors::Result<String> {
    match term {
        TermValue::Iri(iri) => Ok(iri.clone()),
        other => Err(reason_err(format!(
            "reasoning row subject must be an IRI (or Skolem IRI) term, got {other:?}"
        ))),
    }
}

/// The raw world string of a typed world term.
///
/// The world position of a ternary reasoning fact is always a plain string
/// literal; any other shape is a hard error.
fn world_string(term: &TermValue) -> gmeow_errors::Result<String> {
    match term {
        TermValue::Literal {
            lexical_form,
            datatype,
            language: None,
            ..
        } if datatype == "http://www.w3.org/2001/XMLSchema#string" => Ok(lexical_form.clone()),
        other => Err(reason_err(format!(
            "reasoning row world must be a plain string literal, got {other:?}"
        ))),
    }
}

/// Decode one typed antecedent row into a `(subject, predicate, object)` triple.
///
/// The antecedent rows are the same ternary shape as derived rows: subject is
/// an IRI term, object is any typed term (surfaced as its display string), and
/// the third value is the world string constant (dropped here — premises carry
/// only the triple shape).
fn decode_premise(row: &TypedRow) -> gmeow_errors::Result<(String, String, String)> {
    if row.args.len() != 3 {
        return Err(reason_err(format!(
            "antecedent row has arity {} (expected 3): {row:?}",
            row.args.len()
        )));
    }
    let subject = subject_iri(&row.args[0])?;
    let object = crate::provenance::term_display(&row.args[1]);
    Ok((subject, row.predicate.clone(), object))
}

// Structured rules are the sole forward reasoning input.
pub(crate) fn run_reasoning_rules(
    edb: &RdfDataset,
    rules: Vec<crate::rule_ir::EvalRule>,
) -> gmeow_errors::Result<Vec<InferredAxiom>> {
    let edb_facts = build_edb_facts(edb)?;
    let (chase, _, status) =
        crate::oracle::native_forward_eval_rules_with_frontier(&edb_facts, rules, None)?;
    if status != BudgetStatus::Ok {
        return Err(reason_err(
            "unbounded structured-rule closure did not complete".to_owned(),
        ));
    }
    chase_rows_to_inferred(&chase)
}

/// The ONE table mapping the canonical `logic:` axiom vocabulary onto the W3C spelling
/// the FIXED calculi match — the single definition of that correspondence for the whole
/// reasoner. Nothing under `reason/` may re-spell a `logic:` IRI outside it.
///
/// The table covers three groups of vocabulary used in lowering and evaluation.
///
/// * the **class-expression body** — `logic:Restriction` and its slots. Their local
///   names are shared by BOTH authoring surfaces (the same fact the compiler's
///   `RestrictionVocab` is parameterized on: only the namespace differs between a
///   `logic:`-authored restriction and its `owl:` projection), so each entry is built
///   from the local alone.
/// * the **anchors** that attach a body to the class it constrains — `logic:subClassOf`
///   / `logic:equivalentClass`, the two `RestrictionVocab` names as well, plus
///   `logic:subPropertyOf` for the property hierarchy. A body without its anchor is
///   still dark: `dl:type-propagation` and `cax-sco` reach a restriction node only
///   along a subsumption edge, so lowering the slots and not the anchor would read the
///   restriction and never apply it to an individual.
/// * the **typing + class-axiom vocabulary** the DL post-pass and the counting/case-split
///   refuters read BY NAME off the raw dataset (`owl:Class`/`owl:ObjectProperty`/… type
///   markers, the property-characteristic types, `owl:disjointWith`/`owl:inverseOf`/
///   `owl:unionOf`/`owl:oneOf`/…, and the `owl:Thing`/`owl:Nothing` top/bottom the clash
///   readers compare against). Once the `owl:` authoring spelling is retired, a slice
///   authors these as `logic:`; without the row the normalized read never matches the
///   hardcoded `owl:` constant and the axiom goes dark exactly as a bare `logic:Restriction`
///   would. Every entry here is a slice-authorable construct the reasoner already reads —
///   see the matching arms in `dl.rs` and `refute/counting.rs`.
///
/// The reasoner's fixed-calculus lowering table: each `(canonical logic: IRI, projected
/// W3C OWL/RDFS IRI)` pair the EDB boundary normalizes (Principle 17). Exposed so the
/// grounding-law cross-check (`crates/validate`) can pin the shipped
/// `logic:GroundingCorrespondence` corpus against THIS table directly, rather than a
/// hand-retyped mirror that can silently drift from it.
pub fn calculus_vocabulary() -> &'static [(&'static str, &'static str)] {
    gmeow_ns::calculus_vocabulary()
}

/// The fixed-calculus spelling of a canonical `logic:` axiom term, or `None` when `iri`
/// is not one — the single lookup behind both lowerings below.
fn calculus_projection(iri: &str) -> Option<&'static str> {
    if !iri.starts_with(gmeow_ns::LOGIC_NS) {
        return None;
    }
    calculus_vocabulary()
        .iter()
        .find(|(canonical, _)| *canonical == iri)
        .map(|(_, projected)| *projected)
}

/// Normalize one term — a predicate, or an `rdf:type` object — onto the vocabulary the
/// fixed calculi match: a canonical `logic:` axiom term becomes its `rdfs:`/`owl:`
/// spelling, every other IRI passes through untouched.
///
/// This is the RAW-DATASET twin of [`edb_predicate_spellings`], and the two differ only
/// in how they carry the projection. The typed EDB holds a quad under two spellings at
/// once, so there the projection ADDS. A raw scan instead folds each quad into a struct
/// field keyed by predicate, where a second spelling would double-count (two
/// `Restriction` entries for one node, a doubled `predicates` completeness set), so here
/// it REPLACES. The direction is the same one in both: canonical → the fixed calculi's
/// W3C vocabulary, never the reverse (Principle 17 — `owl:`/`rdfs:` are the lossy
/// projections, and the reasoner reads them because the rules it implements are
/// specified in them).
///
/// # Why the raw waists need their own lowering at all
///
/// [`build_edb_facts`] keeps only IRI-object quads, so a restriction body — which is
/// anchored through a BLANK node (`C logic:subClassOf [ a logic:Restriction ; … ]`) —
/// never reaches the typed EDB in the first place. The DL post-pass reads those bodies
/// straight off the frozen dataset instead, which is exactly where an unlowered
/// canonical spelling goes dark.
pub(crate) fn calculus_term(iri: &str) -> &str {
    calculus_projection(iri).unwrap_or(iri)
}

/// The predicate spellings one authored quad contributes to a fixed-calculus EDB:
/// the authored predicate itself, plus — for a canonical `logic:` subsumption edge or a
/// canonical `logic:` restriction slot — the `rdfs:`/`owl:` spelling every fixed rule set
/// matches on.
///
/// # Why the lowering lives at the EDB boundary
///
/// The native EL/DL calculi ([`el::structured_el_rules`], [`dl::structured_dl_rules`])
/// and the RL lane's OWL 2 RL chase ([`rl::rl_closure`]) are FIXED and largely
/// W3C-specified: every subsumption rule
/// (`el:subClassOf-transitive`, `el:type-propagation`, `cax-sco`, `scm-sco`,
/// `scm-spo`, `prp-spo1`, …) matches the `rdfs:subClassOf` / `rdfs:subPropertyOf`
/// spelling *by specification*, and is not GMEOW's to re-author. But GMEOW's
/// authored surface is the CANONICAL `logic:` vocabulary (Principle 17: `rdfs:` is
/// one of its lossy projections), so a chase fed authored `module.ttl` sources sees
/// a taxonomy spelled `logic:subClassOf` and would derive nothing from it —
/// silently, with a taxonomy-free closure rather than an error. A consumer of the
/// shipped artifacts could not then answer "is this class a `math:MathConformanceFailure`?"
/// for any class whose parent edge was authored canonically.
///
/// So the projection is materialized at the EDB boundary, once, for every fixed
/// calculus: a canonical `logic:subClassOf` / `logic:subPropertyOf` quad is encoded a
/// second time under its `rdfs:` spelling ([`gmeow_ns::SUB_CLASS_OF`] /
/// [`gmeow_ns::SUB_PROPERTY_OF`], canonical first, projected second), in the same
/// world. The canonical quad is kept too — the projection ADDS the RDFS view, it
/// never replaces the authored edge — and both are asserted (`is_edb`), because a
/// projection of an asserted axiom is asserted, not derived.
///
/// When the `rdfs:` projection ceilings reach zero corpus-wide and the `rdfs:` arm of
/// the [`gmeow_ns`] doctrine is deleted, this stays: the direction of the lowering
/// (canonical → the fixed calculi's RDFS vocabulary) is what those calculi need, not
/// a transitional read of two authored spellings.
///
/// # The same lowering carries the class-expression (restriction) vocabulary
///
/// The restriction slots are the identical situation one construct over. `cls-svf1`,
/// `cls-avf`, `cls-hv1`/`cls-hv2` and the DL existential/counting readers all name
/// `owl:onProperty` / `owl:someValuesFrom` / `owl:allValuesFrom` *by specification*,
/// while a slice authors `[ a logic:Restriction ; logic:onProperty … ]`. Without the
/// projection an authored restriction body reaches the SHACL surface and contributes
/// nothing to the DL/EL closure: a mandatory-value axiom would enforce in validation
/// and be invisible to `gmeow entails`. So [`CLASS_EXPRESSION_VOCABULARY`] is projected
/// here on the same terms as the subsumption edge — canonical first, projected second,
/// both asserted, the authored quad never replaced.
pub(crate) fn edb_predicate_spellings(predicate: &str) -> impl Iterator<Item = &str> {
    std::iter::once(predicate).chain(calculus_projection(predicate))
}

/// Build the typed EDB ([`TypedFactSet`]) for `edb` — the single native
/// fact-set construction the whole reasoning path shares.
///
/// Walks the frozen dataset directly and pushes every IRI-object quad of every
/// named-IRI world into the typed EDB. The IRI-object filter is a SEMANTIC EL/DL
/// restriction: the fixed calculi only fire on axioms whose object is an IRI
/// (subClassOf, type, disjointWith, equivalentClass, subPropertyOf), so a
/// literal-object quad (an annotation such as rdfs:comment / dc:creator) can never
/// participate in any rule, and skipping them is sound for the closure AND the
/// verdict. It is no longer a transport necessity: the typed adapter carries
/// literal objects — control characters included — losslessly through the chase.
///
/// Each surviving quad is pushed under every spelling
/// [`edb_predicate_spellings`] gives it, so a canonically-spelled
/// `logic:subClassOf` / `logic:subPropertyOf` taxonomy drives the fixed
/// RDFS-vocabulary calculus instead of sitting inert in the EDB. The selected
/// program input adapter shares that spelling policy while retaining literals,
/// default graphs and native statement annotations for authored rule execution.
///
/// This deliberately does not first copy the entire immutable `RdfDataset` into a
/// mutable `WorldStore` and then query every world back out. The frozen IR already
/// carries the same graph/term information; iterating it once avoids a redundant
/// full-dataset intern/index pass on every reasoning call while preserving the
/// world semantics exactly (default and blank-node graph names remain inaccessible
/// to the named-world calculus, as they are through `WorldStore::worlds`).
///
/// Factored out so benchmark seams drive the exact same fact set as the production
/// reasoning path.
///
/// # Errors
///
/// Returns `Err` if the source store cannot be loaded.
pub(crate) fn build_edb_facts(edb: &RdfDataset) -> gmeow_errors::Result<TypedFactSet> {
    let mut edb_facts = TypedFactSet::new();
    // RDF 1.2 annotation assertions live outside the base quad table. They are
    // ordinary facts about a reifier and must reach the same native calculus;
    // the reified proposition itself is never asserted by this admission.
    for quad in edb.quads().chain(edb.annotation_quads()) {
        let Some(graph) = quad.g else { continue };
        let TermRef::Iri(world) = edb.resolve(graph) else {
            continue;
        };
        let TermRef::Iri(predicate) = edb.resolve(quad.p) else {
            continue;
        };
        if !matches!(edb.resolve(quad.o), TermRef::Iri(_)) {
            continue;
        }

        // Resolve only the two fact arguments that survive the semantic filter.
        // Blank subjects/objects are Skolemized inside `push_quad`; the world
        // travels as a plain string literal exactly as before.
        let subject = edb.term_value(quad.s);
        let object = edb.term_value(quad.o);
        for spelling in edb_predicate_spellings(predicate) {
            edb_facts.push_quad(&subject, spelling, &object, world);
        }
    }
    Ok(edb_facts)
}

/// Coerce a typed chase result into the `Vec<InferredAxiom>` closure the DL/EL
/// post-passes and result folds consume.
///
/// Every reasoning fact is the ternary `predicate(subject, object, world)`. The
/// typed rule sets the reasoning chase runs are repo-owned and declare
/// ONLY ternary relations, so a non-ternary row indicates a rule-text bug and is
/// a hard error. (This differs from `materialize`'s explicit non-quad bucket:
/// there the rule text is caller-supplied and may legitimately declare helper
/// predicates of other arities.)
///
/// Kept as a separate fold so native evaluator and benchmark callers share the
/// same provenance-aware conversion into the public closure.
///
/// # Errors
///
/// Returns `Err` if a materialized row is not the ternary reasoning
/// shape or if a subject/world/premise term cannot be decoded.
pub(crate) fn chase_rows_to_inferred(
    chase: &crate::oracle::TypedChaseResult,
) -> gmeow_errors::Result<Vec<InferredAxiom>> {
    let mut inferred: Vec<InferredAxiom> = Vec::new();
    for (row, prov) in &chase.rows {
        if row.args.len() != 3 {
            return Err(reason_err(format!(
                "reasoning chase produced a non-ternary row for predicate \
                 {:?} (arity {}): the fixed reasoning rule texts declare only \
                 ternary relations, so this is a rule-text bug",
                row.predicate,
                row.args.len()
            )));
        }

        let predicate = row.predicate.clone();
        let subject = subject_iri(&row.args[0])?;
        let object = row.args[1].clone();
        let world = world_string(&row.args[2])?;

        let premises = prov
            .antecedents
            .iter()
            .map(decode_premise)
            .collect::<gmeow_errors::Result<Vec<_>>>()?;

        inferred.push(InferredAxiom {
            modal_evaluation: None,
            subject,
            predicate,
            object,
            world,
            is_edb: prov.is_edb,
            rule_name: prov.rule_name.clone(),
            premises,
        });
    }

    Ok(inferred)
}

#[path = "mod.tests.rs"]
#[cfg(test)]
mod tests;
