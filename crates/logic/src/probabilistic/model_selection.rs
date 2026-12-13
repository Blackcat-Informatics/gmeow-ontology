// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Selection and lowering of an explicit `math:` probability model artifact.
//!
//! A probabilistic query names one artifact with
//! `:- probability_model_artifact(artifact, variable, ...).` The artifact is read from
//! the queried world, validated, and lowered to the joint table the evaluator
//! enumerates under. Nothing else in the world is a model: an artifact that is present
//! and not selected is never read, and a selection that cannot be validated is refused
//! with a [`ModelSelectionFailure`], never replaced by a default.
//!
//! # Artifact shape
//!
//! The evaluable artifact is a joint table: a resource typed `math:JointProbabilityTable`
//! (or `logic:DependencyModel`) that
//!
//! - names its correlated facts with `logic:correlates`, each a reifier whose
//!   `rdf:reifies` object is the fact's triple term;
//! - lists its rows with `logic:jointOutcome`; each row carries exactly one
//!   `logic:jointProbability` and names the facts true in it with
//!   `logic:outcomeAssignment` (every correlated fact a row does not name is false in it).
//!
//! Only `logic:jointProbability` supplies mass. A `logic:confidence` annotation on the
//! artifact, a row or a fact is metadata and is never read as a probability.

use std::collections::{BTreeMap, BTreeSet};

use purrdf::{QuadValues, TermValue};

use super::{
    ExactRational, Fact, MAX_CHOICES, Probability, atom_to_fact, dependency_rows, probabilistic_err,
};
use crate::query_ir::{QAtom, QJointOutcome, QModelSelection, QProbModel, QTerm};
use crate::store::WorldStore;

const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const RDF_REIFIES: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies";

/// The artifact classes this path lowers: a tabulated joint law.
const EVALUABLE_CLASSES: [(&str, &str); 2] = [
    (gmeow_ns::MATH_NS, "JointProbabilityTable"),
    (gmeow_ns::LOGIC_NS, "DependencyModel"),
];

/// Probability model classes that are real models but have no lowering to a joint table
/// on this path: they name no facts (or no tabulated law) the evaluator can enumerate.
const UNSUITABLE_CLASSES: [(&str, &str); 5] = [
    (gmeow_ns::MATH_NS, "FullIndependenceModel"),
    (gmeow_ns::MATH_NS, "BayesianNetwork"),
    (gmeow_ns::MATH_NS, "FactorGraph"),
    (gmeow_ns::MATH_NS, "MarkovKernel"),
    (gmeow_ns::LOGIC_NS, "ProbabilityModel"),
];

/// The named reason a selected probability model artifact was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelSelectionFailureKind {
    /// The world holds no statement about the selected artifact.
    ModelAbsent,
    /// The selected resource exists and is not typed as a probability model.
    NotAProbabilityModel,
    /// The selected resource is a probability model this path cannot evaluate.
    UnsuitableModelKind,
    /// The artifact declares no correlated facts or no joint outcomes.
    IncompleteModel,
    /// A correlated or assigned fact does not resolve to one reified triple term.
    MalformedFact,
    /// A joint outcome has no single in-range `logic:jointProbability`, or assigns a
    /// fact outside the correlated scope.
    MalformedOutcome,
    /// Two joint outcomes assign the same facts.
    DuplicateOutcome,
    /// The joint outcome masses do not sum to one.
    MassNotNormalized,
    /// The selected table exceeds the declared choice or arithmetic budget.
    ResourceLimit,
    /// A variable the query reads is outside the artifact's correlated scope.
    VariableNotCovered,
}

impl ModelSelectionFailureKind {
    /// The stable name of this failure.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::ModelAbsent => "ModelAbsent",
            Self::NotAProbabilityModel => "NotAProbabilityModel",
            Self::UnsuitableModelKind => "UnsuitableModelKind",
            Self::IncompleteModel => "IncompleteModel",
            Self::MalformedFact => "MalformedFact",
            Self::MalformedOutcome => "MalformedOutcome",
            Self::DuplicateOutcome => "DuplicateOutcome",
            Self::MassNotNormalized => "MassNotNormalized",
            Self::ResourceLimit => "ResourceLimit",
            Self::VariableNotCovered => "VariableNotCovered",
        }
    }
}

/// Typed evidence for a refused model selection.
///
/// This value is the downcastable source payload of the probabilistic diagnostic the
/// evaluator returns when the selected artifact cannot be validated or lowered.
#[derive(Debug)]
pub struct ModelSelectionFailure {
    /// The named failure.
    pub kind: ModelSelectionFailureKind,
    /// The IRI of the selected artifact.
    pub artifact: String,
    /// What is wrong, naming the offending resource.
    pub detail: String,
    cause: Option<gmeow_errors::PreservedDiagnostic>,
}

impl std::fmt::Display for ModelSelectionFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "probability model selection refused ({}) for <{}>: {}; no default model is substituted",
            self.kind.name(),
            self.artifact,
            self.detail
        )
    }
}

impl std::error::Error for ModelSelectionFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.cause
            .as_ref()
            .map(|cause| cause as &dyn std::error::Error)
    }
}

/// The identity of the model artifact a result was computed under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedModel {
    /// The IRI of the selected artifact.
    pub artifact: String,
    /// The IRI of the artifact class the selection was lowered from.
    pub kind: String,
    /// The content identity of the lowered joint table.
    pub digest: String,
}

/// A validated selection: the joint table to evaluate under and the model's identity.
pub(super) struct ResolvedModel {
    pub(super) model: QProbModel,
    pub(super) identity: SelectedModel,
}

fn refusal(
    kind: ModelSelectionFailureKind,
    artifact: &str,
    detail: impl Into<String>,
) -> gmeow_errors::Diag {
    refusal_with_cause(kind, artifact, detail, None)
}

fn refusal_with_cause(
    kind: ModelSelectionFailureKind,
    artifact: &str,
    detail: impl Into<String>,
    cause: Option<gmeow_errors::Diag>,
) -> gmeow_errors::Diag {
    let failure = ModelSelectionFailure {
        kind,
        artifact: artifact.to_owned(),
        detail: detail.into(),
        cause: cause.map(gmeow_errors::PreservedDiagnostic),
    };
    let mut diagnostic = probabilistic_err(failure.to_string());
    diagnostic.inner_mut().source = Some(Box::new(failure));
    diagnostic
}

/// The predicate-object pairs of each subject (keyed by display form) in `world`.
type WorldIndex = BTreeMap<String, Vec<(String, TermValue)>>;

fn index_world(store: &WorldStore, world: &str) -> WorldIndex {
    let mut index = WorldIndex::new();
    for QuadValues { s, p, o, .. } in store.quads_for_pattern_in_world(world, None, None, None) {
        let Some(predicate) = p.as_iri() else {
            continue;
        };
        index
            .entry(crate::provenance::term_display(&s))
            .or_default()
            .push((predicate.to_owned(), o));
    }
    index
}

fn is_term(iri: &str, namespace: &str, local: &str) -> bool {
    iri.strip_prefix(namespace) == Some(local)
}

/// The objects of `predicate` among a subject's statements.
fn objects<'a>(
    statements: &'a [(String, TermValue)],
    predicate: impl Fn(&str) -> bool + 'a,
) -> impl Iterator<Item = &'a TermValue> {
    statements
        .iter()
        .filter(move |(candidate, _)| predicate(candidate))
        .map(|(_, object)| object)
}

fn statements_of<'a>(index: &'a WorldIndex, node: &TermValue) -> &'a [(String, TermValue)] {
    index
        .get(&crate::provenance::term_display(node))
        .map_or(&[], Vec::as_slice)
}

/// The fact a reifier names: its single `rdf:reifies` triple term.
fn fact_of(index: &WorldIndex, artifact: &str, node: &TermValue) -> gmeow_errors::Result<Fact> {
    use ModelSelectionFailureKind::MalformedFact;
    let shown = crate::provenance::term_display(node);
    let reified: Vec<&TermValue> =
        objects(statements_of(index, node), |p| p == RDF_REIFIES).collect();
    let [TermValue::Triple { s, p, o }] = reified.as_slice() else {
        return Err(refusal(
            MalformedFact,
            artifact,
            format!(
                "{shown} must reify exactly one triple term with rdf:reifies (found {})",
                reified.len()
            ),
        ));
    };
    let Some(predicate) = p.as_ref().as_iri() else {
        return Err(refusal(
            MalformedFact,
            artifact,
            format!("{shown} reifies a triple term whose predicate is not an IRI"),
        ));
    };
    Ok((
        predicate.to_owned(),
        crate::provenance::term_display(s.as_ref()),
        crate::provenance::term_display(o.as_ref()),
    ))
}

fn atom_of(fact: &Fact) -> QAtom {
    QAtom {
        pred: fact.0.clone(),
        args: vec![QTerm::Const(fact.1.clone()), QTerm::Const(fact.2.clone())],
    }
}

/// The IRI of the class under which the artifact is evaluated, or the refusal for its
/// types.
fn lowering_class(
    artifact: &str,
    statements: &[(String, TermValue)],
) -> gmeow_errors::Result<String> {
    use ModelSelectionFailureKind::{NotAProbabilityModel, UnsuitableModelKind};
    let types: Vec<&str> = objects(statements, |p| p == RDF_TYPE)
        .filter_map(TermValue::as_iri)
        .collect();
    let declares = |classes: &[(&'static str, &'static str)]| {
        classes
            .iter()
            .find(|(namespace, local)| types.iter().any(|t| is_term(t, namespace, local)))
            .copied()
    };
    if let Some((namespace, local)) = declares(&EVALUABLE_CLASSES) {
        return Ok(format!("{namespace}{local}"));
    }
    if let Some((_, local)) = declares(&UNSUITABLE_CLASSES) {
        return Err(refusal(
            UnsuitableModelKind,
            artifact,
            format!(
                "a {local} names no tabulated joint law over named facts, and only a \
                 math:JointProbabilityTable or logic:DependencyModel is evaluated"
            ),
        ));
    }
    Err(refusal(
        NotAProbabilityModel,
        artifact,
        format!("it is typed {types:?}, none of which is a probability model"),
    ))
}

/// Read one joint outcome row: the facts true in it and its mass.
fn read_outcome(
    index: &WorldIndex,
    artifact: &str,
    support: &BTreeSet<Fact>,
    row: &TermValue,
) -> gmeow_errors::Result<(BTreeSet<Fact>, Probability)> {
    use ModelSelectionFailureKind::MalformedOutcome;
    let shown = crate::provenance::term_display(row);
    let statements = statements_of(index, row);
    let masses: Vec<&TermValue> = objects(statements, |p| {
        is_term(p, gmeow_ns::LOGIC_NS, "jointProbability")
    })
    .collect();
    let [
        TermValue::Literal {
            lexical_form,
            datatype,
            ..
        },
    ] = masses.as_slice()
    else {
        return Err(refusal(
            MalformedOutcome,
            artifact,
            format!(
                "outcome {shown} must carry exactly one logic:jointProbability literal (found \
                 {}); logic:confidence is metadata and is never read as a probability",
                masses.len()
            ),
        ));
    };
    let mass = ExactRational::from_literal(lexical_form, datatype)
        .and_then(Probability::try_from)
        .map_err(|cause| {
            let kind = if cause.is::<gmeow_math::ExactResourceLimit>() {
                ModelSelectionFailureKind::ResourceLimit
            } else {
                MalformedOutcome
            };
            refusal_with_cause(
                kind,
                artifact,
                format!("outcome {shown} has invalid logic:jointProbability: {cause}"),
                Some(cause),
            )
        })?;
    let mut true_facts = BTreeSet::new();
    for node in objects(statements, |p| {
        is_term(p, gmeow_ns::LOGIC_NS, "outcomeAssignment")
    }) {
        let fact = fact_of(index, artifact, node)?;
        if !support.contains(&fact) {
            return Err(refusal(
                MalformedOutcome,
                artifact,
                format!(
                    "outcome {shown} assigns {} outside the logic:correlates scope",
                    crate::provenance::term_display(node)
                ),
            ));
        }
        true_facts.insert(fact);
    }
    Ok((true_facts, mass))
}

/// Validate the selection against `world` and lower it to the joint table it denotes.
///
/// # Errors
///
/// A probabilistic diagnostic whose source is a [`ModelSelectionFailure`] naming why the
/// selected artifact is absent, not an evaluable probability model, structurally
/// incomplete or malformed, not normalized, or does not cover a queried variable.
pub(super) fn resolve(
    store: &WorldStore,
    world: &str,
    selection: &QModelSelection,
) -> gmeow_errors::Result<ResolvedModel> {
    use ModelSelectionFailureKind::{
        DuplicateOutcome, IncompleteModel, MassNotNormalized, ModelAbsent, VariableNotCovered,
    };
    let artifact = selection.artifact.as_str();
    let index = index_world(store, world);
    let Some(statements) = index.get(&format!("<{artifact}>")) else {
        return Err(refusal(
            ModelAbsent,
            artifact,
            format!("world <{world}> holds no statement about it"),
        ));
    };
    let class = lowering_class(artifact, statements)?;

    let mut support = BTreeSet::new();
    for node in objects(statements, |p| is_term(p, gmeow_ns::LOGIC_NS, "correlates")) {
        support.insert(fact_of(&index, artifact, node)?);
    }
    let rows: Vec<&TermValue> = objects(statements, |p| {
        is_term(p, gmeow_ns::LOGIC_NS, "jointOutcome")
    })
    .collect();
    if support.is_empty() || rows.is_empty() {
        return Err(refusal(
            IncompleteModel,
            artifact,
            format!(
                "it declares {} logic:correlates facts and {} logic:jointOutcome rows; a joint \
                 table needs at least one of each",
                support.len(),
                rows.len()
            ),
        ));
    }

    if rows.len() > MAX_CHOICES {
        return Err(refusal(
            ModelSelectionFailureKind::ResourceLimit,
            artifact,
            format!("joint outcome count exceeds {MAX_CHOICES}"),
        ));
    }
    let mut outcomes = BTreeMap::new();
    for row in rows {
        let (true_facts, mass) = read_outcome(&index, artifact, &support, row)?;
        if outcomes.insert(true_facts, mass).is_some() {
            return Err(refusal(
                DuplicateOutcome,
                artifact,
                format!(
                    "outcome {} repeats the fact assignment of another outcome; outcomes must be \
                     mutually exclusive",
                    crate::provenance::term_display(row)
                ),
            ));
        }
    }
    if let Some(fact) = support
        .iter()
        .find(|fact| !outcomes.keys().any(|true_facts| true_facts.contains(*fact)))
    {
        return Err(refusal(
            IncompleteModel,
            artifact,
            format!(
                "the correlated fact {fact:?} is true in no outcome, so the table gives it no mass"
            ),
        ));
    }
    let total = outcomes
        .values()
        .try_fold(ExactRational::zero(), |sum, mass| {
            sum.checked_add(mass.value())
        })
        .map_err(|cause| {
            refusal_with_cause(
                ModelSelectionFailureKind::ResourceLimit,
                artifact,
                format!("cannot sum selected masses: {cause}"),
                Some(cause),
            )
        })?;
    if total != ExactRational::one() {
        return Err(refusal(
            MassNotNormalized,
            artifact,
            format!("its logic:jointProbability masses sum to {total}, not 1"),
        ));
    }

    for variable in &selection.variables {
        let fact = atom_to_fact(variable)?;
        if !support.contains(&fact) {
            return Err(refusal(
                VariableNotCovered,
                artifact,
                format!("the queried fact {fact:?} is not among its logic:correlates facts"),
            ));
        }
    }

    let joints: Vec<QJointOutcome> = outcomes
        .into_iter()
        .map(|(true_facts, prob)| QJointOutcome {
            true_atoms: true_facts.iter().map(atom_of).collect(),
            prob,
        })
        .collect();
    let digest = crate::versioning::evaluator_contract_identity(
        "probabilistic.model-artifact.exact-rational-v1",
        &[
            artifact.as_bytes(),
            class.as_bytes(),
            dependency_rows(&joints).join("\n").as_bytes(),
        ],
    );
    Ok(ResolvedModel {
        identity: SelectedModel {
            artifact: artifact.to_owned(),
            kind: class,
            digest,
        },
        model: QProbModel::Dependency { joints },
    })
}

#[path = "model_selection.tests.rs"]
#[cfg(test)]
mod tests;
