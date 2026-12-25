// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Retained class-expression source admission and native contextual case analysis.
//!
//! Complement, finite union/disjoint union and nominal membership use exhaustive
//! branch proofs. Every proof retains the original world, source leaves and actual
//! native committed support. Only subjects contradicted in every branch receive a
//! local empty-class head from the shared governor.
//!
//! Class axioms. A class that labels itself (a named class with no definition, or an
//! admitted nominal owner) keys its axioms as told subsumers of its label. Any other
//! expression is resolved wherever it occurs and never labels an individual, so an
//! axiom whose subject it is (`rdfs:subClassOf`, `owl:disjointWith`, `owl:disjointUnionOf`,
//! `owl:equivalentClass`) holds as a general axiom over every inhabitant. A node with
//! several definitions resolves to their conjunction, and general axioms make those
//! definitions equivalent to one another, so a negative occurrence of the node excludes
//! every one of them.
//!
//! Nominal set-equality. A class `C` defined by `owl:oneOf` over a complete list of
//! resources `m1, …, mn` is admitted with `C ≡ {m1, …, mn}`. It resolves to its own atom
//! `C`; the atom has the told subsumer `{m1, …, mn}` (an element labelled `C` is identified
//! with one `mi`, by merging when n = 1 and by an exhaustive case split otherwise); and each
//! `mi` is an inhabitant, bound by every universal obligation and labelled with the full
//! definition of `C`.
//!
//! Soundness. A closed branch uses only consequences of the axioms, so a refutation is
//! sound. For an open branch, take its roots as elements and interpret each atom as the
//! roots whose label holds it. Every root labelled `C` is merged with some `mi` and every
//! `mi` carries `C`, so `C` is exactly `{m1, …, mn}`; every other axiom holds at each root
//! as for any atom, including those that use `¬C`. When that simultaneous interpretation
//! already satisfies every label of a saturated tableau, it witnesses the same open model
//! without further alternatives. Two more conditions make this a model of
//! the world. The domain must be nonempty, and each isolated restriction atom the class
//! model decides needs fresh property successors. Both hold when some element outside
//! every enumeration satisfies the universal obligations: copies of it are
//! indistinguishable by every class axiom. The class model tests such an element (labelled
//! `¬C` for every admitted `C`) whenever the world names no individual or admits an
//! enumeration, and retains an obstruction when there is none; otherwise any named root
//! serves. Every other restriction, and every property premise it does not decide, stays a
//! retained obstruction. An enumeration of `owl:Thing` or `owl:Nothing` constrains the
//! domain itself and stays a retained obstruction, as does an enumeration of an intrinsic
//! datatype, whose value space is fixed, and a list that is incomplete or holds a literal.
//!
//! Source grammar refusal precedes all writers. Runtime model obstructions and
//! resource bounds remain visible alongside positive conflicts. Class diagnostics
//! make no whole-program consistency claim. Typed production execution consumes
//! one retained source Scan and the shared native store/proof DAG; source-only
//! assertion helpers below exist exclusively for tiny synthetic tests.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use purrdf::{DatasetView, RdfTerm, TermValue};

mod proof;
use proof::Support;
pub(crate) mod execution;
pub use execution::ClassExecutionOutcome;
mod admission;
mod empty_property;
mod receipt_cbor;
mod restriction;
pub use admission::{
    ClassAdmissionObservation, ClassAdmissionSourceWorld, ClassAdmissionWorld, ClassSourceRefusal,
    PreparedClassAnalysis,
};

#[cfg(test)]
use super::{
    ContextualConflict, Decision, FragmentFamily, NothingClash, RefutationCertificate, Witness,
    WitnessEvidence, certify_membership,
};
use super::{
    FragmentBoundary, RefutationAssumption, RefutationBranch, RefutationClash,
    RefutationExpression as Concept, RefutationPremise, RefutationProof, RefutationSourceIssue,
    resource_key, world_key,
};

/// Execution observations never participate in class proofs or work accounting.
fn trace_class_phase(world: &str, phase: &'static str, event: &'static str, elapsed_ms: u128) {
    tracing::info!(
        target: "pipeline_reasoning_detail",
        world,
        phase,
        event,
        elapsed_ms,
        "native class analysis phase",
    );
}

// ── IRI constants ────────────────────────────────────────────────────────────────
const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const RDF_FIRST: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#first";
const RDF_REST: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#rest";
const RDF_NIL: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#nil";

const RDFS_SUBCLASSOF: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
const RDFS_SUBPROPERTYOF: &str = "http://www.w3.org/2000/01/rdf-schema#subPropertyOf";
const RDFS_LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
const RDFS_COMMENT: &str = "http://www.w3.org/2000/01/rdf-schema#comment";
const RDFS_SEE_ALSO: &str = "http://www.w3.org/2000/01/rdf-schema#seeAlso";
const RDFS_IS_DEFINED_BY: &str = "http://www.w3.org/2000/01/rdf-schema#isDefinedBy";
const RDFS_DOMAIN: &str = "http://www.w3.org/2000/01/rdf-schema#domain";
const RDFS_RANGE: &str = "http://www.w3.org/2000/01/rdf-schema#range";

const OWL_CLASS: &str = "http://www.w3.org/2002/07/owl#Class";
const OWL_RESTRICTION: &str = "http://www.w3.org/2002/07/owl#Restriction";
const OWL_THING: &str = "http://www.w3.org/2002/07/owl#Thing";
const OWL_NOTHING: &str = "http://www.w3.org/2002/07/owl#Nothing";
const OWL_ONTOLOGY: &str = "http://www.w3.org/2002/07/owl#Ontology";
const OWL_NAMED_INDIVIDUAL: &str = "http://www.w3.org/2002/07/owl#NamedIndividual";
const OWL_OBJECT_PROPERTY: &str = "http://www.w3.org/2002/07/owl#ObjectProperty";
const OWL_DATATYPE_PROPERTY: &str = "http://www.w3.org/2002/07/owl#DatatypeProperty";
const OWL_ANNOTATION_PROPERTY: &str = "http://www.w3.org/2002/07/owl#AnnotationProperty";

const OWL_EQUIVALENT_CLASS: &str = "http://www.w3.org/2002/07/owl#equivalentClass";
const OWL_DISJOINT_WITH: &str = "http://www.w3.org/2002/07/owl#disjointWith";
const OWL_DISJOINT_UNION_OF: &str = "http://www.w3.org/2002/07/owl#disjointUnionOf";
const OWL_UNION_OF: &str = "http://www.w3.org/2002/07/owl#unionOf";
const OWL_INTERSECTION_OF: &str = "http://www.w3.org/2002/07/owl#intersectionOf";
const OWL_COMPLEMENT_OF: &str = "http://www.w3.org/2002/07/owl#complementOf";
const OWL_ONE_OF: &str = "http://www.w3.org/2002/07/owl#oneOf";
const OWL_SAME_AS: &str = "http://www.w3.org/2002/07/owl#sameAs";
const OWL_DIFFERENT_FROM: &str = "http://www.w3.org/2002/07/owl#differentFrom";
const OWL_ALL_DIFFERENT: &str = "http://www.w3.org/2002/07/owl#AllDifferent";
const OWL_DISTINCT_MEMBERS: &str = "http://www.w3.org/2002/07/owl#distinctMembers";
const OWL_MEMBERS: &str = "http://www.w3.org/2002/07/owl#members";

const RULE_CASESPLIT: &str = "refute:casesplit";

/// Each selected definition requires a resource-valued class or finite-list head.
const EXPRESSION_DEFINITION_PREDICATES: &[&str] = &[
    OWL_COMPLEMENT_OF,
    OWL_INTERSECTION_OF,
    OWL_UNION_OF,
    OWL_ONE_OF,
    OWL_DISJOINT_UNION_OF,
];

/// Operators requiring another model family when connected to a selected class
/// obligation. Independent components keep their own family ownership. These
/// obstructions remain visible alongside every positive closing argument.
pub(crate) const CONSISTENT_BLOCKING_PREDICATES: &[&str] = &[
    "http://www.w3.org/2002/07/owl#onProperty",
    "http://www.w3.org/2002/07/owl#onClass",
    "http://www.w3.org/2002/07/owl#onDataRange",
    "http://www.w3.org/2002/07/owl#onDatatype",
    "http://www.w3.org/2002/07/owl#someValuesFrom",
    "http://www.w3.org/2002/07/owl#allValuesFrom",
    "http://www.w3.org/2002/07/owl#hasValue",
    "http://www.w3.org/2002/07/owl#hasSelf",
    "http://www.w3.org/2002/07/owl#cardinality",
    "http://www.w3.org/2002/07/owl#minCardinality",
    "http://www.w3.org/2002/07/owl#maxCardinality",
    "http://www.w3.org/2002/07/owl#qualifiedCardinality",
    "http://www.w3.org/2002/07/owl#minQualifiedCardinality",
    "http://www.w3.org/2002/07/owl#maxQualifiedCardinality",
    "http://www.w3.org/2002/07/owl#propertyChainAxiom",
    "http://www.w3.org/2002/07/owl#inverseOf",
    "http://www.w3.org/2002/07/owl#hasKey",
    "http://www.w3.org/2002/07/owl#equivalentProperty",
    "http://www.w3.org/2002/07/owl#propertyDisjointWith",
    "http://www.w3.org/2002/07/owl#withRestrictions",
    "http://www.w3.org/2002/07/owl#datatypeComplementOf",
    RDFS_DOMAIN,
    RDFS_RANGE,
];

/// Declaration markers requiring another model family for a connected class
/// obligation. AllDifferent is handled through its admitted member-list expansion.
const CONSISTENT_BLOCKING_TYPE_OBJECTS: &[&str] = &[
    OWL_RESTRICTION,
    "http://www.w3.org/2002/07/owl#FunctionalProperty",
    "http://www.w3.org/2002/07/owl#InverseFunctionalProperty",
    "http://www.w3.org/2002/07/owl#TransitiveProperty",
    "http://www.w3.org/2002/07/owl#SymmetricProperty",
    "http://www.w3.org/2002/07/owl#AsymmetricProperty",
    "http://www.w3.org/2002/07/owl#IrreflexiveProperty",
    "http://www.w3.org/2002/07/owl#ReflexiveProperty",
    "http://www.w3.org/2002/07/owl#AllDisjointProperties",
    "http://www.w3.org/2002/07/owl#AllDisjointClasses",
    "http://www.w3.org/2002/07/owl#NegativePropertyAssertion",
];

/// The `rdf:type` objects that are DECLARATIONS, never class membership: they never
/// contribute a concept label to their subject.
const DECLARATION_TYPE_OBJECTS: &[&str] = &[
    OWL_CLASS,
    OWL_RESTRICTION,
    OWL_ONTOLOGY,
    OWL_NAMED_INDIVIDUAL,
    OWL_OBJECT_PROPERTY,
    OWL_DATATYPE_PROPERTY,
    OWL_ANNOTATION_PROPERTY,
    "http://www.w3.org/2002/07/owl#FunctionalProperty",
    "http://www.w3.org/2002/07/owl#InverseFunctionalProperty",
    "http://www.w3.org/2002/07/owl#TransitiveProperty",
    "http://www.w3.org/2002/07/owl#SymmetricProperty",
    "http://www.w3.org/2002/07/owl#AsymmetricProperty",
    "http://www.w3.org/2002/07/owl#IrreflexiveProperty",
    "http://www.w3.org/2002/07/owl#ReflexiveProperty",
    OWL_ALL_DIFFERENT,
    "http://www.w3.org/2002/07/owl#AllDisjointProperties",
    "http://www.w3.org/2002/07/owl#AllDisjointClasses",
    "http://www.w3.org/2002/07/owl#NegativePropertyAssertion",
];

/// Maximum nested class-expression resolution; exceeding it is an explicit
/// unsupported model construct, never an ordinary named-class replacement.
const RESOLVE_DEPTH: u32 = 64;

/// Maximum concept nodes one resolution materializes. A resolution expands each node once
/// and builds conjunctions and disjunctions in canonical form, but a definition that names
/// a shared child in positions that do not simplify still unfolds into a tree that grows
/// with every such level. The search visits the concepts in each active label set,
/// so the allowance bounds that work before any search step. Exceeding it is an
/// unsupported model construct, like exceeding [`RESOLVE_DEPTH`]. The value is far above
/// the size of an authored definition.
const RESOLVE_EXPANSION: u32 = 4_096;

/// Maximum total concept nodes of the universal obligations of one world. Each is asserted
/// of every element the search builds, so a large total makes every search step expensive;
/// a world past the allowance is withheld before any search, as an unsupported model
/// construct.
const UNIVERSAL_CONCEPT_ALLOWANCE: u32 = 16_384;

/// The maximum case-split search RECURSION depth (nested nondeterministic branch
/// points along one DFS path). The selected step allowance alone is NOT a recursion
/// guard: a cyclic class expression (e.g. `_:B = B ⊓ (_:B ⊔ C)`) makes `pick_branch`
/// re-offer a non-progressing disjunct branch, so the DFS recurses one native stack
/// frame per step and SIGABRTs on stack exhaustion (~6500 frames) long before the
/// 400 000-step budget. This explicit bound keeps recursion FINITE and, like the
/// budget, WITHHOLDS ([`SearchResult::Bound`]) rather than crash or guess. Chosen an
/// order of magnitude above the deepest branch nesting any decided corpus case needs
/// (measured tens) and an order of magnitude below the native stack limit.
const SEARCH_DEPTH: u32 = 1024;

// ── Synthetic source-level assertions ──────────────────────────────────────────

// ── Concepts ─────────────────────────────────────────────────────────────────────

/// The negation of a concept, pushed to NNF.
fn negate(c: Concept) -> Concept {
    match c {
        Concept::Top => Concept::Bottom,
        Concept::Bottom => Concept::Top,
        Concept::Pos(s) => Concept::Neg(s),
        Concept::Neg(s) => Concept::Pos(s),
        Concept::And(cs) => Concept::Or(cs.into_iter().map(negate).collect()),
        Concept::Or(cs) => Concept::And(cs.into_iter().map(negate).collect()),
        // The complement of a nominal set is not a sound fragment concept.
        Concept::Nominals(_) | Concept::Blocked => Concept::Blocked,
    }
}

/// The conjunction of `parts` in canonical form: nested conjunctions are flattened in
/// order, a repeated or `Top` conjunct is dropped, and a `Bottom` conjunct or an atom with
/// its own negation makes the whole `Bottom`. Each step is an equivalence, so the result
/// holds of exactly the elements the conjunction does.
fn conjunction(parts: Vec<Concept>) -> Concept {
    let mut kept = Vec::new();
    let mut seen = BTreeSet::new();
    let mut pending: VecDeque<Concept> = parts.into();
    while let Some(part) = pending.pop_front() {
        match part {
            Concept::And(inner) => {
                for concept in inner.into_iter().rev() {
                    pending.push_front(concept);
                }
            }
            Concept::Top => {}
            Concept::Bottom => return Concept::Bottom,
            other => {
                if seen.insert(other.clone()) {
                    kept.push(other);
                }
            }
        }
    }
    if kept.iter().any(|concept| complemented(concept, &seen)) {
        return Concept::Bottom;
    }
    match kept.len() {
        0 => Concept::Top,
        1 => kept.remove(0),
        _ => Concept::And(kept),
    }
}

/// The disjunction of `parts` in canonical form, the dual of [`conjunction`].
fn disjunction(parts: Vec<Concept>) -> Concept {
    let mut kept = Vec::new();
    let mut seen = BTreeSet::new();
    let mut pending: VecDeque<Concept> = parts.into();
    while let Some(part) = pending.pop_front() {
        match part {
            Concept::Or(inner) => {
                for concept in inner.into_iter().rev() {
                    pending.push_front(concept);
                }
            }
            Concept::Bottom => {}
            Concept::Top => return Concept::Top,
            other => {
                if seen.insert(other.clone()) {
                    kept.push(other);
                }
            }
        }
    }
    if kept.iter().any(|concept| complemented(concept, &seen)) {
        return Concept::Top;
    }
    match kept.len() {
        0 => Concept::Bottom,
        1 => kept.remove(0),
        _ => Concept::Or(kept),
    }
}

/// True when `concept` is a positive atom whose negation is also in `others`.
fn complemented(concept: &Concept, others: &BTreeSet<Concept>) -> bool {
    matches!(concept, Concept::Pos(atom) if others.contains(&Concept::Neg(atom.clone())))
}

/// The number of concept nodes in `concept`.
fn concept_size(concept: &Concept) -> u32 {
    match concept {
        Concept::And(parts) | Concept::Or(parts) => parts
            .iter()
            .fold(1_u32, |size, part| size.saturating_add(concept_size(part))),
        _ => 1,
    }
}

/// One resolution's state: every node it has resolved, and the concept nodes it has
/// materialized against [`RESOLVE_EXPANSION`].
#[derive(Default)]
struct Expansion {
    resolved: BTreeMap<String, (Concept, Support)>,
    spent: u32,
}

fn concept_contains_blocked(c: &Concept) -> bool {
    match c {
        Concept::Blocked => true,
        Concept::And(cs) | Concept::Or(cs) => cs.iter().any(concept_contains_blocked),
        _ => false,
    }
}

// ── EDB scan ─────────────────────────────────────────────────────────────────────

/// Which property terms of a world were checked against the writers of the native closure.
#[derive(Default)]
enum WriterCheck {
    /// A standalone source view: no closure runs, so nothing writes a predicate.
    #[default]
    SourceOnly,
    /// Joint execution: these terms were checked when the world was prepared, and every
    /// writable one is in the world's used predicates. A property term that appears later,
    /// through derived schema, was never checked and counts as used.
    Checked(BTreeSet<String>),
}

/// One world's parsed data.
#[derive(Default)]
struct WorldData {
    /// individual → asserted class-membership nodes.
    types: BTreeMap<String, BTreeSet<String>>,
    /// class → `rdfs:subClassOf` / `owl:equivalentClass` superclass targets.
    subclass_of: BTreeMap<String, BTreeSet<String>>,
    /// symmetric `owl:equivalentClass` named-named pairs (for the reverse edge).
    equivalent_named: Vec<(String, String)>,
    /// `owl:disjointWith` pairs `(a, b)`.
    disjoint_with: Vec<(String, String)>,
    /// `owl:disjointUnionOf` `(class, list head)`.
    disjoint_union_of: Vec<(String, String)>,
    /// class-expression node definitions.
    complement_of: BTreeMap<String, String>,
    intersection_of: BTreeMap<String, String>,
    union_of: BTreeMap<String, String>,
    one_of: BTreeMap<String, String>,
    /// list head → ordered members.
    lists: BTreeMap<String, Vec<RdfTerm>>,
    /// `owl:sameAs` / `owl:differentFrom` pairs.
    same_as: Vec<(String, String)>,
    different_from: Vec<(String, String)>,
    /// `owl:AllDifferent` distinct-member list heads.
    all_different_heads: Vec<(String, String)>,
    /// Every used predicate of the world: the predicate of a source statement, or one
    /// that a writer of the native closure can produce.
    predicates: BTreeSet<String>,
    /// The writer check behind `predicates`; see [`WriterCheck`].
    writers: WriterCheck,
    /// every `rdf:type` object present (for the consistent-fragment gate).
    type_objects: BTreeSet<String>,
    /// Reachable list nodes are owned by selected definitions, never bare list fields.
    list_nodes: BTreeMap<String, BTreeSet<String>>,
    /// Admission is prepared once, after every selected source operand is known.
    source_boundary: Option<FragmentBoundary>,
    admission_issues: BTreeMap<FragmentBoundary, Support>,
    source_premises: BTreeMap<(String, String, TermValue), Support>,
    /// The `owl:inverseOf` values each node states in the source. `source_premises` also
    /// takes derived schema, and a derived row neither completes nor spoils an
    /// inverse-property expression.
    source_inverses: BTreeMap<String, BTreeSet<TermValue>>,
    list_premises: BTreeMap<String, Support>,
    incomplete_lists: BTreeSet<String>,
    cyclic_lists: BTreeSet<String>,
    nonresource_list_members: BTreeSet<String>,
    field_values: BTreeMap<(String, String), TermValue>,
    list_fields: BTreeMap<String, Support>,
    ambiguous_fields: BTreeSet<(String, String)>,
    /// Unsupported selected operands remain visible before resource-only lowering.
    unsupported_expression_operands: BTreeSet<(String, String, TermValue)>,
    unsupported_expression_owners: BTreeMap<(String, String), TermValue>,
}

fn semantic_predicate(predicate: &str) -> String {
    let semantics = crate::native_semantics::SemanticVocabulary::GroundedLogicV1;
    let native = semantics.predicate(predicate);
    semantics
        .alternate_predicate(native)
        .unwrap_or(native)
        .to_owned()
}

/// Only class-owner positions admit the two built-in class markers as subjects.
/// A property, nominal member or ordinary data resource with the same IRI stays exact.
fn semantic_class_owner(predicate: &str, subject: String) -> String {
    if EXPRESSION_DEFINITION_PREDICATES.contains(&predicate)
        || matches!(
            predicate,
            RDFS_SUBCLASSOF | OWL_EQUIVALENT_CLASS | OWL_DISJOINT_WITH
        )
    {
        let canonical = match subject.as_str() {
            "https://blackcatinformatics.ca/logic/Thing" => Some(OWL_THING),
            "https://blackcatinformatics.ca/logic/Nothing" => Some(OWL_NOTHING),
            _ => None,
        };
        if let Some(marker) = canonical {
            return marker.to_owned();
        }
    }
    subject
}

fn semantic_value(predicate: &str, term: &TermValue) -> TermValue {
    let term = crate::facts::skolemize(term).into_owned();
    if let TermValue::Iri(iri) = &term {
        let semantics = crate::native_semantics::SemanticVocabulary::GroundedLogicV1;
        if semantics.alternate_marker(predicate, iri).is_some()
            && let Some(projected) = gmeow_ns::owl_view_of_type_marker(iri)
        {
            return TermValue::iri(projected);
        }
    }
    term
}

impl WorldData {
    /// Reachability through actual logical roles bounds the selected class model.
    /// Unrelated property axioms remain owned by their native family. Shared
    /// individuals, class axioms and property restrictions retain their interactions.
    fn model_scope(&self) -> BTreeSet<String> {
        let mut scope: BTreeSet<_> = self
            .source_premises
            .keys()
            .filter(|(owner, predicate, _)| self.selects_definition(owner, predicate))
            .map(|(owner, _, _)| owner.clone())
            .collect();
        let owned_list_nodes: BTreeSet<_> = self
            .list_nodes
            .values()
            .flat_map(|nodes| nodes.iter().map(String::as_str))
            .collect();
        let mut edges = BTreeMap::<&str, BTreeSet<&str>>::new();
        for (subject, predicate, object) in self.source_premises.keys() {
            let Some(object) = object.as_iri() else {
                continue;
            };
            if object == RDF_NIL || subject == RDF_NIL {
                continue;
            }
            let membership = predicate == RDF_TYPE
                && !DECLARATION_TYPE_OBJECTS.contains(&object)
                && !CONSISTENT_BLOCKING_TYPE_OBJECTS.contains(&object);
            let list_field = matches!(predicate.as_str(), RDF_FIRST | RDF_REST)
                && owned_list_nodes.contains(subject.as_str());
            let edge = membership
                || list_field
                || EXPRESSION_DEFINITION_PREDICATES.contains(&predicate.as_str())
                || CONSISTENT_BLOCKING_PREDICATES.contains(&predicate.as_str())
                || matches!(
                    predicate.as_str(),
                    RDFS_SUBCLASSOF
                        | OWL_EQUIVALENT_CLASS
                        | OWL_DISJOINT_WITH
                        | OWL_SAME_AS
                        | OWL_DIFFERENT_FROM
                )
                || (matches!(predicate.as_str(), OWL_MEMBERS | OWL_DISTINCT_MEMBERS)
                    && self.selects_definition(subject, predicate));
            if edge {
                edges.entry(subject).or_default().insert(object);
                edges.entry(object).or_default().insert(subject);
            }
        }
        let mut pending: Vec<_> = scope.iter().cloned().collect();
        while let Some(owner) = pending.pop() {
            if let Some(neighbors) = edges.get(owner.as_str()) {
                for next in neighbors {
                    if scope.insert((*next).to_owned()) {
                        pending.push((*next).to_owned());
                    }
                }
            }
        }
        scope
    }

    /// Defining class operators select their operands directly; a member-list
    /// property selects a list only with its actual AllDifferent declaration.
    fn selects_definition(&self, owner: &str, predicate: &str) -> bool {
        EXPRESSION_DEFINITION_PREDICATES.contains(&predicate)
            || (matches!(predicate, OWL_MEMBERS | OWL_DISTINCT_MEMBERS)
                && !self.support(owner, RDF_TYPE, OWL_ALL_DIFFERENT).is_empty())
    }

    /// Each selected list retains its defining owner and source declaration.
    /// Shared heads are walked once; their independent owners remain visible.
    fn selected_lists(&self) -> Vec<(&str, &str, Support)> {
        let mut selected = Vec::new();
        for ((owner, predicate, operand), source) in &self.source_premises {
            if !matches!(
                predicate.as_str(),
                OWL_UNION_OF
                    | OWL_INTERSECTION_OF
                    | OWL_ONE_OF
                    | OWL_DISJOINT_UNION_OF
                    | OWL_MEMBERS
                    | OWL_DISTINCT_MEMBERS
            ) || !self.selects_definition(owner, predicate)
            {
                continue;
            }
            let Some(head) = operand.as_iri() else {
                continue;
            };
            let mut definition = source.clone();
            if matches!(predicate.as_str(), OWL_MEMBERS | OWL_DISTINCT_MEMBERS) {
                definition.extend(&self.support(owner, RDF_TYPE, OWL_ALL_DIFFERENT));
            }
            selected.push((owner.as_str(), head, definition));
        }
        selected.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
        selected
    }

    /// Refuse only the selected source grammar, with its owner and reached path.
    fn admission_boundaries(&self, world: &str) -> BTreeMap<FragmentBoundary, Support> {
        let boundary = |support: Support, issue| {
            (
                FragmentBoundary::SourceAdmission {
                    world: world.to_owned(),
                    premises: support.rows(),
                    issue,
                },
                support,
            )
        };
        let mut boundaries = Vec::new();
        for ((owner_key, predicate), owner) in &self.unsupported_expression_owners {
            if !self.selects_definition(owner_key, predicate) {
                continue;
            }
            let mut support = Support::default();
            for ((subject, field, _), source) in &self.source_premises {
                if subject == owner_key && field == predicate {
                    support.extend(source);
                }
            }
            if matches!(predicate.as_str(), OWL_MEMBERS | OWL_DISTINCT_MEMBERS) {
                support.extend(&self.support(owner_key, RDF_TYPE, OWL_ALL_DIFFERENT));
            }
            for (_, head, definition) in self
                .selected_lists()
                .into_iter()
                .filter(|(owner, _, _)| *owner == owner_key)
            {
                support.extend(&definition);
                if let Some(path) = self.list_premises.get(head) {
                    support.extend(path);
                }
            }
            boundaries.push(boundary(
                support,
                RefutationSourceIssue::UnsupportedExpressionOwner {
                    owner: owner.clone(),
                    predicate: predicate.clone(),
                },
            ));
        }
        for (owner, predicate, operand) in &self.unsupported_expression_operands {
            if !self.selects_definition(owner, predicate) {
                continue;
            }
            let mut support = self
                .source_premises
                .get(&(owner.clone(), predicate.clone(), operand.clone()))
                .expect("an unsupported selected operand retains its original source row")
                .clone();
            if matches!(predicate.as_str(), OWL_MEMBERS | OWL_DISTINCT_MEMBERS) {
                support.extend(&self.support(owner, RDF_TYPE, OWL_ALL_DIFFERENT));
            }
            boundaries.push(boundary(
                support,
                RefutationSourceIssue::UnsupportedExpressionOperand {
                    owner: owner.clone(),
                    predicate: predicate.clone(),
                    operand: operand.clone(),
                },
            ));
        }
        for (subject, predicate) in &self.ambiguous_fields {
            if !self.selects_definition(subject, predicate) {
                continue;
            }
            let mut support = Support::default();
            for ((s, p, _), source) in &self.source_premises {
                if s == subject && p == predicate {
                    support.extend(source);
                }
            }
            boundaries.push(boundary(
                support,
                RefutationSourceIssue::ExpressionMultiplicity {
                    subject: subject.clone(),
                    predicate: predicate.clone(),
                },
            ));
        }
        for (owner, head, definition) in self.selected_lists() {
            let nodes = self
                .list_nodes
                .get(head)
                .expect("selected list paths are prepared");
            let support = definition.merge(
                self.list_premises
                    .get(head)
                    .expect("selected list source evidence is retained"),
            );
            if nodes.contains(RDF_NIL) && self.list_fields.contains_key(RDF_NIL) {
                boundaries.push(boundary(
                    support.clone(),
                    RefutationSourceIssue::MalformedNil,
                ));
            }
            for (node, predicate) in self.ambiguous_fields.iter().filter(|(node, predicate)| {
                node.as_str() != RDF_NIL
                    && matches!(predicate.as_str(), RDF_FIRST | RDF_REST)
                    && nodes.contains(node)
            }) {
                boundaries.push(boundary(
                    support.clone(),
                    RefutationSourceIssue::ConflictingListField {
                        subject: node.clone(),
                        predicate: predicate.clone(),
                    },
                ));
            }
            if self.incomplete_lists.contains(head) {
                boundaries.push(boundary(
                    support.clone(),
                    RefutationSourceIssue::IncompleteList {
                        owner: owner.to_owned(),
                        head: head.to_owned(),
                    },
                ));
            }
            if self.cyclic_lists.contains(head) {
                boundaries.push(boundary(
                    support.clone(),
                    RefutationSourceIssue::CyclicList {
                        owner: owner.to_owned(),
                        head: head.to_owned(),
                    },
                ));
            }
            if nodes.iter().any(|node| {
                node.as_str() != RDF_NIL && self.nonresource_list_members.contains(node)
            }) {
                boundaries.push(boundary(
                    support,
                    RefutationSourceIssue::UnsupportedListMember {
                        owner: owner.to_owned(),
                        head: head.to_owned(),
                    },
                ));
            }
        }
        boundaries.into_iter().collect()
    }

    fn support_term(&self, subject: &str, predicate: &str, object: &TermValue) -> Support {
        self.source_premises
            .get(&(
                subject.to_owned(),
                predicate.to_owned(),
                semantic_value(predicate, object),
            ))
            .cloned()
            .unwrap_or_default()
    }
    fn support(&self, subject: &str, predicate: &str, object: &str) -> Support {
        self.support_term(subject, predicate, &TermValue::iri(object))
    }
    fn note(&mut self, subject: &str, predicate: &str, quad: &purrdf::RdfQuad, support: &Support) {
        let value = semantic_value(predicate, &crate::reason::dataset::value(&quad.object));
        if (EXPRESSION_DEFINITION_PREDICATES.contains(&predicate)
            || matches!(predicate, OWL_MEMBERS | OWL_DISTINCT_MEMBERS))
            && !matches!(&value, TermValue::Iri(_))
        {
            self.unsupported_expression_operands.insert((
                subject.to_owned(),
                predicate.to_owned(),
                value.clone(),
            ));
        }
        if matches!(
            predicate,
            RDF_FIRST
                | RDF_REST
                | OWL_COMPLEMENT_OF
                | OWL_INTERSECTION_OF
                | OWL_UNION_OF
                | OWL_ONE_OF
        ) {
            let field = (subject.to_owned(), predicate.to_owned());
            if let Some(prior) = self.field_values.insert(field.clone(), value.clone())
                && prior != value
            {
                self.ambiguous_fields.insert(field);
            }
        }
        if predicate == RDF_FIRST && !matches!(&value, TermValue::Iri(_)) {
            self.nonresource_list_members.insert(subject.to_owned());
        }
        if matches!(predicate, RDF_FIRST | RDF_REST) {
            self.list_fields
                .entry(subject.to_owned())
                .or_default()
                .extend(support);
        }
        let key = (subject.to_owned(), predicate.to_owned(), value);
        self.source_premises.entry(key).or_default().extend(support);
    }
}

/// Adapt one native statement to the tableau's owned term surface, never RDF text.
fn supported_quad(
    subject: &TermValue,
    predicate: &str,
    object: &TermValue,
    graph: Option<&TermValue>,
) -> gmeow_errors::Result<purrdf::RdfQuad> {
    let mut quad = purrdf::RdfQuad::new(
        crate::reason::term_value_to_rdf_term(subject)?,
        predicate,
        crate::reason::term_value_to_rdf_term(object)?,
    );
    quad.graph_name = graph
        .map(crate::reason::term_value_to_rdf_term)
        .transpose()?;
    Ok(quad)
}

struct Scan {
    source_worlds: BTreeMap<String, ClassAdmissionSourceWorld>,
    source_alias: bool,
    firsts: BTreeMap<String, BTreeMap<String, RdfTerm>>,
    rests: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    worlds: BTreeMap<String, WorldData>,
    /// Joint execution checks property terms against closure writers; every world this
    /// scan creates then starts with no checked term, so each of its property terms fails
    /// closed until preparation checks it.
    joint: bool,
}

/// The world `world` of a scan, created with the scan's writer check when it is new.
fn world_entry(
    worlds: &mut BTreeMap<String, WorldData>,
    world: String,
    joint: bool,
) -> &mut WorldData {
    worlds.entry(world).or_insert_with(|| WorldData {
        writers: if joint {
            WriterCheck::Checked(BTreeSet::new())
        } else {
            WriterCheck::SourceOnly
        },
        ..WorldData::default()
    })
}

impl Scan {
    fn of(edb: &impl DatasetView<ReadError = std::convert::Infallible>) -> Self {
        let graphs = edb
            .named_graphs()
            .map(|id| crate::reason::dataset::native(edb, id));
        let rows = crate::reason::dataset::owned_quads(edb).map(|quad| {
            let support = Support::one(RefutationPremise {
                subject: crate::reason::dataset::value(&quad.subject),
                predicate: quad.predicate.clone(),
                object: crate::reason::dataset::value(&quad.object),
                graph: quad.graph_name.as_ref().map(crate::reason::dataset::value),
            });
            Ok((quad, support))
        });
        Self::from_parts(graphs, rows)
            .expect("admitted native RDF rows do not require a fallible conversion")
    }

    /// One typed ingress over retained native occurrences, without any dataset rebuild.
    fn from_parts(
        graphs: impl IntoIterator<Item = TermValue>,
        rows: impl IntoIterator<Item = gmeow_errors::Result<(purrdf::RdfQuad, Support)>>,
    ) -> gmeow_errors::Result<Self> {
        let worlds: BTreeMap<String, WorldData> = BTreeMap::new();
        let mut source_worlds: BTreeMap<String, ClassAdmissionSourceWorld> = BTreeMap::new();
        let mut source_alias = false;
        for graph in graphs {
            if let Ok(world) = admission::graph_world(Some(&graph)) {
                if let Some(prior) = source_worlds.insert(
                    world,
                    ClassAdmissionSourceWorld {
                        graph: Some(graph.clone()),
                        assertions: 0,
                    },
                ) {
                    source_alias |= prior.graph.as_ref() != Some(&graph);
                }
            } else {
                source_alias = true;
            }
        }
        // raw first/rest edges per world for the list walk.
        let firsts: BTreeMap<String, BTreeMap<String, RdfTerm>> = BTreeMap::new();
        let rests: BTreeMap<String, BTreeMap<String, BTreeSet<String>>> = BTreeMap::new();

        let mut scan = Scan {
            worlds,
            source_worlds,
            source_alias,
            firsts,
            rests,
            joint: false,
        };
        for row in rows {
            let (quad, support) = row?;
            scan.ingest(&quad, &support);
        }
        scan.prepare_schema();
        Ok(scan)
    }

    /// Append one committed statement with its real native origin and source leaves.
    fn ingest(&mut self, quad: &purrdf::RdfQuad, support: &Support) {
        let world = world_key(&quad.graph_name);
        let graph = quad.graph_name.as_ref().map(crate::reason::dataset::value);
        let source =
            self.source_worlds
                .entry(world.clone())
                .or_insert_with(|| ClassAdmissionSourceWorld {
                    graph: graph.clone(),
                    assertions: 0,
                });
        self.source_alias |= source.graph != graph;
        source.assertions += 1;
        // The shared native resolver admits predicate roles before the selected
        // case-split operators inspect them. Marker interpretation is separately
        // role-checked; nominal members and other data IRIs remain exact. The
        // evidence table retains each original statement before interpretation.
        let predicate = semantic_predicate(&quad.predicate);
        // A predicate holds between its subject and object whatever the subject's kind, so
        // every use counts, quoted owners included.
        world_entry(&mut self.worlds, world.clone(), self.joint)
            .predicates
            .insert(predicate.clone());
        let Some(subject) = resource_key(&quad.subject) else {
            // A quoted owner does not become its embedded subject. Retain only
            // actual source grammar fields so selected operators cannot vanish.
            if EXPRESSION_DEFINITION_PREDICATES.contains(&predicate.as_str())
                || matches!(
                    predicate.as_str(),
                    OWL_MEMBERS | OWL_DISTINCT_MEMBERS | RDF_TYPE
                )
            {
                let owner = crate::reason::dataset::value(&quad.subject);
                let owner_key = gmeow_term_arena::engine::native_term_key(&owner);
                let w = world_entry(&mut self.worlds, world, self.joint);
                w.note(&owner_key, &predicate, quad, support);
                if predicate != RDF_TYPE {
                    w.unsupported_expression_owners
                        .insert((owner_key, predicate.clone()), owner);
                }
            }
            return;
        };
        let subject = semantic_class_owner(&predicate, subject);
        let w = world_entry(&mut self.worlds, world.clone(), self.joint);
        // Joint execution starts after source admission and ingests derived schema only.
        if !self.joint && predicate == empty_property::INVERSE_OF {
            w.source_inverses
                .entry(subject.clone())
                .or_default()
                .insert(semantic_value(
                    &predicate,
                    &crate::reason::dataset::value(&quad.object),
                ));
        }
        if CONSISTENT_BLOCKING_PREDICATES.contains(&predicate.as_str())
            || matches!(
                predicate.as_str(),
                RDF_TYPE
                    | RDFS_SUBCLASSOF
                    | RDFS_SUBPROPERTYOF
                    | OWL_EQUIVALENT_CLASS
                    | OWL_DISJOINT_WITH
                    | OWL_DISJOINT_UNION_OF
                    | OWL_COMPLEMENT_OF
                    | OWL_INTERSECTION_OF
                    | OWL_UNION_OF
                    | OWL_ONE_OF
                    | OWL_SAME_AS
                    | OWL_DIFFERENT_FROM
                    | OWL_MEMBERS
                    | OWL_DISTINCT_MEMBERS
                    | RDF_FIRST
                    | RDF_REST
            )
        {
            w.note(&subject, &predicate, quad, support);
        }

        match predicate.as_str() {
            RDF_TYPE => {
                if let Some(object) = resource_key(&quad.object) {
                    let object = semantic_value(&predicate, &TermValue::iri(object))
                        .as_iri()
                        .expect("resource marker")
                        .to_owned();
                    w.type_objects.insert(object.clone());
                    if !DECLARATION_TYPE_OBJECTS.contains(&object.as_str()) {
                        w.types.entry(subject).or_default().insert(object);
                    }
                }
            }
            RDFS_SUBCLASSOF => {
                if let Some(object) = resource_key(&quad.object) {
                    w.subclass_of.entry(subject).or_default().insert(object);
                }
            }
            OWL_EQUIVALENT_CLASS => {
                if let Some(object) = resource_key(&quad.object) {
                    w.subclass_of
                        .entry(subject.clone())
                        .or_default()
                        .insert(object.clone());
                    w.equivalent_named.push((subject, object));
                }
            }
            OWL_DISJOINT_WITH => {
                if let Some(object) = resource_key(&quad.object) {
                    w.disjoint_with.push((subject, object));
                }
            }
            OWL_DISJOINT_UNION_OF => {
                if let Some(object) = resource_key(&quad.object) {
                    w.disjoint_union_of.push((subject, object));
                }
            }
            OWL_COMPLEMENT_OF => {
                if let Some(object) = resource_key(&quad.object) {
                    w.complement_of.insert(subject, object);
                }
            }
            OWL_INTERSECTION_OF => {
                if let Some(object) = resource_key(&quad.object) {
                    w.intersection_of.insert(subject, object);
                }
            }
            OWL_UNION_OF => {
                if let Some(object) = resource_key(&quad.object) {
                    w.union_of.insert(subject, object);
                }
            }
            OWL_ONE_OF => {
                if let Some(object) = resource_key(&quad.object) {
                    w.one_of.insert(subject, object);
                }
            }
            OWL_SAME_AS => {
                if let Some(object) = resource_key(&quad.object) {
                    w.same_as.push((subject, object));
                }
            }
            OWL_DIFFERENT_FROM => {
                if let Some(object) = resource_key(&quad.object) {
                    w.different_from.push((subject, object));
                }
            }
            OWL_DISTINCT_MEMBERS | OWL_MEMBERS => {
                if let Some(object) = resource_key(&quad.object) {
                    w.all_different_heads.push((subject, object));
                }
            }
            RDF_FIRST => {
                self.firsts
                    .entry(world)
                    .or_default()
                    .insert(subject.clone(), quad.object.clone());
            }
            RDF_REST => {
                if let Some(object) = resource_key(&quad.object) {
                    self.rests
                        .entry(world)
                        .or_default()
                        .entry(subject.clone())
                        .or_default()
                        .insert(object);
                }
            }
            RDFS_LABEL | RDFS_COMMENT | RDFS_SEE_ALSO | RDFS_IS_DEFINED_BY => {}
            _ => {}
        }
    }

    /// Resolve selected definitions and reachable list paths once for this schema.
    fn prepare_schema(&mut self) {
        // Only complete source-owned lists can justify exhaustive alternatives.
        for (world, w) in &mut self.worlds {
            w.lists.clear();
            w.list_nodes.clear();
            w.list_premises.clear();
            w.incomplete_lists.clear();
            w.cyclic_lists.clear();
            w.same_as.sort();
            w.same_as.dedup();
            w.different_from.sort();
            w.different_from.dedup();
            w.equivalent_named.sort();
            w.equivalent_named.dedup();
            w.disjoint_with.sort();
            w.disjoint_with.dedup();
            w.disjoint_union_of.sort();
            w.disjoint_union_of.dedup();
            w.all_different_heads.sort();
            w.all_different_heads.dedup();
            let first = self.firsts.get(world);
            let rest = self.rests.get(world);
            let selected_heads: BTreeSet<String> = w
                .selected_lists()
                .into_iter()
                .map(|(_, head, _)| head.to_owned())
                .collect();
            for head in selected_heads {
                // Enter/leave frames retain the active path without recursion;
                // each reachable source node is read once even after ambiguous tails.
                let mut pending = vec![(head.clone(), false)];
                let mut active = BTreeSet::new();
                let mut seen = BTreeSet::new();
                let mut members = Vec::new();
                let mut support = Support::default();
                let mut complete = true;
                while let Some((node, leaving)) = pending.pop() {
                    if leaving {
                        active.remove(&node);
                        continue;
                    }
                    if active.contains(&node) {
                        complete = false;
                        w.cyclic_lists.insert(head.clone());
                        continue;
                    }
                    if !seen.insert(node.clone()) {
                        continue;
                    }
                    active.insert(node.clone());
                    pending.push((node.clone(), true));
                    if let Some(fields) = w.list_fields.get(&node) {
                        support.extend(fields);
                    }
                    if node == RDF_NIL {
                        complete &= !w.list_fields.contains_key(RDF_NIL);
                        continue;
                    }
                    if w.ambiguous_fields
                        .contains(&(node.clone(), RDF_FIRST.to_owned()))
                        || w.ambiguous_fields
                            .contains(&(node.clone(), RDF_REST.to_owned()))
                        || w.nonresource_list_members.contains(&node)
                    {
                        complete = false;
                    }
                    if let Some(value) = first.and_then(|fields| fields.get(&node)) {
                        members.push(value.clone());
                    } else {
                        complete = false;
                        w.incomplete_lists.insert(head.clone());
                    }
                    if let Some(next) = rest.and_then(|fields| fields.get(&node)) {
                        pending.extend(next.iter().rev().map(|tail| (tail.clone(), false)));
                    } else {
                        complete = false;
                        w.incomplete_lists.insert(head.clone());
                    }
                }
                if complete {
                    w.lists.insert(head.clone(), members);
                }
                w.list_premises.insert(head.clone(), support);
                w.list_nodes.insert(head, seen);
            }
            w.admission_issues = w.admission_boundaries(world);
            w.source_boundary = match w.admission_issues.len() {
                0 => None,
                1 => w.admission_issues.keys().next().cloned(),
                _ => Some(FragmentBoundary::Combined(
                    w.admission_issues.keys().cloned().collect(),
                )),
            };
        }
    }

    /// True iff any case-split shape is present in any world (the engage set):
    /// `owl:complementOf` / `owl:unionOf` / `owl:oneOf` / `owl:disjointUnionOf`, or
    /// an unadmitted selected expression/list/declaration operand. Unowned list
    /// fields never select this procedure. Pure admitted `owl:intersectionOf` / `owl:disjointWith` (no
    /// disjunction) is left to the native EL/DL chase.
    fn engages(&self) -> bool {
        self.worlds.values().any(|w| {
            w.source_boundary.is_some()
                || !w.complement_of.is_empty()
                || !w.union_of.is_empty()
                || !w.one_of.is_empty()
                || !w.disjoint_union_of.is_empty()
        })
    }

    fn run_world_budget(
        &self,
        world: &str,
        budget: &mut u64,
    ) -> (WorldOutcome, BTreeMap<String, Support>) {
        let w = &self.worlds[world];

        if let Some(boundary) = &w.source_boundary {
            return (
                WorldOutcome::SourceBoundary(boundary.clone()),
                BTreeMap::new(),
            );
        }

        let context_started = crate::timing::Instant::now();
        trace_class_phase(world, "construct-native-class-context", "start", 0);
        let mut ctx = Ctx::build(w);
        // Every universal obligation is asserted of every element the search builds, so
        // their total size bounds the work of each search step. Past the allowance the
        // world is withheld before any search.
        let mut obligations = Support::default();
        let size = ctx
            .universal
            .iter()
            .fold(0_u32, |size, (concept, support)| {
                obligations.extend(support);
                size.saturating_add(concept_size(concept))
            });
        if size > UNIVERSAL_CONCEPT_ALLOWANCE {
            let detail =
                "universal class obligations exceed the class model's allowance".to_owned();
            ctx.obstructions
                .entry(detail.clone())
                .or_default()
                .extend(&obligations);
            return (WorldOutcome::OutOfFragment(detail), ctx.obstructions);
        }
        // Without a named individual, or with an enumeration that may bound the domain, the
        // model needs an element outside every enumeration.
        let unnamed = w.types.is_empty() && w.same_as.is_empty() && ctx.different.is_empty();
        if (unnamed || !ctx.nominals.is_empty())
            && let Some(support) = ctx.fresh_element_gap(world, budget)
        {
            let detail = if ctx.nominals.is_empty() {
                "universal class obligations admit no element".to_owned()
            } else {
                "nominal class closure admits no element outside every enumeration".to_owned()
            };
            ctx.obstructions.entry(detail).or_default().extend(&support);
        }
        trace_class_phase(
            world,
            "construct-native-class-context",
            "end",
            context_started.elapsed().as_millis(),
        );
        let resolver = Resolver::new(w);
        let outcome = (|| {
            // Initial tableau: assert every individual's membership concepts, then the
            // sameAs merges and differentFrom constraints.
            let seed_started = crate::timing::Instant::now();
            trace_class_phase(world, "seed-native-class-tableau", "start", 0);
            let mut state = State::default();
            let mut all_individuals: BTreeSet<String> = BTreeSet::new();
            for (ind, classes) in &w.types {
                all_individuals.insert(ind.clone());
                let _ = classes;
            }
            for (a, b) in &w.same_as {
                all_individuals.insert(a.clone());
                all_individuals.insert(b.clone());
            }
            for (a, b, _) in &ctx.different {
                all_individuals.insert(a.clone());
                all_individuals.insert(b.clone());
            }
            // An enumerated individual exists by the definition that names it.
            let mut enumerated = BTreeMap::<&str, Support>::new();
            for (member, _, support) in &ctx.enumerated {
                all_individuals.insert(member.clone());
                enumerated.entry(member).or_default().extend(support);
            }
            for ind in &all_individuals {
                state.make(ind);
            }
            for (a, b) in &w.same_as {
                state.union(a, b, &w.support(a, OWL_SAME_AS, b));
            }

            for individual in &all_individuals {
                let mut existence = Support::default();
                if let Some(classes) = w.types.get(individual) {
                    for class in classes {
                        existence.extend(&w.support(individual, RDF_TYPE, class));
                    }
                }
                for (left, right) in &w.same_as {
                    if left == individual || right == individual {
                        existence.extend(&w.support(left, OWL_SAME_AS, right));
                    }
                }
                for (left, right, support) in &ctx.different {
                    if left == individual || right == individual {
                        existence.extend(support);
                    }
                }
                if let Some(support) = enumerated.get(individual.as_str()) {
                    existence.extend(support);
                }
                for (obligation, definition) in &ctx.universal {
                    if let Err(proof) = state.add(
                        individual,
                        obligation.clone(),
                        &existence.merge(definition),
                        budget,
                    ) {
                        return WorldOutcome::Inconsistent(proof);
                    }
                }
            }

            // Seed the individual membership concepts.
            for (ind, classes) in &w.types {
                for class in classes {
                    let (concept, definition) = resolver.resolve_supported(class);
                    let support = w.support(ind, RDF_TYPE, class).merge(&definition);
                    if let Err(proof) = state.add(ind, concept, &support, budget) {
                        return WorldOutcome::Inconsistent(proof);
                    }
                }
            }
            for (member, definition, support) in &ctx.enumerated {
                if let Err(proof) = state.add(member, definition.clone(), &support.clone(), budget)
                {
                    return WorldOutcome::Inconsistent(proof);
                }
            }

            trace_class_phase(
                world,
                "seed-native-class-tableau",
                "end",
                seed_started.elapsed().as_millis(),
            );
            let search_started = crate::timing::Instant::now();
            trace_class_phase(world, "search-native-class-tableau", "start", 0);
            let mut progress = SearchProgress::new(world, "named-elements");
            let searched = search(&mut state, &ctx, budget, 0, &mut progress);
            trace_class_phase(
                world,
                "search-native-class-tableau",
                "end",
                search_started.elapsed().as_millis(),
            );
            match searched {
                SearchResult::Unsat(proof) => WorldOutcome::Inconsistent(proof),
                SearchResult::Bound(bound) => WorldOutcome::SearchBoundary(bound),
                SearchResult::Sat => {
                    if !ctx.obstructions.is_empty() {
                        WorldOutcome::OutOfFragment(
                            ctx.obstructions
                                .keys()
                                .cloned()
                                .collect::<Vec<_>>()
                                .join("; "),
                        )
                    } else {
                        WorldOutcome::Consistent
                    }
                }
            }
        })();
        (outcome, ctx.obstructions)
    }
}

enum WorldOutcome {
    SourceBoundary(FragmentBoundary),
    Inconsistent(RefutationProof),
    Consistent,
    OutOfFragment(String),
    SearchBoundary(SearchBound),
}

// ── The reasoning context (immutable per world) ─────────────────────────────────

struct Ctx {
    /// Obligations on every actual inhabitant, with source-owned class axioms.
    universal: Vec<(Concept, Support)>,
    /// named class → told-subsumer concepts (added when `Pos(C)` is present).
    subsumers: BTreeMap<String, Vec<(Concept, Support)>>,
    /// distinctness pairs (original individuals).
    different: Vec<(String, String, Support)>,
    /// Every selected model obstruction with exact source/native support, retained
    /// even when a different obligation already closes the current branches.
    obstructions: BTreeMap<String, Support>,
    /// Each enumerated individual of an admitted nominal owner, with the owner's definition
    /// it inhabits and the support of that definition.
    enumerated: Vec<(String, Concept, Support)>,
    /// Every admitted nominal owner, with the support of its enumeration.
    nominals: Vec<(String, Support)>,
}

impl Ctx {
    fn build(w: &WorldData) -> Self {
        let mut subsumers: BTreeMap<String, Vec<(Concept, Support)>> = BTreeMap::new();
        let resolver = Resolver::new(w);
        let scope = w.model_scope();
        let mut obstructions = BTreeMap::<String, Support>::new();
        let owners: BTreeSet<_> = w
            .source_premises
            .keys()
            .filter(|(_, predicate, _)| {
                EXPRESSION_DEFINITION_PREDICATES.contains(&predicate.as_str())
            })
            .map(|(owner, _, _)| owner.as_str())
            .collect();
        // Several definitions of one node are each an equivalence with it, so they are
        // equivalent to one another.
        let mut several = Vec::new();
        for owner in owners {
            let (concept, support) = resolver.resolve_node(owner, false);
            if concept_contains_blocked(&concept) {
                obstructions
                    .entry(format!("unsupported selected definition on <{owner}>"))
                    .or_default()
                    .extend(&support);
            }
            if resolver.definition_count(owner) > 1 {
                several.push(resolver.definitions(owner));
            }
        }
        // An axiom keyed on a class that labels itself is a told subsumer of that label. Any
        // other expression is never the label of an individual, so an axiom with it as the
        // subject holds as a general axiom `¬subject ⊔ target` over every inhabitant.
        let mut general = Vec::<(Concept, Support)>::new();
        // `subject ⊑ concept`: a told subsumer of a subject that labels itself, otherwise a
        // general axiom `¬subject ⊔ concept` over every inhabitant. A blocked subject
        // definition is already a retained obstruction of its owner above.
        // Past the universal allowance the world is withheld, so further general axioms are
        // not built: the running size bounds the work before the allowance check.
        let general_size = std::cell::Cell::new(0_u32);
        let exceeded = || general_size.get() > UNIVERSAL_CONCEPT_ALLOWANCE;
        let mut tell = |subject: &str, concept: Concept, support: Support| {
            if exceeded() {
                return;
            }
            if resolver.labels_itself(subject) {
                subsumers
                    .entry(subject.to_owned())
                    .or_default()
                    .push((concept, support));
            } else {
                let (definition, proof) = resolver.resolve_supported(subject);
                let axiom = Concept::Or(vec![negate(definition), concept]);
                general_size.set(general_size.get().saturating_add(concept_size(&axiom)));
                general.push((axiom, support.merge(&proof)));
            }
        };
        for (class, supers) in &w.subclass_of {
            if exceeded() {
                break;
            }
            let atom = resolver.labels_itself(class);
            for target in supers {
                if exceeded() {
                    break;
                }
                let told = w.support(class, RDFS_SUBCLASSOF, target);
                // An equivalence with an expression subject is the general axiom below.
                if !atom && told.is_empty() {
                    continue;
                }
                let (concept, definitions) = resolver.resolve_supported(target);
                let support =
                    definitions
                        .merge(&told)
                        .merge(&w.support(class, OWL_EQUIVALENT_CLASS, target));
                if concept_contains_blocked(&concept) && scope.contains(class) {
                    obstructions
                        .entry(format!("unsupported subsumer <{target}> of <{class}>"))
                        .or_default()
                        .extend(&support);
                }
                tell(class, concept, support);
            }
        }
        for (a, b) in &w.disjoint_with {
            if exceeded() {
                break;
            }
            let support = w.support(a, OWL_DISJOINT_WITH, b);
            // Disjointness is symmetric: one direction keyed on a side that labels itself
            // states it, and a pair of two other expressions is one general axiom.
            let subjects: Vec<_> = [(a, b), (b, a)]
                .into_iter()
                .filter(|(subject, _)| resolver.labels_itself(subject))
                .collect();
            let directions = if subjects.is_empty() {
                vec![(a, b)]
            } else {
                subjects
            };
            for (subject, target) in directions {
                let (concept, definitions) = resolver.resolve_supported(target);
                let concept = negate(concept);
                if scope.contains(subject) && concept_contains_blocked(&concept) {
                    obstructions
                        .entry(format!(
                            "unsupported disjoint expression <{target}> against <{subject}>"
                        ))
                        .or_default()
                        .extend(&definitions.merge(&support));
                }
                tell(subject, concept, definitions.merge(&support));
            }
        }
        for (class, head) in &w.disjoint_union_of {
            let Some(list_support) = w.list_premises.get(head) else {
                obstructions
                    .entry(format!(
                        "incomplete disjoint union list <{head}> for <{class}>"
                    ))
                    .or_default()
                    .extend(&w.support(class, OWL_DISJOINT_UNION_OF, head));
                continue;
            };
            let members = resolver.list_resources(head);
            let mut support = w
                .support(class, OWL_DISJOINT_UNION_OF, head)
                .merge(list_support);
            let (class_concept, class_definition) = resolver.resolve_supported(class);
            support.extend(&class_definition);
            let concepts: Vec<_> = members
                .iter()
                .map(|member| {
                    let (concept, definition) = resolver.resolve_supported(member);
                    support.extend(&definition);
                    concept
                })
                .collect();
            let blocked = concept_contains_blocked(&class_concept)
                || concepts.iter().any(|concept| {
                    concept_contains_blocked(concept)
                        || concept_contains_blocked(&negate(concept.clone()))
                });
            if blocked && (scope.contains(class) || members.iter().any(|m| scope.contains(m))) {
                obstructions
                    .entry(format!("unsupported disjoint union member of <{class}>"))
                    .or_default()
                    .extend(&support);
            }
            tell(class, Concept::Or(concepts.clone()), support.clone());
            for (index, member) in members.iter().enumerate() {
                tell(member, class_concept.clone(), support.clone());
                for (other_index, other) in concepts.iter().enumerate() {
                    if index != other_index {
                        tell(member, negate(other.clone()), support.clone());
                    }
                }
            }
        }
        // An equivalence is two subsumptions. A side that labels itself carries the other
        // side as a told subsumer; any other expression side holds as a general axiom.
        for (a, b) in &w.equivalent_named {
            let (a_concept, a_definition) = resolver.resolve_supported(a);
            let (b_concept, b_definition) = resolver.resolve_supported(b);
            let support =
                a_definition
                    .merge(&b_definition)
                    .merge(&w.support(a, OWL_EQUIVALENT_CLASS, b));
            let a_expression = !resolver.labels_itself(a);
            let b_expression = !resolver.labels_itself(b);
            if (a_expression || b_expression)
                && (concept_contains_blocked(&a_concept) || concept_contains_blocked(&b_concept))
                && (scope.contains(a) || scope.contains(b))
            {
                obstructions
                    .entry(format!("unsupported equivalent expression <{a}> to <{b}>"))
                    .or_default()
                    .extend(&support);
            }
            if a_expression {
                general.push((
                    Concept::Or(vec![negate(a_concept.clone()), b_concept.clone()]),
                    support.clone(),
                ));
            }
            if b_expression {
                general.push((
                    Concept::Or(vec![negate(b_concept), a_concept.clone()]),
                    support.clone(),
                ));
            }
            if !b_expression {
                subsumers
                    .entry(b.clone())
                    .or_default()
                    .push((a_concept, support));
            }
        }
        // `D1 ⊑ D2 ⊑ … ⊑ Dk ⊑ D1` over every inhabitant, so each definition of a node with
        // several holds of exactly the same elements. A resolution keeps only their
        // conjunction, which a negative occurrence would weaken to a disjunction.
        for (parts, support) in several {
            for (index, part) in parts.iter().enumerate() {
                let next = parts[(index + 1) % parts.len()].clone();
                general.push((
                    Concept::Or(vec![negate(part.clone()), next]),
                    support.clone(),
                ));
            }
        }
        let mut different: Vec<_> = w
            .different_from
            .iter()
            .map(|(a, b)| (a.clone(), b.clone(), w.support(a, OWL_DIFFERENT_FROM, b)))
            .collect();
        for (node, head) in &w.all_different_heads {
            let declaration = w.support(node, RDF_TYPE, OWL_ALL_DIFFERENT);
            if declaration.is_empty() {
                continue;
            }
            let Some(list_support) = w.list_premises.get(head) else {
                obstructions
                    .entry(format!(
                        "incomplete AllDifferent list <{head}> for <{node}>"
                    ))
                    .or_default()
                    .extend(
                        &declaration
                            .merge(&w.support(node, OWL_MEMBERS, head))
                            .merge(&w.support(node, OWL_DISTINCT_MEMBERS, head)),
                    );
                continue;
            };
            let support = declaration
                .merge(list_support)
                .merge(&w.support(node, OWL_MEMBERS, head))
                .merge(&w.support(node, OWL_DISTINCT_MEMBERS, head));
            let members = resolver.list_resources(head);
            for (index, a) in members.iter().enumerate() {
                for b in &members[index + 1..] {
                    different.push((a.clone(), b.clone(), support.clone()));
                }
            }
        }
        let decided = w.decided_restrictions(&resolver);
        let empty = w.empty_interpretation(&resolver);
        for ((subject, predicate, object), support) in &w.source_premises {
            if !scope.contains(subject) {
                continue;
            }
            // A decided restriction is an exact atom of the class model, so its own
            // premises and its declaration complete.
            if decided.contains(subject)
                && (restriction::is_structural(predicate)
                    || (predicate == RDF_TYPE && object.as_iri() == Some(OWL_RESTRICTION)))
            {
                continue;
            }
            // A premise that holds once its property is empty completes: no statement and no
            // closure writer makes that property hold between two elements.
            if empty.decides(subject, predicate, object) {
                continue;
            }
            if CONSISTENT_BLOCKING_PREDICATES.contains(&predicate.as_str()) {
                obstructions.entry(format!("selected class model does not complete <{subject}> <{predicate}> {object:?}"))
                    .or_default().extend(support);
            }
            if predicate == RDF_TYPE
                && object
                    .as_iri()
                    .is_some_and(|marker| CONSISTENT_BLOCKING_TYPE_OBJECTS.contains(&marker))
            {
                obstructions
                    .entry(format!(
                        "selected class model does not complete declaration <{subject}> {object:?}"
                    ))
                    .or_default()
                    .extend(support);
            }
        }
        // Set-equality `C ≡ {m1, …, mn}` of each admitted nominal owner: the atom `C` has the
        // enumeration as a told subsumer (with any further definition of the owner), and
        // each enumerated individual is an inhabitant carrying the owner's definition.
        let mut enumerated = Vec::new();
        let mut nominals = Vec::new();
        for (owner, head) in &w.one_of {
            let Some((members, support)) = resolver.nominal(owner) else {
                // `owl:Thing` or `owl:Nothing` as an enumeration fixes the domain itself,
                // and a malformed list has no enumeration to admit.
                let source = w.support(owner, OWL_ONE_OF, head);
                let support = w
                    .list_premises
                    .get(head)
                    .map_or(source.clone(), |path| source.merge(path));
                obstructions
                    .entry(format!(
                        "nominal class <{owner}> requires complete set-equality model admission"
                    ))
                    .or_default()
                    .extend(&support);
                continue;
            };
            nominals.push((owner.clone(), support.clone()));
            let (definition, proof) = resolver.resolve_supported(owner);
            let entry = subsumers.entry(owner.clone()).or_default();
            entry.push((Concept::Nominals(members.clone()), support));
            entry.push((definition.clone(), proof.clone()));
            for member in members {
                enumerated.push((member, definition.clone(), proof.clone()));
            }
        }
        for (individual, classes) in &w.types {
            for class in classes {
                if !scope.contains(individual) && !scope.contains(class) {
                    continue;
                }
                let (concept, definition) = resolver.resolve_supported(class);
                if concept_contains_blocked(&concept) {
                    obstructions
                        .entry(format!(
                            "unsupported membership expression <{class}> on <{individual}>"
                        ))
                        .or_default()
                        .extend(&w.support(individual, RDF_TYPE, class).merge(&definition));
                }
            }
        }
        let mut universal = subsumers.remove(OWL_THING).unwrap_or_default();
        universal.extend(general);
        for (owner, is_empty) in [(OWL_THING, false), (OWL_NOTHING, true)] {
            if resolver.is_expression(owner) {
                let (definition, support) = resolver.resolve_node(owner, false);
                let concept = if is_empty {
                    negate(definition)
                } else {
                    definition
                };
                if concept_contains_blocked(&concept) {
                    obstructions
                        .entry(format!("unsupported universal definition on <{owner}>"))
                        .or_default()
                        .extend(&support);
                }
                universal.push((concept, support));
            }
        }
        Self {
            universal,
            subsumers,
            different,
            obstructions,
            enumerated,
            nominals,
        }
    }

    /// The support of the universal obligations and enumerations, with the closing argument
    /// when one is found, when no element outside every enumeration satisfies the
    /// universal obligations, and `None` when one does.
    ///
    /// The class model builds only the named individuals. A model also needs a nonempty
    /// domain, and an isolated restriction atom it decides needs fresh successors. Copies
    /// of an element outside every enumeration provide both, since no axiom of the class
    /// model distinguishes a copy from its original. An element inside an enumeration has
    /// no copy, so when the obligations force every element into one the domain is bounded
    /// and neither holds.
    fn fresh_element_gap(&self, world: &str, budget: &mut u64) -> Option<Support> {
        let mut state = State::default();
        let mut support = Support::default();
        let obligations = self.universal.iter().cloned().chain(
            self.nominals
                .iter()
                .map(|(owner, proof)| (Concept::Neg(owner.clone()), proof.clone())),
        );
        for (obligation, proof) in obligations {
            support.extend(&proof);
            if let Err(closing) = state.add(FRESH_ELEMENT, obligation, &proof, budget) {
                return Some(support.merge(&Support::of_proof(&closing)));
            }
        }
        let mut progress = SearchProgress::new(world, "fresh-element");
        match search(&mut state, self, budget, 0, &mut progress) {
            SearchResult::Sat => None,
            SearchResult::Unsat(closing) => Some(support.merge(&Support::of_proof(&closing))),
            SearchResult::Bound(_) => Some(support),
        }
    }
}

/// The element the class model tests outside every enumeration; never a source term.
const FRESH_ELEMENT: &str = "urn:gmeow:class-model:element-outside-every-enumeration";

/// A class-expression resolver over one world's definition maps.
struct Resolver<'a> {
    w: &'a WorldData,
    /// The concept of each node already resolved, so every call for one node returns the
    /// same concept without expanding its definitions again.
    resolved: std::cell::RefCell<BTreeMap<(String, bool), (Concept, Support)>>,
}

impl<'a> Resolver<'a> {
    fn new(w: &'a WorldData) -> Self {
        Self {
            w,
            resolved: std::cell::RefCell::default(),
        }
    }
}

impl Resolver<'_> {
    /// True iff `node` names a class EXPRESSION (a definition node), not a plain
    /// named class / atom.
    fn is_expression(&self, node: &str) -> bool {
        self.w.complement_of.contains_key(node)
            || self.w.intersection_of.contains_key(node)
            || self.w.union_of.contains_key(node)
            || self.w.one_of.contains_key(node)
    }

    fn list_resources(&self, head: &str) -> Vec<String> {
        self.w
            .lists
            .get(head)
            .map(|members| members.iter().filter_map(resource_key).collect())
            .unwrap_or_default()
    }

    /// The concept of `node`, with `owl:Thing` and `owl:Nothing` read as their fixed
    /// interpretations, and the support of every definition it uses.
    fn resolve_supported(&self, node: &str) -> (Concept, Support) {
        self.resolve_node(node, true)
    }

    /// The concept of `node` and the support of every definition it uses. The concept
    /// contains [`Concept::Blocked`] where the resolution exceeds [`RESOLVE_DEPTH`] or
    /// [`RESOLVE_EXPANSION`]. Each call resolves every node once, reuses that concept at
    /// each further occurrence, and charges every node it materializes to its own
    /// allowance, so every call for one node returns the same concept.
    fn resolve_node(&self, node: &str, intrinsic: bool) -> (Concept, Support) {
        let key = (node.to_owned(), intrinsic);
        if let Some(hit) = self.resolved.borrow().get(&key) {
            return hit.clone();
        }
        let mut expansion = Expansion::default();
        let (parts, support) = self.parts(node, 0, intrinsic, &mut expansion);
        let resolved = (conjunction(parts), support);
        self.resolved.borrow_mut().insert(key, resolved.clone());
        resolved
    }

    /// Each definition of `node`, resolved on its own, with the support of all of them.
    fn definitions(&self, node: &str) -> (Vec<Concept>, Support) {
        let mut expansion = Expansion::default();
        self.parts(node, 0, false, &mut expansion)
    }

    fn expand(&self, node: &str, depth: u32, expansion: &mut Expansion) -> (Concept, Support) {
        if let Some((concept, support)) = expansion.resolved.get(node) {
            let size = concept_size(concept);
            if expansion.spent.saturating_add(size) > RESOLVE_EXPANSION {
                return (Concept::Blocked, Support::default());
            }
            expansion.spent += size;
            return (concept.clone(), support.clone());
        }
        let (parts, support) = self.parts(node, depth, true, expansion);
        let concept = conjunction(parts);
        expansion
            .resolved
            .insert(node.to_owned(), (concept.clone(), support.clone()));
        (concept, support)
    }

    /// The concept of each definition of `node`. A node with none is its own atom, so its
    /// only part is `Pos(node)`.
    fn parts(
        &self,
        node: &str,
        depth: u32,
        intrinsic: bool,
        expansion: &mut Expansion,
    ) -> (Vec<Concept>, Support) {
        if depth >= RESOLVE_DEPTH || expansion.spent >= RESOLVE_EXPANSION {
            return (vec![Concept::Blocked], Support::default());
        }
        expansion.spent += 1;
        let marker = semantic_value(RDF_TYPE, &TermValue::iri(node));
        if intrinsic && marker.as_iri() == Some(OWL_THING) {
            return (vec![Concept::Top], Support::default());
        }
        if intrinsic && marker.as_iri() == Some(OWL_NOTHING) {
            return (vec![Concept::Bottom], Support::default());
        }
        // Each definition of a node is an equivalence, so a node with several definitions
        // is their conjunction; none of them is dropped.
        let mut parts = Vec::new();
        let mut support = Support::default();
        if let Some(inner) = self.w.complement_of.get(node) {
            let (concept, proof) = self.expand(inner, depth + 1, expansion);
            parts.push(negate(concept));
            support.extend(&proof.merge(&self.w.support(node, OWL_COMPLEMENT_OF, inner)));
        }
        for (predicate, head) in [
            (OWL_INTERSECTION_OF, self.w.intersection_of.get(node)),
            (OWL_UNION_OF, self.w.union_of.get(node)),
            (OWL_ONE_OF, self.w.one_of.get(node)),
        ] {
            let Some(head) = head else { continue };
            let source = self.w.support(node, predicate, head);
            let (Some(raw), Some(list)) = (self.w.lists.get(head), self.w.list_premises.get(head))
            else {
                parts.push(Concept::Blocked);
                support.extend(&source);
                continue;
            };
            support.extend(&source.merge(list));
            if raw.iter().any(|term| resource_key(term).is_none()) {
                parts.push(Concept::Blocked);
                continue;
            }
            let members = self.list_resources(head);
            if predicate == OWL_ONE_OF {
                // A nominal owner is its own atom; the class model ties the atom to the
                // enumeration (see `Resolver::nominal`). The two class markers keep the
                // enumeration itself, since their atoms are fixed.
                parts.push(if is_class_marker(node) {
                    Concept::Nominals(members)
                } else {
                    Concept::Pos(node.to_owned())
                });
                continue;
            }
            let concepts = members
                .iter()
                .map(|member| {
                    let (concept, proof) = self.expand(member, depth + 1, expansion);
                    support.extend(&proof);
                    concept
                })
                .collect();
            parts.push(if predicate == OWL_UNION_OF {
                disjunction(concepts)
            } else {
                conjunction(concepts)
            });
        }
        if parts.is_empty() {
            return (vec![Concept::Pos(node.to_owned())], Support::default());
        }
        (parts, support)
    }

    /// The enumerated individuals of a nominal owner, with the support of its definition,
    /// when the owner is an ordinary class with a complete resource-valued `owl:oneOf` list.
    /// An intrinsic datatype has a fixed value space, like `owl:Thing` and `owl:Nothing`,
    /// so an enumeration on one is never admitted.
    ///
    /// Such an owner resolves to its own atom `C`, and the class model gives the atom the
    /// set-equality `C ≡ {m1, …, mn}`: `C` has the told subsumer `{m1, …, mn}`, so every
    /// element labelled `C` is identified with an enumerated individual, and every
    /// enumerated individual is an inhabitant labelled with the owner's full definition.
    fn nominal(&self, owner: &str) -> Option<(Vec<String>, Support)> {
        let head = self.w.one_of.get(owner)?;
        if is_class_marker(owner) || crate::reason::value::NativeValues::is_named_datatype(owner) {
            return None;
        }
        let raw = self.w.lists.get(head)?;
        let list = self.w.list_premises.get(head)?;
        if raw.iter().any(|term| resource_key(term).is_none()) {
            return None;
        }
        Some((
            self.list_resources(head),
            self.w.support(owner, OWL_ONE_OF, head).merge(list),
        ))
    }

    /// How many class definitions (`owl:complementOf`, `owl:intersectionOf`, `owl:unionOf`,
    /// `owl:oneOf`) `node` has.
    fn definition_count(&self, node: &str) -> usize {
        [
            self.w.complement_of.contains_key(node),
            self.w.intersection_of.contains_key(node),
            self.w.union_of.contains_key(node),
            self.w.one_of.contains_key(node),
        ]
        .into_iter()
        .filter(|present| *present)
        .count()
    }

    /// True when the label `Pos(node)` carries the meaning of `node`: a named class with no
    /// definition, or a well-formed nominal owner. Any other expression is resolved
    /// wherever it occurs and never appears as a label, so an axiom keyed on it must hold
    /// as a general axiom instead.
    fn labels_itself(&self, node: &str) -> bool {
        !self.is_expression(node) || self.nominal(node).is_some()
    }
}

/// `owl:Thing` and `owl:Nothing` have fixed interpretations, so neither is a free atom.
fn is_class_marker(node: &str) -> bool {
    matches!(node, OWL_THING | OWL_NOTHING)
}

// ── The bounded tableau ──────────────────────────────────────────────────────────

type Labels = BTreeMap<Concept, Support>;

/// A branch owns the edits needed to restore its parent tableau.
enum Undo {
    Individual(String),
    Merge(String, Labels),
    Label(String, Concept, Option<Support>),
}

#[derive(Default)]
struct State {
    parent: BTreeMap<String, String>,
    parent_support: BTreeMap<String, Support>,
    labels: BTreeMap<String, Labels>,
    trail: Option<Vec<Undo>>,
}

#[derive(Clone)]
enum Action {
    Add(String, Concept, Support),
    Merge(String, String, Support),
}

impl Action {
    fn assumption(&self) -> RefutationAssumption {
        match self {
            Self::Add(subject, expression, _) => RefutationAssumption::Membership {
                subject: subject.clone(),
                expression: expression.clone(),
            },
            Self::Merge(subject, member, _) => RefutationAssumption::Equality {
                subject: subject.clone(),
                member: member.clone(),
            },
        }
    }
}

struct Choice {
    support: Support,
    alternatives: Vec<Action>,
}

enum Saturation {
    Closed(RefutationProof),
    Open,
    Branch(Choice),
    Bound,
}

enum SearchResult {
    Sat,
    Unsat(RefutationProof),
    Bound(SearchBound),
}

/// Periodic observations of search work, independent of the reasoning allowance.
struct SearchProgress<'a> {
    world: &'a str,
    domain: &'static str,
    last_report: crate::timing::Instant,
    alternatives: u64,
    saturation_rounds: u64,
}

impl<'a> SearchProgress<'a> {
    fn new(world: &'a str, domain: &'static str) -> Self {
        Self {
            world,
            domain,
            last_report: crate::timing::Instant::now(),
            alternatives: 0,
            saturation_rounds: 0,
        }
    }

    fn saturation_round(&mut self, depth: u32) {
        self.saturation_rounds = self.saturation_rounds.saturating_add(1);
        if self.saturation_rounds.is_multiple_of(1024)
            && self.last_report.elapsed() >= std::time::Duration::from_secs(15)
        {
            tracing::info!(
                target: "pipeline_reasoning_detail",
                world = self.world,
                domain = self.domain,
                phase = "search-native-class-tableau",
                event = "progress",
                depth,
                alternatives = self.alternatives,
                saturation_rounds = self.saturation_rounds,
                "native class analysis progress",
            );
            self.last_report = crate::timing::Instant::now();
        }
    }
}

#[derive(Clone, Copy)]
enum SearchBound {
    Steps,
    Depth,
    NonProgress,
}
impl SearchBound {
    fn detail(self) -> String {
        match self {
            Self::Steps => "class search exhausted its shared analysis allowance".to_owned(),
            Self::Depth => format!("class search reached its recursion ceiling of {SEARCH_DEPTH}"),
            Self::NonProgress => {
                "class source choice requires an unsupported recursive model completion".to_owned()
            }
        }
    }
}

impl State {
    fn checkpoint(&mut self) -> usize {
        self.trail.get_or_insert_with(Vec::new).len()
    }

    fn restore(&mut self, checkpoint: usize) {
        let trail = self.trail.as_mut().expect("a branch records its changes");
        while trail.len() > checkpoint {
            match trail.pop().expect("the trail extends past the checkpoint") {
                Undo::Individual(name) => {
                    self.parent.remove(&name);
                    self.labels.remove(&name);
                }
                Undo::Merge(child, labels) => {
                    self.parent.insert(child.clone(), child.clone());
                    self.parent_support.remove(&child);
                    self.labels.insert(child, labels);
                }
                Undo::Label(root, concept, prior) => {
                    let labels = self
                        .labels
                        .get_mut(&root)
                        .expect("merges unwind in reverse order");
                    if let Some(support) = prior {
                        labels.insert(concept, support);
                    } else {
                        labels.remove(&concept);
                    }
                }
            }
        }
    }

    fn make(&mut self, individual: &str) {
        if self.parent.contains_key(individual) {
            return;
        }
        if let Some(trail) = &mut self.trail {
            trail.push(Undo::Individual(individual.to_owned()));
        }
        self.parent
            .insert(individual.to_owned(), individual.to_owned());
        self.labels.insert(individual.to_owned(), Labels::new());
    }

    fn insert_label(&mut self, root: &str, concept: Concept, support: Support) -> bool {
        let labels = self
            .labels
            .get_mut(root)
            .expect("every root owns its labels");
        let prior = labels.get(&concept);
        if prior.is_some_and(|current| *current <= support) {
            return false;
        }
        if let Some(trail) = &mut self.trail {
            trail.push(Undo::Label(
                root.to_owned(),
                concept.clone(),
                prior.cloned(),
            ));
        }
        labels.insert(concept, support).is_none()
    }

    // Keep the union forest's supporting edges. Path compression without carrying
    // their proof would destroy the source of a nominal/equality contradiction.
    fn find(&mut self, individual: &str) -> String {
        self.make(individual);
        self.root(individual).to_owned()
    }

    fn root<'a>(&'a self, mut individual: &'a str) -> &'a str {
        while let Some(parent) = self.parent.get(individual) {
            if parent == individual {
                break;
            }
            individual = parent;
        }
        individual
    }

    fn equality_support(&self, individual: &str) -> Support {
        let mut support = Support::default();
        let mut node = individual;
        while let Some(parent) = self.parent.get(node) {
            if parent == node {
                break;
            }
            support.extend(
                self.parent_support
                    .get(node)
                    .expect("every merge retains its support"),
            );
            node = parent;
        }
        support
    }

    fn union(&mut self, left: &str, right: &str, support: &Support) -> bool {
        let a = self.find(left);
        let b = self.find(right);
        if a == b {
            return false;
        }
        let support = support
            .merge(&self.equality_support(left))
            .merge(&self.equality_support(right));
        let (root, child) = if a <= b { (a, b) } else { (b, a) };
        let moved = self
            .labels
            .remove(&child)
            .expect("a merged root owns its labels");
        self.parent.insert(child.clone(), root.clone());
        self.parent_support.insert(child.clone(), support.clone());
        for (concept, prior) in &moved {
            self.insert_label(&root, concept.clone(), prior.merge(&support));
        }
        if let Some(trail) = &mut self.trail {
            trail.push(Undo::Merge(child, moved));
        }
        true
    }

    fn conflict(
        &mut self,
        individual: &str,
        kind: RefutationClash,
        mut support: Support,
    ) -> RefutationProof {
        let root = self.find(individual);
        let names: Vec<_> = self.parent.keys().cloned().collect();
        let subjects = names
            .into_iter()
            .filter(|name| self.find(name) == root)
            .collect::<BTreeSet<_>>();
        for subject in &subjects {
            support.extend(&self.equality_support(subject));
        }
        RefutationProof::Conflict {
            kind,
            subjects,
            premises: support.rows(),
            support: support.native(),
        }
    }

    fn current_conflict(&mut self, root: &str) -> Option<RefutationProof> {
        let labels = self.labels_of(root);
        for (concept, support) in labels {
            if let Concept::Pos(class) = concept
                && let Some(opposed) = labels.get(&Concept::Neg(class.clone()))
            {
                let kind = RefutationClash::OpposedClass(class.clone());
                let support = support.merge(opposed);
                return Some(self.conflict(root, kind, support));
            }
        }
        None
    }

    fn add(
        &mut self,
        individual: &str,
        concept: Concept,
        support: &Support,
        budget: &mut u64,
    ) -> Result<bool, RefutationProof> {
        *budget = budget.saturating_sub(1);
        if *budget == 0 {
            return Ok(false);
        }
        let root = self.find(individual);
        let support = support.merge(&self.equality_support(individual));
        match concept {
            Concept::Top | Concept::Blocked => Ok(false),
            Concept::Bottom => Err(self.conflict(&root, RefutationClash::Bottom, support)),
            Concept::And(concepts) => {
                let mut changed = false;
                for concept in concepts {
                    changed |= self.add(&root, concept, &support.clone(), budget)?;
                }
                Ok(changed)
            }
            other => {
                let opposite = match &other {
                    Concept::Pos(class) => Some((class, Concept::Neg(class.clone()))),
                    Concept::Neg(class) => Some((class, Concept::Pos(class.clone()))),
                    _ => None,
                };
                if let Some((class, opposite)) = opposite
                    && let Some(prior) = self.labels_of(&root).get(&opposite)
                {
                    let kind = RefutationClash::OpposedClass(class.clone());
                    let support = support.merge(prior);
                    return Err(self.conflict(&root, kind, support));
                }
                Ok(self.insert_label(&root, other, support))
            }
        }
    }

    fn labels_of(&self, root: &str) -> &Labels {
        self.labels.get(root).expect("every root owns its labels")
    }

    /// Check one simultaneous interpretation of the saturated tableau. Positive
    /// names hold at their labelled roots, and every admitted concept is then
    /// evaluated in that same interpretation.
    fn has_candidate_model(&self, budget: &mut u64) -> Result<bool, SearchBound> {
        for (root, labels) in &self.labels {
            for concept in labels.keys() {
                if !self.candidate_satisfies(root, labels, concept, budget)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn candidate_satisfies(
        &self,
        root: &str,
        labels: &Labels,
        concept: &Concept,
        budget: &mut u64,
    ) -> Result<bool, SearchBound> {
        charge_candidate_step(budget)?;
        Ok(match concept {
            Concept::Top => true,
            Concept::Bottom | Concept::Blocked => false,
            Concept::Pos(_) => labels.contains_key(concept),
            Concept::Neg(name) => !labels.contains_key(&Concept::Pos(name.clone())),
            Concept::And(conjuncts) => {
                for conjunct in conjuncts {
                    if !self.candidate_satisfies(root, labels, conjunct, budget)? {
                        return Ok(false);
                    }
                }
                true
            }
            Concept::Or(disjuncts) => {
                for disjunct in disjuncts {
                    if self.candidate_satisfies(root, labels, disjunct, budget)? {
                        return Ok(true);
                    }
                }
                false
            }
            Concept::Nominals(members) => {
                for member in members {
                    charge_candidate_step(budget)?;
                    if self.root(member) == root {
                        return Ok(true);
                    }
                }
                false
            }
        })
    }
}

fn charge_candidate_step(budget: &mut u64) -> Result<(), SearchBound> {
    let Some(remaining) = budget.checked_sub(1) else {
        return Err(SearchBound::Steps);
    };
    *budget = remaining;
    Ok(())
}

/// True when the labels already hold `disjunct`. A conjunction is never a label itself (`add`
/// spreads it into its conjuncts), so it holds when every conjunct does; a disjunction holds
/// when it is a label or one of its disjuncts holds.
fn disjunct_satisfied(labels: &BTreeMap<Concept, Support>, disjunct: &Concept) -> bool {
    match disjunct {
        Concept::Top => true,
        Concept::And(conjuncts) => conjuncts
            .iter()
            .all(|conjunct| disjunct_satisfied(labels, conjunct)),
        Concept::Or(disjuncts) => {
            labels.contains_key(disjunct)
                || disjuncts
                    .iter()
                    .any(|inner| disjunct_satisfied(labels, inner))
        }
        _ => labels.contains_key(disjunct),
    }
}

fn disjunct_refutation(labels: &BTreeMap<Concept, Support>, disjunct: &Concept) -> Option<Support> {
    match disjunct {
        Concept::Bottom => Some(Support::default()),
        Concept::Pos(class) => labels.get(&Concept::Neg(class.clone())).cloned(),
        Concept::Neg(class) => labels.get(&Concept::Pos(class.clone())).cloned(),
        _ => None,
    }
}

fn live_disjuncts(
    labels: &BTreeMap<Concept, Support>,
    disjuncts: &[Concept],
    source: &Support,
) -> (Vec<Concept>, Support) {
    let mut support = source.clone();
    let live = disjuncts
        .iter()
        .filter_map(|disjunct| {
            if let Some(proof) = disjunct_refutation(labels, disjunct) {
                support.extend(&proof);
                None
            } else {
                Some(disjunct.clone())
            }
        })
        .collect();
    (live, support)
}

fn distinct_roots(state: &mut State) -> Vec<String> {
    let keys = state.parent.keys().cloned().collect::<Vec<_>>();
    keys.iter()
        .map(|key| state.find(key))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn identity_conflict(state: &mut State, ctx: &Ctx) -> Option<RefutationProof> {
    for (a, b, support) in &ctx.different {
        if state.find(a) == state.find(b) {
            let support = support
                .merge(&state.equality_support(a))
                .merge(&state.equality_support(b));
            return Some(state.conflict(a, RefutationClash::EqualityDistinctness, support));
        }
    }
    None
}

fn saturate(
    state: &mut State,
    ctx: &Ctx,
    budget: &mut u64,
    depth: u32,
    progress: &mut SearchProgress<'_>,
) -> Saturation {
    let mut dirty: BTreeSet<_> = distinct_roots(state).into_iter().collect();
    while let Some(first) = dirty.pop_first() {
        if *budget == 0 {
            return Saturation::Bound;
        }
        let mut root = state.find(&first);
        loop {
            if *budget == 0 {
                return Saturation::Bound;
            }
            progress.saturation_round(depth);
            if let Some(proof) = state.current_conflict(&root) {
                return Saturation::Closed(proof);
            }
            let mut local_changed = false;
            let mut merged = false;
            // Retain this round's work while rules update the live labels.
            let current = state.labels_of(&root).clone();
            for (concept, support) in &current {
                match concept {
                    Concept::Pos(name) => {
                        if let Some(subsumers) = ctx.subsumers.get(name) {
                            for (sub, definition) in subsumers {
                                match state.add(
                                    &root,
                                    sub.clone(),
                                    &support.merge(definition),
                                    budget,
                                ) {
                                    Ok(changed) => local_changed |= changed,
                                    Err(proof) => return Saturation::Closed(proof),
                                }
                            }
                        }
                    }
                    Concept::And(concepts) => {
                        for concept in concepts {
                            match state.add(&root, concept.clone(), &support.clone(), budget) {
                                Ok(changed) => local_changed |= changed,
                                Err(proof) => return Saturation::Closed(proof),
                            }
                        }
                    }
                    Concept::Nominals(members) => {
                        let root_of = state.find(&root);
                        if members.iter().any(|member| state.find(member) == root_of) {
                            continue;
                        }
                        if members.is_empty() {
                            return Saturation::Closed(state.conflict(
                                &root,
                                RefutationClash::EmptyEnumeration,
                                support.clone(),
                            ));
                        }
                        if members.len() == 1
                            && state.union(&root_of, &members[0], &support.clone())
                        {
                            merged = true;
                            break;
                        }
                    }
                    Concept::Or(disjuncts) => {
                        let labels = state.labels_of(&root);
                        if disjuncts
                            .iter()
                            .any(|disjunct| disjunct_satisfied(labels, disjunct))
                        {
                            continue;
                        }
                        let (live, proof) = live_disjuncts(labels, disjuncts, support);
                        if live.is_empty() {
                            return Saturation::Closed(state.conflict(
                                &root,
                                RefutationClash::ExhaustedDisjunction,
                                proof,
                            ));
                        }
                        if live.len() == 1 {
                            match state.add(&root, live[0].clone(), &proof, budget) {
                                Ok(changed) => local_changed |= changed,
                                Err(proof) => return Saturation::Closed(proof),
                            }
                        }
                    }
                    Concept::Top | Concept::Bottom | Concept::Neg(_) | Concept::Blocked => {}
                }
            }
            if merged {
                if let Some(proof) = identity_conflict(state, ctx) {
                    return Saturation::Closed(proof);
                }
                dirty = distinct_roots(state).into_iter().collect();
                root = state.find(&first);
                dirty.remove(&root);
                continue;
            }
            if !local_changed {
                break;
            }
        }
    }
    if let Some(proof) = identity_conflict(state, ctx) {
        return Saturation::Closed(proof);
    }
    let roots = distinct_roots(state);
    pick_branch(state, &roots).map_or(Saturation::Open, Saturation::Branch)
}

fn pick_branch(state: &State, roots: &[String]) -> Option<Choice> {
    for root in roots {
        let labels = state.labels_of(root);
        for (concept, support) in labels {
            if let Concept::Or(disjuncts) = concept {
                if disjuncts
                    .iter()
                    .any(|disjunct| disjunct_satisfied(labels, disjunct))
                {
                    continue;
                }
                let (live, proof) = live_disjuncts(labels, disjuncts, support);
                if live.len() >= 2 {
                    return Some(Choice {
                        support: proof.clone(),
                        alternatives: live
                            .into_iter()
                            .map(|disjunct| Action::Add(root.clone(), disjunct, proof.clone()))
                            .collect(),
                    });
                }
            }
        }
    }
    for root in roots {
        let labels = state.labels_of(root);
        for (concept, support) in labels {
            if let Concept::Nominals(members) = concept {
                if members.iter().any(|member| state.root(member) == root) {
                    continue;
                }
                if members.len() >= 2 {
                    return Some(Choice {
                        support: support.clone(),
                        alternatives: members
                            .iter()
                            .map(|member| {
                                Action::Merge(root.clone(), member.clone(), support.clone())
                            })
                            .collect(),
                    });
                }
            }
        }
    }
    None
}

fn search(
    state: &mut State,
    ctx: &Ctx,
    budget: &mut u64,
    depth: u32,
    progress: &mut SearchProgress<'_>,
) -> SearchResult {
    if *budget == 0 {
        return SearchResult::Bound(SearchBound::Steps);
    }
    if depth >= SEARCH_DEPTH {
        return SearchResult::Bound(SearchBound::Depth);
    }
    match saturate(state, ctx, budget, depth, progress) {
        Saturation::Closed(proof) => SearchResult::Unsat(proof),
        Saturation::Open => SearchResult::Sat,
        Saturation::Bound => SearchResult::Bound(SearchBound::Steps),
        Saturation::Branch(choice) => {
            match state.has_candidate_model(budget) {
                Ok(true) => return SearchResult::Sat,
                Ok(false) => {}
                Err(bound) => return SearchResult::Bound(bound),
            }
            let alternatives = choice.alternatives.iter().map(Action::assumption).collect();
            let mut branches = Vec::with_capacity(choice.alternatives.len());
            for action in choice.alternatives {
                *budget = budget.saturating_sub(1);
                if *budget == 0 {
                    return SearchResult::Bound(SearchBound::Steps);
                }
                progress.alternatives = progress.alternatives.saturating_add(1);
                let checkpoint = state.checkpoint();
                let assumption = action.assumption();
                let result = match action {
                    Action::Add(root, concept, support) => {
                        match state.add(&root, concept, &support, budget) {
                            Err(proof) => SearchResult::Unsat(proof),
                            // A non-progressing recursive source choice cannot certify either result.
                            Ok(false) => SearchResult::Bound(if *budget == 0 {
                                SearchBound::Steps
                            } else {
                                SearchBound::NonProgress
                            }),
                            Ok(true) => search(state, ctx, budget, depth + 1, progress),
                        }
                    }
                    Action::Merge(root, member, support) => {
                        state.union(&root, &member, &support);
                        search(state, ctx, budget, depth + 1, progress)
                    }
                };
                state.restore(checkpoint);
                match result {
                    SearchResult::Sat => return SearchResult::Sat,
                    SearchResult::Bound(bound) => return SearchResult::Bound(bound),
                    SearchResult::Unsat(proof) => {
                        branches.push(RefutationBranch { assumption, proof })
                    }
                }
            }
            SearchResult::Unsat(RefutationProof::Cases {
                choice: choice.support.rows(),
                support: choice.support.native(),
                alternatives,
                branches,
            })
        }
    }
}

#[cfg(test)]
use purrdf::RdfDataset;

#[cfg(test)]
mod scope_tests;

#[cfg(test)]
mod logic_lists_tests;

#[path = "casesplit.tests.rs"]
#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "casesplit_test_support.rs"]
mod test_support;
#[cfg(test)]
pub(crate) use test_support::{decide, decides};
