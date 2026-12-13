// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Position records bound to one ordered source pack.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use gmeow_errors::Diag;
use purrdf::{DatasetView, GraphMatch, QuadIds, RdfDataset, TermId};
use serde::{Deserialize, Serialize};

use super::super::{
    AxiomSource, CollectionField, CollectionRole, CollectionSource, CompiledTheory, EmissionTrace,
    FormulaDisposition, FormulaLowering, OwnerDisposition, OwnerFamily, OwnerLowering,
    SourceOwnerRole,
};
use super::super::{
    SourceCarrier, SourceDocument, SourceDocumentNode, SourceDocumentOccurrences, SourceNode,
    SourceNodeBinding, SourceOccurrencePosition, SourceStatementBinding,
};
use crate::error::Frontend;
use crate::ir::presentation::PresentationProgramIr;
use crate::ir::{Formula, LogicProgram};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(super) struct TermPosition(usize);

impl From<TermId> for TermPosition {
    fn from(term: TermId) -> Self {
        Self(term.index())
    }
}

impl TermPosition {
    fn bind(self, dataset: &RdfDataset) -> Result<TermId, Diag> {
        u32::try_from(self.0)
            .ok()
            .filter(|_| self.0 < dataset.term_count())
            .and_then(|index| TermId::from_index(index).ok())
            .ok_or_else(invalid_evidence)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct NodePosition {
    term: TermPosition,
    graph: Option<TermPosition>,
}

impl From<SourceNode> for NodePosition {
    fn from(node: SourceNode) -> Self {
        Self {
            term: node.term.into(),
            graph: node.graph.map(TermPosition::from),
        }
    }
}

impl NodePosition {
    fn bind(self, dataset: &RdfDataset) -> Result<SourceNode, Diag> {
        Ok(SourceNode {
            term: self.term.bind(dataset)?,
            graph: self.graph.map(|graph| graph.bind(dataset)).transpose()?,
        })
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct StatementPosition {
    subject: TermPosition,
    predicate: TermPosition,
    object: TermPosition,
    graph: Option<TermPosition>,
    carrier: SourceCarrier,
}

impl From<SourceStatementBinding> for StatementPosition {
    fn from(statement: SourceStatementBinding) -> Self {
        Self {
            subject: statement.canonical.s.into(),
            predicate: statement.canonical.p.into(),
            object: statement.canonical.o.into(),
            graph: statement.canonical.g.map(TermPosition::from),
            carrier: statement.carrier,
        }
    }
}

impl StatementPosition {
    fn bind(self, dataset: &RdfDataset) -> Result<SourceStatementBinding, Diag> {
        let canonical = QuadIds {
            s: self.subject.bind(dataset)?,
            p: self.predicate.bind(dataset)?,
            o: self.object.bind(dataset)?,
            g: self.graph.map(|graph| graph.bind(dataset)).transpose()?,
        };
        let QuadIds { s, p, o, g } = canonical;
        let present = match self.carrier {
            SourceCarrier::Statement => dataset
                .quads_for_pattern(
                    Some(s),
                    Some(p),
                    Some(o),
                    g.map_or(GraphMatch::Default, GraphMatch::Named),
                )
                .next()
                .is_some(),
            SourceCarrier::Annotation => dataset
                .annotations_of_with_graph(s)
                .any(|row| row == (p, o, g)),
            SourceCarrier::Reifier => dataset.reifier_quads_of(s).any(|row| row == canonical),
        };
        if !present {
            return Err(invalid_evidence());
        }
        Ok(SourceStatementBinding {
            canonical,
            carrier: self.carrier,
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct NodeOccurrence {
    original: SourceDocumentNode,
    canonical: NodePosition,
    position: SourceOccurrencePosition,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct DocumentOccurrences {
    document: SourceDocument,
    bindings: Vec<NodeOccurrence>,
    statements: Vec<StatementPosition>,
}

impl From<&SourceDocumentOccurrences> for DocumentOccurrences {
    fn from(origin: &SourceDocumentOccurrences) -> Self {
        Self {
            document: origin.document.clone(),
            bindings: origin
                .bindings
                .iter()
                .map(|binding| NodeOccurrence {
                    original: binding.original,
                    canonical: binding.canonical.into(),
                    position: binding.position,
                })
                .collect(),
            statements: origin
                .statements
                .iter()
                .copied()
                .map(StatementPosition::from)
                .collect(),
        }
    }
}

impl DocumentOccurrences {
    pub(super) fn bind(self, dataset: &RdfDataset) -> Result<SourceDocumentOccurrences, Diag> {
        let mut bindings = BTreeSet::new();
        for occurrence in self.bindings {
            if !bindings.insert(SourceNodeBinding {
                original: occurrence.original,
                canonical: occurrence.canonical.bind(dataset)?,
                position: occurrence.position,
            }) {
                return Err(invalid_evidence());
            }
        }
        let statements = self
            .statements
            .into_iter()
            .map(|statement| statement.bind(dataset))
            .collect::<Result<Vec<_>, _>>()?;
        if !statements.windows(2).all(|pair| pair[0] < pair[1]) {
            return Err(invalid_evidence());
        }
        Ok(SourceDocumentOccurrences {
            document: self.document,
            bindings,
            statements,
        })
    }
}

fn invalid_evidence() -> Diag {
    Diag::of_kind(Frontend::new("invalid source evidence position".into()))
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct EmissionSnapshot {
    axioms: Vec<Vec<AxiomPosition>>,
    formulas: Vec<(NodePosition, FormulaDisposition)>,
    owners: Vec<OwnerPosition>,
    presentation_formulas: Vec<(NodePosition, Arc<Formula>)>,
}

impl EmissionSnapshot {
    pub(super) fn capture(theory: &CompiledTheory) -> Self {
        Self {
            axioms: theory
                .axiom_sources()
                .iter()
                .map(|contributors| {
                    contributors
                        .iter()
                        .copied()
                        .map(AxiomPosition::from)
                        .collect()
                })
                .collect(),
            formulas: theory
                .formula_lowerings()
                .iter()
                .map(|lowering| (lowering.source.into(), lowering.disposition.clone()))
                .collect(),
            owners: theory
                .owner_lowerings()
                .iter()
                .map(OwnerPosition::from)
                .collect(),
            presentation_formulas: theory
                .presentation_formulas()
                .iter()
                .map(|(&node, formula)| (node.into(), Arc::clone(formula)))
                .collect(),
        }
    }

    pub(super) fn bind(
        self,
        dataset: &RdfDataset,
        program: &LogicProgram,
        diagnostic_count: usize,
    ) -> Result<EmissionTrace, Diag> {
        if self.axioms.len() != program.axioms.len() {
            return Err(invalid_evidence());
        }
        let axiom_sources = self
            .axioms
            .into_iter()
            .map(|contributors| {
                contributors
                    .into_iter()
                    .map(|contributor| contributor.bind(dataset))
                    .collect()
            })
            .collect::<Result<_, _>>()?;
        let formulas = self
            .formulas
            .into_iter()
            .map(|(node, disposition)| {
                let valid = match &disposition {
                    FormulaDisposition::Axiom(index) => *index < program.axioms.len(),
                    FormulaDisposition::Formula(index) => *index < program.formulas.len(),
                    FormulaDisposition::Malformed { diagnostic } => *diagnostic < diagnostic_count,
                    FormulaDisposition::ReadForOwner | FormulaDisposition::OutsideDefaultGraph => {
                        true
                    }
                };
                if !valid {
                    return Err(invalid_evidence());
                }
                Ok(FormulaLowering {
                    source: node.bind(dataset)?,
                    disposition,
                })
            })
            .collect::<Result<_, _>>()?;
        let owners = self
            .owners
            .into_iter()
            .map(|owner| owner.bind(dataset, program, diagnostic_count))
            .collect::<Result<_, _>>()?;
        let mut presentation_formulas = BTreeMap::new();
        for (node, formula) in self.presentation_formulas {
            if presentation_formulas
                .insert(node.bind(dataset)?, formula)
                .is_some()
            {
                return Err(invalid_evidence());
            }
        }
        Ok(EmissionTrace {
            axiom_sources,
            formulas,
            owners,
            presentation_formulas,
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
enum AxiomPosition {
    Statement {
        subject: NodePosition,
        predicate: TermPosition,
        object: TermPosition,
    },
    ClassExpression(NodePosition),
    Collection {
        constructor: StatementPosition,
        role: CollectionRole,
        field: CollectionField,
    },
    RewrittenField {
        source: StatementPosition,
        owner: SourceOwnerRole,
    },
    Reification(NodePosition),
    Formula(NodePosition),
}

impl From<AxiomSource> for AxiomPosition {
    fn from(source: AxiomSource) -> Self {
        match source {
            AxiomSource::Statement {
                subject,
                predicate,
                object,
            } => Self::Statement {
                subject: subject.into(),
                predicate: predicate.into(),
                object: object.into(),
            },
            AxiomSource::ClassExpression(node) => Self::ClassExpression(node.into()),
            AxiomSource::Collection { source, field } => Self::Collection {
                constructor: source.constructor.into(),
                role: source.role,
                field,
            },
            AxiomSource::RewrittenField { source, owner } => Self::RewrittenField {
                source: source.into(),
                owner,
            },
            AxiomSource::Reification(node) => Self::Reification(node.into()),
            AxiomSource::Formula(node) => Self::Formula(node.into()),
        }
    }
}

impl AxiomPosition {
    fn bind(self, dataset: &RdfDataset) -> Result<AxiomSource, Diag> {
        Ok(match self {
            Self::Statement {
                subject,
                predicate,
                object,
            } => AxiomSource::Statement {
                subject: subject.bind(dataset)?,
                predicate: predicate.bind(dataset)?,
                object: object.bind(dataset)?,
            },
            Self::ClassExpression(node) => AxiomSource::ClassExpression(node.bind(dataset)?),
            Self::Collection {
                constructor,
                role,
                field,
            } => AxiomSource::Collection {
                source: CollectionSource {
                    constructor: constructor.bind(dataset)?,
                    role,
                },
                field,
            },
            Self::RewrittenField { source, owner } => AxiomSource::RewrittenField {
                source: source.bind(dataset)?,
                owner,
            },
            Self::Reification(node) => AxiomSource::Reification(node.bind(dataset)?),
            Self::Formula(node) => AxiomSource::Formula(node.bind(dataset)?),
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct OwnerPosition {
    source: NodePosition,
    family: OwnerFamily,
    disposition: OwnerDisposition,
    diagnostics: Vec<usize>,
    support: Vec<StatementPosition>,
}

impl From<&OwnerLowering> for OwnerPosition {
    fn from(owner: &OwnerLowering) -> Self {
        Self {
            source: owner.source.into(),
            family: owner.family,
            disposition: owner.disposition.clone(),
            diagnostics: owner.diagnostics.clone(),
            support: owner
                .record_support
                .iter()
                .copied()
                .map(StatementPosition::from)
                .collect(),
        }
    }
}

impl OwnerPosition {
    fn bind(
        self,
        dataset: &RdfDataset,
        program: &LogicProgram,
        diagnostic_count: usize,
    ) -> Result<OwnerLowering, Diag> {
        if self
            .diagnostics
            .iter()
            .any(|&index| index >= diagnostic_count)
            || matches!(self.disposition, OwnerDisposition::Emitted { index } if index >= owner_count(program, self.family))
        {
            return Err(invalid_evidence());
        }
        let mut record_support = BTreeSet::new();
        for statement in self.support {
            if !record_support.insert(statement.bind(dataset)?) {
                return Err(invalid_evidence());
            }
        }
        Ok(OwnerLowering {
            source: self.source.bind(dataset)?,
            family: self.family,
            disposition: self.disposition,
            diagnostics: self.diagnostics,
            record_support,
        })
    }
}

fn owner_count(program: &LogicProgram, family: OwnerFamily) -> usize {
    let presentations = match &program.presentations {
        PresentationProgramIr::Lowered(definitions) => Some(definitions),
        PresentationProgramIr::Empty | PresentationProgramIr::Refused { .. } => None,
    };
    match family {
        OwnerFamily::Rule => program.rules.len(),
        OwnerFamily::Contract => program.contracts.len(),
        OwnerFamily::PathShape => program.path_shapes.len(),
        OwnerFamily::Constraint => program.constraints.len(),
        OwnerFamily::ReasoningProgram => program.reasoning_programs.len(),
        OwnerFamily::Correspondence => program.correspondences.len(),
        OwnerFamily::CorrespondenceComposition => program.correspondence_compositions.len(),
        OwnerFamily::TransactionProgram => program.transaction_programs.len(),
        OwnerFamily::PresentationMerge => presentations.map_or(0, |defs| defs.merges.len()),
        OwnerFamily::FinitePresentation => presentations.map_or(0, |defs| defs.presentations.len()),
        OwnerFamily::PresentationContext => presentations.map_or(0, |defs| defs.contexts.len()),
        OwnerFamily::PresentationSymbol => presentations.map_or(0, |defs| defs.symbols.len()),
        OwnerFamily::PresentationSentence => presentations.map_or(0, |defs| defs.sentences.len()),
        OwnerFamily::PresentationEvidence => presentations.map_or(0, |defs| defs.evidence.len()),
        OwnerFamily::PresentationMap => presentations.map_or(0, |defs| defs.maps.len()),
    }
}
