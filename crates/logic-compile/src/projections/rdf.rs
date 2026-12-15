// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! RDF-isomorphic projection back-ends: OWL-DL, OWL-EL, gUFO, canonical-RDF12.
//!
//! These build a wasm-clean triple set ([`RdfDatasetBuilder`]) and serialize to
//! Turtle through the native codec.  The conformance goldens compare these targets
//! by **graph isomorphism** (not bytes), so the serialization need only reproduce
//! the same triples.  This is the single source of truth for these projections.

use crate::ir::AtomicTerm;

use std::collections::HashSet;

use purrdf::{RdfDatasetBuilder, RdfLiteral, SerializeGraph, serialize_dataset};
use purrdf_hash::fixed::FixedState;

use std::collections::{BTreeMap, BTreeSet};

use super::super::graphutil::sha256_12;
use super::super::ir::{Formula, LogicAxiom, LogicModality, LogicProgram, NodeKind, Term};
use super::super::restriction;
use super::{
    GMEOW_NS, LOGIC_NS, OWL_NS, ProjectionResult, RDF_TYPE, RDFS_NS, XSD_NS, assert_no_overclaim,
    contract_drop_notes, generated_banner, is_modal_or_scoped, target_meta,
};

const GUFO_NS: &str = "http://purl.org/nemo/gufo#";

fn rdfs(local: &str) -> String {
    format!("{RDFS_NS}{local}")
}
fn owl(local: &str) -> String {
    format!("{OWL_NS}{local}")
}
fn logic(local: &str) -> String {
    format!("{LOGIC_NS}{local}")
}

/// Lower only the canonical top and bottom classes at an OWL class position.
/// The same IRIs in individual, property, annotation or data roles retain their identity.
#[must_use]
pub fn owl_class_iri(iri: &str) -> &str {
    match iri {
        gmeow_ns::LOGIC_THING | gmeow_ns::LOGIC_NOTHING => gmeow_ns::to_owl_view(iri),
        _ => iri,
    }
}

fn emit_owl_class_object(
    g: &mut TripleSink,
    subject: &str,
    predicate: &str,
    object: &AtomicTerm,
) -> gmeow_errors::Result<()> {
    match object {
        AtomicTerm::Iri(iri) => g.add_iri(subject, predicate, owl_class_iri(iri)),
        _ => g.add_atomic(subject, predicate, object),
    }
}

/// Structural property edges keep their endpoints; class relations lower both
/// endpoints, while domain/range lower only their class-valued object.
fn emit_owl_structural_edge(
    g: &mut TripleSink,
    subject: &str,
    source_predicate: &str,
    target_predicate: &str,
    object: &AtomicTerm,
) -> gmeow_errors::Result<()> {
    match source_predicate.strip_prefix(LOGIC_NS) {
        Some("subClassOf" | "equivalentClass" | "disjointWith") => {
            emit_owl_class_object(g, owl_class_iri(subject), target_predicate, object)
        }
        Some("domain" | "range") => emit_owl_class_object(g, subject, target_predicate, object),
        _ => g.add_atomic(subject, target_predicate, object),
    }
}

/// Resolve a facet *value* to its emitted IRI. The open facet-value vocabulary
/// admits values that are already full custom IRIs (not under the
/// `logic:` namespace); these must be emitted verbatim, not re-prefixed (which
/// would yield a corrupt `…/logic/https://…`). A bare local name is prefixed under
/// the `logic:` namespace. This is symmetric with the front-end storage convention
/// (`strip_prefix(LOGIC_NAMESPACE).unwrap_or(full_iri)`), so a custom IRI
/// round-trips identically.
fn facet_value_iri(value: &str) -> String {
    if value.starts_with("http://") || value.starts_with("https://") {
        value.to_owned()
    } else {
        logic(value)
    }
}

// --------------------------------------------------------------------------- //
// Projection-side mapping tables (the authoritative logic: → OWL/gUFO maps)
// --------------------------------------------------------------------------- //

/// Map a canonical sort to the local name of its gUFO type.
fn gufo_for_sort(obj: &str) -> Option<&'static str> {
    let local = obj.strip_prefix(LOGIC_NS)?;
    Some(match local {
        "Kind" => "Kind",
        "SubKind" => "SubKind",
        "Phase" => "Phase",
        "Role" => "Role",
        "Category" => "Category",
        "Mixin" => "Mixin",
        "RoleMixin" => "RoleMixin",
        "PhaseMixin" => "PhaseMixin",
        "Relator" => "Relator",
        "Event" => "EventType",
        "Situation" => "SituationType",
        "Individual" => "Individual",
        "ConcreteIndividual" => "ConcreteIndividual",
        "AbstractIndividual" => "AbstractIndividual",
        "Endurant" => "Endurant",
        "Participation" => "Participation",
        "Object" => "Object",
        "Aspect" => "Aspect",
        "Quality" => "Quality",
        "QualityValue" => "QualityValue",
        "Collection" => "Collection",
        "FixedCollection" => "FixedCollection",
        "VariableCollection" => "VariableCollection",
        "Quantity" => "Quantity",
        "FunctionalComplex" => "FunctionalComplex",
        "Type" => "Type",
        "EndurantType" => "EndurantType",
        "RelationshipType" => "RelationshipType",
        "MaterialRelationshipType" => "MaterialRelationshipType",
        "ComparativeRelationshipType" => "ComparativeRelationshipType",
        "AbstractIndividualType" => "AbstractIndividualType",
        "ConcreteIndividualType" => "ConcreteIndividualType",
        "Sortal" => "Sortal",
        "NonSortal" => "NonSortal",
        "RigidType" => "RigidType",
        "AntiRigidType" => "AntiRigidType",
        "SemiRigidType" => "SemiRigidType",
        "NonRigidType" => "NonRigidType",
        _ => return None,
    })
}

fn asserted_classes(program: &LogicProgram) -> HashSet<&str, FixedState> {
    program
        .axioms
        .iter()
        .filter(|axiom| {
            axiom.predicate == RDF_TYPE
                && axiom.obj.as_iri() == Some(gmeow_ns::LOGIC_CLASS)
                && axiom.node_kind != NodeKind::Annotation
                && !axiom.negated
                && !is_modal_or_scoped(axiom)
        })
        .map(|axiom| axiom.subject.as_str())
        .collect()
}

/// Select the gUFO type and whether the canonical typing gives the subject a
/// class role. Instance membership can coexist with a separate class declaration.
fn gufo_subject_role(sort: &str, class_declared: bool) -> (&str, bool) {
    match sort {
        "EventType" if !class_declared => ("Event", false),
        "SituationType" if !class_declared => ("Situation", false),
        "Kind"
        | "SubKind"
        | "Phase"
        | "Role"
        | "Category"
        | "Mixin"
        | "RoleMixin"
        | "PhaseMixin"
        | "EndurantType"
        | "AbstractIndividualType"
        | "ConcreteIndividualType"
        | "Sortal"
        | "NonSortal"
        | "RigidType"
        | "AntiRigidType"
        | "SemiRigidType"
        | "NonRigidType" => (sort, true),
        _ => (sort, class_declared),
    }
}

fn admit_gufo_typing(
    axiom: &LogicAxiom,
    drops: &mut Vec<String>,
    attributed: &mut BTreeMap<String, String>,
) -> bool {
    if !axiom.negated && !is_modal_or_scoped(axiom) {
        return true;
    }
    let note = format!(
        "contextual or negated typing on <{}> is outside the flat gUFO projection",
        axiom.subject
    );
    if let Some(source) = super::gmeow_term(&axiom.subject) {
        attributed.insert(note.clone(), source);
    }
    drops.push(note);
    false
}

fn emit_owl_gufo_type(
    sink: &mut TripleSink,
    subject: &str,
    gufo_type: &str,
    declared_classes: &HashSet<&str, FixedState>,
) -> gmeow_errors::Result<()> {
    let (local, is_class) = gufo_subject_role(gufo_type, declared_classes.contains(subject));
    let gufo_iri = format!("{GUFO_NS}{local}");
    if is_class {
        let class = owl_class_iri(subject);
        sink.add_iri(class, RDF_TYPE, &gufo_iri)?;
        return sink.add_iri(class, RDF_TYPE, &owl("Class"));
    }
    sink.add_iri(subject, RDF_TYPE, &gufo_iri)
}

/// logic: structural predicate IRI → OWL/RDFS predicate IRI.
fn owl_for_pred(pred: &str) -> Option<String> {
    let local = pred.strip_prefix(LOGIC_NS)?;
    Some(match local {
        "subClassOf" => rdfs("subClassOf"),
        "equivalentClass" => owl("equivalentClass"),
        "disjointWith" => owl("disjointWith"),
        "subPropertyOf" => rdfs("subPropertyOf"),
        "equivalentProperty" => owl("equivalentProperty"),
        "inverseOf" => owl("inverseOf"),
        "domain" => rdfs("domain"),
        "range" => rdfs("range"),
        _ => return None,
    })
}

/// logic: characteristic sort IRI → OWL characteristic-type IRI.
fn owl_for_char(obj: &str) -> Option<String> {
    let local = obj.strip_prefix(LOGIC_NS)?;
    Some(match local {
        "transitiveProperty" => owl("TransitiveProperty"),
        "symmetricProperty" => owl("SymmetricProperty"),
        "functionalProperty" => owl("FunctionalProperty"),
        "inverseFunctionalProperty" => owl("InverseFunctionalProperty"),
        "reflexiveProperty" => owl("ReflexiveProperty"),
        "asymmetricProperty" => owl("AsymmetricProperty"),
        "irreflexiveProperty" => owl("IrreflexiveProperty"),
        _ => return None,
    })
}

/// The characteristic sort local names an OWL grounding view re-emits from a canonical
/// `logic:PropertyCharacteristicAssertion` carrier. These are exactly the sorts that OWL 2 DL
/// admits on a GENERAL object property: `functionalProperty` and `inverseFunctionalProperty`
/// (single-carrier since the direct marker was retired at source), and `transitiveProperty` /
/// `symmetricProperty` (the marker was flipped to its `logic:` spelling but the canonical
/// carrier is the record). `asymmetricProperty` and `irreflexiveProperty` are DELIBERATELY
/// absent: OWL 2 DL forbids them on a non-simple property, so — exactly as `logic:properPartOf`
/// keeps only `owl:TransitiveProperty` (see the holon-loss note) — they stay `logic:`-only and
/// are never projected. `owl_for_char` maps each of these to its OWL characteristic class.
const DL_PROJECTABLE_CHARACTERISTIC_SORTS: [&str; 4] = [
    "functionalProperty",
    "inverseFunctionalProperty",
    "transitiveProperty",
    "symmetricProperty",
];

/// The object properties a `logic:PropertyCharacteristicAssertion` characterises with a
/// DL-PROJECTABLE sort, each paired with that sort's local name, joining `logic:characterizes ?P`
/// with `logic:characteristicSort logic:<sort>` on the record IRI. This central record is the
/// CANONICAL carrier of the characteristic; the `owl:{…}Property` rdf:type marker is its lossy
/// projection and is no longer an authored slice source. The OWL grounding view re-emits the
/// matching `owl:{…}Property` from this record (a valid lossy down-projection of the canonical
/// characteristic), so the characteristic survives the removal of the direct
/// `?P rdf:type owl:{…}Property` marker — exactly as each carrier record's prose promises, and
/// mirroring the direct-marker `owl_for_char` emission (the OWL type + `owl:ObjectProperty`).
/// The third field retains explicit datatype-property declarations, so functional
/// metadata fields do not become object properties at the OWL exit. Returned sorted.
fn dl_projectable_carrier_characteristics(
    program: &LogicProgram,
) -> std::collections::BTreeSet<(String, String, bool)> {
    let characterizes = logic("characterizes");
    let characteristic_sort = logic("characteristicSort");
    let mut rec_prop: BTreeMap<String, String> = BTreeMap::new();
    let mut rec_sort: BTreeMap<String, String> = BTreeMap::new();
    let datatype_property = logic("DatatypeProperty");
    let mut data_properties = BTreeSet::new();
    for ax in &program.axioms {
        let Some(object) = ax.obj.as_iri() else {
            continue;
        };
        if ax.predicate == RDF_TYPE && object == datatype_property {
            data_properties.insert(ax.subject.as_str());
        }
        if ax.predicate == characterizes {
            rec_prop.insert(ax.subject.clone(), object.to_owned());
        } else if ax.predicate == characteristic_sort
            && let Some(local) = object.strip_prefix(LOGIC_NS)
            && DL_PROJECTABLE_CHARACTERISTIC_SORTS.contains(&local)
        {
            rec_sort.insert(ax.subject.clone(), local.to_owned());
        }
    }
    rec_prop
        .iter()
        .filter_map(|(rec, prop)| {
            rec_sort.get(rec).map(|sort| {
                (
                    prop.clone(),
                    sort.clone(),
                    data_properties.contains(prop.as_str()),
                )
            })
        })
        .collect()
}

fn is_el_safe_pred(pred: &str) -> bool {
    matches!(
        pred.strip_prefix(LOGIC_NS),
        Some("subClassOf" | "equivalentClass" | "subPropertyOf" | "domain" | "range")
    )
}

fn is_el_safe_char(obj: &str) -> bool {
    obj.strip_prefix(LOGIC_NS) == Some("transitiveProperty")
}

/// Whether a lifted restriction constraint local name is expressible in OWL 2 EL.
/// `someValuesFrom` and `hasValue` are EL-safe; the remaining families
/// (`allValuesFrom`, cardinality, `oneOf`, …) are not and force the whole restriction
/// to drop from the EL projection.
fn is_el_safe_restriction_constraint(local: &str) -> bool {
    matches!(local, "someValuesFrom" | "hasValue")
}

// --------------------------------------------------------------------------- //
// Triple sink + deterministic Turtle serialization
// --------------------------------------------------------------------------- //

/// Accumulates triples (default graph) and serializes them to deterministic
/// Turtle. Predicates are IRIs; subjects preserve the compact IR's resource kind
/// (absolute IRI or canonical blank label); objects retain their native kind.
/// Variables travel only through the explicit reified formula/rule paths.
#[derive(Default)]
pub(crate) struct TripleSink {
    pub(super) builder: RdfDatasetBuilder,
}

impl TripleSink {
    fn intern_subject(&mut self, subject: &str) -> gmeow_errors::Result<purrdf::TermId> {
        if subject.starts_with('?') {
            return Err(super::overclaim(
                "logical variables require a reified projection path".into(),
            ));
        }
        Ok(if crate::ir::atomic::is_absolute_iri(subject) {
            self.builder.intern_iri(subject)?
        } else {
            self.builder.intern_blank(
                subject.trim_start_matches("_:"),
                purrdf::BlankScope::DEFAULT,
            )?
        })
    }

    pub(crate) fn add_iri(&mut self, s: &str, p: &str, o: &str) -> gmeow_errors::Result<()> {
        let s = self.intern_subject(s)?;
        let p = self.builder.intern_iri(p)?;
        let o = self.builder.intern_iri(o)?;
        Ok(self.builder.push_quad(s, p, o, None)?)
    }

    pub(crate) fn add_lit(
        &mut self,
        s: &str,
        p: &str,
        lit: RdfLiteral,
    ) -> gmeow_errors::Result<()> {
        let s = self.intern_subject(s)?;
        let p = self.builder.intern_iri(p)?;
        let o = self.builder.intern_literal(lit)?;
        Ok(self.builder.push_quad(s, p, o, None)?)
    }

    /// Emit the exact native object. Variables use the explicit reified rule path.
    fn add_atomic(&mut self, s: &str, p: &str, object: &AtomicTerm) -> gmeow_errors::Result<()> {
        let subject = self.intern_subject(s)?;
        let predicate = self.builder.intern_iri(p)?;
        let object = self.intern_atomic(object)?;
        Ok(self.builder.push_quad(subject, predicate, object, None)?)
    }

    fn intern_atomic(&mut self, object: &AtomicTerm) -> gmeow_errors::Result<purrdf::TermId> {
        Ok(match object {
            AtomicTerm::Var(value) => self.builder.intern_literal(RdfLiteral::simple(value)),
            AtomicTerm::Iri(value) => self.builder.intern_iri(value),
            AtomicTerm::Blank(value) => self
                .builder
                .intern_blank(value, purrdf::BlankScope::DEFAULT),
            AtomicTerm::Literal(value) => self.builder.intern_literal(value.clone()),
        }?)
    }

    /// Build a collection through its native home while retaining the supplied cell identities.
    fn add_list(
        &mut self,
        members: &[AtomicTerm],
        cells: &[String],
    ) -> gmeow_errors::Result<String> {
        if members.len() != cells.len() {
            return Err(super::overclaim(
                "one cell per list member is required".into(),
            ));
        }
        let vocab = purrdf_core::ListVocab {
            first: self.builder.intern_iri(crate::lists::RDF_FIRST)?,
            rest: self.builder.intern_iri(crate::lists::RDF_REST)?,
            nil: self.builder.intern_iri(crate::lists::RDF_NIL)?,
        };
        let cell_ids = cells
            .iter()
            .map(|cell| self.intern_subject(cell))
            .collect::<gmeow_errors::Result<Vec<_>>>()?;
        let values = members
            .iter()
            .map(|member| self.intern_atomic(member))
            .collect::<gmeow_errors::Result<Vec<_>>>()?;
        purrdf_core::collections::try_build_rdf_list(
            values,
            &vocab,
            |index| Ok(cell_ids[index]),
            |s, p, o| self.builder.push_quad(s, p, o, None),
        )?;
        Ok(cells
            .first()
            .cloned()
            .unwrap_or_else(|| crate::lists::RDF_NIL.to_owned()))
    }

    /// Carry the native annotation literal, including its authored carrier tag.
    pub(crate) fn add_annotation(&mut self, axiom: &LogicAxiom) -> gmeow_errors::Result<()> {
        debug_assert!(axiom.obj.is_literal(), "annotation must be literal-valued");
        self.add_atomic(&axiom.subject, &axiom.predicate, &axiom.obj)
    }

    /// Serialize to deterministic Turtle with a generated banner.
    ///
    /// # Errors
    /// Returns the original storage, codec or UTF-8 failure.
    pub(crate) fn serialize(self, banner: &str) -> gmeow_errors::Result<String> {
        let body = self.serialize_as("text/turtle")?;
        Ok(format!("{banner}{}\n", body.trim_end_matches('\n')))
    }

    /// Serialize the accumulated default graph without a generated banner.
    ///
    /// # Errors
    /// Returns the original storage, codec or UTF-8 failure.
    fn serialize_as(self, media_type: &str) -> gmeow_errors::Result<String> {
        let dataset = self.builder.freeze()?;
        let bytes = serialize_dataset(dataset.as_ref(), media_type, SerializeGraph::DefaultGraph)?;
        Ok(String::from_utf8(bytes)?)
    }
}

/// A typed RDF projection with its target judgment. The target's structural and
/// actual drops are owned by the caller's single [`crate::loss_ledger::LossLedger`],
/// exactly as for [`ProjectionResult`]. Keeping this dataset native does not
/// strengthen the preservation claim or discharge correspondence laws.
#[derive(Debug, Clone)]
pub struct RdfProjectionResult {
    /// Selected projection target.
    pub target: String,
    /// The admitted RDF projection, ready for another native stage.
    pub dataset: std::sync::Arc<purrdf::RdfDataset>,
    /// Declared preservation judgment checked against actual drops.
    pub preservation: super::PreservationKind,
    /// The target's declared complexity class.
    pub complexity: String,
    banner: String,
}

impl RdfProjectionResult {
    /// Metadata-only row for the shared projection report. The native dataset
    /// remains the content owner; the report never reads serialized payloads.
    #[must_use]
    pub fn report_row(&self) -> ProjectionResult {
        ProjectionResult {
            target: self.target.clone(),
            content: String::new(),
            is_rdf: true,
            preservation: self.preservation,
            complexity: self.complexity.clone(),
        }
    }

    /// Render the terminal Turtle artifact. Native consumers use `dataset`
    /// directly and never pay for serialization or a subsequent parse.
    ///
    /// # Errors
    /// Returns the original codec or UTF-8 failure.
    pub fn into_text(self) -> gmeow_errors::Result<ProjectionResult> {
        let bytes = serialize_dataset(&self.dataset, "text/turtle", SerializeGraph::DefaultGraph)?;
        let body = String::from_utf8(bytes)?;
        let content = format!("{}{}\n", self.banner, body.trim_end_matches('\n'));
        Ok(ProjectionResult {
            target: self.target,
            content,
            is_rdf: true,
            preservation: self.preservation,
            complexity: self.complexity,
        })
    }
}

/// Admit a typed RDF target after checking its actual residue. The caller interns
/// the drops once; neither native execution nor terminal serialization duplicates
/// or weakens that ledger.
fn rdf_result(
    target: &str,
    sink: TripleSink,
    banner_label: &str,
    actual_drops: &[String],
) -> gmeow_errors::Result<RdfProjectionResult> {
    let (kind, cx, _drops) = target_meta(target);
    let residue: Vec<&str> = actual_drops.iter().map(String::as_str).collect();
    assert_no_overclaim(target, kind, &residue).map_err(gmeow_errors::Diag::of_kind)?;
    let dataset = sink.builder.freeze()?;
    Ok(RdfProjectionResult {
        target: target.to_owned(),
        dataset,
        preservation: kind,
        complexity: cx.to_owned(),
        banner: generated_banner(banner_label),
    })
}

/// Intern a lossy RDF target's structural (from [`target_meta`]) + per-run `actual_drops`
/// into the single loss store, keyed by the target focus. `attributed` maps a drop note (by
/// its EXACT string — never scraped) to the DOCUMENTED gmeow: source term it concerns (e.g. a
/// rule-head predicate with no OWL form), so that drop lands on the term's per-term
/// projection-loss table; a note absent from the map stays whole-program.
fn intern_rdf_drops(
    loss: &mut crate::loss_ledger::LossLedger,
    target: &str,
    actual_drops: &[String],
    attributed: &std::collections::BTreeMap<String, String>,
) {
    let (kind, _, structural) = target_meta(target);
    let structural: Vec<String> = structural.into_iter().map(str::to_owned).collect();
    let drops: Vec<(String, Option<String>)> = actual_drops
        .iter()
        .map(|note| (note.clone(), attributed.get(note).cloned()))
        .collect();
    loss.record_projection_drops_attributed(target, kind, &structural, &drops);
}

// --------------------------------------------------------------------------- //
// Holon surface helper
// --------------------------------------------------------------------------- //

/// Emit the OWL skeleton for the holon vocabulary: class and property
/// declarations that survive the lossy OWL projection.  Called only when the
/// program actually uses `logic:properPartOf` (i.e. it has holon axioms).
///
/// Loss ledger rationale:
/// * `asymmetric` + `irreflexive` characteristics on `logic:properPartOf` are
///   not expressible in OWL 2 DL; only `owl:TransitiveProperty` survives.
/// * The five-place `logic:HolonicPosition` relation is projected as the unary
///   `logic:Holon` class; positional arity is dropped.
/// * `logic:WeakSupplementation` stays in the logic: layer; no OWL lowering.
fn emit_holon_surface(g: &mut TripleSink) -> gmeow_errors::Result<()> {
    // Classes
    for cls in &["Holon", "HolonicPosition", "Holarchy"] {
        g.add_iri(&logic(cls), RDF_TYPE, &owl("Class"))?;
    }
    // Object properties
    for prop in &[
        "properPartOf",
        "isHolon",
        "positionEntity",
        "positionHolarchy",
        "positionContext",
        "positionInterval",
        "positionPath",
    ] {
        g.add_iri(&logic(prop), RDF_TYPE, &owl("ObjectProperty"))?;
    }
    // properPartOf also gets TransitiveProperty (transitivity survives;
    // asymmetric + irreflexive are the documented loss).
    g.add_iri(&logic("properPartOf"), RDF_TYPE, &owl("TransitiveProperty"))?;
    // Datatype property
    g.add_iri(&logic("holonicLevel"), RDF_TYPE, &owl("DatatypeProperty"))?;
    Ok(())
}

// --------------------------------------------------------------------------- //
// Class-expression restrictions (owl:Restriction re-emission)
// --------------------------------------------------------------------------- //

/// A lifted restriction reconstructed from the flat `logic:` axiom set for OWL
/// re-emission.  The `node` is the skolem IRI (`logic:restriction/<hash>`) that serves
/// as the (non-blank) `owl:Restriction` node.
#[derive(Default)]
struct LiftedRestriction {
    on_property: Option<String>,
    /// Constraint local name and complete native filler/value, in axiom order.
    constraints: Vec<(String, AtomicTerm)>,
}

/// Collect every lifted restriction from the program's flat axioms, keyed by skolem
/// node IRI.  A node qualifies once it is typed `logic:Restriction` or carries
/// `logic:onProperty`; its constraints are the [`restriction::CONSTRAINT_LOCALS`]
/// predicates on it.  The `BTreeMap` gives a deterministic emission order.
fn collect_lifted_restrictions(program: &LogicProgram) -> BTreeMap<String, LiftedRestriction> {
    let restriction_ty = logic(restriction::RESTRICTION_CLASS_LOCAL);
    let on_property = logic(restriction::ON_PROPERTY_LOCAL);
    let mut out: BTreeMap<String, LiftedRestriction> = BTreeMap::new();
    for axiom in &program.axioms {
        let pred = axiom.predicate.as_str();
        if pred == RDF_TYPE && axiom.obj.as_iri() == Some(restriction_ty.as_str()) {
            out.entry(axiom.subject.clone()).or_default();
        } else if pred == on_property {
            out.entry(axiom.subject.clone()).or_default().on_property =
                axiom.obj.as_iri().map(str::to_owned);
        } else if let Some(local) = pred.strip_prefix(LOGIC_NS)
            && restriction::CONSTRAINT_LOCALS.contains(&local)
        {
            out.entry(axiom.subject.clone())
                .or_default()
                .constraints
                .push((local.to_owned(), axiom.obj.clone()));
        }
    }
    out
}

/// Emit the `owl:Restriction` graph for one lifted restriction (used by OWL 2 DL,
/// which expresses every restriction family).  The skolem `node` IRI is the restriction
/// node; the `C rdfs:subClassOf node` anchor is emitted by the main axiom loop from the
/// `logic:subClassOf` axiom.  A restriction missing `onProperty` or constraints is
/// structurally incomplete and is skipped (the lift never produces one).
fn emit_restriction(
    g: &mut TripleSink,
    node: &str,
    r: &LiftedRestriction,
) -> gmeow_errors::Result<()> {
    let Some(on_property) = &r.on_property else {
        return Ok(());
    };
    if r.constraints.is_empty() {
        return Ok(());
    }
    let node = owl_class_iri(node);
    g.add_iri(node, RDF_TYPE, &owl("Restriction"))?;
    g.add_iri(node, &owl(restriction::ON_PROPERTY_LOCAL), on_property)?;
    for (local, object) in &r.constraints {
        if matches!(
            local.as_str(),
            "cardinality"
                | "minCardinality"
                | "maxCardinality"
                | "qualifiedCardinality"
                | "minQualifiedCardinality"
                | "maxQualifiedCardinality"
        ) {
            let literal = owl_cardinality_literal(object).ok_or_else(|| super::overclaim(
                format!("OWL restriction <{node}> logic:{local} requires a non-negative integer count, found {}", object.key()),
            ))?;
            g.add_atomic(node, &owl(local), &AtomicTerm::Literal(literal))?;
        } else if matches!(
            local.as_str(),
            "someValuesFrom" | "allValuesFrom" | "onClass"
        ) {
            emit_owl_class_object(g, node, &owl(local), object)?;
        } else {
            g.add_atomic(node, &owl(local), object)?;
        }
    }
    Ok(())
}

/// The OWL RDF mapping requires xsd:nonNegativeInteger at this target boundary.
/// Preserve the authored value in the IR; validate its integer value with PurRDF.
/// Plain strings are the explicit lexical-count convention of logic cardinalities.
fn owl_cardinality_literal(object: &AtomicTerm) -> Option<RdfLiteral> {
    let literal = object.as_literal()?;
    if literal.language.is_some() || literal.direction.is_some() {
        return None;
    }
    let datatype = if literal.datatype_iri() == "http://www.w3.org/2001/XMLSchema#string" {
        purrdf::xsd::XsdDatatype::NonNegativeInteger
    } else {
        purrdf::xsd::XsdDatatype::from_iri(literal.datatype_iri())?
    };
    let purrdf::xsd::XsdValue::Integer { value, .. } =
        purrdf::xsd::parse(&literal.lexical_form, datatype).ok()?
    else {
        return None;
    };
    (value >= purrdf::xsd::exact::Integer::ZERO).then(|| {
        RdfLiteral::typed(
            value.to_string(),
            "http://www.w3.org/2001/XMLSchema#nonNegativeInteger",
        )
    })
}

/// The IR's list cells (`cell rdf:first member` / `cell rdf:rest next`, see
/// [`crate::lists`]), indexed once per projection.
struct ListCells<'a> {
    first: BTreeMap<&'a str, &'a AtomicTerm>,
    rest: BTreeMap<&'a str, &'a str>,
}

impl<'a> ListCells<'a> {
    fn of(program: &'a LogicProgram) -> Self {
        let mut first = BTreeMap::new();
        let mut rest = BTreeMap::new();
        for axiom in &program.axioms {
            match axiom.predicate.as_str() {
                crate::lists::RDF_FIRST => {
                    first.insert(axiom.subject.as_str(), &axiom.obj);
                }
                crate::lists::RDF_REST => {
                    if let Some(next) = axiom.obj.as_iri() {
                        rest.insert(axiom.subject.as_str(), next);
                    }
                }
                _ => {}
            }
        }
        Self { first, rest }
    }

    /// The `(cell, member)` chain from `head` to `rdf:nil`, or `None` when it is not a
    /// complete, finite, non-empty list (the frontend never emits one).
    fn walk(&self, head: &'a str) -> Option<Vec<(&'a str, &'a AtomicTerm)>> {
        use purrdf_core::SoleObject;
        let values = purrdf_core::walk_rdf_list(
            (head, None),
            Some((crate::lists::RDF_NIL, None)),
            |(cell, _)| {
                self.first.get(cell).map_or(SoleObject::None, |member| {
                    SoleObject::One((cell, Some(*member)))
                })
            },
            |(cell, _)| {
                self.rest
                    .get(cell)
                    .map_or(SoleObject::None, |next| SoleObject::One((*next, None)))
            },
        )
        .ok()?;
        let out: Vec<_> = values
            .into_iter()
            .map(|(cell, member)| {
                (
                    cell,
                    member.expect("the native first accessor returns a member"),
                )
            })
            .collect();
        (!out.is_empty()).then_some(out)
    }
}

/// Whether `axiom` is one `rdf:first` / `rdf:rest` field of an IR list cell.
fn is_list_cell_axiom(axiom: &LogicAxiom) -> bool {
    matches!(
        axiom.predicate.as_str(),
        crate::lists::RDF_FIRST | crate::lists::RDF_REST
    )
}

/// Emit a walked list verbatim under the IR's own cell IRIs, so every RDF projection
/// spells one list with the same cells.
fn emit_list_cells(g: &mut TripleSink, cells: &[(&str, &AtomicTerm)]) -> gmeow_errors::Result<()> {
    let names: Vec<_> = cells.iter().map(|(cell, _)| (*cell).to_owned()).collect();
    let members: Vec<_> = cells.iter().map(|(_, member)| (*member).clone()).collect();
    g.add_list(&members, &names)?;
    Ok(())
}

/// Class lists may share source cells with nominal lists. When a class member
/// changes spelling, give the OWL class view its own cells so oneOf stays intact.
fn emit_owl_class_cells(
    g: &mut TripleSink,
    owner: &str,
    constructor: &str,
    cells: &[(&str, &AtomicTerm)],
) -> gmeow_errors::Result<String> {
    let head = cells
        .first()
        .map_or(crate::lists::RDF_NIL, |(cell, _)| *cell);
    if !cells
        .iter()
        .any(|(_, member)| matches!(member, AtomicTerm::Iri(iri) if owl_class_iri(iri) != iri))
    {
        emit_list_cells(g, cells)?;
        return Ok(head.to_owned());
    }
    // Length framing distinguishes arbitrary owner/constructor/head identities,
    // including blank-node spellings, without using them as IRI path segments.
    let key = format!(
        "{}:{owner}{}:{constructor}{}:{head}",
        owner.len(),
        constructor.len(),
        head.len()
    );
    let base = format!("{GMEOW_NS}owl/class-list/{}", sha256_12(&key));
    let names: Vec<_> = (0..cells.len())
        .map(|index| crate::lists::cell_iri(&base, index))
        .collect();
    let members: Vec<_> = cells
        .iter()
        .map(|(_, member)| match member {
            AtomicTerm::Iri(iri) => AtomicTerm::Iri(owl_class_iri(iri).to_owned()),
            _ => (*member).clone(),
        })
        .collect();
    g.add_list(&members, &names)
}

/// The boolean / nominal class constructors a lifted anonymous class expression carries,
/// as `logic:` local names. `complementOf` takes a single operand; the rest take lists.
const CLASS_EXPRESSION_CONSTRUCTORS: [&str; 5] = [
    "oneOf",
    "unionOf",
    "intersectionOf",
    "disjointUnionOf",
    "complementOf",
];

/// One lifted anonymous class expression: a `logic:Enumeration` (`logic:enumeration/<hash>`)
/// or a skolemized boolean class expression (`logic:class-expression/<hash>`).
#[derive(Default)]
struct LiftedClassExpression<'a> {
    /// Explicit source kinds retained by anonymous-owner lifting. Both may be
    /// present in canonical RDF even though OWL DL cannot project that combination.
    class: bool,
    datatype: bool,
    /// `(constructor local name, operand or list head)`.
    edges: Vec<(&'a str, &'a AtomicTerm)>,
    /// Any further non-typing statement on the node (none is lifted today).
    other: Vec<&'a str>,
}

/// Collect every lifted anonymous expression, keyed by node IRI. Preserve explicit
/// datatype kind so its OWL view cannot be emitted as an object-class expression.
fn collect_lifted_class_expressions(
    program: &LogicProgram,
) -> BTreeMap<String, LiftedClassExpression<'_>> {
    let enumeration_ty = logic(restriction::ENUMERATION_CLASS_LOCAL);
    let class_ty = logic("Class");
    let mut out: BTreeMap<String, LiftedClassExpression<'_>> = BTreeMap::new();
    for axiom in &program.axioms {
        let typed_enumeration =
            axiom.predicate == RDF_TYPE && axiom.obj.as_iri() == Some(enumeration_ty.as_str());
        if typed_enumeration
            || axiom
                .subject
                .starts_with(crate::lists::CLASS_EXPRESSION_PREFIX)
        {
            out.entry(axiom.subject.clone()).or_default();
        }
    }
    for axiom in &program.axioms {
        let Some(expression) = out.get_mut(&axiom.subject) else {
            continue;
        };
        if axiom.predicate == RDF_TYPE {
            match axiom.obj.as_iri() {
                Some(kind) if kind == class_ty => expression.class = true,
                Some("http://www.w3.org/2000/01/rdf-schema#Datatype") => expression.datatype = true,
                _ => {}
            }
            continue;
        }
        match axiom
            .predicate
            .strip_prefix(LOGIC_NS)
            .filter(|local| CLASS_EXPRESSION_CONSTRUCTORS.contains(local))
        {
            Some(local) => expression.edges.push((local, &axiom.obj)),
            None => expression.other.push(axiom.predicate.as_str()),
        }
    }
    out
}

/// One constructor operand of a lifted class expression, validated for emission.
enum LoweredOperand<'a> {
    /// The walked `(cell, member)` chain of a list-valued constructor.
    List(Vec<(&'a str, &'a AtomicTerm)>),
    /// The single class operand of `complementOf`.
    Class(&'a AtomicTerm),
}

/// Define the canonical named datatype through an anonymous OWL data range.
/// Target-only expressions and collection cells use a separate blank scope from
/// the compact IR's source blanks; their labels encode the complete owner IRI.
/// The caller admits at least two operands, so the collection head exists.
fn emit_datatype_definition(
    g: &mut TripleSink,
    node: &str,
    constructor: &str,
    cells: &[(&str, &AtomicTerm)],
) -> gmeow_errors::Result<()> {
    let scope = purrdf::BlankScope(1);
    let label = purrdf_hash::hex::encode(node.as_bytes());
    let range = g.builder.intern_blank(&label, scope)?;
    let datatype = g.builder.intern_iri(&rdfs("Datatype"))?;
    let rdf_type = g.builder.intern_iri(RDF_TYPE)?;
    let named = g.builder.intern_iri(node)?;
    let equivalent = g.builder.intern_iri(&owl("equivalentClass"))?;
    g.builder.push_quad(named, rdf_type, datatype, None)?;
    g.builder.push_quad(range, rdf_type, datatype, None)?;
    g.builder.push_quad(named, equivalent, range, None)?;
    let vocab = purrdf_core::ListVocab {
        first: g.builder.intern_iri(crate::lists::RDF_FIRST)?,
        rest: g.builder.intern_iri(crate::lists::RDF_REST)?,
        nil: g.builder.intern_iri(crate::lists::RDF_NIL)?,
    };
    let cell_ids = (0..cells.len())
        .map(|index| {
            g.builder
                .intern_blank(&format!("{label}-cell-{index}"), scope)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let values = cells
        .iter()
        .map(|(_, member)| g.intern_atomic(member))
        .collect::<gmeow_errors::Result<Vec<_>>>()?;
    purrdf_core::collections::try_build_rdf_list(
        values,
        &vocab,
        |index| Ok(cell_ids[index]),
        |s, p, o| g.builder.push_quad(s, p, o, None),
    )?;
    let predicate = g.builder.intern_iri(&owl(constructor))?;
    g.builder.push_quad(range, predicate, cell_ids[0], None)?;
    Ok(())
}

/// Emit one lifted anonymous expression to OWL 2 DL with its retained class or
/// datatype kind, constructor edges and list cells. An expression OWL 2 DL cannot carry
/// faithfully here — an incomplete list, a literal (data) enumeration member, or any
/// unrecognized statement — is dropped whole and disclosed in `drops`. Returns whether the
/// expression was emitted.
fn emit_class_expression(
    g: &mut TripleSink,
    node: &str,
    expression: &LiftedClassExpression<'_>,
    lists: &ListCells<'_>,
    drops: &mut Vec<String>,
) -> gmeow_errors::Result<bool> {
    if expression.class && expression.datatype {
        drops.push(format!(
            "anonymous expression <{node}> is explicitly both logic:Class and rdfs:Datatype; \
             OWL DL cannot preserve both kinds, so the whole expression is dropped. \
             Inspect the canonical RDF and resolve the intended target kind"
        ));
        return Ok(false);
    }
    if let Some(predicate) = expression.other.first() {
        drops.push(format!(
            "class expression <{node}> carries <{predicate}>, which has no OWL DL class-\
             expression equivalent; dropped"
        ));
        return Ok(false);
    }
    if expression.edges.is_empty() {
        drops.push(format!(
            "class expression <{node}> has no constructor; dropped"
        ));
        return Ok(false);
    }
    if expression.datatype && expression.edges.len() != 1 {
        drops.push(format!(
            "datatype expression <{node}> needs exactly one OWL data-range constructor; dropped"
        ));
        return Ok(false);
    }
    let mut lowered: Vec<(&str, LoweredOperand<'_>)> = Vec::new();
    for (local, operand) in &expression.edges {
        if expression.datatype && !matches!(*local, "unionOf" | "intersectionOf") {
            drops.push(format!(
                "datatype expression <{node}> carries logic:{local}, which has no admitted \
                 OWL datatype constructor here; dropped"
            ));
            return Ok(false);
        }
        if *local == "complementOf" {
            if operand.as_iri().is_none() {
                drops.push(format!(
                    "owl:complementOf class expression <{node}> has a non-resource operand; \
                     dropped"
                ));
                return Ok(false);
            }
            lowered.push((local, LoweredOperand::Class(operand)));
            continue;
        }
        let Some(cells) = operand.as_iri().and_then(|head| lists.walk(head)) else {
            drops.push(format!(
                "owl:{local} class expression <{node}> has no complete member list; dropped"
            ));
            return Ok(false);
        };
        if cells.iter().any(|(_, member)| member.as_iri().is_none()) {
            drops.push(format!(
                "owl:{local} class expression <{node}> has a literal member, which is not an \
                 OWL class or individual; dropped"
            ));
            return Ok(false);
        }
        if expression.datatype && cells.len() < 2 {
            drops.push(format!(
                "datatype expression <{node}> needs at least two operands for owl:{local}; dropped"
            ));
            return Ok(false);
        }
        lowered.push((local, LoweredOperand::List(cells)));
    }
    if expression.datatype {
        let [(local, LoweredOperand::List(cells))] = lowered.as_slice() else {
            return Err(super::overclaim(
                "validated OWL datatype constructor requires one operand list".into(),
            ));
        };
        emit_datatype_definition(g, node, local, cells)?;
        return Ok(true);
    }
    let node = owl_class_iri(node);
    g.add_iri(node, RDF_TYPE, &owl("Class"))?;
    for (local, operand) in lowered {
        match operand {
            LoweredOperand::List(cells) => {
                let head = if local == "oneOf" {
                    emit_list_cells(g, &cells)?;
                    cells[0].0.to_owned()
                } else {
                    emit_owl_class_cells(g, node, local, &cells)?
                };
                g.add_iri(node, &owl(local), &head)?;
            }
            LoweredOperand::Class(class) => emit_owl_class_object(g, node, &owl(local), class)?,
        }
    }
    Ok(true)
}

// --------------------------------------------------------------------------- //
// Datatype restrictions (owl:withRestrictions dataranges)
// --------------------------------------------------------------------------- //

/// A lifted datatype restriction (datarange) reconstructed from the flat `logic:` axiom
/// set for OWL re-emission.  The `node` is the skolem IRI (`logic:datarange/<hash>`) that
/// serves as the (non-blank) `rdfs:Datatype` node.
#[derive(Default)]
struct LiftedDatarange {
    on_datatype: Option<String>,
    /// `(full xsd: facet IRI, facet value)`, sorted + deduped for a deterministic list.
    facets: Vec<(String, AtomicTerm)>,
}

/// Collect every lifted datarange from the program's flat axioms, keyed by skolem node
/// IRI.  A node qualifies once it is typed `logic:Datarange` or carries `logic:onDatatype`;
/// its facets are the `xsd:`-namespaced [`restriction::FACET_LOCALS`] predicates on it.
/// Each facet list is sorted + deduped locally so the emitted `owl:withRestrictions` list
/// is deterministic (the enumeration collector's discipline), and the `BTreeMap` gives a
/// deterministic emission order.
fn collect_lifted_dataranges(program: &LogicProgram) -> BTreeMap<String, LiftedDatarange> {
    let datarange_ty = logic(restriction::DATARANGE_CLASS_LOCAL);
    let on_datatype = logic(restriction::ON_DATATYPE_LOCAL);
    let mut out: BTreeMap<String, LiftedDatarange> = BTreeMap::new();
    for axiom in &program.axioms {
        let pred = axiom.predicate.as_str();
        if pred == RDF_TYPE && axiom.obj.as_iri() == Some(datarange_ty.as_str()) {
            out.entry(axiom.subject.clone()).or_default();
        } else if pred == on_datatype {
            out.entry(axiom.subject.clone()).or_default().on_datatype =
                axiom.obj.as_iri().map(str::to_owned);
        } else if let Some(local) = pred.strip_prefix(XSD_NS)
            && restriction::FACET_LOCALS.contains(&local)
        {
            out.entry(axiom.subject.clone())
                .or_default()
                .facets
                .push((pred.to_owned(), axiom.obj.clone()));
        }
    }
    for dr in out.values_mut() {
        dr.facets.sort();
        dr.facets.dedup();
    }
    out
}

/// Emit the `owl:withRestrictions` `rdf:List` for one datarange: each list element is a
/// facet node carrying its single `<facetIRI> <value>` triple (never a bare member).  The
/// facet-cell and list-cell IRIs are minted deterministically off `base` (never blank
/// nodes), adapting [`emit_class_list`].  Returns the list head IRI.
fn emit_facet_list(
    g: &mut TripleSink,
    base: &str,
    facets: &[(String, AtomicTerm)],
) -> gmeow_errors::Result<String> {
    for (i, (facet_iri, value)) in facets.iter().enumerate().rev() {
        let facet_node = format!("{base}/facet/{i:04}");
        g.add_atomic(&facet_node, facet_iri, value)?;
    }
    let members: Vec<_> = (0..facets.len())
        .map(|i| AtomicTerm::Iri(format!("{base}/facet/{i:04}")))
        .collect();
    let cells: Vec<_> = (0..facets.len())
        .map(|i| format!("{base}/cell/{i:04}"))
        .collect();
    g.add_list(&members, &cells)
}

/// Emit the `rdfs:Datatype` graph for one lifted datarange (used by OWL 2 DL, which
/// expresses datatype facets): the skolem `node` typed `rdfs:Datatype` with its
/// `owl:onDatatype` base and an `owl:withRestrictions` list of facet cells.  A datarange
/// missing `onDatatype` or facets is structurally incomplete and is skipped (the lift
/// never produces one).
fn emit_datarange(
    g: &mut TripleSink,
    node: &str,
    dr: &LiftedDatarange,
) -> gmeow_errors::Result<()> {
    let Some(on_datatype) = &dr.on_datatype else {
        return Ok(());
    };
    if dr.facets.is_empty() {
        return Ok(());
    }
    g.add_iri(node, RDF_TYPE, &rdfs("Datatype"))?;
    g.add_iri(node, &owl(restriction::ON_DATATYPE_LOCAL), on_datatype)?;
    let list_head = emit_facet_list(g, node, &dr.facets)?;
    g.add_iri(node, &owl(restriction::WITH_RESTRICTIONS_LOCAL), &list_head)?;
    Ok(())
}

// --------------------------------------------------------------------------- //
// OWL 2 DL
// --------------------------------------------------------------------------- //

/// Project to OWL 2 DL Turtle (`generated/owl/gmeow-dl.ttl`).
///
/// # Errors
/// Returns a typed preservation refusal or the original storage/codec failure.
pub fn project_owl_dl(
    program: &LogicProgram,
    loss: &mut crate::loss_ledger::LossLedger,
) -> gmeow_errors::Result<ProjectionResult> {
    project_owl_dl_dataset(program, loss).and_then(RdfProjectionResult::into_text)
}

/// Produce the native OWL DL projection through the same lowering and loss ledger.
///
/// # Errors
/// Returns a typed preservation refusal or the original storage/codec failure.
pub fn project_owl_dl_dataset(
    program: &LogicProgram,
    loss: &mut crate::loss_ledger::LossLedger,
) -> gmeow_errors::Result<RdfProjectionResult> {
    let mut g = TripleSink::default();
    let declared_classes = asserted_classes(program);
    let mut actual_drops: Vec<String> = Vec::new();
    // Per-drop attribution to a DOCUMENTED gmeow: source term (by exact note string).
    let mut attributed: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();

    g.add_iri(
        &format!("{GMEOW_NS}owl/gmeow-dl"),
        RDF_TYPE,
        &owl("Ontology"),
    )?;

    // Detect holon usage before the axiom loop so we can emit the surface once.
    let uses_holons = program
        .axioms
        .iter()
        .any(|a| a.predicate == logic("properPartOf"));
    if uses_holons {
        emit_holon_surface(&mut g)?;
    }

    // Re-emit class-expression restrictions as owl:Restriction graphs and anonymous
    // enumerations / boolean class expressions as owl:oneOf / owl:unionOf / … graphs over
    // the IR's own list cells (DL expresses all of them), and skip their internals in the
    // axiom loop.
    let restrictions = collect_lifted_restrictions(program);
    for (node, r) in &restrictions {
        emit_restriction(&mut g, node, r)?;
    }
    let lists = ListCells::of(program);
    let enumerations = collect_lifted_class_expressions(program);
    let mut dropped_class_exprs: HashSet<&str> = HashSet::new();
    for (node, expression) in &enumerations {
        if !emit_class_expression(&mut g, node, expression, &lists, &mut actual_drops)? {
            dropped_class_exprs.insert(node);
        }
    }
    let dataranges = collect_lifted_dataranges(program);
    for (node, dr) in &dataranges {
        emit_datarange(&mut g, node, dr)?;
    }

    for axiom in &program.axioms {
        let pred = &axiom.predicate;
        let obj = &axiom.obj;
        // Restriction / class-expression / datarange internals are emitted above; list
        // cells are emitted with the class expression that owns them.
        if restrictions.contains_key(&axiom.subject)
            || enumerations.contains_key(&axiom.subject)
            || dataranges.contains_key(&axiom.subject)
            || is_list_cell_axiom(axiom)
        {
            continue;
        }
        // A subClassOf / equivalentClass edge into a dropped class expression must not
        // dangle; the drop itself is disclosed.
        if obj
            .as_iri()
            .is_some_and(|iri| dropped_class_exprs.contains(iri))
            && matches!(
                pred.strip_prefix(LOGIC_NS),
                Some("subClassOf" | "equivalentClass")
            )
        {
            continue;
        }
        // Lifted RDFS/SKOS annotations are valid OWL annotation assertions — carry them
        // through the grounding view losslessly, with its native carrier tag.
        if axiom.node_kind == NodeKind::Annotation {
            g.add_annotation(axiom)?;
            continue;
        }
        if pred == RDF_TYPE {
            if obj.as_iri().is_some_and(|iri| owl_class_iri(iri) != iri) {
                emit_owl_class_object(&mut g, &axiom.subject, RDF_TYPE, obj)?;
                continue;
            }
            if let Some(gufo_type) = obj.as_iri().and_then(gufo_for_sort) {
                if admit_gufo_typing(axiom, &mut actual_drops, &mut attributed) {
                    emit_owl_gufo_type(&mut g, &axiom.subject, gufo_type, &declared_classes)?;
                }
                continue;
            }
            if let Some(owl_char) = obj.as_iri().and_then(owl_for_char) {
                g.add_iri(&axiom.subject, RDF_TYPE, &owl_char)?;
                g.add_iri(&axiom.subject, RDF_TYPE, &owl("ObjectProperty"))?;
                continue;
            }
            // A canonical `logic:` bare typing / header marker (`logic:Class`,
            // `logic:ObjectProperty`, `logic:Ontology`, …) is projected exactly as its
            // `owl:` spelling was: OMITTED from the grounding view. A bare `owl:Class` /
            // `owl:Ontology` declaration never reached this projection (the frontend lifts
            // only the structural edges + the gUFO sort, and each class earns its
            // `owl:Class` from that sort), so the canonical marker is dropped in lockstep
            // rather than leaking through as a `logic:`-namespaced type.
            if obj
                .as_iri()
                .is_some_and(crate::typing_vocab::is_logic_typing_marker)
            {
                continue;
            }
            if !axiom.obj.is_literal() {
                g.add_atomic(&axiom.subject, RDF_TYPE, obj)?;
            }
            continue;
        }
        // properPartOf edges survive as object-property assertions.
        if pred == &logic("properPartOf") {
            if !axiom.obj.is_literal() {
                g.add_atomic(&axiom.subject, &logic("properPartOf"), obj)?;
            }
            continue;
        }
        if let Some(owl_pred) = owl_for_pred(pred) {
            emit_owl_structural_edge(&mut g, &axiom.subject, pred, &owl_pred, obj)?;
            continue;
        }
        if let Some(local) = pred.strip_prefix(LOGIC_NS) {
            let note = format!(
                "logic:{local} on <{}> has no OWL DL equivalent",
                axiom.subject
            );
            // The dropped assertion is ABOUT its subject; attribute to it when the subject is
            // a documented gmeow: term (a logic:-NS subject has no term page yet → whole-program).
            if let Some(src) = super::gmeow_term(&axiom.subject) {
                attributed.insert(note.clone(), src);
            }
            actual_drops.push(note);
        }
    }

    // Record holon-surface structural losses.
    if uses_holons {
        actual_drops.push(
            "logic:properPartOf strict-order characteristics (asymmetric + irreflexive) \
             cannot be declared in OWL 2 DL; only owl:TransitiveProperty is projected"
                .to_string(),
        );
        actual_drops.push(
            "the five-place logic:HolonicPosition relation is projected lossily as the \
             unary logic:Holon class; its positional arity (holarchy, context, interval, \
             path) is dropped"
                .to_string(),
        );
        actual_drops.push(
            "the logic:WeakSupplementation mereology axiom is not lowered to OWL and \
             stays in logic:"
                .to_string(),
        );
    }

    for rule in &program.rules {
        let head = &rule.head;
        if rule.body.len() == 1
            && owl_for_pred(&head.predicate).is_some()
            && !head.obj.is_literal()
            && owl_for_pred(&rule.body[0].predicate).is_some()
        {
            let owl_head_pred = owl_for_pred(&head.predicate).unwrap();
            emit_owl_structural_edge(
                &mut g,
                &head.subject,
                &head.predicate,
                &owl_head_pred,
                &head.obj,
            )?;
            continue;
        }
        let note = format!(
            "rule head <{}> {} not expressible in OWL DL (body complexity)",
            rule.head.subject,
            super::python_repr(&rule.head.predicate)
        );
        // The dropped rule is ABOUT its head predicate; attribute to it when it is a
        // documented gmeow: property (so gmeow:knowsAbout / gmeow:findingCluster / … carry
        // this OWL-DL loss on their pages), else the drop stays whole-program.
        if let Some(src) = super::gmeow_term(&rule.head.predicate) {
            attributed.insert(note.clone(), src);
        }
        actual_drops.push(note);
    }

    // Re-emit each DL-projectable characteristic marker from its canonical carrier record. The
    // direct `?P rdf:type owl:{…}Property` marker is no longer an authored source (functionality /
    // inverse-functionality were retired to a carrier-only record; transitivity / symmetry were
    // flipped to their `logic:` spelling), so the ONLY thing carrying the characteristic into this
    // OWL grounding view is the `logic:PropertyCharacteristicAssertion` record. Projecting the
    // matching `owl:{…}Property` from it (a lossy down-projection of the canonical characteristic)
    // is exactly what each carrier record's prose promises, and mirrors the `owl_for_char`
    // emission for a direct marker (the OWL type + owl:ObjectProperty). The triple set is a set,
    // so this is idempotent with any surviving direct marker. Asymmetric / irreflexive sorts are
    // excluded by the projectable set — OWL 2 DL cannot carry them on a non-simple property.
    for (prop, sort_local, is_data) in dl_projectable_carrier_characteristics(program) {
        if let Some(owl_char) = owl_for_char(&logic(&sort_local)) {
            g.add_iri(&prop, RDF_TYPE, &owl_char)?;
            g.add_iri(
                &prop,
                RDF_TYPE,
                &owl(if is_data {
                    "DatatypeProperty"
                } else {
                    "ObjectProperty"
                }),
            )?;
        }
    }

    project_formulas_owl_dl(&mut g, program)?;

    actual_drops.extend(contract_drop_notes(program, "OWL 2 DL", &|f| {
        recognize_covering(f).is_some()
    }));
    intern_rdf_drops(loss, "owl-dl", &actual_drops, &attributed);
    rdf_result("owl-dl", g, "OWL 2 DL", &actual_drops)
}

// --------------------------------------------------------------------------- //
// OWL 2 EL
// --------------------------------------------------------------------------- //

/// Project to OWL 2 EL Turtle (`generated/owl/gmeow-el.ttl`).
///
/// # Errors
/// Returns a typed preservation refusal or the original storage/codec failure.
pub fn project_owl_el(
    program: &LogicProgram,
    loss: &mut crate::loss_ledger::LossLedger,
) -> gmeow_errors::Result<ProjectionResult> {
    project_owl_el_dataset(program, loss).and_then(RdfProjectionResult::into_text)
}

/// Produce the native OWL EL projection through the same lowering and loss ledger.
///
/// # Errors
/// Returns a typed preservation refusal or the original storage/codec failure.
pub fn project_owl_el_dataset(
    program: &LogicProgram,
    loss: &mut crate::loss_ledger::LossLedger,
) -> gmeow_errors::Result<RdfProjectionResult> {
    let mut g = TripleSink::default();
    let declared_classes = asserted_classes(program);
    let mut actual_drops: Vec<String> = Vec::new();
    let mut attributed: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();

    g.add_iri(
        &format!("{GMEOW_NS}owl/gmeow-el"),
        RDF_TYPE,
        &owl("Ontology"),
    )?;

    // Detect holon usage before the axiom loop so we can emit the surface once.
    let uses_holons = program
        .axioms
        .iter()
        .any(|a| a.predicate == logic("properPartOf"));
    if uses_holons {
        emit_holon_surface(&mut g)?;
    }

    // Re-emit only the EL-safe class-expression restrictions (someValuesFrom /
    // hasValue).  A restriction with any non-EL constraint (allValuesFrom, cardinality,
    // oneOf, …) drops WHOLE — its node and every `subClassOf` edge pointing at it — so
    // the EL surface never carries a dangling reference.  EL is SoundUnder, so dropping
    // needs no enum change, only an `actual_drops` note.
    let restrictions = collect_lifted_restrictions(program);
    let mut dropped_class_exprs: HashSet<String> = HashSet::new();
    for (node, r) in &restrictions {
        let well_formed = r.on_property.is_some() && !r.constraints.is_empty();
        let el_safe = well_formed
            && r.constraints
                .iter()
                .all(|(local, _)| is_el_safe_restriction_constraint(local));
        if el_safe {
            emit_restriction(&mut g, node, r)?;
        } else {
            dropped_class_exprs.insert(node.clone());
            if well_formed {
                let kinds = r
                    .constraints
                    .iter()
                    .map(|(local, _)| local.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                actual_drops.push(format!(
                    "owl:Restriction <{node}> ({kinds}) is not OWL 2 EL-safe; dropped"
                ));
            }
        }
    }
    // Enumerations are nominals (owl:oneOf) — not OWL 2 EL — and every other lifted
    // anonymous class expression carries a union / complement / partition (or an
    // intersection over such members) this view does not project. Each drops whole,
    // along with the subClassOf/equivalentClass edges into it.
    let enumerations = collect_lifted_class_expressions(program);
    for (node, expression) in &enumerations {
        dropped_class_exprs.insert(node.clone());
        if expression.edges.iter().any(|(local, _)| *local == "oneOf") {
            actual_drops.push(format!(
                "owl:oneOf enumeration <{node}> is not OWL 2 EL-safe (nominals); dropped"
            ));
        } else {
            let constructors = expression
                .edges
                .iter()
                .map(|(local, _)| format!("owl:{local}"))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(", ");
            actual_drops.push(format!(
                "{constructors} class expression <{node}> is not projected to OWL 2 EL; dropped"
            ));
        }
    }
    // Datatype facets are not OWL 2 EL either. Every datarange drops whole, along with the
    // subClassOf/equivalentClass edges into it.
    let dataranges = collect_lifted_dataranges(program);
    for node in dataranges.keys() {
        dropped_class_exprs.insert(node.clone());
        actual_drops.push(format!(
            "owl:withRestrictions datarange <{node}> is not OWL 2 EL-safe (datatype facets); \
             dropped"
        ));
    }

    for axiom in &program.axioms {
        let pred = &axiom.predicate;
        let obj = &axiom.obj;
        // Restriction / class-expression / datarange internals are emitted (or dropped)
        // above; list cells belong to the class expression that owns them.
        if restrictions.contains_key(&axiom.subject)
            || enumerations.contains_key(&axiom.subject)
            || dataranges.contains_key(&axiom.subject)
            || is_list_cell_axiom(axiom)
        {
            continue;
        }
        // Lifted RDFS/SKOS annotations are valid OWL annotation assertions — EL-safe as plain
        // annotation triples; carry them through losslessly with its native carrier tag.
        if axiom.node_kind == NodeKind::Annotation {
            g.add_annotation(axiom)?;
            continue;
        }
        // A subClassOf / equivalentClass edge into a dropped class expression must not
        // dangle in EL.
        if obj
            .as_iri()
            .is_some_and(|iri| dropped_class_exprs.contains(iri))
            && matches!(
                pred.strip_prefix(LOGIC_NS),
                Some("subClassOf" | "equivalentClass")
            )
        {
            continue;
        }
        if pred == RDF_TYPE {
            if obj.as_iri().is_some_and(|iri| owl_class_iri(iri) != iri) {
                emit_owl_class_object(&mut g, &axiom.subject, RDF_TYPE, obj)?;
                continue;
            }
            if let Some(gufo_type) = obj.as_iri().and_then(gufo_for_sort) {
                if admit_gufo_typing(axiom, &mut actual_drops, &mut attributed) {
                    emit_owl_gufo_type(&mut g, &axiom.subject, gufo_type, &declared_classes)?;
                }
                continue;
            }
            if obj.as_iri().is_some_and(is_el_safe_char) {
                let owl_char = obj.as_iri().and_then(owl_for_char).unwrap();
                g.add_iri(&axiom.subject, RDF_TYPE, &owl_char)?;
                g.add_iri(&axiom.subject, RDF_TYPE, &owl("ObjectProperty"))?;
                continue;
            }
            if let Some(local) = obj.as_iri().and_then(|iri| iri.strip_prefix(LOGIC_NS))
                && obj.as_iri().and_then(owl_for_char).is_some()
            {
                actual_drops.push(format!(
                    "logic:{local} on <{}> is not EL-safe; dropped",
                    axiom.subject
                ));
                continue;
            }
            // A canonical `logic:` bare typing / header marker is OMITTED from the OWL 2 EL
            // grounding view exactly as its `owl:` spelling was (see the OWL-DL twin) — it is
            // dropped in lockstep rather than leaking through as a `logic:`-namespaced type.
            if obj
                .as_iri()
                .is_some_and(crate::typing_vocab::is_logic_typing_marker)
            {
                continue;
            }
            if !axiom.obj.is_literal() {
                g.add_atomic(&axiom.subject, RDF_TYPE, obj)?;
            }
            continue;
        }
        // properPartOf edges survive as object-property assertions (transitivity
        // is EL-safe; asymmetric/irreflexive are the documented loss).
        if pred == &logic("properPartOf") {
            if !axiom.obj.is_literal() {
                g.add_atomic(&axiom.subject, &logic("properPartOf"), obj)?;
            }
            continue;
        }
        if is_el_safe_pred(pred) {
            let owl_pred = owl_for_pred(pred).unwrap();
            emit_owl_structural_edge(&mut g, &axiom.subject, pred, &owl_pred, obj)?;
            continue;
        }
        if let Some(local) = pred.strip_prefix(LOGIC_NS) {
            if owl_for_pred(pred).is_some() {
                actual_drops.push(format!(
                    "logic:{local} on <{}> is not EL-safe; dropped",
                    axiom.subject
                ));
            } else {
                actual_drops.push(format!(
                    "logic:{local} on <{}> has no EL equivalent",
                    axiom.subject
                ));
            }
        }
    }

    // Re-emit the EL-safe characteristic markers from their canonical carrier records, mirroring
    // the OWL-DL twin but confined to the sorts OWL 2 EL admits — only `owl:TransitiveProperty`
    // (`is_el_safe_char`). Symmetry, functionality, and inverse-functionality are NOT EL-safe, so
    // their carriers are the documented EL loss and never projected here. Set-idempotent with any
    // surviving direct marker the axiom loop above already lowered.
    for (prop, sort_local, _) in dl_projectable_carrier_characteristics(program) {
        let sort_iri = logic(&sort_local);
        if is_el_safe_char(&sort_iri)
            && let Some(owl_char) = owl_for_char(&sort_iri)
        {
            g.add_iri(&prop, RDF_TYPE, &owl_char)?;
            g.add_iri(&prop, RDF_TYPE, &owl("ObjectProperty"))?;
        }
    }

    // Record holon-surface structural losses.
    if uses_holons {
        actual_drops.push(
            "logic:properPartOf strict-order characteristics (asymmetric + irreflexive) \
             cannot be declared in OWL 2 EL; only owl:TransitiveProperty is projected"
                .to_string(),
        );
        actual_drops.push(
            "the five-place logic:HolonicPosition relation is projected lossily as the \
             unary logic:Holon class; its positional arity (holarchy, context, interval, \
             path) is dropped"
                .to_string(),
        );
        actual_drops.push(
            "the logic:WeakSupplementation mereology axiom is not lowered to OWL 2 EL \
             and stays in logic:"
                .to_string(),
        );
    }

    for rule in &program.rules {
        let note = format!(
            "rule head <{}> dropped (EL has no rule surface)",
            rule.head.subject
        );
        // The dropped rule is ABOUT its head predicate; attribute to it when it is a
        // documented gmeow: property (structural, not scraped from the note).
        if let Some(src) = super::gmeow_term(&rule.head.predicate) {
            attributed.insert(note.clone(), src);
        }
        actual_drops.push(note);
    }

    actual_drops.extend(contract_drop_notes(program, "OWL 2 EL", &|_| false));
    intern_rdf_drops(loss, "owl-el", &actual_drops, &attributed);
    rdf_result("owl-el", g, "OWL 2 EL", &actual_drops)
}

// --------------------------------------------------------------------------- //
// gUFO bridge
// --------------------------------------------------------------------------- //

/// Project to gUFO bridge Turtle (`generated/foundation/gufo.ttl`).
///
/// # Errors
/// Returns a typed preservation refusal or the original storage/codec failure.
pub fn project_gufo(
    program: &LogicProgram,
    loss: &mut crate::loss_ledger::LossLedger,
) -> gmeow_errors::Result<ProjectionResult> {
    project_gufo_dataset(program, loss).and_then(RdfProjectionResult::into_text)
}

/// Produce the native GUFO projection through the same lowering and loss ledger.
///
/// # Errors
/// Returns a typed preservation refusal or the original storage/codec failure.
pub fn project_gufo_dataset(
    program: &LogicProgram,
    loss: &mut crate::loss_ledger::LossLedger,
) -> gmeow_errors::Result<RdfProjectionResult> {
    let mut g = TripleSink::default();
    let declared_classes = asserted_classes(program);
    let mut actual_drops: Vec<String> = Vec::new();
    let mut attributed: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();

    g.add_iri(
        &format!("{GMEOW_NS}foundation/gufo"),
        RDF_TYPE,
        &owl("Ontology"),
    )?;

    for axiom in &program.axioms {
        let pred = &axiom.predicate;
        let obj = &axiom.obj;
        if pred == RDF_TYPE {
            if let Some(gufo_type) = obj.as_iri().and_then(gufo_for_sort) {
                if admit_gufo_typing(axiom, &mut actual_drops, &mut attributed) {
                    let (local, _) = gufo_subject_role(
                        gufo_type,
                        declared_classes.contains(axiom.subject.as_str()),
                    );
                    g.add_iri(&axiom.subject, RDF_TYPE, &format!("{GUFO_NS}{local}"))?;
                }
                continue;
            }
            if let Some(local) = obj.as_iri().and_then(|iri| iri.strip_prefix(LOGIC_NS)) {
                let note = format!(
                    "rdf:type logic:{local} on <{}> has no gUFO equivalent",
                    axiom.subject
                );
                if let Some(src) = super::gmeow_term(&axiom.subject) {
                    attributed.insert(note.clone(), src);
                }
                actual_drops.push(note);
            }
            continue;
        }
        if pred == &logic("subClassOf") {
            if !axiom.obj.is_literal() {
                g.add_atomic(&axiom.subject, &rdfs("subClassOf"), obj)?;
            }
            continue;
        }
        if let Some(local) = pred.strip_prefix(LOGIC_NS) {
            let note = format!(
                "logic:{local} on <{}> has no gUFO bridge equivalent",
                axiom.subject
            );
            if let Some(src) = super::gmeow_term(&axiom.subject) {
                attributed.insert(note.clone(), src);
            }
            actual_drops.push(note);
        }
    }

    for rule in &program.rules {
        let note = format!(
            "rule head <{}> dropped (gUFO bridge has no rule surface)",
            rule.head.subject
        );
        if let Some(src) = super::gmeow_term(&rule.head.predicate) {
            attributed.insert(note.clone(), src);
        }
        actual_drops.push(note);
    }

    actual_drops.extend(contract_drop_notes(program, "the gUFO bridge", &|_| false));
    intern_rdf_drops(loss, "gufo", &actual_drops, &attributed);
    rdf_result("gufo", g, "gUFO bridge", &actual_drops)
}

// --------------------------------------------------------------------------- //
// Canonical RDF 1.2 (round-trippable)
// --------------------------------------------------------------------------- //

/// Project to canonical RDF 1.2 Turtle (`generated/logic/gmeow.logic.rdf12.ttl`).
///
/// # Errors
/// Returns a typed preservation refusal or the original storage/codec failure.
pub fn project_canonical_rdf12(program: &LogicProgram) -> gmeow_errors::Result<ProjectionResult> {
    project_canonical_rdf12_dataset(program).and_then(RdfProjectionResult::into_text)
}

/// Project named formula sets as native `logic:Module` sources: each module IRI is typed
/// `logic:Module` and owns its formulas through `logic:hasFormula`, so the native reasoner can
/// select a module and read its sentences as a theory. Each formula is emitted in full.
///
/// # Errors
/// Returns the storage failure of the underlying dataset builder.
pub fn project_formula_modules(
    modules: &[(&str, Vec<&Formula>)],
) -> gmeow_errors::Result<std::sync::Arc<purrdf::RdfDataset>> {
    let mut g = TripleSink::default();
    for (iri, formulas) in modules {
        g.add_iri(iri, RDF_TYPE, &logic("Module"))?;
        for (index, formula) in formulas.iter().enumerate() {
            let node = format!("{iri}/formula/_{:06}", index + 1);
            g.add_iri(iri, &logic("hasFormula"), &node)?;
            emit_formula(&mut g, &node, formula)?;
        }
    }
    Ok(g.builder.freeze()?)
}

/// Produce the native canonical RDF 1.2 projection without rendering Turtle.
///
/// # Errors
/// Returns a typed preservation refusal or the original storage/codec failure.
pub fn project_canonical_rdf12_dataset(
    program: &LogicProgram,
) -> gmeow_errors::Result<RdfProjectionResult> {
    if let crate::ir::PresentationProgramIr::Refused { detail, .. } = &program.presentations {
        return Err(super::overclaim(detail.clone()));
    }
    let mut g = TripleSink::default();

    g.add_iri(
        &format!("{GMEOW_NS}logic/gmeow.logic.rdf12"),
        RDF_TYPE,
        &owl("Ontology"),
    )?;

    let rule_struct_preds = [
        logic("head"),
        logic("body"),
        logic("negatedBody"),
        logic("distinctBody"),
    ];

    // Axioms (skipping rule-structural predicates — re-emitted as Rule nodes).
    for axiom in &program.axioms {
        if rule_struct_preds.contains(&axiom.predicate) {
            continue;
        }
        // The complete annotation value, including its native carrier tag, is preserved.
        if axiom.node_kind == NodeKind::Annotation {
            g.add_annotation(axiom)?;
            continue;
        }
        // Canonical output keeps the authored value. Target-specific datatype conversions
        // belong at the corresponding projection boundary.
        // List cells are the structural carrier of a list-valued constructor's operand
        // (see `crate::lists`): asserted directly so the list reaches the object level.
        let direct_predicate = axiom.predicate.starts_with(LOGIC_NS)
            || is_list_cell_axiom(axiom)
            || (axiom.predicate == RDF_TYPE
                && axiom
                    .obj
                    .as_iri()
                    .is_some_and(|iri| iri.starts_with(LOGIC_NS)));
        if !is_modal_or_scoped(axiom)
            && (!direct_predicate
                || axiom.subject.starts_with('?')
                || axiom.obj.as_variable().is_some())
        {
            emit_compact_formula(&mut g, axiom)?;
            continue;
        }
        if is_modal_or_scoped(axiom) {
            let key_hash = sha256_12(&axiom.content_key());
            let reifier = format!("{LOGIC_NS}reifier/{key_hash}");
            add_native_atom(&mut g, &reifier, axiom)?;
        } else {
            g.add_atomic(&axiom.subject, &axiom.predicate, &axiom.obj)?;
        }
    }

    // Reasoning contracts. LOSSLESS projection: every contract — whether
    // it carries a preset or only direct facets — is emitted in full as DIRECT
    // facet properties on its subject node, so a re-parse through
    // `extract_contracts` reconstructs the byte-identical `ReasoningContract`
    // (same `sort_key()`).  The values are emitted as plain `logic:<Value>` IRIs;
    // the parser routes them by the FACET PROPERTY (not the value's rdf:type), so
    // the projection need not (and does not) re-emit each value's facet-class type.
    super::presentation::contracts(&mut g, program)?;

    // Rule atoms are quoted RDF 1.2 statements, never asserted propositions.
    for (idx, rule) in program.rules.iter().enumerate() {
        let rule_id = format!("_{:06}", idx + 1);
        let rule_node = format!("{LOGIC_NS}rule/{rule_id}");
        g.add_iri(&rule_node, RDF_TYPE, &logic("Rule"))?;

        // Head.
        let head = &rule.head;
        let head_node = format!("{LOGIC_NS}rule/{rule_id}/head");
        g.add_iri(&rule_node, &logic("head"), &head_node)?;
        add_native_atom(&mut g, &head_node, head)?;

        // Body (positive then negated), each polarity sorted independently.
        let positive: Vec<_> = rule.body.iter().filter(|a| !a.negated).collect();
        let negated: Vec<_> = rule.body.iter().filter(|a| a.negated).collect();
        for (link_local, path_seg, atoms) in [
            ("body", "body", &positive),
            ("negatedBody", "negatedBody", &negated),
        ] {
            let mut sorted = atoms.clone();
            sorted.sort_by_cached_key(|a| a.sort_key());
            for (i, ba) in sorted.iter().enumerate() {
                let body_node = format!("{LOGIC_NS}rule/{rule_id}/{path_seg}/{i:04}");
                g.add_iri(&rule_node, &logic(link_local), &body_node)?;
                add_native_atom(&mut g, &body_node, ba)?;
            }
        }

        // Inequality guards.
        for (i, (var_a, var_b)) in rule.distinct_pairs.iter().enumerate() {
            let distinct_node = format!("{LOGIC_NS}rule/{rule_id}/distinctBody/{i:04}");
            g.add_iri(&rule_node, &logic("distinctBody"), &distinct_node)?;
            for (index, variable) in [var_a, var_b].into_iter().enumerate() {
                let carrier = format!("{distinct_node}/arg/{index:04}");
                g.add_iri(&distinct_node, &logic("argument"), &carrier)?;
                g.add_iri(&carrier, RDF_TYPE, &logic("TermCarrier"))?;
                emit_term_index(&mut g, &carrier, index)?;
                let name = variable.strip_prefix('?').ok_or_else(|| {
                    super::overclaim("rule guard variables require a question-mark sigil".into())
                })?;
                let term = Term::var(name)?;
                emit_term_value(&mut g, &carrier, &term)?;
            }
        }

        emit_contextual_scope(&mut g, &rule_node, &rule.scope)?;

        // Aggregation (reduce): the function, the aggregated variable, the result variable, and
        // the group keys, carried directly on the rule node (parallel to the scope properties).
        // Default-absent so a non-aggregating rule round-trips byte-identically.
        if let Some(agg) = &rule.aggregation {
            g.add_lit(
                &rule_node,
                &logic("aggregateFunction"),
                RdfLiteral::simple(&agg.function),
            )?;
            g.add_lit(
                &rule_node,
                &logic("aggregateVariable"),
                RdfLiteral::simple(&agg.aggregate_var),
            )?;
            g.add_lit(
                &rule_node,
                &logic("aggregateResult"),
                RdfLiteral::simple(&agg.result_var),
            )?;
            for key in &agg.group_keys {
                g.add_lit(&rule_node, &logic("groupKey"), RdfLiteral::simple(key))?;
            }
        }
    }

    // Full first-order formulas (the typed full-FOL core beyond the Horn fragment).
    // ExactPreservation: every formula is emitted in full as a reified logic:Formula
    // tree, so nothing is dropped and the canonical target stays lossless.
    for (idx, formula) in program.formulas.iter().enumerate() {
        let f_node = format!("{LOGIC_NS}formula/_{:06}", idx + 1);
        g.add_iri(
            &format!("{GMEOW_NS}logic/gmeow.logic.rdf12"),
            &logic("hasFormula"),
            &f_node,
        )?;
        emit_formula(&mut g, &f_node, formula)?;
    }

    // `program.reasoning_programs` (`logic:ReasoningProgram`) is DELIBERATELY not re-emitted
    // here, exactly like `program.constraints` / `program.validation_shapes` /
    // `program.path_shapes` / `program.correspondences` above: none of those collections is
    // re-serialized by this projection either. This projection carries only the content that
    // genuinely CHANGES shape between the source graph and the IR (formula-tree nodes
    // reassembled from term-carrier triples, rule/contract nodes reassembled from reified
    // structural triples) — content the frontend can only reconstruct from a byte-identical
    // re-emission. A `logic:ReasoningProgram`'s clause/query/probe formulas are ALREADY
    // ordinary reified `logic:Formula` trees authored verbatim in the source graph (the same
    // shape `emit_formula` would produce), so the authored triples themselves are the
    // canonical round-trip surface for reasoning-program content — the source graph is
    // preserved verbatim by the surrounding slice pipeline, not reconstructed through this
    // compiled-IR-only projection. Re-deriving a second reified copy here would source-fork
    // the same clause set under a fresh set of minted IRIs, which is the anti-pattern
    // `extract_formulas`'s "referenced" exclusion set (clause/programQuery/verdictProbe
    // roots) exists to prevent on the read side.
    //
    // Exact target: drops nothing, so it interns nothing into the loss store (its
    // read-back is empty and its report/ledger rows carry no `gmeow:lossyDrop`).
    super::presentation::emit(&mut g, &program.presentations)?;
    rdf_result("canonical-rdf12", g, "Canonical RDF 1.2", &[])
}

/// External predicates and logical variables need a declared formula envelope:
/// an arbitrary RDF domain triple alone does not declare a logic assertion.
fn emit_compact_formula(g: &mut TripleSink, axiom: &LogicAxiom) -> gmeow_errors::Result<()> {
    let node = format!("{LOGIC_NS}axiom-formula/{}", sha256_12(&axiom.sort_key()));
    g.add_iri(&node, RDF_TYPE, &logic("Formula"))?;
    g.add_iri(&node, &logic("relation"), &axiom.predicate)?;
    let subject = AtomicTerm::resource(&axiom.subject);
    for (index, term) in [&subject, &axiom.obj].into_iter().enumerate() {
        let arg = format!("{node}/arg/{index:04}");
        g.add_iri(&node, &logic("argument"), &arg)?;
        emit_term_index(g, &arg, index)?;
        match term {
            AtomicTerm::Var(name) => g.add_lit(
                &arg,
                &logic("termVariable"),
                RdfLiteral::simple(name.trim_start_matches('?')),
            )?,
            AtomicTerm::Iri(iri) => g.add_iri(&arg, &logic("termIri"), iri)?,
            AtomicTerm::Literal(value) => g.add_lit(&arg, &logic("termLiteral"), value.clone())?,
            AtomicTerm::Blank(_) => {
                return Err(super::overclaim(format!(
                    "compact axiom {} requires an explicit existential formula for its blank term",
                    axiom.sort_key(),
                )));
            }
        }
    }
    Ok(())
}

/// Emit a [`Formula`] as a reified `logic:Formula` tree rooted at `node`. Deterministic
/// minted child IRIs (path segment + zero-padded index) make the serialization stable;
/// commutative connectives sort their operands by content key so emission order does not
/// depend on the stored vector order.
pub(crate) fn emit_formula(
    g: &mut TripleSink,
    node: &str,
    formula: &Formula,
) -> gmeow_errors::Result<()> {
    g.add_iri(node, RDF_TYPE, &logic("Formula"))?;
    match formula {
        Formula::Atom { relation, args } => {
            if let Term::Iri(iri) = relation {
                g.add_iri(node, &logic("relation"), iri)?;
            }
            for (i, arg) in args.iter().enumerate() {
                let arg_node = format!("{node}/arg/{i:04}");
                g.add_iri(node, &logic("argument"), &arg_node)?;
                emit_term_index(g, &arg_node, i)?;
                emit_term_value(g, &arg_node, arg)?;
            }
        }
        Formula::Not(f) => {
            let child = format!("{node}/not");
            g.add_iri(node, &logic("not"), &child)?;
            emit_formula(g, &child, f)?;
        }
        Formula::And(fs) => emit_operands(g, node, "and", fs.iter())?,
        Formula::Or(fs) => emit_operands(g, node, "or", fs.iter())?,
        Formula::Iff(a, b) => {
            emit_operands(g, node, "iff", [a.as_ref(), b.as_ref()].into_iter())?;
        }
        Formula::Implies(a, b) => {
            let an = format!("{node}/antecedent");
            let cn = format!("{node}/consequent");
            g.add_iri(node, &logic("antecedent"), &an)?;
            emit_formula(g, &an, a)?;
            g.add_iri(node, &logic("consequent"), &cn)?;
            emit_formula(g, &cn, b)?;
        }
        Formula::Forall { vars, body } => emit_quantifier(g, node, "forall", vars, body)?,
        Formula::Exists { vars, body } => emit_quantifier(g, node, "exists", vars, body)?,
    }
    Ok(())
}

/// Emit the operands of a commutative connective (`and`/`or`/`iff`), sorted by content
/// key so the minted child IRIs are a deterministic function of the operand SET.
fn emit_operands<'a>(
    g: &mut TripleSink,
    node: &str,
    link: &str,
    operands: impl Iterator<Item = &'a Formula>,
) -> gmeow_errors::Result<()> {
    let mut indexed: Vec<&Formula> = operands.collect();
    indexed.sort_by_cached_key(|f| f.content_key());
    for (i, f) in indexed.iter().enumerate() {
        let child = format!("{node}/{link}/{i:04}");
        g.add_iri(node, &logic(link), &child)?;
        emit_formula(g, &child, f)?;
    }
    Ok(())
}

/// Emit a quantifier node: its body plus an ordered list of bound-variable carriers.
fn emit_quantifier(
    g: &mut TripleSink,
    node: &str,
    link: &str,
    vars: &[String],
    body: &Formula,
) -> gmeow_errors::Result<()> {
    let body_node = format!("{node}/body");
    g.add_iri(node, &logic(link), &body_node)?;
    emit_formula(g, &body_node, body)?;
    for (i, v) in vars.iter().enumerate() {
        let var_node = format!("{node}/var/{i:04}");
        g.add_iri(node, &logic("quantifiedVariable"), &var_node)?;
        emit_term_index(g, &var_node, i)?;
        g.add_lit(&var_node, &logic("termVariable"), RdfLiteral::simple(v))?;
    }
    Ok(())
}

/// Emit the zero-based `logic:termIndex` ordinal on a term-carrier node.
fn emit_term_index(g: &mut TripleSink, node: &str, index: usize) -> gmeow_errors::Result<()> {
    g.add_lit(
        node,
        &logic("termIndex"),
        RdfLiteral::typed(index.to_string(), format!("{XSD_NS}nonNegativeInteger")),
    )?;
    Ok(())
}

/// Emit the single term-value property of a term-carrier node, by term kind.
fn emit_term_value(g: &mut TripleSink, node: &str, term: &Term) -> gmeow_errors::Result<()> {
    match term {
        Term::Iri(iri) => g.add_iri(node, &logic("termIri"), iri)?,
        Term::Var(name) => g.add_lit(node, &logic("termVariable"), RdfLiteral::simple(name))?,
        Term::Literal(literal) => {
            g.add_lit(node, &logic("termLiteral"), literal.clone())?;
        }
        Term::SequenceMarker(name) => {
            g.add_lit(node, &logic("termSequenceMarker"), RdfLiteral::simple(name))?
        }
        Term::App { symbol, args } => {
            // A compound function term is carried by a logic:FunctionTerm node the carrier
            // points at via logic:termApplication: one reified logic:functionSymbol plus its
            // ordered logic:argument carriers, emitted with the same index+value machinery a
            // predication's arguments use — so `parse_function_term` reconstructs it and a
            // nested application (`cons(H, cons(1, nil))`) round-trips losslessly.
            let ft = format!("{node}/app");
            g.add_iri(node, &logic("termApplication"), &ft)?;
            g.add_iri(&ft, RDF_TYPE, &logic("FunctionTerm"))?;
            g.add_iri(&ft, &logic("functionSymbol"), symbol)?;
            for (i, arg) in args.iter().enumerate() {
                let arg_node = format!("{ft}/arg/{i:04}");
                g.add_iri(&ft, &logic("argument"), &arg_node)?;
                emit_term_index(g, &arg_node, i)?;
                emit_term_value(g, &arg_node, arg)?;
            }
        }
    }
    Ok(())
}

// --------------------------------------------------------------------------- //
// Class-covering formulas → OWL union / disjoint-union
// --------------------------------------------------------------------------- //

/// A recognized class-covering: `whole ⊑ ⊔ members`, lifted from a covering-shaped
/// `logic:Formula` `∀v. whole(v) → (m₁(v) ∨ … ∨ mₙ(v))`. `members` is sorted and
/// deduped so the emitted OWL list is a deterministic function of the covered SET
/// (independent of authored disjunct order — `logic:or` is commutative anyway).
struct Covering {
    whole: String,
    members: Vec<String>,
}

/// If `f` is a unary class-membership predication `Class(Var(v))`, return `Class`'s IRI.
/// This is the atom shape both the antecedent `whole(v)` and each disjunct `mᵢ(v)` take.
fn unary_membership(f: &Formula, v: &str) -> Option<String> {
    let Formula::Atom { relation, args } = f else {
        return None;
    };
    let Term::Iri(cls) = relation else {
        return None;
    };
    match args.as_slice() {
        [Term::Var(arg)] if arg == v => Some(cls.clone()),
        _ => None,
    }
}

/// Recognize the covering shape `∀v. whole(v) → (m₁(v) ∨ … ∨ mₙ(v))` (n ≥ 2, all
/// disjuncts sharing the single bound variable `v`). Returns `None` for any other
/// formula — the recognizer is exact, so a non-covering formula is disclosed as
/// residue rather than silently mis-emitted.
fn recognize_covering(formula: &Formula) -> Option<Covering> {
    let Formula::Forall { vars, body } = formula else {
        return None;
    };
    let [v] = vars.as_slice() else {
        return None;
    };
    let Formula::Implies(antecedent, consequent) = body.as_ref() else {
        return None;
    };
    let whole = unary_membership(antecedent, v)?;
    let Formula::Or(disjuncts) = consequent.as_ref() else {
        return None;
    };
    let mut members = disjuncts
        .iter()
        .map(|d| unary_membership(d, v))
        .collect::<Option<Vec<String>>>()?;
    if members.len() < 2 {
        return None;
    }
    members.sort();
    members.dedup();
    Some(Covering { whole, members })
}

/// The byte-stable content key of a covering — the covered class plus its sorted
/// member set. Feeds the minted list/union-class IRIs so the OWL serialization is
/// identical across regenerate runs.
fn covering_key(cov: &Covering) -> String {
    format!("{}|{}", cov.whole, cov.members.join(","))
}

/// Pre-index every asserted disjointness (`logic:disjointWith` or `owl:disjointWith`,
/// class-valued, either direction) as an unordered `(a, b)` pair with `a < b`. Built once
/// per projection over all `axioms` so a covering's pairwise-disjoint test is O(M²) hash
/// lookups instead of an O(M²·A) rescan of every axiom.
fn disjoint_pair_index(axioms: &[LogicAxiom]) -> HashSet<(&str, &str)> {
    let disjoint = logic("disjointWith");
    let disjoint_owl = owl("disjointWith");
    axioms
        .iter()
        .filter_map(|ax| {
            if ax.predicate != disjoint && ax.predicate != disjoint_owl {
                return None;
            }
            let object = ax.obj.as_iri()?;
            Some(if ax.subject.as_str() < object {
                (ax.subject.as_str(), object)
            } else {
                (object, ax.subject.as_str())
            })
        })
        .collect()
}

/// `true` iff every unordered pair of `members` is asserted disjoint, looked up in the
/// pre-built `disjoint_pairs` index (canonicalized `a < b`). A fully-disjoint covering
/// lowers to `owl:disjointUnionOf` (a partition); otherwise to a plain `owl:unionOf`
/// cover, so a deliberate overlap is never over-claimed as a partition.
fn all_pairwise_disjoint(members: &[String], disjoint_pairs: &HashSet<(&str, &str)>) -> bool {
    (0..members.len())
        .flat_map(|i| ((i + 1)..members.len()).map(move |j| (i, j)))
        .all(|(i, j)| {
            let (a, b) = (members[i].as_str(), members[j].as_str());
            let key = if a < b { (a, b) } else { (b, a) };
            disjoint_pairs.contains(&key)
        })
}

/// Emit an `rdf:List` of member class IRIs and return the head node —
/// a minted, content-derived IRI (never a blank node, so the deterministic-IRI codec
/// keeps the list byte-stable). An empty member set yields `rdf:nil`.
fn emit_class_list(
    g: &mut TripleSink,
    base: &str,
    members: &[String],
) -> gmeow_errors::Result<String> {
    let values: Vec<_> = members
        .iter()
        .map(|member| AtomicTerm::Iri(owl_class_iri(member).to_owned()))
        .collect();
    let cells: Vec<_> = (0..members.len())
        .map(|i| crate::lists::cell_iri(base, i))
        .collect();
    g.add_list(&values, &cells)
}

/// Lower a recognized covering to OWL 2 DL. A fully-disjoint covering becomes
/// `whole owl:disjointUnionOf ( … )` (a partition); a covering with a deliberate
/// overlap becomes `whole rdfs:subClassOf [ owl:Class ; owl:unionOf ( … ) ]` — the
/// covering (exhaustiveness) without the disjointness the members do not all carry.
/// Both are faithful OWL 2 DL, so a recognized covering is NOT a lossy drop.
fn emit_covering_owl_dl(
    g: &mut TripleSink,
    cov: &Covering,
    disjoint: bool,
) -> gmeow_errors::Result<()> {
    let base = format!("{GMEOW_NS}owl/covering/{}", sha256_12(&covering_key(cov)));
    let list_head = emit_class_list(g, &base, &cov.members)?;
    if disjoint {
        g.add_iri(
            owl_class_iri(&cov.whole),
            &owl("disjointUnionOf"),
            &list_head,
        )?;
    } else {
        let union_cls = format!("{base}/union");
        g.add_iri(&union_cls, RDF_TYPE, &owl("Class"))?;
        g.add_iri(&union_cls, &owl("unionOf"), &list_head)?;
        g.add_iri(owl_class_iri(&cov.whole), &rdfs("subClassOf"), &union_cls)?;
    }
    Ok(())
}

/// Project every recognized class-covering `logic:Formula` into OWL 2 DL: a covering
/// lowers to `owl:unionOf` / `owl:disjointUnionOf` (faithful — NOT a lossy drop). A
/// non-covering formula is disclosed as residue by `formula_residue_notes` (via
/// `contract_drop_notes`), which is told coverings ARE representable here so an emitted
/// covering is never also double-counted as a drop.
fn project_formulas_owl_dl(g: &mut TripleSink, program: &LogicProgram) -> gmeow_errors::Result<()> {
    // Index the disjoint pairs once for the whole program, not once per covering.
    let disjoint_pairs = disjoint_pair_index(&program.axioms);
    for formula in &program.formulas {
        if let Some(cov) = recognize_covering(formula) {
            let disjoint = all_pairwise_disjoint(&cov.members, &disjoint_pairs);
            emit_covering_owl_dl(g, &cov, disjoint)?;
        }
    }
    Ok(())
}

/// Project a single [`ReasoningContract`] losslessly as DIRECT facet properties.
///
/// The subject node is the preset's IRI when the contract carries a preset (typed
/// `logic:ReasoningPreset`), else a deterministic, content-free contract node
/// `logic:contract/_NNNNNN` (typed `logic:ReasoningContract`) minted from the
/// contract's canonical position — exactly the `rule/_NNNNNN` scheme used for
/// anonymous rule nodes above.  Because the program's `contracts` vector is
/// canonically sorted, `idx` is a stable function of the program content.
///
/// Every facet selection is emitted as the SAME direct facet property the
/// front-end (`extract_contracts`) reads, so the projection round-trips:
/// single-valued → one `logic:<facetProp> logic:<Value>` triple; set-valued →
/// one triple per member; closure map → a `logic:ClosureEntry` node per entry
/// (`logic:closureKey` string + `logic:closureValue logic:<Value>`) plus the
/// `logic:defaultClosure logic:<Value>` default; complexity →
/// `logic:complexityClass`.
pub(super) fn project_contract(
    g: &mut TripleSink,
    idx: usize,
    contract: &super::super::ir::ReasoningContract,
) -> gmeow_errors::Result<()> {
    let node = match contract.preset {
        Some(preset) => {
            let pid = logic(preset.as_str());
            g.add_iri(&pid, RDF_TYPE, &logic("ReasoningPreset"))?;
            pid
        }
        None => {
            let node = format!("{LOGIC_NS}contract/_{:06}", idx + 1);
            g.add_iri(&node, RDF_TYPE, &logic("ReasoningContract"))?;
            node
        }
    };

    project_named_contract(g, &node, contract)?;
    Ok(())
}

pub(super) fn project_named_contract(
    g: &mut TripleSink,
    node: &str,
    contract: &super::super::ir::ReasoningContract,
) -> gmeow_errors::Result<()> {
    g.add_iri(
        node,
        RDF_TYPE,
        &logic(if contract.preset.is_some() {
            "ReasoningPreset"
        } else {
            "ReasoningContract"
        }),
    )?;
    // Single-valued facets: (property local name, value).
    let singletons: [(&str, &Option<String>); 10] = [
        ("formulaFragment", &contract.formula_fragment),
        ("modelSemantics", &contract.model_semantics),
        ("truthAlgebra", &contract.truth_algebra),
        ("admissibleValuation", &contract.admissible_valuation),
        ("designatedValues", &contract.designated_values),
        ("evolution", &contract.evolution),
        ("argumentation", &contract.argumentation),
        ("revision", &contract.revision),
        ("equalityPolicy", &contract.equality_policy),
        ("defaultClosure", &contract.default_closure),
    ];
    for (prop, value) in singletons {
        if let Some(v) = value {
            g.add_iri(node, &logic(prop), &facet_value_iri(v))?;
        }
    }

    // Set-valued facets: (property local name, sorted member set).
    let sets: [(&str, &std::collections::BTreeSet<String>); 5] = [
        ("negationOperator", &contract.negation_operators),
        ("contextAxis", &contract.context_axes),
        ("uncertaintyMeasure", &contract.uncertainty_measures),
        ("resourcePolicy", &contract.resource_policies),
        ("projectionTarget", &contract.projection_targets),
    ];
    for (prop, members) in sets {
        for member in members {
            g.add_iri(node, &logic(prop), &facet_value_iri(member))?;
        }
    }

    // Closure map: one logic:ClosureEntry node per binding (BTreeMap ⇒ sorted),
    // each carrying its key string + closure value individual.
    for (i, (key, val)) in contract.closure_entries.iter().enumerate() {
        let entry = format!("{node}/closureEntry/{i:04}");
        g.add_iri(node, &logic("closureEntry"), &entry)?;
        g.add_iri(&entry, RDF_TYPE, &logic("ClosureEntry"))?;
        g.add_lit(&entry, &logic("closureKey"), RdfLiteral::simple(key))?;
        g.add_iri(&entry, &logic("closureValue"), &facet_value_iri(val))?;
    }

    // Carried decidability data.
    if let Some(c) = &contract.complexity {
        g.add_lit(
            node,
            &logic("complexityClass"),
            RdfLiteral::simple(c.label()),
        )?;
    }
    Ok(())
}

fn emit_contextual_scope(
    g: &mut TripleSink,
    node: &str,
    scope: &crate::ir::ContextualScope,
) -> gmeow_errors::Result<()> {
    if let Some(sp) = &scope.standpoint {
        g.add_iri(node, &logic("standpoint"), sp)?;
    }
    if let Some(t) = &scope.time {
        g.add_lit(node, &logic("time"), RdfLiteral::simple(t))?;
    }
    if let Some(c) = scope.confidence {
        g.add_lit(node, &logic("confidence"), decimal_literal(c))?;
    }
    if scope.modality != LogicModality::None {
        g.add_iri(node, &logic("modality"), &logic(scope.modality.as_str()))?;
    }
    if let Some(p) = &scope.provenance {
        g.add_iri(node, &logic("provenance"), p)?;
    }
    if let Some(m) = &scope.module {
        g.add_iri(node, &logic("inModule"), m)?;
    }
    Ok(())
}

/// Emit one native statement target. Variable carriers are legal resources in
/// every triple position; literal objects retain their unambiguous native kind.
fn add_native_atom(g: &mut TripleSink, node: &str, atom: &LogicAxiom) -> gmeow_errors::Result<()> {
    let subject = AtomicTerm::resource(&atom.subject);
    let predicate = AtomicTerm::resource(&atom.predicate);
    if !matches!(predicate, AtomicTerm::Iri(_) | AtomicTerm::Var(_)) {
        return Err(super::overclaim(
            "a rule predicate must be an IRI or a variable".into(),
        ));
    }
    let mut intern = |role: &str, term: &AtomicTerm| -> gmeow_errors::Result<_> {
        Ok(match term {
            AtomicTerm::Var(name) => {
                let name = name.strip_prefix('?').ok_or_else(|| {
                    super::overclaim(
                        "compact rule variables require their question-mark sigil".into(),
                    )
                })?;
                let term = Term::var(name)?;
                let carrier = format!("{node}/{role}-term");
                g.add_iri(&carrier, RDF_TYPE, &logic("TermCarrier"))?;
                emit_term_value(g, &carrier, &term)?;
                g.builder.intern_iri(&carrier)
            }
            AtomicTerm::Iri(iri) => g.builder.intern_iri(iri),
            AtomicTerm::Blank(label) => g.builder.intern_blank(label, purrdf::BlankScope::DEFAULT),
            AtomicTerm::Literal(literal) => g.builder.intern_literal(literal.clone()),
        }?)
    };
    let s = intern("subject", &subject)?;
    let p = intern("predicate", &predicate)?;
    let o = intern("object", &atom.obj)?;
    let reifier = g.intern_subject(node)?;
    let triple = g.builder.intern_triple(s, p, o)?;
    g.builder.push_reifier(reifier, triple)?;
    emit_contextual_scope(g, node, &atom.scope)?;
    Ok(())
}

/// `Literal(value, datatype=xsd:decimal)` with a Python-`str(float)`-style lexical.
fn decimal_literal(value: f64) -> RdfLiteral {
    RdfLiteral::typed(format_decimal(value), format!("{XSD_NS}decimal"))
}

/// Format an f64 the way the lexical of an xsd:decimal literal reads (`0.9`),
/// matching the Python/rdflib decimal serialization for the corpus values.
fn format_decimal(value: f64) -> String {
    let s = format!("{value}");
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{s}.0")
    }
}
