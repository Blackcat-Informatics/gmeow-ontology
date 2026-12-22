// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Native MAXIMAL(G) transform kernel: GMEOW A-Box -> base + E(G) + P(G).
//!
//! Python supplies serialized repo-or-bundle inputs and remains the CLI/file
//! surface. This module owns the graph dataflow: deterministic skolemization,
//! suppression-aware strong-equivalence saturation, projection CONSTRUCT
//! execution, provenance merge, and GTS byte emission.
//!
//! Oxigraph-free: the transient triple stores are flat
//! [`purrdf::RdfDataset`]s built from owned [`RdfQuad`] streams and pattern-queried
//! through the native [`DatasetView`]; the projection CONSTRUCT runs through
//! [`purrdf::sparql::NativeSparqlEngine`]. The deterministic Skolem IRI minting, the content-addressed
//! reifier hash, and every committed N-Triples / GTS byte are preserved exactly: the
//! canonical labels come from the SAME RDFC-1.0 canonicalizer and the term tokens come
//! from the native term renderer, which is byte-identical to oxigraph's N-Triples term
//! form for the IRIs / blanks / typed-decimal literals this kernel emits.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use purrdf::{
    DatasetView, GraphMatch, NativeRdfFormat, RdfDataset, RdfLiteral, RdfQuad, RdfTerm,
    SparqlResult, TermId, TermRef, TermValue,
};
use sha2::{Digest, Sha256};

use gmeow_errors::ResultExt;

use crate::projections::{TagMap, retag_quads};

const GM: &str = "https://blackcatinformatics.ca/gmeow/";
const SKOLEM_BASE: &str = "https://blackcatinformatics.ca/gmeow/.well-known/genid/";

const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const RDF_REIFIES: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies";
const RDFS_DOMAIN: &str = "http://www.w3.org/2000/01/rdf-schema#domain";
const RDFS_RANGE: &str = "http://www.w3.org/2000/01/rdf-schema#range";
const OWL_CLASS: &str = "http://www.w3.org/2002/07/owl#Class";
const OWL_OBJECT_PROPERTY: &str = "http://www.w3.org/2002/07/owl#ObjectProperty";
const OWL_DATATYPE_PROPERTY: &str = "http://www.w3.org/2002/07/owl#DatatypeProperty";
const OWL_ANNOTATION_PROPERTY: &str = "http://www.w3.org/2002/07/owl#AnnotationProperty";
const OWL_SAME_AS: &str = "http://www.w3.org/2002/07/owl#sameAs";

const GM_DISPLAYABLE: &str = "https://blackcatinformatics.ca/gmeow/displayable";
const GM_COARSEN_TO: &str = "https://blackcatinformatics.ca/gmeow/coarsenTo";
const GM_COARSEN_GUARDED: &str = "https://blackcatinformatics.ca/gmeow/coarsenGuarded";
const GM_APPELLATION: &str = "https://blackcatinformatics.ca/gmeow/Appellation";
const GM_STATEMENT_METADATA: &str = "https://blackcatinformatics.ca/gmeow/StatementMetadata";
const GM_Q_SUBJECT: &str = "https://blackcatinformatics.ca/gmeow/qSubject";
const GM_Q_PREDICATE: &str = "https://blackcatinformatics.ca/gmeow/qPredicate";
const GM_Q_OBJECT: &str = "https://blackcatinformatics.ca/gmeow/qObject";
const GM_Q_OBJECT_LITERAL: &str = "https://blackcatinformatics.ca/gmeow/qObjectLiteral";
const GM_MAPPED_FROM: &str = "https://blackcatinformatics.ca/gmeow/mappedFrom";
const GM_CONFIDENCE: &str = "https://blackcatinformatics.ca/gmeow/confidence";
const SCHEMA_SAME_AS: &str = "https://schema.org/sameAs";
const SAME_AS_MIRROR_RULE: &str = "https://blackcatinformatics.ca/gmeow/rules/sameAsMirror";

const STRONG_CLASS_PREDICATES: &[&str] = &["owl:equivalentClass", "skos:exactMatch"];
const STRONG_PROPERTY_PREDICATES: &[&str] = &["owl:equivalentProperty", "skos:exactMatch"];

const PREFIXES: &[(&str, &str)] = &[
    ("gmeow", GM),
    ("rdf", "http://www.w3.org/1999/02/22-rdf-syntax-ns#"),
    ("rdfs", "http://www.w3.org/2000/01/rdf-schema#"),
    ("owl", "http://www.w3.org/2002/07/owl#"),
    ("xsd", "http://www.w3.org/2001/XMLSchema#"),
    ("skos", "http://www.w3.org/2004/02/skos/core#"),
    ("schema", "https://schema.org/"),
    ("foaf", "http://xmlns.com/foaf/0.1/"),
    ("doap", "http://usefulinc.com/ns/doap#"),
    ("vcard", "http://www.w3.org/2006/vcard/ns#"),
    ("vcardx", "http://www.w3.org/2006/vcard/ns#"),
    ("org", "http://www.w3.org/ns/org#"),
    ("time", "http://www.w3.org/2006/time#"),
    ("sioc", "http://rdfs.org/sioc/ns#"),
    ("bibo", "http://purl.org/ontology/bibo/"),
    ("bf", "http://id.loc.gov/ontologies/bibframe/"),
    ("bibframe", "http://id.loc.gov/ontologies/bibframe/"),
    ("gedcom", "http://www.w3.org/2000/10/swap/pim/gedcom#"),
    ("rel", "http://purl.org/vocab/relationship/"),
    ("cc", "http://creativecommons.org/ns#"),
    ("odrl", "http://www.w3.org/ns/odrl/2/"),
    ("dcterms", "http://purl.org/dc/terms/"),
    ("dc", "http://purl.org/dc/elements/1.1/"),
    ("spdx", "http://spdx.org/rdf/terms#"),
    ("prov", "http://www.w3.org/ns/prov#"),
    ("geo", "http://www.opengis.net/ont/geosparql#"),
    ("geosparql", "http://www.opengis.net/ont/geosparql#"),
    ("sosa", "http://www.w3.org/ns/sosa/"),
    ("ical", "http://www.w3.org/2002/12/cal/ical#"),
    ("oa", "http://www.w3.org/ns/oa#"),
    ("iiif", "http://iiif.io/api/presentation/3#"),
    ("exif", "http://www.w3.org/2003/12/exif/ns#"),
    ("wgs84", "http://www.w3.org/2003/01/geo/wgs84_pos#"),
    ("mads", "http://www.loc.gov/mads/rdf/v1#"),
    ("codemeta", "https://codemeta.github.io/terms/"),
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TransformReportNative {
    pub base_nt: String,
    pub base_plus_derived_nt: String,
    pub gts_bytes: Vec<u8>,
    /// Complete native input receipt, including exact declaration omissions.
    pub gts_ingestion: purrdf::gts_compose::IngestReport,
    pub asserted: usize,
    pub saturated: usize,
    pub projected: usize,
    pub suppressed_dropped: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellInput {
    pub iri: String,
    pub subject: String,
    pub predicate_curie: String,
    pub object: String,
    pub confidence: Option<gmeow_logic_compile::ir::UnitInterval>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivedRowNative {
    pub subject: String,
    pub predicate: String,
    pub object: String,
    pub reifier: String,
    pub annotations: Vec<(String, String)>,
}

/// The same admitted input cell is shared by the edge index; no second lowering.
type Cell = CellInput;

type EdgeMap = BTreeMap<String, Vec<Cell>>;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct TripleKey(String, String, String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct AnnotationKey(String, AnnotationValue);

/// The actual value domain emitted by derivation provenance.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum AnnotationValue {
    Iri(String),
    Numeric(gmeow_logic_compile::ir::UnitInterval),
}

impl AnnotationValue {
    fn term(&self) -> RdfTerm {
        match self {
            Self::Iri(value) => RdfTerm::iri(value),
            Self::Numeric(value) => RdfTerm::literal(value.literal().clone()),
        }
    }
}

/// A derived triple. The subject is an IRI (a skolemized blank becomes a skolem IRI,
/// and every materialized/projected subject is an IRI), the predicate is an IRI, and
/// the object is any term.
#[derive(Debug, Clone)]
struct DerivedTriple {
    subject: RdfTerm,
    predicate: String,
    object: RdfTerm,
    annotations: BTreeSet<AnnotationKey>,
}

#[derive(Debug, Clone, Default)]
struct SuppressionVocab {
    bearer_props: Vec<String>,
    appellation_domain_props: BTreeSet<String>,
    appellation_classes: BTreeSet<String>,
    coarsen_guarded: BTreeSet<String>,
}

// ── Native flat triple store ─────────────────────────────────────────────────────

/// A transient, flat (un-folded) native index, built once and queried read-only.
/// Owned input rows are released after indexing. The row count preserves the
/// transform's existing input/output accounting without retaining a second carrier.
///
/// The dataset is built with the FLAT codec ([`purrdf::flat_dataset_from_quads`]):
/// `rdf:reifies` / quoted-triple rows stay plain quads (no RDF 1.2 fold), exactly as
/// oxigraph's `Store` held them. The final GTS path folds the native quad stream.
struct Graph {
    row_count: usize,
    ds: Arc<RdfDataset>,
}

impl Graph {
    fn from_quads(quads: &[RdfQuad]) -> gmeow_errors::Result<Self> {
        let ds = purrdf::flat_dataset_from_quads(quads).map_err(|e| {
            gmeow_errors::Diag::of_kind(crate::error::Transform {
                message: format!("flat dataset build failed: {e}"),
            })
        })?;
        Ok(Self {
            row_count: quads.len(),
            ds,
        })
    }

    /// Select the default graph. Already-flat default inputs share their native
    /// carrier directly; other inputs stream only selected assertions into the
    /// flat index, including the RDF 1.2 statement layer in that graph.
    fn from_default_dataset(source: &Arc<RdfDataset>) -> gmeow_errors::Result<Self> {
        if source.reifiers().next().is_none()
            && source.annotations().next().is_none()
            && source.named_graphs().next().is_none()
        {
            return Ok(Self {
                row_count: source.quad_count(),
                ds: Arc::clone(source),
            });
        }
        let quads: Vec<RdfQuad> = purrdf::native_quads::flat_rdf_quads(source)
            .filter(|quad| quad.graph_name.is_none())
            .collect();
        Self::from_quads(&quads)
    }

    fn id(&self, value: &TermValue) -> Option<TermId> {
        self.ds.as_ref().term_id_by_value(value)
    }

    fn iri_id(&self, iri: &str) -> Option<TermId> {
        self.id(&TermValue::iri(iri))
    }

    fn len(&self) -> usize {
        self.row_count
    }

    /// Scan `(s?, p?, o?)` in the DEFAULT graph, yielding the resolved owned quads. The
    /// transform only ever queried the default graph.
    fn scan(&self, s: Option<TermId>, p: Option<TermId>, o: Option<TermId>) -> Vec<OwnedTriple> {
        let mut out = Vec::new();
        for q in self.ds.quads_for_pattern(s, p, o, GraphMatch::Default) {
            out.push(OwnedTriple {
                subject: resolve_term(&self.ds, q.s),
                predicate: resolve_term(&self.ds, q.p),
                object: resolve_term(&self.ds, q.o),
            });
        }
        out
    }

    /// All default-graph quads (subject/predicate/object resolved), in dataset order.
    fn default_triples(&self) -> Vec<OwnedTriple> {
        self.scan(None, None, None)
    }
}

/// A resolved default-graph triple, terms by value.
#[derive(Debug, Clone)]
struct OwnedTriple {
    subject: RdfTerm,
    predicate: RdfTerm,
    object: RdfTerm,
}

/// Resolve a dataset-local term id into an owned [`RdfTerm`].
fn resolve_term(ds: &RdfDataset, id: TermId) -> RdfTerm {
    match ds.resolve(id) {
        TermRef::Iri(iri) => RdfTerm::iri(iri.to_owned()),
        TermRef::Blank { label, scope } => {
            // A flat store's blank labels are scope-qualified; the transform inputs are
            // already canonicalized/skolemized so blanks never survive past
            // skolemization, but resolve faithfully if one appears.
            let _ = scope;
            RdfTerm::blank_node(label.to_owned())
        }
        TermRef::Literal {
            lexical,
            datatype,
            language,
            direction,
        } => {
            let lit = if let Some(lang) = language {
                let mut l = RdfLiteral::language_tagged(lexical.to_owned(), lang.to_owned());
                l.direction = direction;
                l
            } else {
                let dt = ds.resolve(datatype);
                match dt {
                    TermRef::Iri(dt_iri) => {
                        RdfLiteral::typed(lexical.to_owned(), dt_iri.to_owned())
                    }
                    _ => RdfLiteral::simple(lexical.to_owned()),
                }
            };
            RdfTerm::literal(lit)
        }
        TermRef::Triple { s, p, o } => {
            let st = resolve_term(ds, s);
            let pt = resolve_term(ds, p);
            let ot = resolve_term(ds, o); // codespell:ignore ot
            let predicate = match pt {
                RdfTerm::Iri(iri) => iri,
                other => other.to_string(),
            };
            RdfTerm::triple(purrdf::RdfTriple::new(st, predicate, ot)) // codespell:ignore ot
        }
    }
}

/// Return the deterministic skolemized default graph as N-Triples.
pub fn skolemize_nt(raw_nt: &str) -> gmeow_errors::Result<String> {
    let graph = skolemized_graph(raw_nt)?;
    dump_nt(&graph)
}

/// Compute only E(G), returning row-shaped data for the Python compatibility API.
pub fn saturate_nt(
    abox_nt: &str,
    ontology_nt: &str,
    cells: &[CellInput],
    denied: &[(String, String, String)],
) -> gmeow_errors::Result<Vec<DerivedRowNative>> {
    let abox = parse_graph(abox_nt.as_bytes())?;
    let onto = parse_graph(ontology_nt.as_bytes())?;
    let denied = denied.iter().cloned().collect();
    let vocab = suppression_vocab(&onto)?;
    let derived = saturate_graph(&abox, &onto, cells, &denied, &vocab)?;
    Ok(derived_to_rows(&derived))
}

/// Compute MAXIMAL(G) over serialized inputs.
///
/// `tag_map` is the projection-boundary internal→public BCP-47 language-tag
/// remap (empty = no-op). It is applied to the base+derived quad stream — and
/// therefore to both `base_plus_derived_nt` and `gts_bytes` — before this
/// function returns: `saturate_graph`/`projection_derived` run their CONSTRUCTs
/// over `abox ∪ onto`, and a profile CONSTRUCT (e.g. the `ontolex` profile's
/// static exonym/endonym catalog) can copy an internally-tagged ontology
/// literal straight through to a derived triple. Without this retag, that
/// internal `x-gmeow-*` tag would leak into every consumer-facing MAXIMAL(G)
/// output regardless of source content — the exact class of regression the
/// self-sufficiency parity harness (`gmeow-cli/tests/self_sufficiency.rs`)
/// pins. Reuses [`crate::projections::retag_quads`], the SAME retag already
/// applied at the `project`/`export` projection boundaries (Principle 4: one
/// canonical source), rather than re-deriving the rule here.
pub fn transform_nt(
    raw_nt: &str,
    ontology_nt: &str,
    cells: &[CellInput],
    denied: &[(String, String, String)],
    projection_programs: &[crate::projection_execution::PreparedProjectionProfile],
    tag_map: &TagMap,
) -> gmeow_errors::Result<TransformReportNative> {
    let source = purrdf::parse_dataset(raw_nt.as_bytes(), "application/n-triples", None)?;
    TransformProgram::prepare(ontology_nt, cells, denied, projection_programs, tag_map)?
        .execute_default_graph(&source)?
        .into_text()
}

/// Corpus-independent analyses and prepared projection operations for MAXIMAL(G).
/// Each execution owns its query state; only immutable ontology and plans are shared.
pub struct TransformProgram {
    ontology: Graph,
    class_edges: EdgeMap,
    property_edges: EdgeMap,
    vocab: SuppressionVocab,
    projections: Vec<crate::projection_execution::PreparedProjectionProfile>,
    tag_map: TagMap,
}

impl TransformProgram {
    /// Prepare every selected input once. A malformed operation fails before any file runs.
    pub fn prepare(
        ontology_nt: &str,
        cells: &[CellInput],
        denied: &[(String, String, String)],
        projection_programs: &[crate::projection_execution::PreparedProjectionProfile],
        tag_map: &TagMap,
    ) -> gmeow_errors::Result<Self> {
        let ontology = parse_graph(ontology_nt.as_bytes())?;
        let denied = denied.iter().cloned().collect();
        let (class_edges, property_edges) = build_strong_edges(cells, &ontology, &denied)?;
        let vocab = suppression_vocab(&ontology)?;
        let projections = projection_programs.to_vec();
        Ok(Self {
            ontology,
            class_edges,
            property_edges,
            vocab,
            projections,
            tag_map: tag_map.clone(),
        })
    }

    /// Transform the selected default graph, retaining the native output and the complete
    /// distribution bundle. Named graphs are outside this operation's explicit input scope.
    pub fn execute_default_graph(
        &self,
        source: &Arc<RdfDataset>,
    ) -> gmeow_errors::Result<TransformDatasetReport> {
        let input = Graph::from_default_dataset(source)?;
        let mut abox = skolemized_dataset(&input.ds)?;
        let suppressed = suppressed_nodes(&abox, &self.vocab)?;
        if !suppressed.is_empty() {
            abox = published_graph(&abox, &suppressed)?;
        }
        let saturated =
            saturate_with_edges(&abox, &self.class_edges, &self.property_edges, &self.vocab)?;
        let saturated_count = saturated.len();
        let projected = projection_derived(&abox, &self.ontology, &self.projections, &suppressed)?;
        let projected_count = projected.len();
        let derived = merge_derived(saturated, projected);
        let maximal = base_plus_derived_graph(&abox, &derived, &self.tag_map)?;
        let emission = gts_from_maximal(&maximal, &derived, &self.tag_map)?;
        Ok(TransformDatasetReport {
            asserted: abox.len(),
            saturated: saturated_count,
            projected: projected_count,
            suppressed_dropped: suppressed.len(),
            base: abox.ds,
            dataset: maximal.ds,
            gts_bytes: emission.bytes,
            gts_ingestion: emission.ingestion,
        })
    }
}

/// The complete transform result before requesting textual graph projections.
#[derive(Debug, Clone)]
pub struct TransformDatasetReport {
    /// Published, skolemized source before derivation.
    pub base: Arc<RdfDataset>,
    /// Public-tagged source and derivations, consumed directly by downstream checks.
    pub dataset: Arc<RdfDataset>,
    /// Complete distribution bundle, including derivation provenance.
    pub gts_bytes: Vec<u8>,
    /// Complete native input receipt, including exact declaration omissions.
    pub gts_ingestion: purrdf::gts_compose::IngestReport,
    pub asserted: usize,
    pub saturated: usize,
    pub projected: usize,
    pub suppressed_dropped: usize,
}

impl TransformDatasetReport {
    /// Render the existing consumer-facing text outputs without reparsing either graph.
    pub fn into_text(self) -> gmeow_errors::Result<TransformReportNative> {
        let render = |dataset: &RdfDataset| {
            let bytes = purrdf::serialize_dataset(
                dataset,
                "application/n-triples",
                purrdf::SerializeGraph::DefaultGraph,
            )?;
            String::from_utf8(bytes).ctx("transform output is not UTF-8")
        };
        Ok(TransformReportNative {
            base_nt: render(&self.base)?,
            base_plus_derived_nt: render(&self.dataset)?,
            gts_bytes: self.gts_bytes,
            gts_ingestion: self.gts_ingestion,
            asserted: self.asserted,
            saturated: self.saturated,
            projected: self.projected,
            suppressed_dropped: self.suppressed_dropped,
        })
    }
}

fn skolemized_graph(raw_nt: &str) -> gmeow_errors::Result<Graph> {
    // Relabel the parsed graph using PurRDF's canonical profile before deriving
    // deterministic skolem IRIs.
    let parsed = purrdf::parse_dataset(
        raw_nt.as_bytes(),
        NativeRdfFormat::NTriples.media_type(),
        None,
    )
    .ctx("skolem input parse failed")?;
    let flat = Graph::from_quads(&purrdf::flat_rdf_quads_from_dataset(&parsed))?;
    skolemized_dataset(&flat.ds)
}

fn skolemized_dataset(parsed: &RdfDataset) -> gmeow_errors::Result<Graph> {
    let canon = purrdf::canonical_relabel(
        parsed,
        &mut crate::canon_control::admitted(purrdf::CANON_CORPUS_POLICY, None),
    )
    .map_err(|e| {
        gmeow_errors::Diag::of_kind(crate::error::Transform {
            message: format!("canonicalization failed: {e}"),
        })
    })?;

    let mut out = Vec::with_capacity(canon.quad_count());
    for quad in purrdf::native_quads::flat_rdf_quads(&canon) {
        let subject = skolem_term(&quad.subject)?;
        let object = skolem_term(&quad.object)?;
        let predicate = quad.predicate.clone();
        let graph_name = match &quad.graph_name {
            None => None,
            Some(RdfTerm::Iri(iri)) => Some(RdfTerm::iri(iri.clone())),
            Some(RdfTerm::BlankNode(label)) => Some(RdfTerm::iri(format!("{SKOLEM_BASE}{label}"))),
            Some(other) => Some(other.clone()),
        };
        let mut q = RdfQuad::new(subject, predicate, object);
        if let Some(g) = graph_name {
            q = q.in_graph(g);
        }
        out.push(q);
    }
    Graph::from_quads(&out)
}

/// Map a term to its skolemized form: a blank node becomes the deterministic skolem
/// IRI `{SKOLEM_BASE}{label}`; every other term passes through. Recurses into quoted
/// triple components.
fn skolem_term(term: &RdfTerm) -> gmeow_errors::Result<RdfTerm> {
    Ok(match term {
        RdfTerm::Iri(iri) => RdfTerm::iri(iri.clone()),
        RdfTerm::BlankNode(label) => RdfTerm::iri(format!("{SKOLEM_BASE}{label}")),
        RdfTerm::Literal(lit) => RdfTerm::literal(lit.clone()),
        RdfTerm::Triple(triple) => RdfTerm::triple(purrdf::RdfTriple::new(
            skolem_term(&triple.subject)?,
            triple.predicate.clone(),
            skolem_term(&triple.object)?,
        )),
    })
}

fn build_strong_edges(
    cells: &[Cell],
    onto: &Graph,
    denied: &BTreeSet<(String, String, String)>,
) -> gmeow_errors::Result<(EdgeMap, EdgeMap)> {
    let mut class_edges: EdgeMap = BTreeMap::new();
    let mut property_edges: EdgeMap = BTreeMap::new();
    for cell in cells {
        let subject = cell.subject.as_str();
        if !subject.starts_with(GM) {
            continue;
        }
        let denial = (
            curie(subject),
            cell.predicate_curie.clone(),
            curie(cell.object.as_str()),
        );
        if denied.contains(&denial) {
            continue;
        }
        // The GMEOW term is authored in the canonical `logic:` typing vocabulary after the
        // owl:→logic: surface flip, so a `has_type` against the `owl:` marker alone would read
        // false and silently drop the mapping edge. Recognize BOTH spellings (canonical first).
        let is_class =
            has_type(onto, subject, gmeow_ns::LOGIC_CLASS) || has_type(onto, subject, OWL_CLASS);
        let mut is_property = false;
        for (logic_kind, owl_kind) in [
            (gmeow_ns::LOGIC_OBJECT_PROPERTY, OWL_OBJECT_PROPERTY),
            (gmeow_ns::LOGIC_DATATYPE_PROPERTY, OWL_DATATYPE_PROPERTY),
            (gmeow_ns::LOGIC_ANNOTATION_PROPERTY, OWL_ANNOTATION_PROPERTY),
        ] {
            if has_type(onto, subject, logic_kind) || has_type(onto, subject, owl_kind) {
                is_property = true;
                break;
            }
        }
        if is_class && STRONG_CLASS_PREDICATES.contains(&cell.predicate_curie.as_str()) {
            class_edges
                .entry(subject.to_owned())
                .or_default()
                .push(cell.clone());
        } else if is_property && STRONG_PROPERTY_PREDICATES.contains(&cell.predicate_curie.as_str())
        {
            property_edges
                .entry(subject.to_owned())
                .or_default()
                .push(cell.clone());
        }
    }
    Ok((class_edges, property_edges))
}

fn saturate_graph(
    abox: &Graph,
    onto: &Graph,
    cells: &[Cell],
    denied: &BTreeSet<(String, String, String)>,
    vocab: &SuppressionVocab,
) -> gmeow_errors::Result<BTreeMap<TripleKey, DerivedTriple>> {
    let (class_edges, property_edges) = build_strong_edges(cells, onto, denied)?;
    saturate_with_edges(abox, &class_edges, &property_edges, vocab)
}

fn saturate_with_edges(
    abox: &Graph,
    class_edges: &EdgeMap,
    property_edges: &EdgeMap,
    vocab: &SuppressionVocab,
) -> gmeow_errors::Result<BTreeMap<TripleKey, DerivedTriple>> {
    let suppressed = suppressed_nodes(abox, vocab)?;
    let mut derived: BTreeMap<TripleKey, DerivedTriple> = BTreeMap::new();

    if let Some(rdf_type) = abox.iri_id(RDF_TYPE) {
        for q in abox.scan(None, Some(rdf_type), None) {
            if suppressed.contains(&term_token(&q.subject)) {
                continue;
            }
            let RdfTerm::Iri(cls) = &q.object else {
                continue;
            };
            if let Some(edge_cells) = class_edges.get(cls.as_str()) {
                for cell in edge_cells {
                    emit_derived(
                        &mut derived,
                        abox,
                        q.subject.clone(),
                        RDF_TYPE.to_owned(),
                        RdfTerm::iri(cell.object.clone()),
                        cell_annotations(cell),
                    )?;
                }
            }
        }
    }

    for (prop, edge_cells) in property_edges {
        let Some(pred) = abox.iri_id(prop) else {
            continue;
        };
        for q in abox.scan(None, Some(pred), None) {
            if suppressed.contains(&term_token(&q.subject))
                || suppressed.contains(&term_token(&q.object))
            {
                continue;
            }
            if vocab.coarsen_guarded.contains(prop) && has_any(abox, &q.subject, GM_COARSEN_TO) {
                continue;
            }
            for cell in edge_cells {
                emit_derived(
                    &mut derived,
                    abox,
                    q.subject.clone(),
                    cell.object.clone(),
                    q.object.clone(),
                    cell_annotations(cell),
                )?;
            }
        }
    }

    if let Some(same_as) = abox.iri_id(OWL_SAME_AS) {
        for q in abox.scan(None, Some(same_as), None) {
            if suppressed.contains(&term_token(&q.subject))
                || suppressed.contains(&term_token(&q.object))
            {
                continue;
            }
            emit_derived(
                &mut derived,
                abox,
                q.subject,
                SCHEMA_SAME_AS.to_owned(),
                q.object,
                vec![AnnotationKey(
                    GM_MAPPED_FROM.to_owned(),
                    AnnotationValue::Iri(SAME_AS_MIRROR_RULE.to_owned()),
                )],
            )?;
        }
    }

    Ok(derived)
}

fn emit_derived(
    derived: &mut BTreeMap<TripleKey, DerivedTriple>,
    abox: &Graph,
    subject: RdfTerm,
    predicate: String,
    object: RdfTerm,
    annotations: Vec<AnnotationKey>,
) -> gmeow_errors::Result<()> {
    if contains_triple(abox, &subject, &predicate, &object) {
        return Ok(());
    }
    let key = triple_key(&subject, &predicate, &object);
    let row = derived.entry(key).or_insert_with(|| DerivedTriple {
        subject,
        predicate,
        object,
        annotations: BTreeSet::new(),
    });
    row.annotations.extend(annotations);
    Ok(())
}

fn cell_annotations(cell: &Cell) -> Vec<AnnotationKey> {
    let mut rows = vec![AnnotationKey(
        GM_MAPPED_FROM.to_owned(),
        AnnotationValue::Iri(cell.iri.clone()),
    )];
    if let Some(confidence) = &cell.confidence {
        rows.push(AnnotationKey(
            GM_CONFIDENCE.to_owned(),
            AnnotationValue::Numeric(confidence.clone()),
        ));
    }
    rows
}

fn projection_derived(
    abox: &Graph,
    onto: &Graph,
    projection_programs: &[crate::projection_execution::PreparedProjectionProfile],
    suppressed: &BTreeSet<String>,
) -> gmeow_errors::Result<BTreeMap<TripleKey, DerivedTriple>> {
    let projection_input = projection_input_graph(abox, onto)?;
    let onto_subjects = subjects(onto);
    // Strip the `<`/`>` brackets off every onto subject ONCE, up front: the
    // per-quad `derives_from_onto_subject` check below is called once per
    // projection-result quad (potentially thousands, across every projection
    // query), and re-deriving these unbracketed IRIs from `onto_subjects` on
    // every call would be O(quads × onto_subjects) redundant string work.
    let onto_subject_iris: Vec<&str> = onto_subjects
        .iter()
        .filter_map(|s| s.strip_prefix('<').and_then(|s| s.strip_suffix('>')))
        .collect();
    let mut derived: BTreeMap<TripleKey, DerivedTriple> = BTreeMap::new();
    let admitted =
        crate::projection_execution::admit_all(projection_programs, &projection_input.ds)?;
    for program in admitted {
        let name = program.profile().to_owned();
        let alignment = program.identity().to_owned();
        let result = program.execute()?;
        let SparqlResult::Graph(triples) = result else {
            return Err(gmeow_errors::Diag::of_kind(crate::error::Transform {
                message: format!("projection query {name} did not return a graph"),
            }));
        };
        for quad in triples.owned_quads() {
            let subject = quad.subject;
            let object = quad.object;
            // CONSTRUCT predicates are always IRIs; `RdfQuad::predicate` carries the IRI.
            let predicate = quad.predicate;
            let subject_token = term_token(&subject);
            if onto_subjects.contains(&subject_token)
                || derives_from_onto_subject(&subject_token, &onto_subject_iris)
            {
                continue;
            }
            if suppressed.contains(&term_token(&subject))
                || suppressed.contains(&term_token(&object))
            {
                continue;
            }
            emit_derived(
                &mut derived,
                abox,
                subject,
                predicate,
                object,
                vec![AnnotationKey(
                    GM_MAPPED_FROM.to_owned(),
                    AnnotationValue::Iri(alignment.clone()),
                )],
            )?;
        }
    }
    Ok(derived)
}

fn projection_input_graph(abox: &Graph, onto: &Graph) -> gmeow_errors::Result<Graph> {
    let mut quads: Vec<RdfQuad> = Vec::new();
    quads.extend(default_quads(onto));
    quads.extend(default_quads(abox));
    for triple in materialized_claims(abox) {
        quads.push(triple);
    }
    Graph::from_quads(&quads)
}

fn materialized_claims(abox: &Graph) -> Vec<RdfQuad> {
    let mut out = Vec::new();
    for cell in subjects_for_type(abox, GM_STATEMENT_METADATA) {
        let Some(s_term) = value(abox, &cell, GM_Q_SUBJECT) else {
            continue;
        };
        let Some(p_term) = value(abox, &cell, GM_Q_PREDICATE) else {
            continue;
        };
        let mut o_term = value(abox, &cell, GM_Q_OBJECT);
        if o_term.is_none() {
            o_term = value(abox, &cell, GM_Q_OBJECT_LITERAL);
        }
        let Some(o_term) = o_term else {
            continue;
        };
        if !is_subject_term(&s_term) {
            continue;
        }
        let RdfTerm::Iri(predicate) = p_term else {
            continue;
        };
        out.push(RdfQuad::new(s_term, predicate, o_term));
    }
    out
}

fn merge_derived(
    saturated: BTreeMap<TripleKey, DerivedTriple>,
    projected: BTreeMap<TripleKey, DerivedTriple>,
) -> BTreeMap<TripleKey, DerivedTriple> {
    let mut merged = saturated;
    for (key, row) in projected {
        let target = merged.entry(key).or_insert_with(|| DerivedTriple {
            subject: row.subject,
            predicate: row.predicate,
            object: row.object,
            annotations: BTreeSet::new(),
        });
        target.annotations.extend(row.annotations);
    }
    merged
}

fn base_plus_derived_graph(
    base: &Graph,
    derived: &BTreeMap<TripleKey, DerivedTriple>,
    tag_map: &TagMap,
) -> gmeow_errors::Result<Graph> {
    let mut quads: Vec<RdfQuad> = default_quads(base);
    for row in derived.values() {
        quads.push(RdfQuad::new(
            row.subject.clone(),
            row.predicate.clone(),
            row.object.clone(),
        ));
    }
    retag_quads(&mut quads, tag_map);
    Graph::from_quads(&quads)
}

fn gts_from_maximal(
    base_plus_derived: &Graph,
    derived: &BTreeMap<TripleKey, DerivedTriple>,
    tag_map: &TagMap,
) -> gmeow_errors::Result<gmeow_gts_profile::GmeowGtsEmission> {
    let mut builder = purrdf::gts_compose::SnapshotBuilder::new();
    // Fold the native quad stream with PurRDF's same RDF 1.2 ingestion authority.
    let fold = |quads: &[RdfQuad]| {
        purrdf::native_quads::dataset_from_quads(quads).map_err(gmeow_errors::Diag::from)
    };
    let _ingestion = builder.add_view(&base_plus_derived.ds).map_err(|message| {
        gmeow_errors::Diag::of_kind(crate::error::Transform {
            message: message.to_string(),
        })
    })?;
    let mut statements = statement_layer_quads(derived);
    retag_quads(&mut statements, tag_map);
    if !statements.is_empty() {
        let _ingestion = builder
            .add_view(fold(&statements)?.as_ref())
            .map_err(|message| {
                gmeow_errors::Diag::of_kind(crate::error::Transform {
                    message: message.to_string(),
                })
            })?;
    }
    gmeow_gts_profile::emit_gmeow_gts(
        builder,
        Vec::new(),
        Vec::new(),
        None,
        &gmeow_gts_profile::baseline_medium_plan(),
    )
}

fn statement_layer_quads(derived: &BTreeMap<TripleKey, DerivedTriple>) -> Vec<RdfQuad> {
    let mut quads = Vec::new();
    for row in derived.values() {
        let reifier = RdfTerm::iri(reifier_for(&row.subject, &row.predicate, &row.object));
        quads.push(RdfQuad::new(
            reifier.clone(),
            RDF_REIFIES,
            RdfTerm::triple(purrdf::RdfTriple::new(
                row.subject.clone(),
                row.predicate.clone(),
                row.object.clone(),
            )),
        ));
        for annotation in &row.annotations {
            quads.push(RdfQuad::new(
                reifier.clone(),
                annotation.0.clone(),
                annotation.1.term(),
            ));
        }
    }
    quads
}

fn derived_to_rows(derived: &BTreeMap<TripleKey, DerivedTriple>) -> Vec<DerivedRowNative> {
    derived
        .values()
        .map(|row| DerivedRowNative {
            subject: term_token(&row.subject),
            predicate: row.predicate.clone(),
            object: term_token(&row.object),
            reifier: reifier_for(&row.subject, &row.predicate, &row.object),
            annotations: row
                .annotations
                .iter()
                .map(|ann| (ann.0.clone(), term_token(&ann.1.term())))
                .collect(),
        })
        .collect()
}

fn published_graph(abox: &Graph, suppressed: &BTreeSet<String>) -> gmeow_errors::Result<Graph> {
    let mut quads: Vec<RdfQuad> = Vec::new();
    for q in abox.default_triples() {
        if !suppressed.contains(&term_token(&q.subject))
            && !suppressed.contains(&term_token(&q.object))
        {
            quads.push(RdfQuad::new(
                q.subject,
                predicate_iri(&q.predicate),
                q.object,
            ));
        }
    }
    Graph::from_quads(&quads)
}

fn suppression_vocab(onto: &Graph) -> gmeow_errors::Result<SuppressionVocab> {
    let classes = subclass_closure(onto, GM_APPELLATION);
    let view = gmeow_logic_compile::ingest::DslView::new(&onto.ds);
    let mut properties: BTreeSet<String> = BTreeSet::new();
    for predicate in [
        gmeow_ns::LOGIC_DOMAIN,
        gmeow_ns::LOGIC_RANGE,
        RDFS_DOMAIN,
        RDFS_RANGE,
    ] {
        for (subject, _) in subject_objects(onto, predicate) {
            if let Some(prop) = subject_iri(&subject) {
                properties.insert(prop);
            }
        }
    }
    let mut bearer: BTreeSet<String> = BTreeSet::new();
    let mut domain_props: BTreeSet<String> = BTreeSet::new();
    // Every refused signature is reported together, so one run names all of them.
    let mut refusals = Vec::new();
    for prop in properties {
        match view.named_property_signature(&prop) {
            Ok(signature) => {
                if signature
                    .range
                    .iter()
                    .any(|rng| classes.contains(&format!("<{rng}>")))
                {
                    bearer.insert(prop.clone());
                }
                if signature
                    .domain
                    .iter()
                    .any(|dom| classes.contains(&format!("<{dom}>")))
                {
                    domain_props.insert(prop);
                }
            }
            Err(refusal) => refusals.push(refusal.to_string()),
        }
    }
    if !refusals.is_empty() {
        return Err(gmeow_errors::Diag::of_kind(crate::error::Transform {
            message: refusals.join("\n"),
        }));
    }
    let mut coarsen_guarded = BTreeSet::new();
    for (sub, obj) in subject_objects(onto, GM_COARSEN_GUARDED) {
        if matches!(&obj, RdfTerm::Literal(lit) if lit.lexical_form == "true")
            && let Some(prop) = subject_iri(&sub)
        {
            coarsen_guarded.insert(prop);
        }
    }
    Ok(SuppressionVocab {
        bearer_props: bearer.into_iter().collect(),
        appellation_domain_props: domain_props,
        appellation_classes: classes,
        coarsen_guarded,
    })
}

fn suppressed_nodes(
    abox: &Graph,
    vocab: &SuppressionVocab,
) -> gmeow_errors::Result<BTreeSet<String>> {
    let mut suppressed = BTreeSet::new();
    for (subject, object) in subject_objects(abox, GM_DISPLAYABLE) {
        if matches!(&object, RdfTerm::Literal(lit) if lit.lexical_form == "false" || lit.lexical_form == "0")
        {
            suppressed.insert(term_token(&subject));
        }
    }
    if suppressed.is_empty() {
        return Ok(suppressed);
    }

    let mut appellations = BTreeSet::new();
    for cls in &vocab.appellation_classes {
        for subject in subjects_for_type_token(abox, cls) {
            appellations.insert(subject);
        }
    }
    for prop in &vocab.appellation_domain_props {
        for (subject, _object) in subject_objects(abox, prop) {
            appellations.insert(term_token(&subject));
        }
    }

    let mut extra = BTreeSet::new();
    for prop in &vocab.bearer_props {
        for (bearer, appellation) in subject_objects(abox, prop) {
            if suppressed.contains(&term_token(&bearer))
                && appellations.contains(&term_token(&appellation))
            {
                extra.insert(term_token(&appellation));
            }
        }
    }
    suppressed.extend(extra);
    Ok(suppressed)
}

/// `graph` here is `onto`/`ontology_nt` — `ontology/gmeow.ttl` ⊕ every slice
/// `module.ttl`, parsed directly from the committed AUTHORED sources (see
/// `ontology_source_files` in `crates/pipeline/src/scoreboards.rs`), never a
/// lowered `rdfs:`-only projection. So this closure must scan both the canonical
/// `logic:subClassOf` edge and its `rdfs:` projection (gmeow_ns::SUB_CLASS_OF
/// doctrine; crates/ns/src/lib.rs:106-166) or a re-authored Appellation subclass
/// silently drops out of the suppression vocabulary.
fn subclass_closure(graph: &Graph, root: &str) -> BTreeSet<String> {
    let mut closure = BTreeSet::new();
    closure.insert(format!("<{root}>"));
    let mut edges: Vec<(RdfTerm, RdfTerm)> = Vec::new();
    for predicate in gmeow_ns::SUB_CLASS_OF {
        edges.extend(subject_objects(graph, predicate));
    }
    loop {
        let mut grew = false;
        for (sub, sup) in &edges {
            if closure.contains(&term_token(sup)) && !closure.contains(&term_token(sub)) {
                closure.insert(term_token(sub));
                grew = true;
            }
        }
        if !grew {
            return closure;
        }
    }
}

fn subjects_for_type(graph: &Graph, class: &str) -> Vec<RdfTerm> {
    let (Some(rdf_type), Some(cls)) = (graph.iri_id(RDF_TYPE), graph.iri_id(class)) else {
        return Vec::new();
    };
    graph
        .scan(None, Some(rdf_type), Some(cls))
        .into_iter()
        .map(|q| q.subject)
        .collect()
}

fn subjects_for_type_token(graph: &Graph, class_token: &str) -> Vec<String> {
    let Ok(class) = iri_from_token(class_token) else {
        return Vec::new();
    };
    subjects_for_type(graph, &class)
        .iter()
        .map(term_token)
        .collect()
}

fn subject_objects(graph: &Graph, predicate: &str) -> Vec<(RdfTerm, RdfTerm)> {
    let Some(pred) = graph.iri_id(predicate) else {
        return Vec::new();
    };
    graph
        .scan(None, Some(pred), None)
        .into_iter()
        .map(|q| (q.subject, q.object))
        .collect()
}

fn value(graph: &Graph, subject: &RdfTerm, predicate: &str) -> Option<RdfTerm> {
    let subj_id = graph.id(&term_value(subject))?;
    let pred = graph.iri_id(predicate)?;
    graph
        .scan(Some(subj_id), Some(pred), None)
        .into_iter()
        .next()
        .map(|q| q.object)
}

fn subjects(graph: &Graph) -> BTreeSet<String> {
    graph
        .default_triples()
        .iter()
        .map(|q| term_token(&q.subject))
        .collect()
}

/// Whether `subject_token` (an already-bracketed IRI token, e.g.
/// `<https://…/appAbkhazianExonym-form>`) is a FRESHLY MINTED individual derived
/// from an onto-only subject — i.e. its IRI is a proper string extension of some
/// `onto_subjects` entry.
///
/// Closes a coverage gap in the exact-match guard `onto_subjects.contains(..)`:
/// that guard only catches a projection CONSTRUCT that re-emits an onto
/// subject's IRI verbatim, not one that mints a fresh sub-resource IRI off it
/// (the common `BIND(IRI(CONCAT(STR(?onto_individual), "-form")))` idiom several
/// projection profiles use, e.g. `ontolex`'s per-Appellation lexical Form). Both
/// guards exist for the SAME reason: `MAXIMAL(G) = G + E(G) + P(G)` projects
/// facts *about the instance data*, so a CONSTRUCT result whose driving
/// individual is purely ontology/reference-catalog content (never in `abox`)
/// is NOT a derived fact about the transpiled instance — without this check, a
/// profile whose WHERE clause matches static ontology-authored reference data
/// (e.g. the imported `imports/languages-reference.ttl` catalog) leaks that
/// ENTIRE static catalog into every MAXIMAL(G) transform, regardless of the
/// actual instance content.
fn derives_from_onto_subject(subject_token: &str, onto_subject_iris: &[&str]) -> bool {
    // Tokens are bracketed IRIs (`<https://…>`); compare the INNER IRI text, not
    // the bracketed token — `<...Exonym-form>` does not `starts_with`
    // `<...Exonym>` (the closing `>` breaks the naive bracketed prefix match),
    // but the inner IRI `...Exonym-form` does start with `...Exonym`. Callers
    // pre-strip the brackets off `onto_subject_iris` ONCE (this runs once per
    // projection-result quad, so re-deriving the onto side's unbracketed IRIs
    // on every call would be redundant O(quads × onto_subjects) string work).
    let Some(subject_iri) = subject_token
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
    else {
        return false;
    };
    onto_subject_iris
        .iter()
        .any(|onto_iri| onto_iri.len() < subject_iri.len() && subject_iri.starts_with(onto_iri))
}

fn has_type(graph: &Graph, subject: &str, class: &str) -> bool {
    let (Some(s), Some(p), Some(o)) = (
        graph.iri_id(subject),
        graph.iri_id(RDF_TYPE),
        graph.iri_id(class),
    ) else {
        return false;
    };
    !graph.scan(Some(s), Some(p), Some(o)).is_empty()
}

fn has_any(graph: &Graph, subject: &RdfTerm, predicate: &str) -> bool {
    let (Some(s), Some(p)) = (graph.id(&term_value(subject)), graph.iri_id(predicate)) else {
        return false;
    };
    !graph.scan(Some(s), Some(p), None).is_empty()
}

fn contains_triple(graph: &Graph, subject: &RdfTerm, predicate: &str, object: &RdfTerm) -> bool {
    let (Some(s), Some(p), Some(o)) = (
        graph.id(&term_value(subject)),
        graph.iri_id(predicate),
        graph.id(&term_value(object)),
    ) else {
        return false;
    };
    !graph.scan(Some(s), Some(p), Some(o)).is_empty()
}

/// The default-graph quads of `graph`, as owned `RdfQuad`s (no graph name).
fn default_quads(graph: &Graph) -> Vec<RdfQuad> {
    graph
        .default_triples()
        .into_iter()
        .map(|q| RdfQuad::new(q.subject, predicate_iri(&q.predicate), q.object))
        .collect()
}

fn dump_nt(graph: &Graph) -> gmeow_errors::Result<String> {
    // Serialize the FLAT default graph to N-Triples, matching oxigraph's
    // `dump_graph_to_writer(DefaultGraph, NTriples)`: every default-graph quad as a
    // single `s p o .` line, in canonical dataset order.
    let bytes = purrdf::serialize_dataset(
        graph.ds.as_ref(),
        NativeRdfFormat::NTriples.media_type(),
        purrdf::SerializeGraph::DefaultGraph,
    )
    .ctx("N-Triples serialization failed")?;
    String::from_utf8(bytes).ctx("N-Triples output is not UTF-8")
}

fn subject_iri(subject: &RdfTerm) -> Option<String> {
    match subject {
        RdfTerm::Iri(n) => Some(n.clone()),
        _ => None,
    }
}

/// Whether a term can stand in subject position (IRI or blank node).
fn is_subject_term(term: &RdfTerm) -> bool {
    matches!(term, RdfTerm::Iri(_) | RdfTerm::BlankNode(_))
}

/// The IRI of a predicate term (predicates are always IRIs).
fn predicate_iri(term: &RdfTerm) -> String {
    match term {
        RdfTerm::Iri(iri) => iri.clone(),
        other => other.to_string(),
    }
}

/// The dataset-independent value of a term, for `term_id_by_value` lookups.
fn term_value(term: &RdfTerm) -> TermValue {
    match term {
        RdfTerm::Iri(iri) => TermValue::iri(iri.clone()),
        RdfTerm::BlankNode(label) => TermValue::blank(label.clone()),
        RdfTerm::Literal(lit) => literal_value(lit),
        RdfTerm::Triple(triple) => TermValue::Triple {
            s: term_value(&triple.subject).into(),
            p: TermValue::iri(triple.predicate.clone()).into(),
            o: term_value(&triple.object).into(),
        },
    }
}

fn literal_value(lit: &RdfLiteral) -> TermValue {
    if let Some(lang) = &lit.language {
        TermValue::lang_literal(lit.lexical_form.clone(), lang)
    } else if let Some(dt) = &lit.datatype {
        TermValue::typed_literal(lit.lexical_form.clone(), dt.clone())
    } else {
        TermValue::simple_literal(lit.lexical_form.clone())
    }
}

/// The N-Triples token of a term — `<iri>` / `_:label` / a typed/lang literal —
/// byte-identical to oxigraph's `Term::to_string()` for the terms this kernel handles
/// (the native renderer is the single source of truth, [`purrdf::RdfTerm`]'s
/// `Display`). This feeds the content-addressed reifier hash and the statement-layer
/// N-Triples, so its byte stability is reasoning-critical.
fn term_token(term: &RdfTerm) -> String {
    term.to_string()
}

fn triple_key(subject: &RdfTerm, predicate: &str, object: &RdfTerm) -> TripleKey {
    TripleKey(
        term_token(subject),
        format!("<{predicate}>"),
        term_token(object),
    )
}

fn reifier_for(subject: &RdfTerm, predicate: &str, object: &RdfTerm) -> String {
    let mut hasher = Sha256::new();
    hasher.update(
        format!(
            "{}|<{}>|{}",
            term_token(subject),
            predicate,
            term_token(object)
        )
        .as_bytes(),
    );
    let digest = hasher.finalize();
    format!(
        "{GM}derivations/{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7]
    )
}

fn curie(iri: &str) -> String {
    static SORTED_PREFIXES: OnceLock<Vec<(&'static str, &'static str)>> = OnceLock::new();
    let prefixes = SORTED_PREFIXES.get_or_init(|| {
        let mut prefixes = PREFIXES.to_vec();
        prefixes.sort_by_key(|(_, ns)| std::cmp::Reverse(ns.len()));
        prefixes
    });
    for (prefix, ns) in prefixes {
        if let Some(local) = iri.strip_prefix(ns) {
            return format!("{prefix}:{local}");
        }
    }
    iri.to_owned()
}

fn iri_from_token(token: &str) -> gmeow_errors::Result<String> {
    token
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
        .map(str::to_owned)
        .ok_or_else(|| {
            gmeow_errors::Diag::of_kind(crate::error::Transform {
                message: format!("expected IRI token, got {token:?}"),
            })
        })
}

fn parse_graph(data: &[u8]) -> gmeow_errors::Result<Graph> {
    let parsed = purrdf::parse_dataset(data, NativeRdfFormat::NTriples.media_type(), None)
        .ctx("RDF parse failed")?;
    // Un-fold to the flat quad stream so `rdf:reifies` / quoted-triple rows stay plain
    // quads (the old oxigraph `Store` held them flat), then re-freeze flat.
    let flat = purrdf::flat_rdf_quads_from_dataset(parsed.as_ref());
    Graph::from_quads(&flat)
}

#[path = "transform.tests.rs"]
#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "transform_test_support.rs"]
mod test_support;
#[cfg(test)]
use test_support::XSD_DECIMAL;
