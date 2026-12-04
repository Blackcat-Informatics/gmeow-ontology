// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The LOZE grounding-target inventory, derived from the pinned upstream RDF.
//!
//! The pinned release is vendored verbatim under `imports/loze/`: five Turtle modules and the
//! separate concretization rule. [`derive`] parses each module with the native RDF codec and
//! computes, never transcribes:
//!
//! * one `named` row per named class or property (the grounding targets),
//! * one `axiom` row per formal commitment attached to the named construct that owns it:
//!   every anonymous class or datatype expression, every inverse and transitive law, every
//!   partition (`owl:disjointUnionOf`), and the plain subsumption, signature, equivalence and
//!   disjointness axioms,
//! * one `definition` row per `skos:definition`, the commitments stated in prose only,
//! * one `rule` row for the concretization rule, a target of its own.
//!
//! Every row names its source module, that module's SHA-256 digest and its owning construct.
//! [`Inventory::findings`] is the inventory check: a module whose bytes differ from the pin,
//! a per-module count that differs from the baseline, a total other than the baseline, an IRI
//! declared more than once (so a removal plus a duplicate cannot hide behind an unchanged
//! total), an anonymous node no named construct owns, and any statement the derivation cannot
//! classify. Nothing here writes to the pinned source: derivation consumes bytes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::path::Path;

use gmeow_errors::Diag;
use purrdf::RdfTerm;
use purrdf::iri::vocab::{owl, rdf, rdfs, skos};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::error;

/// Repository and revision the vendored bytes are pinned to.
const REPOSITORY: &str = "https://github.com/Semantic-partners/loze";
const COMMIT: &str = "8c4910104c778be55eed565c290eed85baf1f089";
const NAMESPACE: &str = "https://loze-ontology.org/";
/// Directory of the vendored pinned source, relative to the repository root.
pub(crate) const SOURCE_DIR: &str = "imports/loze";
/// The committed, derived inventory, relative to the repository root.
pub(crate) const INVENTORY_PATH: &str = "imports/loze/inventory.json";
const RULE_PATH: &str = "inference-rules/concretization-inheritance.rq";
const RULE_SHA256: &str = "50856223101250abd583ab49c2a616f5bbfea386a3c77d0658149ac8a302de06";
const RULE_MODULE: &str = "concretization-rule";
const TOTAL_BASELINE: usize = 109;
const SCHEMA: &str = "gmeow.loze-inventory/1";

/// `(key, file, ontology IRI, SHA-256, named-construct baseline)` for each pinned module.
const MODULES: [(&str, &str, &str, &str, usize); 5] = [
    (
        "foundation",
        "loze-foundation.ttl",
        "https://loze-ontology.org/",
        "b89995289caf3b48ee3abaa643727054aa15040a22601e102ec044581ee0e842",
        63,
    ),
    (
        "materials-and-composition",
        "materials-and-composition.ttl",
        "https://loze-ontology.org/materials-and-composition",
        "b7571192eb59de137a967f8088c34d84bef3b9529b13a1d4dac3abe8146a32c4",
        8,
    ),
    (
        "temporal-relations",
        "temporal-relations.ttl",
        "https://loze-ontology.org/temporal-relations",
        "3d17f527773457c4fd0a2f872bb9fe0ddf18e6824d95120cff7702e940e2fd3d",
        15,
    ),
    (
        "artefacts-information-and-instructions",
        "artefacts-information-and-instructions.ttl",
        "https://loze-ontology.org/artefacts-information-and-instructions",
        "7f8dfa39a8dbc5240933f81485a1424a5b2b7cbfe2146264932ee956678b31af",
        9,
    ),
    (
        "suggested-social-extension",
        "suggested-social-extension.ttl",
        "https://loze-ontology.org/suggested-social-extension",
        "59c6a2541bfc3131fd9cfe4a939957a50cd5f1e0e8e8cd28b98867f9cea75a5f",
        14,
    ),
];

/// One pinned module: where it lives, who it claims to be and what it must contain.
#[derive(Debug, Clone)]
pub(crate) struct ModuleSpec {
    pub key: String,
    pub file: String,
    pub ontology_iri: String,
    pub sha256: String,
    pub baseline: usize,
}

/// The pinned identity and baseline the derived inventory is checked against.
#[derive(Debug, Clone)]
pub(crate) struct Pin {
    pub repository: String,
    pub commit: String,
    pub namespace: String,
    pub modules: Vec<ModuleSpec>,
    pub rule_path: String,
    pub rule_sha256: String,
    pub total: usize,
}

impl Pin {
    /// The pinned LOZE release.
    #[must_use]
    pub(crate) fn loze() -> Self {
        Self {
            repository: REPOSITORY.to_owned(),
            commit: COMMIT.to_owned(),
            namespace: NAMESPACE.to_owned(),
            modules: MODULES
                .iter()
                .map(|(key, file, iri, sha256, baseline)| ModuleSpec {
                    key: (*key).to_owned(),
                    file: (*file).to_owned(),
                    ontology_iri: (*iri).to_owned(),
                    sha256: (*sha256).to_owned(),
                    baseline: *baseline,
                })
                .collect(),
            rule_path: RULE_PATH.to_owned(),
            rule_sha256: RULE_SHA256.to_owned(),
            total: TOTAL_BASELINE,
        }
    }

    /// Raw-content URL of a pinned file at the pinned revision.
    #[must_use]
    pub(crate) fn raw_url(&self, relative: &str) -> String {
        let host = self.repository.replace("https://github.com/", "");
        format!(
            "https://raw.githubusercontent.com/{host}/{}/{relative}",
            self.commit
        )
    }
}

/// The bytes of the pinned source, one entry per [`Pin::modules`] entry plus the rule.
#[derive(Debug)]
pub(crate) struct Sources {
    modules: Vec<Vec<u8>>,
    rule: Vec<u8>,
}

impl Sources {
    /// Read the pinned files under `dir`. Read-only.
    pub(crate) fn read(dir: &Path, pin: &Pin) -> Result<Self, Diag> {
        let load = |relative: &str| {
            let path = dir.join(relative);
            std::fs::read(&path).map_err(|e| error::source(format!("{}: {e}", path.display())))
        };
        let modules = pin
            .modules
            .iter()
            .map(|module| load(&module.file))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            modules,
            rule: load(&pin.rule_path)?,
        })
    }

    /// Build sources from in-memory bytes, parallel to [`Pin::modules`].
    #[cfg(test)]
    #[must_use]
    pub(crate) fn from_bytes(modules: Vec<Vec<u8>>, rule: Vec<u8>) -> Self {
        Self { modules, rule }
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// What a violation is about; tests and callers discriminate on this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ViolationKind {
    /// A pinned file's bytes differ from the pinned digest.
    Digest,
    /// A module's ontology header is absent, repeated or names another IRI.
    OntologyIri,
    /// A module's named-construct count differs from the baseline.
    ModuleCount,
    /// The total number of named constructs differs from the baseline.
    TotalCount,
    /// One IRI is declared more than once across the modules.
    DuplicateIri,
    /// A statement the derivation cannot classify as a target, a commitment or an annotation.
    Unclassified,
    /// An anonymous node that no named construct owns.
    UnownedAnonymous,
    /// The concretization rule is not a parseable CONSTRUCT over declared constructs.
    Rule,
}

/// One failed inventory check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Violation {
    pub kind: ViolationKind,
    pub detail: String,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.detail)
    }
}

/// What a row is a target or commitment of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Target {
    Named,
    Axiom,
    Definition,
    Rule,
}

/// Whether a commitment is axiomatized or stated only in prose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Commitment {
    /// Stated as an RDF axiom or as the executable rule.
    FormalAxiom,
    /// Stated in a `skos:definition` only; no inventory row promotes prose to an axiom.
    DefinitionOnly,
}

/// Position of a partition among the partitions its owner declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Partition {
    /// One-based position in canonical order.
    pub ordinal: usize,
    /// Number of independent partitions the owner declares.
    pub of: usize,
}

/// One inventory row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Row {
    pub target: Target,
    /// Declaration type for a named construct, the axiom family for an axiom.
    pub form: String,
    /// Key of the module the row comes from.
    pub module: String,
    /// SHA-256 of that module's file (of the rule file for the rule).
    pub module_sha256: String,
    /// The named construct that owns the row; the rule owns itself.
    pub owner: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commitment: Option<Commitment>,
    /// True for an axiom whose content is an anonymous expression.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub anonymous: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partition: Option<Partition>,
    /// The canonical statement: a blank-node-free rendering, the definition text, or the rule's
    /// references.
    pub detail: String,
}

/// Identity of a pinned module in the published inventory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ModuleRecord {
    pub key: String,
    pub file: String,
    pub ontology_iri: String,
    pub sha256: String,
    pub named_constructs: usize,
}

/// The pinned upstream release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SourceRecord {
    pub repository: String,
    pub commit: String,
}

/// Identity of the concretization rule in the published inventory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct RuleRecord {
    pub file: String,
    pub sha256: String,
}

/// The derived inventory and the result of its checks.
#[derive(Debug, Serialize)]
pub(crate) struct Inventory {
    schema: &'static str,
    source: SourceRecord,
    modules: Vec<ModuleRecord>,
    rule: RuleRecord,
    named_constructs: usize,
    rows: Vec<Row>,
    #[serde(skip)]
    findings: Vec<Violation>,
}

impl Inventory {
    /// Every failed check; empty when the inventory is publishable.
    #[must_use]
    pub(crate) fn findings(&self) -> &[Violation] {
        &self.findings
    }

    /// All rows in canonical order.
    #[must_use]
    pub(crate) fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Per-module named-construct counts, in pin order.
    #[must_use]
    pub(crate) fn modules(&self) -> &[ModuleRecord] {
        &self.modules
    }

    /// The deterministic published form.
    pub(crate) fn render(&self) -> Result<String, Diag> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|e| error::source(format!("inventory serialization: {e}")))?;
        text.push('\n');
        Ok(text)
    }
}

/// A term of a module graph, reduced to what the derivation reads.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Node {
    Iri(String),
    Blank(String),
    Literal { lexical: String, rendered: String },
    Triple(String),
}

impl Node {
    fn of(term: &RdfTerm) -> Self {
        match term {
            RdfTerm::Iri(iri) => Self::Iri(iri.clone()),
            RdfTerm::BlankNode(label) => Self::Blank(label.clone()),
            RdfTerm::Literal(literal) => Self::Literal {
                lexical: literal.lexical_form.clone(),
                rendered: purrdf::turtle::emit_term(term),
            },
            RdfTerm::Triple(_) => Self::Triple(purrdf::turtle::emit_term(term)),
        }
    }
}

type Index = BTreeMap<Node, Vec<(String, Node)>>;

/// The declaration types that make an IRI a named construct, with their row form.
fn declaration_form(iri: &str) -> Option<&'static str> {
    match iri {
        owl::CLASS => Some("class"),
        owl::OBJECT_PROPERTY => Some("object-property"),
        owl::DATATYPE_PROPERTY => Some("datatype-property"),
        owl::TRANSITIVE_PROPERTY => Some("transitive-property"),
        _ => None,
    }
}

/// Predicates that carry a formal commitment about their subject, with the axiom family.
fn axiom_family(predicate: &str) -> Option<&'static str> {
    match predicate {
        rdfs::SUB_CLASS_OF => Some("sub-class-of"),
        rdfs::SUB_PROPERTY_OF => Some("sub-property-of"),
        rdfs::DOMAIN => Some("domain"),
        rdfs::RANGE => Some("range"),
        owl::EQUIVALENT_CLASS => Some("equivalent-class"),
        owl::INVERSE_OF => Some("inverse-of"),
        owl::DISJOINT_WITH => Some("disjoint-with"),
        owl::DISJOINT_UNION_OF => Some("partition"),
        _ => None,
    }
}

/// Annotation predicates with no logical content.
fn is_annotation(predicate: &str) -> bool {
    matches!(predicate, rdfs::LABEL | skos::EXAMPLE | skos::NOTE)
}

struct ModuleGraph<'a> {
    spec: &'a ModuleSpec,
    index: Index,
    owned: BTreeSet<String>,
    findings: &'a mut Vec<Violation>,
}

impl ModuleGraph<'_> {
    fn flag(&mut self, kind: ViolationKind, detail: String) {
        self.findings.push(Violation {
            kind,
            detail: format!("{}: {detail}", self.spec.key),
        });
    }

    /// Render a node without blank-node labels, marking every anonymous node it reaches as owned.
    fn render(&mut self, node: &Node, path: &mut Vec<String>) -> String {
        match node {
            Node::Iri(iri) if iri == rdf::NIL => "()".to_owned(),
            Node::Iri(iri) => format!("<{iri}>"),
            Node::Literal { rendered, .. } | Node::Triple(rendered) => rendered.clone(),
            Node::Blank(label) => {
                if path.contains(label) {
                    self.flag(
                        ViolationKind::Unclassified,
                        "anonymous expression refers back to itself".to_owned(),
                    );
                    return "[cycle]".to_owned();
                }
                path.push(label.clone());
                self.owned.insert(label.clone());
                let entries = self.index.get(node).cloned().unwrap_or_default();
                let text = if entries.iter().any(|(p, _)| p == rdf::FIRST) {
                    self.render_list(node, path)
                } else {
                    let mut parts: Vec<String> = entries
                        .iter()
                        .map(|(predicate, object)| {
                            format!("<{predicate}> {}", self.render(object, path))
                        })
                        .collect();
                    parts.sort();
                    format!("[ {} ]", parts.join(" ; "))
                };
                path.pop();
                text
            }
        }
    }

    fn render_list(&mut self, head: &Node, path: &mut Vec<String>) -> String {
        let mut items = Vec::new();
        let mut visited = BTreeSet::new();
        let mut cursor = head.clone();
        loop {
            match &cursor {
                Node::Iri(iri) if iri == rdf::NIL => break,
                Node::Blank(label) if visited.insert(label.clone()) => {
                    self.owned.insert(label.clone());
                }
                _ => {
                    self.flag(
                        ViolationKind::Unclassified,
                        "malformed or cyclic RDF list".to_owned(),
                    );
                    break;
                }
            }
            let entries = self.index.get(&cursor).cloned().unwrap_or_default();
            let firsts: Vec<&Node> = entries
                .iter()
                .filter(|(p, _)| p == rdf::FIRST)
                .map(|(_, o)| o)
                .collect();
            let rests: Vec<&Node> = entries
                .iter()
                .filter(|(p, _)| p == rdf::REST)
                .map(|(_, o)| o)
                .collect();
            let (&[first], &[rest]) = (firsts.as_slice(), rests.as_slice()) else {
                self.flag(
                    ViolationKind::Unclassified,
                    "RDF list node without exactly one first and one rest".to_owned(),
                );
                break;
            };
            let (first, rest) = (first.clone(), rest.clone());
            items.push(self.render(&first, path));
            cursor = rest;
        }
        if items.is_empty() {
            "()".to_owned()
        } else {
            format!("( {} )", items.join(" "))
        }
    }
}

/// Derive the inventory from the pinned bytes and check it against the pin.
///
/// # Errors
///
/// Returns a diagnostic when a file cannot be parsed as Turtle or the rule is not UTF-8. Every
/// other defect is a [`Violation`] in [`Inventory::findings`], so one run reports them all.
pub(crate) fn derive(pin: &Pin, sources: &Sources) -> Result<Inventory, Diag> {
    let mut findings = Vec::new();
    let mut rows = Vec::new();
    let mut modules = Vec::new();
    let mut declared: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for (spec, bytes) in pin.modules.iter().zip(&sources.modules) {
        let digest = sha256_hex(bytes);
        if digest != spec.sha256 {
            findings.push(Violation {
                kind: ViolationKind::Digest,
                detail: format!(
                    "{}: {} is {digest}, pinned {}",
                    spec.key, spec.file, spec.sha256
                ),
            });
        }
        let before = rows.len();
        derive_module(pin, spec, &digest, bytes, &mut rows, &mut findings)?;
        let named: Vec<&Row> = rows[before..]
            .iter()
            .filter(|row| row.target == Target::Named)
            .collect();
        for row in &named {
            declared
                .entry(row.owner.clone())
                .or_default()
                .push(spec.key.clone());
        }
        if named.len() != spec.baseline {
            findings.push(Violation {
                kind: ViolationKind::ModuleCount,
                detail: format!(
                    "{}: {} named constructs, baseline {}",
                    spec.key,
                    named.len(),
                    spec.baseline
                ),
            });
        }
        modules.push(ModuleRecord {
            key: spec.key.clone(),
            file: spec.file.clone(),
            ontology_iri: spec.ontology_iri.clone(),
            sha256: digest,
            named_constructs: named.len(),
        });
    }

    let named_total: usize = modules.iter().map(|m| m.named_constructs).sum();
    if named_total != pin.total {
        findings.push(Violation {
            kind: ViolationKind::TotalCount,
            detail: format!("{named_total} named constructs, baseline {}", pin.total),
        });
    }
    for (iri, homes) in &declared {
        if homes.len() > 1 {
            findings.push(Violation {
                kind: ViolationKind::DuplicateIri,
                detail: format!(
                    "<{iri}> is declared {} times: {}",
                    homes.len(),
                    homes.join(", ")
                ),
            });
        }
    }

    let rule_digest = sha256_hex(&sources.rule);
    if rule_digest != pin.rule_sha256 {
        findings.push(Violation {
            kind: ViolationKind::Digest,
            detail: format!(
                "{}: {rule_digest}, pinned {}",
                pin.rule_path, pin.rule_sha256
            ),
        });
    }
    let named_iris: BTreeSet<&str> = declared.keys().map(String::as_str).collect();
    rows.push(derive_rule(
        pin,
        &rule_digest,
        &sources.rule,
        &named_iris,
        &mut findings,
    )?);

    let order: BTreeMap<&str, usize> = pin
        .modules
        .iter()
        .enumerate()
        .map(|(i, m)| (m.key.as_str(), i))
        .collect();
    rows.sort_by(|a, b| {
        let rank = |row: &Row| {
            order
                .get(row.module.as_str())
                .copied()
                .unwrap_or(usize::MAX)
        };
        (rank(a), a.target, &a.owner, &a.form, &a.detail).cmp(&(
            rank(b),
            b.target,
            &b.owner,
            &b.form,
            &b.detail,
        ))
    });

    Ok(Inventory {
        schema: SCHEMA,
        source: SourceRecord {
            repository: pin.repository.clone(),
            commit: pin.commit.clone(),
        },
        modules,
        rule: RuleRecord {
            file: pin.rule_path.clone(),
            sha256: rule_digest,
        },
        named_constructs: named_total,
        rows,
        findings,
    })
}

fn derive_module(
    pin: &Pin,
    spec: &ModuleSpec,
    digest: &str,
    bytes: &[u8],
    rows: &mut Vec<Row>,
    findings: &mut Vec<Violation>,
) -> Result<(), Diag> {
    let dataset = purrdf::parse_dataset(bytes, "text/turtle", None)
        .map_err(|e| error::source(format!("{}: {e}", spec.file)))?;
    let mut graph = ModuleGraph {
        spec,
        index: Index::new(),
        owned: BTreeSet::new(),
        findings,
    };
    for quad in dataset.owned_quads() {
        if quad.graph_name.is_some() {
            graph.flag(
                ViolationKind::Unclassified,
                format!(
                    "statement about {:?} outside the default graph",
                    quad.subject
                ),
            );
            continue;
        }
        graph
            .index
            .entry(Node::of(&quad.subject))
            .or_default()
            .push((quad.predicate, Node::of(&quad.object)));
    }

    let subjects: Vec<Node> = graph.index.keys().cloned().collect();
    let mut ontologies = Vec::new();
    for subject in &subjects {
        let Node::Iri(iri) = subject else { continue };
        let types: Vec<String> = types_of(&graph.index, subject);
        if types.iter().any(|t| t == owl::ONTOLOGY) {
            ontologies.push(iri.clone());
            continue;
        }
        let forms: BTreeSet<&str> = types.iter().filter_map(|t| declaration_form(t)).collect();
        if forms.is_empty() {
            graph.flag(
                ViolationKind::Unclassified,
                format!("<{iri}> is described but declared neither a class nor a property"),
            );
            continue;
        }
        if let Some(other) = types.iter().find(|t| declaration_form(t).is_none()) {
            graph.flag(
                ViolationKind::Unclassified,
                format!("<{iri}> has the undeclared type <{other}>"),
            );
        }
        if !iri.starts_with(&pin.namespace) {
            graph.flag(
                ViolationKind::Unclassified,
                format!("<{iri}> is declared outside {}", pin.namespace),
            );
        }
        let form = forms.into_iter().collect::<Vec<_>>().join("+");
        derive_construct(&mut graph, digest, iri, &form, rows);
    }
    if ontologies != [spec.ontology_iri.clone()] {
        graph.flag(
            ViolationKind::OntologyIri,
            format!(
                "ontology header {ontologies:?}, expected <{}>",
                spec.ontology_iri
            ),
        );
    }

    let unowned: Vec<String> = subjects
        .iter()
        .filter_map(|s| match s {
            Node::Blank(label) if !graph.owned.contains(label) => Some(label.clone()),
            _ => None,
        })
        .collect();
    for label in unowned {
        let entries = graph
            .index
            .get(&Node::Blank(label))
            .cloned()
            .unwrap_or_default();
        let shape: Vec<String> = entries.iter().map(|(p, _)| format!("<{p}>")).collect();
        graph.flag(
            ViolationKind::UnownedAnonymous,
            format!(
                "an anonymous node ({}) is owned by no named construct",
                shape.join(" ")
            ),
        );
    }
    Ok(())
}

fn types_of(index: &Index, subject: &Node) -> Vec<String> {
    index
        .get(subject)
        .into_iter()
        .flatten()
        .filter(|(p, _)| p == rdf::TYPE)
        .filter_map(|(_, o)| match o {
            Node::Iri(iri) => Some(iri.clone()),
            _ => None,
        })
        .collect()
}

fn derive_construct(
    graph: &mut ModuleGraph<'_>,
    digest: &str,
    iri: &str,
    form: &str,
    rows: &mut Vec<Row>,
) {
    let row = |target, form: &str, commitment, anonymous, partition, detail: String| Row {
        target,
        form: form.to_owned(),
        module: graph.spec.key.clone(),
        module_sha256: digest.to_owned(),
        owner: iri.to_owned(),
        commitment,
        anonymous,
        partition,
        detail,
    };
    let mut produced = vec![row(
        Target::Named,
        form,
        None,
        false,
        None,
        format!("<{iri}>"),
    )];
    let entries = graph
        .index
        .get(&Node::Iri(iri.to_owned()))
        .cloned()
        .unwrap_or_default();
    let mut partitions = Vec::new();
    for (predicate, object) in &entries {
        match (predicate.as_str(), object) {
            (rdf::TYPE, Node::Iri(declared)) if declaration_form(declared).is_some() => {
                if declared == owl::TRANSITIVE_PROPERTY {
                    produced.push(row(
                        Target::Axiom,
                        "transitive",
                        Some(Commitment::FormalAxiom),
                        false,
                        None,
                        format!("<{declared}>"),
                    ));
                }
            }
            (rdf::TYPE, _) => {}
            (skos::DEFINITION, Node::Literal { lexical, .. }) => produced.push(row(
                Target::Definition,
                "skos-definition",
                Some(Commitment::DefinitionOnly),
                false,
                None,
                lexical.clone(),
            )),
            (p, _) if is_annotation(p) => {}
            (p, object) => {
                let Some(family) = axiom_family(p) else {
                    graph.flag(
                        ViolationKind::Unclassified,
                        format!("<{iri}> carries the unrecognized predicate <{p}>"),
                    );
                    continue;
                };
                if matches!(object, Node::Literal { .. } | Node::Triple(_)) {
                    graph.flag(
                        ViolationKind::Unclassified,
                        format!("<{iri}> {family} has a non-resource object"),
                    );
                    continue;
                }
                let anonymous = family != "partition" && matches!(object, Node::Blank(_));
                let detail = graph.render(object, &mut Vec::new());
                let axiom = row(
                    Target::Axiom,
                    family,
                    Some(Commitment::FormalAxiom),
                    anonymous,
                    None,
                    detail,
                );
                if family == "partition" {
                    partitions.push(axiom);
                } else {
                    produced.push(axiom);
                }
            }
        }
    }
    partitions.sort_by(|a, b| a.detail.cmp(&b.detail));
    let of = partitions.len();
    for (position, mut partition) in partitions.into_iter().enumerate() {
        partition.partition = Some(Partition {
            ordinal: position + 1,
            of,
        });
        produced.push(partition);
    }
    rows.extend(produced);
}

fn derive_rule(
    pin: &Pin,
    digest: &str,
    bytes: &[u8],
    named: &BTreeSet<&str>,
    findings: &mut Vec<Violation>,
) -> Result<Row, Diag> {
    let text = std::str::from_utf8(bytes)
        .map_err(|e| error::source(format!("{}: not UTF-8: {e}", pin.rule_path)))?;
    let mut rule_defect = |detail: String| {
        findings.push(Violation {
            kind: ViolationKind::Rule,
            detail: format!("{}: {detail}", pin.rule_path),
        });
    };
    match purrdf::sparql::SparqlParser::new().parse_query(text) {
        Ok(purrdf::sparql::Query::Construct { .. }) => {}
        Ok(_) => rule_defect("the rule is not a CONSTRUCT query".to_owned()),
        Err(e) => rule_defect(format!("the rule does not parse: {e}")),
    }
    let references =
        rule_references(text).map_err(|e| error::source(format!("{}: {e}", pin.rule_path)))?;
    for iri in references.iter().filter(|i| i.starts_with(&pin.namespace)) {
        if !named.contains(iri.as_str()) {
            rule_defect(format!("<{iri}> is not a declared named construct"));
        }
    }
    let detail = references
        .iter()
        .map(|iri| format!("<{iri}>"))
        .collect::<Vec<_>>()
        .join(" ");
    Ok(Row {
        target: Target::Rule,
        form: "sparql-construct".to_owned(),
        module: RULE_MODULE.to_owned(),
        module_sha256: digest.to_owned(),
        owner: pin.rule_path.clone(),
        commitment: Some(Commitment::FormalAxiom),
        anonymous: false,
        partition: None,
        detail,
    })
}

/// The IRIs a SPARQL text refers to outside its prologue, sorted and distinct.
fn rule_references(text: &str) -> Result<BTreeSet<String>, String> {
    use purrdf::sparql::lexer::{Token, tokenize};
    let tokens = tokenize(text).map_err(|e| e.to_string())?;
    let mut prefixes = BTreeMap::new();
    let mut references = BTreeSet::new();
    let mut index = 0;
    while index < tokens.len() {
        match (
            &tokens[index].token,
            tokens.get(index + 1).map(|t| &t.token),
        ) {
            (Token::Word(word), Some(Token::PrefixedName(prefix, local)))
                if word.eq_ignore_ascii_case("PREFIX") && local.is_empty() =>
            {
                let Some(Token::Iri(namespace)) = tokens.get(index + 2).map(|t| &t.token) else {
                    return Err("PREFIX declaration without a namespace IRI".to_owned());
                };
                prefixes.insert((*prefix).to_owned(), namespace.to_string());
                index += 3;
            }
            (Token::Word(word), Some(Token::Iri(_))) if word.eq_ignore_ascii_case("BASE") => {
                index += 2;
            }
            (Token::Iri(iri), _) => {
                references.insert(iri.to_string());
                index += 1;
            }
            (Token::PrefixedName(prefix, local), _) => {
                let namespace = prefixes
                    .get(*prefix)
                    .ok_or_else(|| format!("undeclared prefix `{prefix}:`"))?;
                references.insert(format!("{namespace}{local}"));
                index += 1;
            }
            _ => index += 1,
        }
    }
    Ok(references)
}

/// What `gmeow-dev loze-inventory` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Derive and compare with the committed inventory; write nothing.
    Check,
    /// Derive and publish the committed inventory.
    Write,
    /// Fetch the pinned files at the pinned revision, verified against the pinned digests.
    Vendor,
}

/// `gmeow-dev loze-inventory [--write | --vendor]`.
pub fn run(mode: Mode) -> i32 {
    let root = crate::dev_common::project_root();
    match execute(&root, mode) {
        Ok(summary) => {
            println!("{summary}");
            0
        }
        Err(diag) => crate::dev_common::fail(diag),
    }
}

fn execute(root: &Path, mode: Mode) -> Result<String, Diag> {
    let pin = Pin::loze();
    let dir = root.join(SOURCE_DIR);
    if mode == Mode::Vendor {
        return vendor(&pin, &dir);
    }
    let inventory = derive(&pin, &Sources::read(&dir, &pin)?)?;
    if !inventory.findings().is_empty() {
        let lines: Vec<String> = inventory
            .findings()
            .iter()
            .map(ToString::to_string)
            .collect();
        return Err(error::source(format!(
            "LOZE inventory check failed:\n{}",
            lines.join("\n")
        )));
    }
    let published = inventory.render()?;
    let path = root.join(INVENTORY_PATH);
    if mode == Mode::Write {
        std::fs::write(&path, &published)
            .map_err(|e| error::source(format!("{}: {e}", path.display())))?;
    } else {
        let committed = std::fs::read_to_string(&path)
            .map_err(|e| error::source(format!("{}: {e}", path.display())))?;
        if committed != published {
            return Err(error::source(format!(
                "{INVENTORY_PATH} is not the derivation of the pinned source; run \
                 `gmeow-dev loze-inventory --write`"
            )));
        }
    }
    Ok(summary(&inventory))
}

fn summary(inventory: &Inventory) -> String {
    let mut text = String::new();
    for module in inventory.modules() {
        let _ = writeln!(text, "{}: {}", module.key, module.named_constructs);
    }
    let _ = write!(
        text,
        "total: {} named constructs, {} rows",
        inventory.named_constructs,
        inventory.rows().len()
    );
    text
}

/// Fetch every pinned file, refusing any whose digest differs from the pin before writing.
fn vendor(pin: &Pin, dir: &Path) -> Result<String, Diag> {
    let files = pin
        .modules
        .iter()
        .map(|m| (m.file.as_str(), m.sha256.as_str()))
        .chain(std::iter::once((
            pin.rule_path.as_str(),
            pin.rule_sha256.as_str(),
        )));
    let mut fetched = Vec::new();
    for (relative, expected) in files {
        let url = pin.raw_url(relative);
        let mut body = ureq::get(&url)
            .config()
            .timeout_global(Some(std::time::Duration::from_secs(30)))
            .build()
            .call()
            .map_err(|e| error::refresh(format!("{url}: {e}")))?
            .into_body();
        let bytes = body
            .read_to_vec()
            .map_err(|e| error::refresh(format!("{url}: read body: {e}")))?;
        let actual = sha256_hex(&bytes);
        if actual != expected {
            return Err(error::refresh(format!(
                "{url}: digest {actual} differs from the pinned {expected}; nothing was written"
            )));
        }
        fetched.push((relative, bytes));
    }
    for (relative, bytes) in &fetched {
        let path = dir.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| error::refresh(format!("{}: {e}", parent.display())))?;
        }
        std::fs::write(&path, bytes)
            .map_err(|e| error::refresh(format!("{}: {e}", path.display())))?;
    }
    Ok(format!("vendored {} pinned files", fetched.len()))
}

#[path = "dev_loze_inventory.tests.rs"]
#[cfg(test)]
mod tests;
