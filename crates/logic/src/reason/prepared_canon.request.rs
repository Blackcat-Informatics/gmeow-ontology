// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Ground binary requests over the prepared native canon.

use gmeow_errors::{Diag, PreservedDiagnostic, Result};
use gmeow_logic_compile::frontend::{SourceAssertion, SourceNode, SourceSelection};
use gmeow_logic_compile::ir::{AtomicTerm, ContextualScope, LogicAxiom};
use gmeow_logic_compile::source_inventory::SourceInventory;
use purrdf::{TermValue, iri::BaseIri};
use serde::{Deserialize, Serialize};

use super::{AuthenticatedPreparedCanon, PreparedCanonProof};
use crate::native_semantics::SemanticVocabulary;
use crate::query_ir::Budget;
use crate::reason::claims::prepare_selected_theory_input_with_facts;
use crate::reason::{
    DomainProfile, InconsistencyWitness, InferredAxiom, LogicalGraph, NativeSourceAdmission,
    NativeSourceDrop, SelectedDomains, SelectedLogicalWorld, reason_admitted_theory_within,
    reason_err,
};
use crate::result::EvaluationStatus;
use crate::rule_ir::{Fact, literal_value};

const PROFILE: &str = "gmeow-canon-positive-ground-binary-v1";

/// Positive ground binary assertions in the canonical logic carrier.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CanonProofRequest {
    pub premises: Vec<SourceAssertion>,
    pub goal: SourceAssertion,
}

/// Outcome of evaluating a goal in the complete-source native profile.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum CanonGoalVerdict {
    Proved,
    Inconsistent,
    NotDecided,
}

/// Native goal observation and provenance for the selected execution.
#[derive(Debug, Serialize)]
pub struct CanonGoalResult {
    pub profile: &'static str,
    pub verdict: CanonGoalVerdict,
    pub source_complete: bool,
    pub input_contract: String,
    pub goal_evidence: Option<InferredAxiom>,
    pub goal_formula_roots: Vec<String>,
    pub contradiction_witnesses: Vec<InconsistencyWitness>,
    pub drops: Vec<NativeSourceDrop>,
}

impl AuthenticatedPreparedCanon {
    /// Evaluate a ground goal against the authenticated compiler source and premises.
    ///
    /// The goal is a query of the closure, never an assertion.
    /// A missing goal remains undecided under this positive request profile.
    ///
    /// # Errors
    /// Refuses invalid assertions, incompatible publications and execution failures.
    pub fn evaluate(
        self,
        request: &CanonProofRequest,
        max_steps: Option<u64>,
    ) -> Result<CanonGoalResult> {
        self.proof.evaluate(request, max_steps)
    }
}

impl PreparedCanonProof {
    pub(super) fn evaluate(
        self,
        request: &CanonProofRequest,
        max_steps: Option<u64>,
    ) -> Result<CanonGoalResult> {
        let premises: Vec<Fact> = request
            .premises
            .iter()
            .enumerate()
            .map(|(index, premise)| {
                asserted_fact(premise).map_err(|error| {
                    Diag::of_kind(crate::error::CanonProofRequest::caused_by(
                        format!(
                            "invalid canon proof premise at index {index}: {}",
                            error.message()
                        ),
                        PreservedDiagnostic(error),
                    ))
                })
            })
            .collect::<Result<_>>()?;
        let goal = asserted_fact(&request.goal).map_err(|error| {
            Diag::of_kind(crate::error::CanonProofRequest::caused_by(
                format!("invalid canon proof goal: {}", error.message()),
                PreservedDiagnostic(error),
            ))
        })?;
        let (theory, lowering) = self.restore_compiler()?;
        let source = theory.source();
        let grammar: Vec<_> = crate::reason::source_existentials::grammar_patterns()
            .into_iter()
            .chain(crate::modal::native::definition_vocabulary())
            .chain(crate::contextual::native::definition_vocabulary())
            .chain(crate::contextual::native::source_qualification_vocabulary())
            .collect();
        for premise in &premises {
            let subject_is_source_owner = premise
                .subject
                .as_iri()
                .and_then(|iri| source.dataset().term_id_by_iri(iri))
                .is_some_and(|term| {
                    source
                        .source_graph()
                        .unit(SourceNode { term, graph: None })
                        .is_some()
                });
            if subject_is_source_owner
                || grammar.iter().any(|pattern| {
                    pattern.matches_fact(premise, SemanticVocabulary::GroundedLogicV1)
                })
            {
                return Err(Diag::of_kind(crate::error::CanonProofRequest::new(
                    format!(
                        "canon proof premise would modify source-owned definitions through {}",
                        premise.predicate,
                    ),
                )));
            }
        }
        let inventory =
            SourceInventory::new(&theory, SourceSelection::all_classical_roots(&theory));
        let selected = lowering.bind(&inventory)?;
        let mut admission =
            NativeSourceAdmission::inspect_selected(&inventory, &selected.selection)?;
        if admission.malformed() {
            return Err(reason_err(
                "the restored canon contains malformed source obligations".into(),
            ));
        }
        let world = LogicalGraph::Default;
        let (input, ingress) = prepare_selected_theory_input_with_facts(
            &inventory,
            &world,
            &selected.selection,
            premises,
        )?;
        let domains = SelectedDomains::new([SelectedLogicalWorld::new(
            world.clone(),
            DomainProfile::NonemptyObjectDomainV1,
            PROFILE.into(),
            *input.ingress_contract(),
        )?])?;
        let input_contract = purrdf_hash::hex::encode(input.ingress_contract());
        let result = reason_admitted_theory_within(
            &mut admission,
            &selected,
            input,
            &domains,
            &ingress,
            &Budget {
                max_answers: None,
                max_steps,
            },
        );
        let result = match result {
            Ok(result) => result,
            Err(error)
                if error.is::<crate::error::NativeRefusal>()
                    || error.is::<crate::error::RefusedRuleHead>() =>
            {
                let mut drops: Vec<_> = admission.drops().collect();
                drops.push(NativeSourceDrop::new(
                    "native",
                    gmeow_errors::code::code_str(error.code()),
                    error.message(),
                ));
                return Ok(CanonGoalResult {
                    profile: PROFILE,
                    verdict: CanonGoalVerdict::NotDecided,
                    source_complete: false,
                    input_contract,
                    goal_evidence: None,
                    goal_formula_roots: Vec::new(),
                    contradiction_witnesses: Vec::new(),
                    drops,
                });
            }
            Err(error) => return Err(error),
        };
        let native = result.native_verdict()?;
        let drops: Vec<_> = admission.drops().collect();
        let source_complete = admission.complete_for(&result)? && drops.is_empty();
        let world = world.world()?;
        let goal_evidence = result
            .inferred()
            .iter()
            .find(|row| {
                row.world == world
                    && goal.subject.as_iri() == Some(row.subject.as_str())
                    && row.predicate == goal.predicate
                    && row.object == goal.object
            })
            .cloned();
        let verdict = if !native.consistent {
            CanonGoalVerdict::Inconsistent
        } else if source_complete
            && result.evaluation == EvaluationStatus::Completed
            && goal_evidence.is_some()
        {
            CanonGoalVerdict::Proved
        } else {
            CanonGoalVerdict::NotDecided
        };
        let goal_formula_roots = match goal_evidence
            .as_ref()
            .and_then(|row| row.rule_name.as_ref())
        {
            Some(rule) => selected
                .authored_rule_formulas(&theory)?
                .remove(rule)
                .unwrap_or_default(),
            None => Vec::new(),
        };
        Ok(CanonGoalResult {
            profile: PROFILE,
            verdict,
            source_complete,
            input_contract,
            goal_evidence,
            goal_formula_roots,
            contradiction_witnesses: native.inconsistencies,
            drops,
        })
    }
}

fn asserted_fact(assertion: &SourceAssertion) -> Result<Fact> {
    let AtomicTerm::Iri(subject) = &assertion.subject else {
        return Err(reason_err(
            "a canon proof atom requires a named subject".into(),
        ));
    };
    let subject = checked_iri(subject)?;
    checked_iri(&assertion.predicate)?;
    let axiom = LogicAxiom::new(
        subject,
        &assertion.predicate,
        assertion.object.clone(),
        false,
        ContextualScope::default(),
    )?;
    crate::reason::source_admission::admit_canon_predication(&axiom)?;
    let object = match &axiom.obj {
        AtomicTerm::Iri(iri) => TermValue::Iri(checked_iri(iri)?.into()),
        AtomicTerm::Literal(literal) => literal_value(literal),
        AtomicTerm::Var(_) | AtomicTerm::Blank(_) => {
            return Err(reason_err(
                "a canon proof atom requires a named or literal object".into(),
            ));
        }
    };
    Ok(Fact {
        subject: TermValue::Iri(axiom.subject),
        predicate: axiom.predicate,
        object,
    })
}

fn checked_iri(value: &str) -> Result<&str> {
    BaseIri::parse(value)?;
    Ok(value)
}
