// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Explicit source selection and complete semantic-unit admission for classical FOF.
//!
//! A [`CompiledTheory`] is extraction evidence, not permission to treat every row as
//! one flat theory. This module binds a concrete document/root selection to the native
//! source graph and assigns every selected semantic unit a disposition. A projection
//! may run only from a complete admission; an unsupported required unit blocks the
//! whole problem instead of yielding a smaller, vacuously consistent theory.

use std::collections::{BTreeMap, BTreeSet};

mod classes;
mod contracts;
mod json;
use crate::source_inventory::{
    SourceInventory, SourceObligationOrigin, XSD_STRING, assertion_from_quad, atomic_term,
    class_field, digest_bytes, frame, node_anchor, single_iri_object, source_digest, term_anchor,
};

use purrdf::{DatasetView, GraphMatch, QuadIds, RdfDataset, TermId, TermRef};

use super::{
    AxiomSource, CompiledTheory, FormulaDisposition, OwnerDisposition, OwnerFamily, OwnerLowering,
    Severity, SourceCarrier, SourceEdgeRole, SourceNode, SourceStatementBinding, SourceUnitKind,
    StructuralSourceGraph,
};
use crate::ir::{AtomicTerm, ContextualScope, Formula, LogicAxiom, LogicModality, Term};

const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const LOGIC: &str = "https://blackcatinformatics.ca/logic/";
const LOGIC_INSTANCE_OF: &str = "https://blackcatinformatics.ca/logic/instanceOf";

/// Classical object-theory task with explicit metatheory catalogue accounting.
pub const FOF_SOURCE_PROFILE: &str =
    "https://blackcatinformatics.ca/logic/profile/tptp-fof-source-v4";

/// The only graph placement admitted by the initial external classical profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SourceGraphSelection {
    DefaultGraph,
}

/// Exact portable document selection. Anonymous single-dataset callers have no
/// document receipts and say so explicitly rather than pretending to know a path.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DocumentSelection {
    AnonymousSource,
    Exact(BTreeSet<String>),
}

/// Selection of source roots within the chosen documents.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RootSelection {
    None,
    All,
    Exact(BTreeSet<String>),
}

impl RootSelection {
    fn contains(&self, anchor: &str) -> bool {
        match self {
            Self::None => false,
            Self::All => true,
            Self::Exact(roots) => roots.contains(anchor),
        }
    }
}

/// One explicit proof-theory selection. Documents/imports, top-level formulas,
/// Horn rules and typed semantic owners remain separate choices.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SourceSelection {
    pub graph: SourceGraphSelection,
    pub documents: DocumentSelection,
    pub formulas: RootSelection,
    pub rules: RootSelection,
    pub owners: RootSelection,
}

impl SourceSelection {
    /// Select every recorded document, every top-level formula, every Horn rule,
    /// and every typed owner. Configuration declarations remain explicit
    /// metatheory; unsupported required executable owners block the operation.
    #[must_use]
    pub fn all_classical_roots(theory: &CompiledTheory) -> Self {
        let documents = if theory.source().origins().is_empty() {
            DocumentSelection::AnonymousSource
        } else {
            DocumentSelection::Exact(
                theory
                    .source()
                    .origins()
                    .iter()
                    .map(|origin| origin.document.path.clone())
                    .collect(),
            )
        };
        Self {
            graph: SourceGraphSelection::DefaultGraph,
            documents,
            formulas: RootSelection::All,
            rules: RootSelection::All,
            // Whole-source admission inventories typed owners even when this
            // profile cannot execute them. Their definitions/constraints must
            // become required-unit blockers rather than disappear behind the
            // fact that their child formulas were read as structural support.
            owners: RootSelection::All,
        }
    }

    /// Stable identity of the exact selection contract.
    #[must_use]
    pub fn digest(&self) -> String {
        digest_bytes(
            b"gmeow-source-selection-v1\0",
            &purrdf_lex::json::record::to_vec(self),
        )
    }
}

/// Classical interpretation contract carried by every admission and projection.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FofSemanticProfile {
    pub id: String,
    pub graph: String,
    pub world: String,
    pub equality: String,
    pub blank_nodes: String,
    pub free_variables: String,
    pub context: String,
    pub contracts: String,
}

impl Default for FofSemanticProfile {
    fn default() -> Self {
        Self {
            id: FOF_SOURCE_PROFILE.into(),
            graph: "selected default-graph assertions only".into(),
            world: "open-world classical first-order theory".into(),
            equality: "denotational equality without a unique-name assumption".into(),
            blank_nodes: "source-scoped existential blanks skolemized for satisfiability".into(),
            free_variables: "top-level free variables universally closed".into(),
            context: "explicit inContext and typed modal standard translations use contextualApplication with separate context, reified relation and original argument coordinates; ordinary relation arity is unchanged; other source scope on a formula or any descendant requires typed translation and cannot be erased".into(),
            contracts: "configuration declarations are metatheory catalogue evidence; this classical object-theory task does not execute them or assert their grammar as object axioms".into(),
        }
    }
}

/// Admission-wide verdict. Only `Complete` authorizes a proof problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SourceAdmissionStatus {
    Complete,
    Blocked,
    Malformed,
    Empty,
}

/// Semantic family of an inventoried source unit.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum SemanticUnitKind {
    Assertion,
    Formula,
    Rule,
    PropertyCharacteristic,
    ClassDefinition,
    Import,
    StructuralSyntax,
    Quotation,
    Diagnostic,
    Owner,
}

/// A native RDF assertion selected for the classical theory.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SourceAssertion {
    pub subject: AtomicTerm,
    pub predicate: String,
    pub object: AtomicTerm,
}

impl SourceAssertion {
    #[must_use]
    pub fn key(&self) -> String {
        frame(
            "assertion",
            [
                self.subject.key(),
                self.predicate.clone(),
                self.object.key(),
            ],
        )
    }
}

/// A supported property-characteristic record reconstructed from its typed source
/// node. Its component triples remain syntax; this value is the admitted law.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PropertyCharacteristic {
    pub property: String,
    pub characteristic: String,
}

/// A source class law in the canonical formula IR. Ground bindings retain native
/// blank identity without misrepresenting a source blank as an authored IRI.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SourceClassDefinition {
    pub formula: Formula,
    pub constants: BTreeMap<String, AtomicTerm>,
}

/// An authored configuration declaration and its exact selected RDF facts. The
/// native value remains evidence, never an implicit execution-profile switch.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SourceContractDeclaration {
    pub configuration: crate::ir::ReasoningContract,
    pub facts: Vec<SourceAssertion>,
}

/// Payload carried by an admitted semantic unit. Program indices are valid only
/// for the exact [`CompiledTheory`] whose digest the admission records.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AdmittedSemanticUnit {
    Assertion(SourceAssertion),
    Formula {
        index: usize,
    },
    Rule {
        index: usize,
    },
    /// An admitted compact denial's index in the exact compiled constraint program.
    ForbiddenPattern {
        index: usize,
    },
    PropertyCharacteristic(PropertyCharacteristic),
    ClassDefinition(SourceClassDefinition),
}

/// Complete disposition of one source unit.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SemanticUnitDisposition {
    Admitted(AdmittedSemanticUnit),
    ConfigurationDeclaration {
        declaration: Box<SourceContractDeclaration>,
        reason: String,
    },
    StructuralSupport {
        detail: String,
    },
    OutsideSelection {
        reason: String,
    },
    QuotedUnasserted {
        detail: String,
    },
    Blocked {
        code: String,
        reason: String,
    },
    Malformed {
        code: String,
        reason: String,
    },
    Observed {
        detail: String,
    },
}

impl SemanticUnitDisposition {
    fn blocks(&self) -> bool {
        matches!(self, Self::Blocked { .. })
    }

    fn malformed(&self) -> bool {
        matches!(self, Self::Malformed { .. })
    }

    fn admitted(&self) -> bool {
        matches!(self, Self::Admitted(_))
    }
}

/// Portable accounting row. `anchor` is a canonical term/quad spelling, never a
/// persisted native `TermId`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SemanticUnitAdmission {
    pub id: String,
    pub kind: SemanticUnitKind,
    pub anchor: String,
    pub documents: BTreeSet<String>,
    pub disposition: SemanticUnitDisposition,
}

/// A source-complete classical admission bound to one theory and one selection.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SourceAdmission {
    pub profile: FofSemanticProfile,
    pub source_digest: String,
    pub program_digest: String,
    pub selection: SourceSelection,
    pub selection_digest: String,
    pub status: SourceAdmissionStatus,
    pub units: Vec<SemanticUnitAdmission>,
    pub declared_classes: BTreeSet<String>,
    pub declared_builtins: BTreeSet<String>,
    /// Live compiler authority is not part of an observation receipt. Safe callers
    /// can inspect/edit public evidence, but editing it invalidates projection.
    #[serde(skip)]
    checked_evidence: Option<[u8; 32]>,
}

impl SourceAdmission {
    /// Inventory and admit an exact selected source for classical FOF projection.
    #[must_use]
    pub fn classical_fof(theory: &CompiledTheory, selection: SourceSelection) -> Self {
        let inventory = SourceInventory::new(theory, selection);
        Self::classical_fof_from_inventory(&inventory)
    }

    /// Interpret the shared inventory without reparsing or enumerating another source.
    #[must_use]
    pub fn classical_fof_from_inventory(inventory: &SourceInventory<'_>) -> Self {
        AdmissionBuilder::new(inventory).build()
    }

    pub fn blockers(&self) -> impl Iterator<Item = &SemanticUnitAdmission> {
        self.units
            .iter()
            .filter(|unit| unit.disposition.blocks() || unit.disposition.malformed())
    }

    pub fn admitted(&self) -> impl Iterator<Item = &SemanticUnitAdmission> {
        self.units.iter().filter(|unit| unit.disposition.admitted())
    }

    /// Native configuration metadata retained outside the object-theory axioms.
    pub fn configuration_declarations(&self) -> impl Iterator<Item = &SourceContractDeclaration> {
        self.units
            .iter()
            .filter_map(|unit| match &unit.disposition {
                SemanticUnitDisposition::ConfigurationDeclaration { declaration, .. } => {
                    Some(declaration.as_ref())
                }
                _ => None,
            })
    }

    /// Whether this is an unchanged live compiler decision for the exact source
    /// and program. Deserialized observations require fresh source admission.
    #[must_use]
    pub fn matches(&self, theory: &CompiledTheory) -> bool {
        self.checked_evidence
            .is_some_and(|checked| checked == self.evidence_digest())
            && self.source_digest == source_digest(theory)
            && self.program_digest
                == digest_bytes(
                    b"gmeow-logic-program-v1\0",
                    theory.program().canonical_key().as_bytes(),
                )
    }

    fn evidence_digest(&self) -> [u8; 32] {
        let mut hasher = purrdf_hash::blake3::Hasher::new();
        hasher.update(b"gmeow-live-source-admission-v1\0");
        // Stream all serialized fields into the digest sink. The private compiler
        // commitment is skipped by serde; no second admission-sized buffer or
        // executable/RDF serialization boundary is introduced.
        serde_json::to_writer(&mut hasher, self)
            .expect("SourceAdmission fields serialize to an infallible digest sink");
        *hasher.finalize().as_bytes()
    }
}

struct AdmissionBuilder<'a> {
    theory: &'a CompiledTheory,
    inventory: &'a SourceInventory<'a>,
    selection: SourceSelection,
    selected_documents: BTreeSet<String>,
    units: Vec<SemanticUnitAdmission>,
    rule_unit_ids: BTreeSet<String>,
    declared_classes: BTreeSet<String>,
    declared_builtins: BTreeSet<String>,
    certified_classes: BTreeSet<SourceNode>,
    definition_support: BTreeSet<SourceStatementBinding>,
    untranslated_formula_contexts: BTreeSet<SourceNode>,
}

impl<'a> AdmissionBuilder<'a> {
    /// Bind one immutable compilation and its occurrence index to the exact selection.
    fn new(inventory: &'a SourceInventory<'a>) -> Self {
        let theory = inventory.theory();
        let selection = inventory.selection().clone();
        let selected_documents = match &selection.documents {
            DocumentSelection::AnonymousSource => BTreeSet::new(),
            DocumentSelection::Exact(paths) => paths.clone(),
        };
        Self {
            theory,
            inventory,
            selection,
            selected_documents,
            units: Vec::new(),
            rule_unit_ids: BTreeSet::new(),
            declared_classes: BTreeSet::new(),
            declared_builtins: BTreeSet::new(),
            certified_classes: BTreeSet::new(),
            definition_support: BTreeSet::new(),
            untranslated_formula_contexts: inventory.untranslated_formula_contexts().clone(),
        }
    }

    fn build(mut self) -> SourceAdmission {
        self.validate_document_selection();
        self.scan_declarations();
        self.admit_classes();
        self.admit_rules_and_owners();
        self.admit_source_statements();
        self.admit_imports();
        self.admit_property_characteristics();
        self.admit_formulas();
        self.admit_remaining_axioms();
        self.record_diagnostics();
        self.units.sort_by(|left, right| {
            (left.kind, &left.anchor, &left.id).cmp(&(right.kind, &right.anchor, &right.id))
        });
        let malformed = self.units.iter().any(|unit| unit.disposition.malformed());
        let blocked = self.units.iter().any(|unit| unit.disposition.blocks());
        let admitted = self.units.iter().any(|unit| unit.disposition.admitted());
        let status = if malformed {
            SourceAdmissionStatus::Malformed
        } else if blocked {
            SourceAdmissionStatus::Blocked
        } else if admitted {
            SourceAdmissionStatus::Complete
        } else {
            SourceAdmissionStatus::Empty
        };
        let selection_digest = self.selection.digest();
        let mut admission = SourceAdmission {
            profile: FofSemanticProfile::default(),
            source_digest: self.inventory.source_digest().to_owned(),
            program_digest: self.inventory.program_digest().to_owned(),
            selection: self.selection,
            selection_digest,
            status,
            units: self.units,
            declared_classes: self.declared_classes,
            declared_builtins: self.declared_builtins,
            checked_evidence: None,
        };
        admission.checked_evidence = Some(admission.evidence_digest());
        admission
    }

    fn validate_document_selection(&mut self) {
        for issue in self.inventory.selection_issues() {
            self.push(
                SemanticUnitKind::Diagnostic,
                issue.anchor.clone(),
                BTreeSet::new(),
                malformed(issue.code, issue.reason.clone()),
            );
        }
    }

    fn scan_declarations(&mut self) {
        self.declared_classes
            .clone_from(self.inventory.declared_classes());
        self.declared_builtins
            .clone_from(self.inventory.declared_builtins());
    }

    fn admit_source_statements(&mut self) {
        let dataset = self.theory.source().dataset();
        for (binding, anchor, documents) in
            self.inventory
                .obligations()
                .filter_map(|obligation| match obligation.origin() {
                    SourceObligationOrigin::Statement(binding)
                        if binding.carrier == SourceCarrier::Statement
                            || obligation.collection_roles().next().is_some() =>
                    {
                        Some((binding, obligation.anchor(), obligation.documents()))
                    }
                    _ => None,
                })
        {
            let quad = binding.canonical;
            if quad.g.is_some() {
                self.push(
                    SemanticUnitKind::Assertion,
                    anchor,
                    documents,
                    outside("the selected profile admits the default graph only"),
                );
                continue;
            }
            if !self.documents_selected(&documents) {
                self.push(
                    SemanticUnitKind::Assertion,
                    anchor,
                    documents,
                    outside("the contributing documents are outside the exact selection"),
                );
                continue;
            }
            if let Some(ordinal) = self.inventory.forbidden_pattern_owner(binding) {
                let source = self.theory.owner_lowerings()[ordinal].source;
                let disposition = if self.documents_selected(&self.node_documents(source))
                    && self
                        .selection
                        .owners
                        .contains(&node_anchor(dataset, source))
                {
                    SemanticUnitDisposition::StructuralSupport {
                        detail: "compact denial field is accounted by its exact owner".into(),
                    }
                } else {
                    outside("the compact denial field's owner is outside the selection")
                };
                self.push(
                    SemanticUnitKind::StructuralSyntax,
                    anchor,
                    documents,
                    disposition,
                );
                continue;
            }
            if self.inventory.collection_roles(binding).next().is_some() {
                let certified = self
                    .inventory
                    .collection_roles(binding)
                    .all(|role| role.owner == super::SourceOwnerRole::ClassDefinition)
                    && self.certified_classes.contains(&SourceNode {
                        term: quad.s,
                        graph: quad.g,
                    });
                self.push(
                    SemanticUnitKind::StructuralSyntax,
                    anchor,
                    documents,
                    if certified {
                        SemanticUnitDisposition::StructuralSupport {
                            detail: "class constructor is represented by exact source-bound formula laws".into(),
                        }
                    } else {
                        blocked("UNSUPPORTED_COLLECTION_LAW", "collection lowering requires a complete source-bound law account")
                    },
                );
                continue;
            }
            if self.is_structural_statement(quad) {
                self.push(
                    SemanticUnitKind::StructuralSyntax,
                    anchor,
                    documents,
                    SemanticUnitDisposition::StructuralSupport {
                        detail: "typed source syntax is accounted by its semantic owner".into(),
                    },
                );
                continue;
            }
            if self.references_class_expression(quad) {
                self.push(
                    SemanticUnitKind::Assertion,
                    anchor,
                    documents,
                    blocked(
                        "UNSUPPORTED_CLASS_EXPRESSION",
                        "the selected assertion reaches a restriction/enumeration whose complete FOF lowering is not admitted",
                    ),
                );
                continue;
            }
            match assertion_from_quad(dataset, quad) {
                Ok(assertion) => {
                    if self.is_procedural_predicate(&assertion.predicate) {
                        self.push(
                            SemanticUnitKind::Assertion,
                            anchor,
                            documents,
                            blocked(
                                "PROCEDURAL_RELATION_REQUIRES_BINDING_SEMANTICS",
                                format!(
                                    "{} is a procedural bound-term relation and cannot be asserted as denotational FOF",
                                    assertion.predicate
                                ),
                            ),
                        );
                    } else {
                        self.push(
                            SemanticUnitKind::Assertion,
                            anchor,
                            documents,
                            SemanticUnitDisposition::Admitted(AdmittedSemanticUnit::Assertion(
                                assertion,
                            )),
                        );
                    }
                }
                Err(reason) if matches!(dataset.resolve(quad.o), TermRef::Triple { .. }) => self
                    .push(
                        SemanticUnitKind::Quotation,
                        anchor,
                        documents,
                        SemanticUnitDisposition::Blocked {
                            code: "UNSUPPORTED_QUOTED_TERM_ARGUMENT".into(),
                            reason: reason.to_string(),
                        },
                    ),
                Err(reason) => self.push(
                    SemanticUnitKind::Assertion,
                    anchor,
                    documents,
                    malformed("MALFORMED_SELECTED_ASSERTION", reason.to_string()),
                ),
            }
        }

        // Statement-layer quotations are deliberately inventoried separately. Their
        // quoted payload is never promoted into the assertional graph.
        for (reifier, triple, graph) in
            self.inventory
                .obligations()
                .filter_map(|obligation| match obligation.origin() {
                    SourceObligationOrigin::Quotation {
                        reifier,
                        triple,
                        graph,
                    } => Some((reifier, triple, graph)),
                    _ => None,
                })
        {
            let node = SourceNode {
                term: reifier,
                graph,
            };
            let documents = self.node_documents(node);
            let anchor = format!(
                "reifier|{}|{}",
                term_anchor(dataset, dataset.resolve(reifier)),
                term_anchor(dataset, dataset.resolve(triple))
            );
            self.push(
                SemanticUnitKind::Quotation,
                anchor,
                documents,
                if graph.is_some() || !self.documents_selected(&self.node_documents(node)) {
                    outside("quoted statement is outside the selected default-graph documents")
                } else {
                    SemanticUnitDisposition::QuotedUnasserted {
                        detail: "RDF 1.2 quotation retained without asserting its payload".into(),
                    }
                },
            );
        }
    }

    fn admit_imports(&mut self) {
        let dataset = self.theory.source().dataset();
        for edge in
            self.inventory
                .obligations()
                .filter_map(|obligation| match obligation.origin() {
                    SourceObligationOrigin::Import(index) => {
                        Some(&self.theory.source().source_graph().edges()[index])
                    }
                    _ => None,
                })
        {
            let documents = self.node_documents(edge.source);
            let anchor = format!(
                "import|{}|{}",
                node_anchor(dataset, edge.source),
                term_anchor(dataset, dataset.resolve(edge.target))
            );
            if edge.source.graph.is_some() || !self.documents_selected(&documents) {
                self.push(
                    SemanticUnitKind::Import,
                    anchor,
                    documents,
                    outside("the importing module is outside the selected default-graph documents"),
                );
                continue;
            }
            let target = SourceNode {
                term: edge.target,
                graph: edge.source.graph,
            };
            let target_documents = self.node_documents(target);
            if target_documents.is_empty() || !self.documents_selected(&target_documents) {
                self.push(
                    SemanticUnitKind::Import,
                    anchor,
                    documents,
                    blocked(
                        "UNADMITTED_IMPORT",
                        "a selected module import has no target in the exact selected document set",
                    ),
                );
            } else {
                self.push(
                    SemanticUnitKind::Import,
                    anchor,
                    documents,
                    SemanticUnitDisposition::StructuralSupport {
                        detail:
                            "selected import target is present in the same exact source selection"
                                .into(),
                    },
                );
            }
        }
    }

    fn admit_property_characteristics(&mut self) {
        let dataset = self.theory.source().dataset();
        let units =
            self.inventory
                .obligations()
                .filter_map(|obligation| match obligation.origin() {
                    SourceObligationOrigin::PropertyCharacteristic(node) => Some(node),
                    _ => None,
                });
        for node in units {
            let documents = self.node_documents(node);
            let anchor = node_anchor(dataset, node);
            if node.graph.is_some() || !self.documents_selected(&documents) {
                self.push(
                    SemanticUnitKind::PropertyCharacteristic,
                    anchor,
                    documents,
                    outside(
                        "the characteristic record is outside the selected default-graph documents",
                    ),
                );
                continue;
            }
            let property = single_iri_object(dataset, node, &format!("{LOGIC}characterizes"));
            let characteristic =
                single_iri_object(dataset, node, &format!("{LOGIC}characteristicSort"));
            let (Ok(property), Ok(characteristic)) = (property, characteristic) else {
                self.push(
                    SemanticUnitKind::PropertyCharacteristic,
                    anchor,
                    documents,
                    malformed(
                        "MALFORMED_PROPERTY_CHARACTERISTIC",
                        "a characteristic record requires exactly one IRI-valued logic:characterizes and logic:characteristicSort",
                    ),
                );
                continue;
            };
            if !supported_characteristic(&characteristic) {
                self.push(
                    SemanticUnitKind::PropertyCharacteristic,
                    anchor,
                    documents,
                    blocked(
                        "UNSUPPORTED_PROPERTY_CHARACTERISTIC",
                        format!(
                            "the classical profile has no certified lowering for {characteristic}"
                        ),
                    ),
                );
                continue;
            }
            self.push(
                SemanticUnitKind::PropertyCharacteristic,
                anchor,
                documents,
                SemanticUnitDisposition::Admitted(AdmittedSemanticUnit::PropertyCharacteristic(
                    PropertyCharacteristic {
                        property,
                        characteristic,
                    },
                )),
            );
        }
    }

    fn admit_formulas(&mut self) {
        let dataset = self.theory.source().dataset();
        for lowering in
            self.inventory
                .obligations()
                .filter_map(|obligation| match obligation.origin() {
                    SourceObligationOrigin::Formula(index) => {
                        Some(&self.theory.formula_lowerings()[index])
                    }
                    _ => None,
                })
        {
            let anchor = node_anchor(dataset, lowering.source);
            let documents = self.node_documents(lowering.source);
            if lowering.source.graph.is_some()
                || !self.documents_selected(&documents)
                || !self.selection.formulas.contains(&anchor)
            {
                self.push(
                    SemanticUnitKind::Formula,
                    anchor,
                    documents,
                    outside(
                        "the formula root is outside the selected documents, graph, or root set",
                    ),
                );
                continue;
            }
            let disposition = match &lowering.disposition {
                FormulaDisposition::Formula(_) | FormulaDisposition::Axiom(_)
                    if self
                        .untranslated_formula_contexts
                        .contains(&lowering.source) =>
                {
                    blocked(
                        "CONTEXT_ERASURE_FORBIDDEN",
                        "formula source scope requires typed translation; only logic:inContext is already represented in the emitted formula",
                    )
                }
                FormulaDisposition::Formula(index) => {
                    self.theory.program().formulas.get(*index).map_or_else(
                        || malformed("MISSING_FORMULA_IR", "formula trace index is out of range"),
                        |formula| self.formula_disposition(*index, formula),
                    )
                }
                FormulaDisposition::Axiom(index) => {
                    self.theory.program().axioms.get(*index).map_or_else(
                        || {
                            malformed(
                                "MISSING_AXIOM_IR",
                                "formula-routed axiom index is out of range",
                            )
                        },
                        |axiom| match self.axiom_disposition(axiom) {
                            SemanticUnitDisposition::Blocked { code, reason } => blocked(
                                "UNSUPPORTED_SELECTED_FORMULA",
                                format!("formula lowering was blocked by {code}: {reason}"),
                            ),
                            disposition => disposition,
                        },
                    )
                }
                FormulaDisposition::ReadForOwner => SemanticUnitDisposition::StructuralSupport {
                    detail: "formula is exclusively owned and requires explicit owner selection"
                        .into(),
                },
                FormulaDisposition::Malformed { diagnostic } => malformed(
                    "MALFORMED_SELECTED_FORMULA",
                    format!(
                        "selected formula failed compiler admission at diagnostic {diagnostic}"
                    ),
                ),
                FormulaDisposition::OutsideDefaultGraph => {
                    outside("formula is outside the selected default graph")
                }
            };
            self.push(SemanticUnitKind::Formula, anchor, documents, disposition);
        }
    }

    fn admit_rules_and_owners(&mut self) {
        let dataset = self.theory.source().dataset();
        for (ordinal, lowering) in
            self.inventory
                .obligations()
                .filter_map(|obligation| match obligation.origin() {
                    SourceObligationOrigin::Owner(index) => {
                        Some((index, &self.theory.owner_lowerings()[index]))
                    }
                    _ => None,
                })
        {
            let anchor = node_anchor(dataset, lowering.source);
            let documents = self.node_documents(lowering.source);
            let selected = lowering.source.graph.is_none() && self.documents_selected(&documents);
            if lowering.family == OwnerFamily::Rule {
                if !selected || !self.selection.rules.contains(&anchor) {
                    self.push_rule_once(
                        anchor,
                        documents,
                        outside(
                            "the rule root is outside the selected documents, graph, or root set",
                        ),
                    );
                    continue;
                }
                let disposition = match &lowering.disposition {
                    OwnerDisposition::Emitted { index } => {
                        self.theory.program().rules.get(*index).map_or_else(
                            || malformed("MISSING_RULE_IR", "rule trace index is out of range"),
                            |rule| rule_disposition(*index, rule, &self.declared_builtins),
                        )
                    }
                    OwnerDisposition::Rejected => self.rejected(
                        "rule",
                        "MALFORMED_SELECTED_RULE",
                        "SKIPPED_SELECTED_RULE",
                        &lowering.diagnostics,
                    ),
                    OwnerDisposition::OutsideDefaultGraph => {
                        outside("rule is outside the selected default graph")
                    }
                };
                self.push_rule_once(anchor, documents, disposition);
            } else {
                let disposition = if !selected || !self.selection.owners.contains(&anchor) {
                    outside("the owner root is outside the selected documents, graph, or root set")
                } else {
                    match &lowering.disposition {
                        OwnerDisposition::Emitted { .. }
                            if lowering.diagnostics.iter().any(|&index| {
                                self.theory.diagnostics()[index].severity == Severity::Error
                            }) =>
                        {
                            malformed(
                                "MALFORMED_SELECTED_OWNER",
                                format!(
                                    "selected {:?} owner carries compiler errors at diagnostics {:?}",
                                    lowering.family, lowering.diagnostics
                                ),
                            )
                        }
                        OwnerDisposition::Emitted { index }
                            if lowering.family == OwnerFamily::Contract =>
                        {
                            self.contract_declaration(lowering.source, *index)
                        }
                        OwnerDisposition::Emitted { index }
                            if self.inventory.is_forbidden_pattern(ordinal) =>
                        {
                            self.forbidden_pattern_declaration(lowering, *index)
                        }
                        OwnerDisposition::Emitted { .. } => blocked(
                            "UNSUPPORTED_SELECTED_OWNER",
                            format!(
                                "the classical profile has no execution contract for owner family {:?}",
                                lowering.family
                            ),
                        ),
                        OwnerDisposition::Rejected => self.rejected(
                            &format!("{:?} owner", lowering.family),
                            "MALFORMED_SELECTED_OWNER",
                            "SKIPPED_SELECTED_OWNER",
                            &lowering.diagnostics,
                        ),
                        OwnerDisposition::OutsideDefaultGraph => {
                            outside("owner is outside the selected default graph")
                        }
                    }
                };
                self.push(SemanticUnitKind::Owner, anchor, documents, disposition);
            }
        }
        for index in
            self.inventory
                .obligations()
                .filter_map(|obligation| match obligation.origin() {
                    SourceObligationOrigin::MissingRule(index) => Some(index),
                    _ => None,
                })
        {
            {
                self.push(
                    SemanticUnitKind::Rule,
                    format!("program:rule:{index}"),
                    BTreeSet::new(),
                    malformed(
                        "RULE_WITHOUT_SOURCE_TRACE",
                        "compiled rule has no exact source-owner lowering",
                    ),
                );
            }
        }
    }

    fn contract_declaration(&mut self, root: SourceNode, index: usize) -> SemanticUnitDisposition {
        let Some((disposition, support)) = self.inventory.contract_declaration(root, index) else {
            return malformed(
                "MISSING_CONTRACT_IR",
                "contract source trace is absent from the shared inventory",
            );
        };
        self.definition_support.extend(support.iter().copied());
        disposition.clone()
    }

    fn forbidden_pattern_declaration(
        &self,
        lowering: &OwnerLowering,
        index: usize,
    ) -> SemanticUnitDisposition {
        let source = self.theory.source();
        let graph = source.source_graph();
        if graph.outgoing(lowering.source).iter().any(|edge| {
            matches!(
                edge.role,
                SourceEdgeRole::Standpoint
                    | SourceEdgeRole::Context
                    | SourceEdgeRole::Provenance
                    | SourceEdgeRole::Module
            )
        }) || graph
            .default_statement_annotations(lowering.source.term)
            .next()
            .is_some()
        {
            return blocked(
                "CONTEXT_ERASURE_FORBIDDEN",
                "a scoped or statement-annotated denial requires a typed context translation",
            );
        }
        if lowering.record_support.iter().any(|binding| {
            binding.canonical.g.is_some()
                || binding.carrier != SourceCarrier::Statement
                || !self.statement_selected(binding.canonical, binding.carrier)
        }) {
            return blocked(
                "UNADMITTED_FORBIDDEN_PATTERN_SUPPORT",
                "the denial requires every exact field as a selected default-graph assertion",
            );
        }
        if lowering.record_support.iter().any(|binding| {
            matches!(
                source.dataset().resolve(binding.canonical.p),
                TermRef::Iri("https://blackcatinformatics.ca/logic/onClass")
            ) && self.references_class_expression(binding.canonical)
        }) {
            return blocked(
                "UNADMITTED_CLASS_DEPENDENCY",
                "the denial's class guard depends on an excluded or unsupported class definition",
            );
        }
        let dataset = source.dataset();
        if let Some(predicate) = lowering.record_support.iter().find_map(|binding| {
            let quad = binding.canonical;
            if matches!(
                dataset.resolve(quad.p),
                TermRef::Iri("https://blackcatinformatics.ca/logic/forbiddenPredicate")
            ) && let TermRef::Iri(predicate) = dataset.resolve(quad.o)
                && crate::datalog::is_interpreted(predicate)
            {
                Some(predicate)
            } else {
                None
            }
        }) {
            return blocked(
                "UNSUPPORTED_FORBIDDEN_PATTERN",
                format!("the denial predicate {predicate} requires interpreted execution"),
            );
        }
        let Some(constraint) = self.theory.program().constraints.get(index) else {
            return malformed(
                "MISSING_CONSTRAINT_IR",
                "constraint trace index is out of range",
            );
        };
        if let Some(reason) = unsupported_formula(&constraint.integrity, &self.declared_builtins) {
            return blocked("UNSUPPORTED_FORBIDDEN_PATTERN", reason);
        }
        SemanticUnitDisposition::Admitted(AdmittedSemanticUnit::ForbiddenPattern { index })
    }

    fn admit_remaining_axioms(&mut self) {
        for (index, sources) in
            self.inventory
                .obligations()
                .filter_map(|obligation| match obligation.origin() {
                    SourceObligationOrigin::Axiom(index) => {
                        Some((index, &self.theory.axiom_sources()[index]))
                    }
                    _ => None,
                })
        {
            let mut documents = BTreeSet::new();
            let mut all_sources_outside = !sources.is_empty();
            for source in sources {
                let contributing = self.axiom_source_documents(source);
                all_sources_outside &=
                    !contributing.is_empty() && !self.documents_selected(&contributing);
                documents.extend(contributing);
            }
            let anchor = format!("program:axiom:{index}");
            // Canonical deduplication can combine several source roots into one
            // axiom. Any selected contributor keeps it required. Only positive
            // evidence that every contributing document is excluded permits an
            // outside-selection disposition; absent receipts are not that evidence.
            if all_sources_outside {
                self.push(
                    SemanticUnitKind::Assertion,
                    anchor,
                    documents,
                    outside("the axiom's contributing documents are outside the exact selection"),
                );
                continue;
            }
            if sources
                .iter()
                .any(|source| matches!(source, AxiomSource::Reification(_)))
            {
                self.push(
                    SemanticUnitKind::Assertion,
                    anchor,
                    documents,
                    blocked(
                        "CONTEXTUAL_REIFICATION_REQUIRES_TYPED_TRANSLATION",
                        "a reified assertion cannot be flattened without preserving its standpoint/provenance/context envelope",
                    ),
                );
            } else if sources.iter().any(|source| {
                matches!(
                    source,
                    AxiomSource::Collection { .. } | AxiomSource::RewrittenField { .. }
                ) && source.class_definition().is_none()
                    && {
                        let documents = self.axiom_source_documents(source);
                        documents.is_empty() || self.documents_selected(&documents)
                    }
            }) {
                self.push(
                    SemanticUnitKind::Assertion,
                    anchor,
                    documents,
                    blocked(
                        "UNSUPPORTED_SCHEMA_LOWERING",
                        "rewritten schema and collection laws are not ordinary source assertions",
                    ),
                );
            } else if sources
                .iter()
                .any(|source| source.class_definition().is_some())
                && sources.iter().all(|source| {
                    let documents = self.axiom_source_documents(source);
                    if !documents.is_empty() && !self.documents_selected(&documents) {
                        return true;
                    }
                    matches!(source, AxiomSource::Statement { .. })
                        || source
                            .class_definition()
                            .is_some_and(|node| self.certified_classes.contains(&node))
                })
            {
                self.push(
                    SemanticUnitKind::StructuralSyntax,
                    anchor,
                    documents,
                    SemanticUnitDisposition::StructuralSupport {
                        detail: "class lowering is represented by exact source-bound formula laws"
                            .into(),
                    },
                );
            } else if sources
                .iter()
                .any(|source| source.class_definition().is_some())
            {
                self.push(
                    SemanticUnitKind::Assertion,
                    anchor,
                    documents,
                    blocked(
                        "UNSUPPORTED_CLASS_EXPRESSION",
                        "class-expression lowering is not yet certified for the classical external profile",
                    ),
                );
            } else if let Some(axiom) = self.theory.program().axioms.get(index) {
                let disposition = self.axiom_disposition(axiom);
                self.push(SemanticUnitKind::Assertion, anchor, documents, disposition);
            } else {
                self.push(
                    SemanticUnitKind::Assertion,
                    anchor,
                    documents,
                    malformed(
                        "MISSING_AXIOM_IR",
                        "axiom source trace index is out of range",
                    ),
                );
            }
        }
    }

    fn record_diagnostics(&mut self) {
        for (index, diagnostic) in
            self.inventory
                .obligations()
                .filter_map(|obligation| match obligation.origin() {
                    SourceObligationOrigin::Diagnostic(index) => {
                        Some((index, &self.theory.diagnostics()[index]))
                    }
                    _ => None,
                })
        {
            // The compiler names the element it objects to; without it a reader of
            // the report cannot find the statement.
            let subject = diagnostic
                .subject
                .as_ref()
                .map_or_else(String::new, |subject| format!(" (subject {subject})"));
            let disposition = if diagnostic.severity == Severity::Error {
                malformed(
                    "COMPILER_ERROR_IN_SELECTED_THEORY",
                    format!("[{}] {}{subject}", diagnostic.code, diagnostic.message),
                )
            } else {
                SemanticUnitDisposition::Observed {
                    detail: format!(
                        "{} [{}] {}{subject}",
                        diagnostic.severity.as_str(),
                        diagnostic.code,
                        diagnostic.message
                    ),
                }
            };
            self.push(
                SemanticUnitKind::Diagnostic,
                format!("compiler-diagnostic:{index}"),
                BTreeSet::new(),
                disposition,
            );
        }
    }

    fn axiom_disposition(&self, axiom: &LogicAxiom) -> SemanticUnitDisposition {
        if axiom.negated {
            return blocked(
                "NEGATION_AS_FAILURE_IS_NOT_CLASSICAL_NEGATION",
                "a compact negated axiom is procedural NAF and cannot become classical not",
            );
        }
        if !scope_is_flat(&axiom.scope) {
            return blocked(
                "CONTEXT_ERASURE_FORBIDDEN",
                "standpoint/time/modality/confidence/provenance/module scope requires a typed translation",
            );
        }
        if self.is_procedural_predicate(&axiom.predicate) {
            return blocked(
                "PROCEDURAL_RELATION_REQUIRES_BINDING_SEMANTICS",
                format!(
                    "{} is a procedural bound-term relation and cannot become denotational equality or a classical predicate",
                    axiom.predicate
                ),
            );
        }
        SemanticUnitDisposition::Admitted(AdmittedSemanticUnit::Assertion(SourceAssertion {
            subject: AtomicTerm::resource(axiom.subject.clone()),
            predicate: axiom.predicate.clone(),
            object: axiom.obj.clone(),
        }))
    }

    fn formula_disposition(&self, index: usize, formula: &Formula) -> SemanticUnitDisposition {
        if let Some(reason) = unsupported_formula(formula, &self.declared_builtins) {
            blocked("UNSUPPORTED_SELECTED_FORMULA", reason)
        } else {
            SemanticUnitDisposition::Admitted(AdmittedSemanticUnit::Formula { index })
        }
    }

    fn is_structural_statement(&self, quad: QuadIds) -> bool {
        if self.definition_support.contains(&SourceStatementBinding {
            canonical: quad,
            carrier: SourceCarrier::Statement,
        }) {
            return true;
        }
        let dataset = self.theory.source().dataset();
        let TermRef::Iri(predicate) = dataset.resolve(quad.p) else {
            return true;
        };
        if StructuralSourceGraph::predicate_role(predicate).is_some() {
            return true;
        }
        let node = SourceNode {
            term: quad.s,
            graph: quad.g,
        };
        let Some(unit) = self.theory.source().source_graph().unit(node) else {
            return false;
        };
        matches!(predicate, RDF_TYPE | LOGIC_INSTANCE_OF) && unit.declarations.contains(&quad.o)
    }

    fn references_class_expression(&self, quad: QuadIds) -> bool {
        let node = SourceNode {
            term: quad.o,
            graph: quad.g,
        };
        !self.certified_classes.contains(&node)
            && self
                .theory
                .source()
                .source_graph()
                .declares(node, SourceUnitKind::ClassExpression)
    }

    fn is_procedural_predicate(&self, predicate: &str) -> bool {
        is_known_procedural(predicate) || self.declared_builtins.contains(predicate)
    }

    /// Resolve provenance before document selection, preserving the statement carrier.
    fn statement_documents(&self, quad: QuadIds, carrier: SourceCarrier) -> BTreeSet<String> {
        self.inventory.statement_documents(quad, carrier)
    }

    fn statement_selected(&self, quad: QuadIds, carrier: SourceCarrier) -> bool {
        let documents = self.statement_documents(quad, carrier);
        self.documents_selected(&documents)
    }

    /// Resolve a native node's contributing documents without erasing its graph.
    fn node_documents(&self, node: SourceNode) -> BTreeSet<String> {
        self.inventory.node_documents(node)
    }

    fn documents_selected(&self, documents: &BTreeSet<String>) -> bool {
        match &self.selection.documents {
            DocumentSelection::AnonymousSource => self.theory.source().origins().is_empty(),
            DocumentSelection::Exact(_) => documents
                .iter()
                .any(|document| self.selected_documents.contains(document)),
        }
    }

    fn axiom_source_documents(&self, source: &AxiomSource) -> BTreeSet<String> {
        match source {
            AxiomSource::Statement { subject, .. }
            | AxiomSource::ClassExpression(subject)
            | AxiomSource::Reification(subject)
            | AxiomSource::Formula(subject) => self.node_documents(*subject),
            AxiomSource::Collection { source, .. } => {
                self.statement_documents(source.constructor.canonical, source.constructor.carrier)
            }
            AxiomSource::RewrittenField { source, .. } => {
                self.statement_documents(source.canonical, source.carrier)
            }
        }
    }

    /// The disposition of a selected unit the compiler rejected, graded as the compiler
    /// graded it. An error, or a rejection that names no diagnostic, means the source is
    /// malformed. A rejection that carries only warnings means the compiler skipped a
    /// unit it does not lower: the source is valid and the unit is not decided.
    fn rejected(
        &self,
        what: &str,
        malformed_code: &str,
        skipped_code: &str,
        diagnostics: &[usize],
    ) -> SemanticUnitDisposition {
        let hard = diagnostics.is_empty()
            || diagnostics
                .iter()
                .any(|&index| self.theory.diagnostics()[index].severity == Severity::Error);
        if hard {
            malformed(
                malformed_code,
                format!("selected {what} failed compiler admission at diagnostics {diagnostics:?}"),
            )
        } else {
            blocked(
                skipped_code,
                format!(
                    "the compiler skipped selected {what} with warnings at diagnostics {diagnostics:?}"
                ),
            )
        }
    }

    fn push(
        &mut self,
        kind: SemanticUnitKind,
        anchor: String,
        documents: BTreeSet<String>,
        disposition: SemanticUnitDisposition,
    ) {
        let unit = Self::unit(kind, anchor, documents, disposition);
        self.units.push(unit);
    }

    /// Record a Rule unit unless an identical one is already recorded.
    ///
    /// The admission ledger describes authored units. Two rules lowered from one
    /// authored rule node that receive the same disposition are one admission fact
    /// about that node, not two; the fan-out is a lowering detail. Only exact
    /// duplicates (same kind, anchor, documents and disposition, which is what the
    /// id digests) collapse. Lowered rules whose dispositions differ, such as
    /// admitted rules carrying different rule indices, stay separate units.
    fn push_rule_once(
        &mut self,
        anchor: String,
        documents: BTreeSet<String>,
        disposition: SemanticUnitDisposition,
    ) {
        let unit = Self::unit(SemanticUnitKind::Rule, anchor, documents, disposition);
        if self.rule_unit_ids.insert(unit.id.clone()) {
            self.units.push(unit);
        }
    }

    fn unit(
        kind: SemanticUnitKind,
        anchor: String,
        documents: BTreeSet<String>,
        disposition: SemanticUnitDisposition,
    ) -> SemanticUnitAdmission {
        let encoded = purrdf_lex::json::record::to_vec(&(kind, &anchor, &documents, &disposition));
        SemanticUnitAdmission {
            id: digest_bytes(b"gmeow-semantic-unit-v1\0", &encoded),
            kind,
            anchor,
            documents,
            disposition,
        }
    }
}

fn rule_disposition(
    index: usize,
    rule: &crate::ir::LogicRule,
    builtins: &BTreeSet<String>,
) -> SemanticUnitDisposition {
    if rule.aggregation.is_some() {
        return blocked(
            "AGGREGATION_IS_NOT_FIRST_ORDER",
            "a reduce/GROUP BY rule has no classical FOF sentence",
        );
    }
    if !rule.distinct_pairs.is_empty() {
        return blocked(
            "RULE_TERM_DISTINCT_REQUIRES_BINDING_SEMANTICS",
            "logic:distinctBody is a bound-term guard, not denotational inequality",
        );
    }
    if !scope_is_flat(&rule.scope)
        || !scope_is_flat(&rule.head.scope)
        || rule.body.iter().any(|atom| !scope_is_flat(&atom.scope))
    {
        return blocked(
            "CONTEXT_ERASURE_FORBIDDEN",
            "rule or atom context requires a typed standpoint/modal translation",
        );
    }
    if rule.body.iter().any(|atom| atom.negated) || rule.head.negated {
        return blocked(
            "NEGATION_AS_FAILURE_IS_NOT_CLASSICAL_NEGATION",
            "a NAF rule cannot be strengthened into classical negation",
        );
    }
    if std::iter::once(&rule.head)
        .chain(rule.body.iter())
        .any(|atom| is_known_procedural(&atom.predicate) || builtins.contains(&atom.predicate))
    {
        return blocked(
            "PROCEDURAL_RELATION_REQUIRES_BINDING_SEMANTICS",
            "a rule uses a procedural built-in whose SPARQL binding/value/error contract has no FOF transfer",
        );
    }
    SemanticUnitDisposition::Admitted(AdmittedSemanticUnit::Rule { index })
}

fn unsupported_formula(formula: &Formula, builtins: &BTreeSet<String>) -> Option<String> {
    match formula {
        Formula::Atom { relation, args } => {
            let Term::Iri(relation) = relation else {
                return Some("formula relation is not an IRI".into());
            };
            if is_known_procedural(relation) || builtins.contains(relation) {
                return Some(format!(
                    "{relation} is a procedural built-in; translating it as a classical predicate or equality would be unsound"
                ));
            }
            if args.iter().any(term_has_sequence_marker) {
                return Some(
                    "Common Logic sequence markers are variadic binders and cannot collapse to constants"
                        .into(),
                );
            }
            None
        }
        Formula::Not(inner) => unsupported_formula(inner, builtins),
        Formula::And(parts) | Formula::Or(parts) => parts
            .iter()
            .find_map(|part| unsupported_formula(part, builtins)),
        Formula::Implies(left, right) | Formula::Iff(left, right) => {
            unsupported_formula(left, builtins).or_else(|| unsupported_formula(right, builtins))
        }
        Formula::Forall { body, .. } | Formula::Exists { body, .. } => {
            unsupported_formula(body, builtins)
        }
    }
}

fn term_has_sequence_marker(term: &Term) -> bool {
    match term {
        Term::SequenceMarker(_) => true,
        Term::App { args, .. } => args.iter().any(term_has_sequence_marker),
        Term::Var(_) | Term::Iri(_) | Term::Literal(_) => false,
    }
}

pub(super) fn is_known_procedural(predicate: &str) -> bool {
    matches!(
        predicate.strip_prefix(LOGIC),
        Some(
            "termEqual"
                | "termDistinct"
                | "termSameComponent"
                | "termIn"
                | "termRegex"
                | "directType"
        )
    )
}

fn supported_characteristic(characteristic: &str) -> bool {
    matches!(
        characteristic.strip_prefix(LOGIC),
        Some(
            "functionalProperty"
                | "inverseFunctionalProperty"
                | "transitiveProperty"
                | "symmetricProperty"
                | "asymmetricProperty"
                | "reflexiveProperty"
                | "irreflexiveProperty"
        )
    )
}

fn scope_is_flat(scope: &ContextualScope) -> bool {
    scope.modality == LogicModality::None
        && scope.standpoint.is_none()
        && scope.time.is_none()
        && scope.confidence.is_none()
        && scope.provenance.is_none()
        && scope.module.is_none()
}

fn blocked(code: impl Into<String>, reason: impl Into<String>) -> SemanticUnitDisposition {
    SemanticUnitDisposition::Blocked {
        code: code.into(),
        reason: reason.into(),
    }
}

fn malformed(code: impl Into<String>, reason: impl Into<String>) -> SemanticUnitDisposition {
    SemanticUnitDisposition::Malformed {
        code: code.into(),
        reason: reason.into(),
    }
}

fn outside(reason: impl Into<String>) -> SemanticUnitDisposition {
    SemanticUnitDisposition::OutsideSelection {
        reason: reason.into(),
    }
}
