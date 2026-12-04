// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Pinned upstream sources bound to catalog families, and the admission guard over them.
//!
//! A catalog family that reads an upstream release as authority binds that release in the
//! registry as a `gmeow:CatalogSource`: the revision, each module's ontology, import graph,
//! SHA-256 and named-construct count, the separate rule file, and the path of the derived
//! construct inventory. [`admit`] holds every grounding target of such a family to that
//! binding, from the vendored bytes, with no fallback:
//!
//! * a module whose bytes, ontology header, imports or construct count differ from the pin
//!   is a wrong module identity;
//! * an IRI removed upstream and another duplicated cannot hide behind an unchanged total,
//!   because each module's count and the uniqueness of every IRI are checked;
//! * an IRI declared by two modules, a family with two owners and a source shared by two
//!   families have no unambiguous owner;
//! * a target that is not a named construct of a registered module is unregistered;
//! * a grounding row without native evidence from a physical home of the family's owner is
//!   authored outside the owning slice.
//!
//! [`follow_cited_source`] answers the reverse question: from the cited source to each
//! module, target and native owner.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::{
    CatalogFamily, CatalogRegistry, GMEOW, NativeKernelEvidence, RDF_TYPE, families_for_target,
    registry_err,
};

const DCTERMS_LICENSE: &str = "http://purl.org/dc/terms/license";
const OWL_ONTOLOGY: &str = "http://www.w3.org/2002/07/owl#Ontology";
const OWL_IMPORTS: &str = "http://www.w3.org/2002/07/owl#imports";
const VERSION_FINGERPRINT: &str = "versionFingerprint";
const REVISION_SCHEME: &str = "swh:1:rev:";
const LICENSE: &str = "https://creativecommons.org/licenses/by/4.0/";
const INVENTORY_SCHEMA: &str = "gmeow.loze-inventory/1";
const REFERENCES_PATH: &str = "metadata/references.ttl";

/// One module of a pinned release, as authored in the registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedModule {
    /// Ontology IRI the module declares in its own header.
    pub ontology: String,
    /// Ontology IRIs the module imports.
    pub imports: BTreeSet<String>,
    /// Number of distinct named classes and properties the module declares.
    pub named_constructs: usize,
    /// Repository-relative path of the vendored file.
    pub file: String,
    /// SHA-256 of the vendored file, lowercase hexadecimal.
    pub sha256: String,
}

/// The separate rule file a pinned release ships.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedRule {
    /// Repository-relative path of the vendored file.
    pub file: String,
    /// SHA-256 of the vendored file, lowercase hexadecimal.
    pub sha256: String,
}

/// One pinned upstream release bound to a catalog family.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedSource {
    /// IRI of the `gmeow:CatalogSource`; also the cited work.
    pub iri: String,
    /// IRI of the bound `gmeow:CatalogFamily`.
    pub family: String,
    /// Upstream Git revision, 40 lowercase hexadecimal digits.
    pub revision: String,
    /// Repository-relative path of the derived construct inventory.
    pub inventory: String,
    /// Modules of the release.
    pub modules: Vec<PinnedModule>,
    /// The release's rule file.
    pub rule: PinnedRule,
}

/// One step of the path from a cited source to a grounding row.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourceTrace {
    /// The cited, pinned source.
    pub cited_source: String,
    /// Ontology IRI of the module that declares the target.
    pub module: String,
    /// Named construct the correspondence targets.
    pub target: String,
    /// The correspondence that grounds it.
    pub correspondence: String,
    /// Slice that natively owns the correspondence's source term.
    pub native_owner: String,
}

#[derive(Default)]
struct Index {
    objects: BTreeMap<(String, String), Vec<purrdf::RdfTerm>>,
}

impl Index {
    fn new(dataset: &purrdf::RdfDataset) -> Self {
        let mut objects: BTreeMap<(String, String), Vec<purrdf::RdfTerm>> = BTreeMap::new();
        for quad in dataset.owned_quads() {
            if let purrdf::RdfTerm::Iri(subject) = quad.subject {
                objects
                    .entry((subject, quad.predicate))
                    .or_default()
                    .push(quad.object);
            }
        }
        Self { objects }
    }

    fn all(&self, subject: &str, predicate: &str) -> &[purrdf::RdfTerm] {
        self.objects
            .get(&(subject.to_owned(), predicate.to_owned()))
            .map_or(&[], Vec::as_slice)
    }

    fn typed(&self, subject: &str, class: &str) -> bool {
        self.all(subject, RDF_TYPE)
            .iter()
            .any(|term| matches!(term, purrdf::RdfTerm::Iri(iri) if iri == class))
    }

    fn iris(&self, subject: &str, predicate: &str) -> BTreeSet<String> {
        self.all(subject, predicate)
            .iter()
            .filter_map(|term| match term {
                purrdf::RdfTerm::Iri(iri) => Some(iri.clone()),
                _ => None,
            })
            .collect()
    }

    fn one_iri(&self, subject: &str, predicate: &str) -> Result<String, gmeow_errors::Diag> {
        let values = self.all(subject, predicate);
        match values {
            [purrdf::RdfTerm::Iri(iri)] => Ok(iri.clone()),
            _ => Err(registry_err(format!(
                "{subject} needs exactly one IRI value for {predicate}, found {}",
                values.len()
            ))),
        }
    }

    fn one_literal(
        &self,
        subject: &str,
        predicate: &str,
    ) -> Result<(String, Option<String>), gmeow_errors::Diag> {
        let values = self.all(subject, predicate);
        match values {
            [purrdf::RdfTerm::Literal(literal)] => {
                Ok((literal.lexical_form.clone(), literal.datatype.clone()))
            }
            _ => Err(registry_err(format!(
                "{subject} needs exactly one literal value for {predicate}, found {}",
                values.len()
            ))),
        }
    }
}

fn gmeow(local: &str) -> String {
    format!("{GMEOW}{local}")
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn is_hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Read the pinned sources the registry binds, from one original registry document.
///
/// # Errors
/// A pin with a missing, repeated or malformed binding, a source bound to two families, a
/// family with a pin and not exactly one owner, a module import outside the release, or a
/// `gmeow:CatalogSource` no family binds.
pub fn pinned_sources_from_dataset(
    dataset: &purrdf::RdfDataset,
    families: &[CatalogFamily],
) -> Result<Vec<PinnedSource>, gmeow_errors::Diag> {
    let index = Index::new(dataset);
    let source_p = gmeow("catalogSource");
    let mut sources = Vec::new();
    let mut bound_to: BTreeMap<String, String> = BTreeMap::new();
    for family in families {
        if index.all(&family.iri, &source_p).is_empty() {
            continue;
        }
        let iri = index.one_iri(&family.iri, &source_p)?;
        if family.owners.len() != 1 {
            return Err(registry_err(format!(
                "{} binds the pinned source {iri} but names {} gmeow:catalogOwner values — every \
                 target of a pinned family needs one unambiguous owner",
                family.name,
                family.owners.len()
            )));
        }
        if let Some(previous) = bound_to.insert(iri.clone(), family.iri.clone()) {
            return Err(registry_err(format!(
                "{iri} is bound by both {previous} and {} — a pinned source has one family",
                family.iri
            )));
        }
        sources.push(read_source(&index, &iri, &family.iri)?);
    }
    for subject in index
        .objects
        .iter()
        .filter(|((_, predicate), _)| predicate == RDF_TYPE)
        .flat_map(|((subject, _), types)| {
            types
                .iter()
                .any(|t| matches!(t, purrdf::RdfTerm::Iri(i) if *i == gmeow("CatalogSource")))
                .then_some(subject)
        })
    {
        if !bound_to.contains_key(subject) {
            return Err(registry_err(format!(
                "{subject} is a gmeow:CatalogSource no gmeow:CatalogFamily binds with \
                 gmeow:catalogSource — an unbound pin admits nothing"
            )));
        }
    }
    Ok(sources)
}

fn read_source(index: &Index, iri: &str, family: &str) -> Result<PinnedSource, gmeow_errors::Diag> {
    if !index.typed(iri, &gmeow("CatalogSource")) || !index.typed(iri, &gmeow("CreativeWork")) {
        return Err(registry_err(format!(
            "{iri} must be typed both gmeow:CatalogSource and gmeow:CreativeWork so it can be \
             cited"
        )));
    }
    let (fingerprint, _) = index.one_literal(iri, &gmeow(VERSION_FINGERPRINT))?;
    let revision = fingerprint
        .strip_prefix(REVISION_SCHEME)
        .filter(|revision| is_hex(revision, 40))
        .ok_or_else(|| {
            registry_err(format!(
                "{iri}: gmeow:versionFingerprint {fingerprint:?} must be {REVISION_SCHEME} \
                 followed by the 40 lowercase hexadecimal digits of the Git revision"
            ))
        })?
        .to_owned();
    require_license(index, iri)?;
    let (attribution, _) = index.one_literal(iri, &gmeow("attributionText"))?;
    if attribution.trim().is_empty() {
        return Err(registry_err(format!(
            "{iri}: gmeow:attributionText is blank — the CC BY 4.0 credit line is mandatory"
        )));
    }
    index.one_literal(iri, &gmeow("attributionUrl"))?;
    let (inventory, _) = index.one_literal(iri, &gmeow("sourceInventory"))?;

    let module_iris = index.iris(iri, &gmeow("sourceModule"));
    if module_iris.is_empty() {
        return Err(registry_err(format!("{iri} lists no gmeow:sourceModule")));
    }
    let mut modules = Vec::new();
    for module in &module_iris {
        if !index.typed(module, &gmeow("CatalogSourceModule")) {
            return Err(registry_err(format!(
                "{module} must be typed gmeow:CatalogSourceModule"
            )));
        }
        require_license(index, module)?;
        let (count, _) = index.one_literal(module, &gmeow("moduleNamedCount"))?;
        let (file, _) = index.one_literal(module, &gmeow("sourceLocation"))?;
        modules.push(PinnedModule {
            ontology: index.one_iri(module, &gmeow("moduleOntology"))?,
            imports: index.iris(module, &gmeow("moduleImports")),
            named_constructs: count.parse().map_err(|_| {
                registry_err(format!(
                    "{module}: gmeow:moduleNamedCount {count:?} is not a non-negative integer"
                ))
            })?,
            file,
            sha256: sha256_binding(index, module)?,
        });
    }
    let ontologies: BTreeSet<&str> = modules.iter().map(|m| m.ontology.as_str()).collect();
    if ontologies.len() != modules.len() {
        return Err(registry_err(format!(
            "{iri}: two modules declare the same gmeow:moduleOntology — a module identity is \
             unique within its release"
        )));
    }
    for module in &modules {
        if let Some(outside) = module
            .imports
            .iter()
            .find(|import| !ontologies.contains(import.as_str()) || **import == module.ontology)
        {
            return Err(registry_err(format!(
                "{}: gmeow:moduleImports {outside} is not another module of the release",
                module.ontology
            )));
        }
    }
    modules.sort_by(|a, b| a.ontology.cmp(&b.ontology));

    let rule = index.one_iri(iri, &gmeow("sourceRule"))?;
    require_license(index, &rule)?;
    let (rule_file, _) = index.one_literal(&rule, &gmeow("sourceLocation"))?;
    Ok(PinnedSource {
        iri: iri.to_owned(),
        family: family.to_owned(),
        revision,
        inventory,
        modules,
        rule: PinnedRule {
            file: rule_file,
            sha256: sha256_binding(index, &rule)?,
        },
    })
}

fn require_license(index: &Index, subject: &str) -> Result<(), gmeow_errors::Diag> {
    if index.iris(subject, DCTERMS_LICENSE) == BTreeSet::from([LICENSE.to_owned()]) {
        Ok(())
    } else {
        Err(registry_err(format!(
            "{subject} must carry dcterms:license <{LICENSE}> and no other licence"
        )))
    }
}

fn sha256_binding(index: &Index, subject: &str) -> Result<String, gmeow_errors::Diag> {
    let (digest, datatype) = index.one_literal(subject, &gmeow("contentDigest"))?;
    if datatype.as_deref() != Some(gmeow("sha256Digest").as_str()) || !is_hex(&digest, 64) {
        return Err(registry_err(format!(
            "{subject}: gmeow:contentDigest must be 64 lowercase hexadecimal digits typed \
             gmeow:sha256Digest"
        )));
    }
    Ok(digest)
}

/// Load the pinned sources from the authored registry document under `root`.
///
/// # Errors
/// An unreadable or malformed registry, or any [`pinned_sources_from_dataset`] failure.
pub fn load_pinned_sources(
    root: &Path,
    families: &[CatalogFamily],
) -> Result<Vec<PinnedSource>, gmeow_errors::Diag> {
    let path = root.join(super::CATALOG_FAMILIES_PATH);
    let bytes = std::fs::read(&path)
        .map_err(|error| registry_err(format!("read {}: {error}", path.display())))?;
    let dataset = purrdf::parse_dataset(&bytes, "text/turtle", None)
        .map_err(|error| registry_err(format!("parse {}: {error}", path.display())))?;
    pinned_sources_from_dataset(&dataset, families)
}

#[derive(Deserialize)]
struct InventoryFile {
    schema: String,
    source: InventorySource,
    modules: Vec<InventoryModule>,
    rule: InventoryRule,
    rows: Vec<InventoryRow>,
}

#[derive(Deserialize)]
struct InventorySource {
    commit: String,
}

#[derive(Deserialize)]
struct InventoryModule {
    key: String,
    file: String,
    ontology_iri: String,
    sha256: String,
    named_constructs: usize,
}

#[derive(Deserialize)]
struct InventoryRule {
    file: String,
    sha256: String,
}

#[derive(Deserialize)]
struct InventoryRow {
    target: String,
    module: String,
    module_sha256: String,
    owner: String,
}

/// The named constructs of a verified release: IRI to the ontology IRI of its module.
pub type NamedConstructs = BTreeMap<String, String>;

/// Verify the vendored bytes, ontology headers and construct inventory against `pin`.
///
/// # Errors
/// Any difference between the pin and the vendored release; each message names the file or
/// IRI and the expected and actual value.
pub fn verify_release(
    root: &Path,
    pin: &PinnedSource,
    family: &CatalogFamily,
) -> Result<NamedConstructs, gmeow_errors::Diag> {
    let read = |relative: &str| {
        std::fs::read(root.join(relative))
            .map_err(|error| registry_err(format!("read pinned file {relative}: {error}")))
    };
    for module in &pin.modules {
        let bytes = read(&module.file)?;
        let actual = sha256_hex(&bytes);
        if actual != module.sha256 {
            return Err(registry_err(format!(
                "wrong module identity: {} has SHA-256 {actual}, the pin for <{}> binds {}",
                module.file, module.ontology, module.sha256
            )));
        }
        verify_header(&bytes, module)?;
    }
    let rule = sha256_hex(&read(&pin.rule.file)?);
    if rule != pin.rule.sha256 {
        return Err(registry_err(format!(
            "wrong rule identity: {} has SHA-256 {rule}, the pin binds {}",
            pin.rule.file, pin.rule.sha256
        )));
    }
    let inventory: InventoryFile =
        serde_json::from_slice(&read(&pin.inventory)?).map_err(|error| {
            registry_err(format!(
                "{} is not a construct inventory: {error}",
                pin.inventory
            ))
        })?;
    check_inventory(pin, family, &inventory)
}

fn verify_header(bytes: &[u8], module: &PinnedModule) -> Result<(), gmeow_errors::Diag> {
    let dataset = purrdf::parse_dataset(bytes, "text/turtle", None)
        .map_err(|error| registry_err(format!("parse {}: {error}", module.file)))?;
    let index = Index::new(&dataset);
    let ontologies: Vec<&String> = index
        .objects
        .iter()
        .filter(|((_, predicate), _)| predicate == RDF_TYPE)
        .filter(|(_, types)| {
            types
                .iter()
                .any(|t| matches!(t, purrdf::RdfTerm::Iri(i) if i == OWL_ONTOLOGY))
        })
        .map(|((subject, _), _)| subject)
        .collect();
    if ontologies != [&module.ontology] {
        return Err(registry_err(format!(
            "wrong module identity: {} declares ontologies {ontologies:?}, the pin binds exactly \
             <{}>",
            module.file, module.ontology
        )));
    }
    let imports = index.iris(&module.ontology, OWL_IMPORTS);
    if imports != module.imports {
        return Err(registry_err(format!(
            "wrong module identity: {} imports {imports:?}, the pin binds {:?}",
            module.file, module.imports
        )));
    }
    Ok(())
}

fn check_inventory(
    pin: &PinnedSource,
    family: &CatalogFamily,
    inventory: &InventoryFile,
) -> Result<NamedConstructs, gmeow_errors::Diag> {
    if inventory.schema != INVENTORY_SCHEMA {
        return Err(registry_err(format!(
            "{} has schema {:?}, expected {INVENTORY_SCHEMA:?}",
            pin.inventory, inventory.schema
        )));
    }
    if inventory.source.commit != pin.revision {
        return Err(registry_err(format!(
            "{} was derived from revision {}, the pin binds {}",
            pin.inventory, inventory.source.commit, pin.revision
        )));
    }
    if !pin.rule.file.ends_with(&inventory.rule.file) || inventory.rule.sha256 != pin.rule.sha256 {
        return Err(registry_err(format!(
            "wrong rule identity: {} records {} with SHA-256 {}, the pin binds {} with {}",
            pin.inventory,
            inventory.rule.file,
            inventory.rule.sha256,
            pin.rule.file,
            pin.rule.sha256
        )));
    }
    let by_key: BTreeMap<&str, &InventoryModule> = inventory
        .modules
        .iter()
        .map(|module| (module.key.as_str(), module))
        .collect();
    if inventory.modules.len() != pin.modules.len() {
        return Err(registry_err(format!(
            "wrong module identity: {} lists {} modules, the pin binds {}",
            pin.inventory,
            inventory.modules.len(),
            pin.modules.len()
        )));
    }
    for recorded in &inventory.modules {
        let Some(module) = pin
            .modules
            .iter()
            .find(|m| m.ontology == recorded.ontology_iri)
        else {
            return Err(registry_err(format!(
                "wrong module identity: {} records module <{}>, which the pin does not bind",
                pin.inventory, recorded.ontology_iri
            )));
        };
        if !module.file.ends_with(&recorded.file)
            || module.sha256 != recorded.sha256
            || module.named_constructs != recorded.named_constructs
        {
            return Err(registry_err(format!(
                "wrong module identity: {} records <{}> as {} with SHA-256 {} and {} constructs, \
                 the pin binds {} with {} and {}",
                pin.inventory,
                recorded.ontology_iri,
                recorded.file,
                recorded.sha256,
                recorded.named_constructs,
                module.file,
                module.sha256,
                module.named_constructs
            )));
        }
    }
    let mut named = NamedConstructs::new();
    let mut per_module: BTreeMap<&str, usize> = BTreeMap::new();
    for row in inventory.rows.iter().filter(|row| row.target == "named") {
        let Some(module) = by_key.get(row.module.as_str()) else {
            return Err(registry_err(format!(
                "wrong module identity: <{}> is attributed to unknown module {:?}",
                row.owner, row.module
            )));
        };
        if row.module_sha256 != module.sha256 {
            return Err(registry_err(format!(
                "wrong module identity: <{}> is attributed to module {:?} with SHA-256 {}, which \
                 is not the module's pinned {}",
                row.owner, row.module, row.module_sha256, module.sha256
            )));
        }
        if !family
            .namespaces
            .iter()
            .any(|stem| row.owner.starts_with(stem.as_str()))
        {
            return Err(registry_err(format!(
                "<{}> is declared by module <{}> outside the family namespace",
                row.owner, module.ontology_iri
            )));
        }
        match named.insert(row.owner.clone(), module.ontology_iri.clone()) {
            Some(previous) if previous != module.ontology_iri => {
                return Err(registry_err(format!(
                    "ambiguous owner: <{}> is declared by both module <{previous}> and module \
                     <{}>",
                    row.owner, module.ontology_iri
                )));
            }
            Some(_) => {
                return Err(registry_err(format!(
                    "<{}> is declared twice by module <{}> — a duplicated IRI hides a removed \
                     one behind an unchanged total",
                    row.owner, module.ontology_iri
                )));
            }
            None => {}
        }
        *per_module.entry(module.key.as_str()).or_default() += 1;
    }
    for module in &inventory.modules {
        let count = per_module.get(module.key.as_str()).copied().unwrap_or(0);
        if count != module.named_constructs {
            return Err(registry_err(format!(
                "module <{}> declares {count} distinct named constructs, the pin binds {} — an \
                 IRI was removed or added",
                module.ontology_iri, module.named_constructs
            )));
        }
    }
    Ok(named)
}

/// Require a `gmeow:CitationAct` in the citation ledger that cites the pinned source.
///
/// # Errors
/// An unreadable ledger or a source no citation act cites.
pub fn require_citation(root: &Path, pin: &PinnedSource) -> Result<(), gmeow_errors::Diag> {
    let path = root.join(REFERENCES_PATH);
    let bytes = std::fs::read(&path)
        .map_err(|error| registry_err(format!("read {}: {error}", path.display())))?;
    let dataset = purrdf::parse_dataset(&bytes, "text/turtle", None)
        .map_err(|error| registry_err(format!("parse {}: {error}", path.display())))?;
    let cited = gmeow("citedEntity");
    let act = gmeow("CitationAct");
    let index = Index::new(&dataset);
    let acts = index.objects.iter().filter(|((_, predicate), types)| {
        predicate == RDF_TYPE
            && types
                .iter()
                .any(|t| matches!(t, purrdf::RdfTerm::Iri(i) if *i == act))
    });
    if acts
        .map(|((subject, _), _)| subject)
        .any(|subject| index.iris(subject, &cited).contains(&pin.iri))
    {
        Ok(())
    } else {
        Err(registry_err(format!(
            "{} cites no gmeow:CitationAct for the pinned source {} — add the citation",
            REFERENCES_PATH, pin.iri
        )))
    }
}

/// Hold every grounding target of a pinned family to its release.
///
/// `grounding` is the multiset of `(correspondence, target)` pairs of the lowered grounding
/// correspondences and `evidence` the native admission evidence for the kernel-owned ones.
/// Returns one [`SourceTrace`] per admitted LOZE row.
///
/// # Errors
/// Any [`verify_release`] failure; a target that is not a named construct of a registered
/// module; a row whose native evidence is missing or whose artifact is outside the family's
/// owner.
pub fn admit<'a, I>(
    root: &Path,
    registry: &CatalogRegistry,
    pins: &[PinnedSource],
    grounding: I,
    evidence: &[NativeKernelEvidence],
) -> Result<Vec<SourceTrace>, gmeow_errors::Diag>
where
    I: IntoIterator<Item = (&'a str, &'a str)> + Clone,
{
    let mut traces = Vec::new();
    for pin in pins {
        let family = registry
            .families
            .iter()
            .find(|family| family.iri == pin.family)
            .ok_or_else(|| {
                registry_err(format!(
                    "pin {} binds unregistered family {}",
                    pin.iri, pin.family
                ))
            })?;
        require_citation(root, pin)?;
        let named = verify_release(root, pin, family)?;
        for (correspondence, target) in grounding.clone() {
            let owners = families_for_target(&registry.families, target);
            if !owners.iter().any(|candidate| candidate.iri == family.iri) {
                continue;
            }
            let Some(module) = named.get(target) else {
                return Err(registry_err(format!(
                    "unregistered IRI: {correspondence} targets <{target}>, which is no named \
                     construct of a registered module of {}",
                    pin.iri
                )));
            };
            let Some(proof) = evidence
                .iter()
                .find(|proof| proof.correspondence == correspondence && proof.family == family.iri)
            else {
                return Err(registry_err(format!(
                    "{correspondence} targets <{target}> without native admission evidence — \
                     grounding onto {} is authored only in the slice that owns the family",
                    family.name
                )));
            };
            if !family.owners.contains(&proof.artifact_owner) {
                return Err(registry_err(format!(
                    "{correspondence} targets <{target}> from an artifact of {}, outside the \
                     owning slice of {}",
                    proof.artifact_owner, family.name
                )));
            }
            traces.push(SourceTrace {
                cited_source: pin.iri.clone(),
                module: module.clone(),
                target: target.to_owned(),
                correspondence: correspondence.to_owned(),
                native_owner: proof.source_owner.clone(),
            });
        }
    }
    traces.sort();
    Ok(traces)
}

/// Follow a cited source to the module, target and native owner of each grounding row.
#[must_use]
pub fn follow_cited_source<'a>(
    traces: &'a [SourceTrace],
    cited_source: &'a str,
) -> impl Iterator<Item = &'a SourceTrace> {
    traces
        .iter()
        .filter(move |trace| trace.cited_source == cited_source)
}

#[cfg(test)]
#[path = "pinned_source.tests.rs"]
mod tests;
