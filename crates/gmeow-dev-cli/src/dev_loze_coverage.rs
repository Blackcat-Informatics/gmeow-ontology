// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The LOZE coverage inventory: one row per term or structural family of the pinned release.
//!
//! The inventory is generated from two canonical inputs, the derived target inventory
//! (`imports/loze/inventory.json`) and the slice manifests, together with the authored plan
//! (`imports/loze/coverage-plan.json`) that groups targets into families and records the
//! judgments a derivation cannot make: the native owner, the intended law or scoped boundary,
//! the implementation owner and the status. [`derive`] computes everything else:
//!
//! * the module and form of every target, from the inventory;
//! * the slice that natively owns an owner term, from the `rdfs:isDefinedBy` declarations of
//!   the slice modules;
//! * the consuming slices of a native owner, from the `gmeow:sliceDependsOn` edges of every
//!   slice manifest;
//! * whether a named query exists under a slice's `queries/competency` or `queries/verify`.
//!
//! [`Coverage::findings`] is the check: every target of the inventory (the concretization rule
//! included) belongs to exactly one family and every family target is in the inventory; every
//! native owner and false-friend candidate is a declared term; every implementation owner and
//! consumer is a slice with a manifest; a family without a native owner names its intended
//! consumers; each false friend records a failure reason; and a row is `verified` only when it
//! names a query that exists. A `proposed` row is never counted as coverage.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use gmeow_errors::Diag;
use purrdf::RdfTerm;
use purrdf::iri::vocab::rdfs;
use serde::{Deserialize, Serialize};

use crate::dev_loze_inventory::INVENTORY_PATH;
use crate::error;

/// The authored plan, relative to the repository root.
pub(crate) const PLAN_PATH: &str = "imports/loze/coverage-plan.json";
/// The generated coverage inventory, relative to the repository root.
pub(crate) const COVERAGE_PATH: &str = "imports/loze/coverage.json";
const SCHEMA: &str = "gmeow.loze-coverage/1";
const PLAN_SCHEMA: &str = "gmeow.loze-coverage-plan/1";
const NAMESPACE: &str = "https://loze-ontology.org/";
const RULE_TARGET: &str = "rule";
const SLICE_DEPENDS_ON: &str = "https://blackcatinformatics.ca/gmeow/sliceDependsOn";
const SLICE_PREFIX: &str = "https://blackcatinformatics.ca/gmeow/slices/";
const QUERY_DIRECTORIES: [&str; 2] = ["competency", "verify"];

/// Coverage status of a row; only `Verified` counts as coverage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Status {
    Proposed,
    Verified,
}

/// What a failed check is about; tests and callers discriminate on this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum FindingKind {
    /// A family names a target the inventory does not contain.
    UnknownTarget,
    /// A target belongs to more than one family.
    DuplicateTarget,
    /// An inventory target belongs to no family.
    UncoveredTarget,
    /// Two families share an identifier, or a family has no target.
    FamilyShape,
    /// A native owner or false-friend candidate is not a declared term.
    UndeclaredNative,
    /// An implementation owner or consumer is not a slice with a manifest.
    UnknownSlice,
    /// A family without a native owner names no intended consumer.
    MissingConsumer,
    /// A false friend records no failure reason, or names an unknown LOZE target.
    FalseFriend,
    /// A row is verified without a named query that exists.
    VerifiedWithoutQuery,
    /// The plan or the inventory is not the expected schema or revision.
    Input,
}

/// One failed coverage check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Finding {
    pub kind: FindingKind,
    pub detail: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.detail)
    }
}

/// The authored plan.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Plan {
    schema: String,
    families: Vec<FamilyPlan>,
    false_friends: Vec<FalseFriendPlan>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct FamilyPlan {
    id: String,
    name: String,
    targets: Vec<String>,
    native_owner: OwnerPlan,
    intended_law: String,
    scoped_boundary: String,
    implementation_owner: String,
    intended_consumers: Vec<String>,
    query: Option<String>,
    status: Status,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum OwnerPlan {
    Term { iri: String },
    None,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct FalseFriendPlan {
    loze: String,
    candidate: String,
    reason: String,
}

/// The slice surface the inventory is surveyed against.
#[derive(Debug, Default, Clone)]
pub(crate) struct Survey {
    /// Every slice with a manifest, to the slices it depends on.
    pub depends: BTreeMap<String, BTreeSet<String>>,
    /// Every term declared with `rdfs:isDefinedBy` in a slice module, to its slice.
    pub declared: BTreeMap<String, String>,
    /// Names of the queries under `queries/competency` and `queries/verify`.
    pub queries: BTreeSet<String>,
}

impl Survey {
    /// Read every slice manifest and module under `root/slices`. Read-only.
    pub(crate) fn read(root: &Path) -> Result<Self, Diag> {
        let mut survey = Self::default();
        for group in sorted_dirs(&root.join("slices"))? {
            for slice in sorted_dirs(&group)? {
                survey.read_slice(&slice)?;
            }
        }
        Ok(survey)
    }

    fn read_slice(&mut self, slice: &Path) -> Result<(), Diag> {
        let manifest = slice.join("manifest.ttl");
        if !manifest.is_file() {
            return Ok(());
        }
        let name = slice
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| error::source(format!("{}: not UTF-8", slice.display())))?;
        let iri = format!("{SLICE_PREFIX}{name}");
        let depends = parse(&manifest)?
            .into_iter()
            .filter(|(s, p, _)| *s == iri && p == SLICE_DEPENDS_ON)
            .map(|(_, _, o)| o)
            .collect();
        self.depends.insert(iri.clone(), depends);
        let module = slice.join("module.ttl");
        if module.is_file() {
            for (subject, predicate, object) in parse(&module)? {
                if predicate == rdfs::IS_DEFINED_BY && object == iri {
                    self.declared.insert(subject, iri.clone());
                }
            }
        }
        for directory in QUERY_DIRECTORIES {
            let queries = slice.join("queries").join(directory);
            if queries.is_dir() {
                for entry in read_dir(&queries)? {
                    if entry.extension().is_some_and(|e| e == "rq")
                        && let Some(stem) = entry.file_stem().and_then(|s| s.to_str())
                    {
                        self.queries.insert(stem.to_owned());
                    }
                }
            }
        }
        Ok(())
    }
}

fn read_dir(dir: &Path) -> Result<Vec<std::path::PathBuf>, Diag> {
    let mut entries = std::fs::read_dir(dir)
        .map_err(|e| error::source(format!("{}: {e}", dir.display())))?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| error::source(format!("{}: {e}", dir.display())))?;
    entries.sort();
    Ok(entries)
}

fn sorted_dirs(dir: &Path) -> Result<Vec<std::path::PathBuf>, Diag> {
    Ok(read_dir(dir)?.into_iter().filter(|p| p.is_dir()).collect())
}

/// IRI-only `(subject, predicate, object)` triples of one Turtle file.
fn parse(path: &Path) -> Result<Vec<(String, String, String)>, Diag> {
    let bytes =
        std::fs::read(path).map_err(|e| error::source(format!("{}: {e}", path.display())))?;
    let dataset = purrdf::parse_dataset(&bytes, "text/turtle", None)
        .map_err(|e| error::source(format!("{}: {e}", path.display())))?;
    Ok(dataset
        .owned_quads()
        .filter_map(|quad| match (quad.subject, quad.object) {
            (RdfTerm::Iri(s), RdfTerm::Iri(o)) => Some((s, quad.predicate, o)),
            _ => None,
        })
        .collect())
}

#[derive(Debug, Deserialize)]
struct InventoryFile {
    schema: String,
    source: InventorySource,
    rows: Vec<InventoryRow>,
}

#[derive(Debug, Deserialize)]
struct InventorySource {
    commit: String,
}

#[derive(Debug, Deserialize)]
struct InventoryRow {
    target: String,
    form: String,
    module: String,
    owner: String,
}

/// One target of a family row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct TargetRecord {
    pub iri: String,
    pub form: String,
    pub module: String,
}

/// The native owner of a family.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(crate) enum NativeOwner {
    /// A declared native term and the slice that owns it.
    Term { iri: String, slice: String },
    /// No native term exists yet.
    None,
}

/// The named query of a row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct QueryRecord {
    pub name: String,
    pub present: bool,
}

/// One coverage row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Row {
    pub id: String,
    pub name: String,
    pub status: Status,
    pub targets: Vec<TargetRecord>,
    pub native_owner: NativeOwner,
    pub consuming_slices: Vec<String>,
    pub query: Option<QueryRecord>,
    pub intended_law: String,
    pub scoped_boundary: String,
    pub implementation_owner: String,
}

/// A plausible but failing native counterpart of a LOZE target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct FalseFriend {
    pub loze: String,
    pub candidate: String,
    pub candidate_slice: Option<String>,
    pub reason: String,
}

/// Counts of rows and targets by status; only verified targets are coverage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Counts {
    pub targets: usize,
    pub families: usize,
    pub verified_targets: usize,
    pub proposed_targets: usize,
}

/// The derived coverage inventory and the result of its checks.
#[derive(Debug, Serialize)]
pub(crate) struct Coverage {
    schema: &'static str,
    source_commit: String,
    counts: Counts,
    rows: Vec<Row>,
    false_friends: Vec<FalseFriend>,
    #[serde(skip)]
    findings: Vec<Finding>,
}

impl Coverage {
    /// Every failed check; empty when the inventory is publishable.
    #[must_use]
    pub(crate) fn findings(&self) -> &[Finding] {
        &self.findings
    }

    /// The deterministic published form.
    pub(crate) fn render(&self) -> Result<String, Diag> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|e| error::source(format!("coverage serialization: {e}")))?;
        text.push('\n');
        Ok(text)
    }
}

fn iri(local: &str) -> String {
    format!("{NAMESPACE}{local}")
}

/// Derive the coverage inventory from the plan, the target inventory and the survey.
pub(crate) fn derive(
    plan: &Plan,
    inventory_json: &[u8],
    survey: &Survey,
) -> Result<Coverage, Diag> {
    let inventory: InventoryFile = serde_json::from_slice(inventory_json)
        .map_err(|e| error::source(format!("{INVENTORY_PATH}: {e}")))?;
    let mut findings = Vec::new();
    let mut input = |detail: String| {
        findings.push(Finding {
            kind: FindingKind::Input,
            detail,
        });
    };
    if inventory.schema != "gmeow.loze-inventory/1" {
        input(format!(
            "{INVENTORY_PATH} has schema {:?}",
            inventory.schema
        ));
    }
    if plan.schema != PLAN_SCHEMA {
        input(format!("{PLAN_PATH} has schema {:?}", plan.schema));
    }

    // The targets the inventory defines: every named construct, and the rule.
    let mut known: BTreeMap<String, TargetRecord> = BTreeMap::new();
    for row in &inventory.rows {
        let record = match row.target.as_str() {
            "named" => TargetRecord {
                iri: row.owner.clone(),
                form: row.form.clone(),
                module: row.module.clone(),
            },
            "rule" => TargetRecord {
                iri: RULE_TARGET.to_owned(),
                form: row.form.clone(),
                module: row.module.clone(),
            },
            _ => continue,
        };
        known.insert(record.iri.clone(), record);
    }

    let mut owner_of: BTreeMap<String, String> = BTreeMap::new();
    let mut ids = BTreeSet::new();
    let mut rows = Vec::new();
    for family in &plan.families {
        if !ids.insert(family.id.clone()) || family.targets.is_empty() {
            findings.push(Finding {
                kind: FindingKind::FamilyShape,
                detail: format!("family {:?} is repeated or has no target", family.id),
            });
        }
        let mut targets = Vec::new();
        for local in &family.targets {
            let target = if local == RULE_TARGET {
                local.clone()
            } else {
                iri(local)
            };
            let Some(record) = known.get(&target) else {
                findings.push(Finding {
                    kind: FindingKind::UnknownTarget,
                    detail: format!(
                        "family {:?} names <{target}>, which the inventory lacks",
                        family.id
                    ),
                });
                continue;
            };
            if let Some(previous) = owner_of.insert(target.clone(), family.id.clone()) {
                findings.push(Finding {
                    kind: FindingKind::DuplicateTarget,
                    detail: format!(
                        "<{target}> belongs to both family {previous:?} and family {:?}",
                        family.id
                    ),
                });
            }
            targets.push(record.clone());
        }
        let native_owner = match &family.native_owner {
            OwnerPlan::Term { iri } => match survey.declared.get(iri) {
                Some(slice) => NativeOwner::Term {
                    iri: iri.clone(),
                    slice: slice.clone(),
                },
                None => {
                    findings.push(Finding {
                        kind: FindingKind::UndeclaredNative,
                        detail: format!(
                            "family {:?} names native owner <{iri}>, which no slice module declares",
                            family.id
                        ),
                    });
                    NativeOwner::None
                }
            },
            OwnerPlan::None => NativeOwner::None,
        };
        let consuming_slices: Vec<String> = match &native_owner {
            NativeOwner::Term { slice, .. } => survey
                .depends
                .iter()
                .filter(|(consumer, deps)| *consumer != slice && deps.contains(slice))
                .map(|(consumer, _)| consumer.clone())
                .collect(),
            NativeOwner::None => {
                if family.intended_consumers.is_empty() {
                    findings.push(Finding {
                        kind: FindingKind::MissingConsumer,
                        detail: format!(
                            "family {:?} has no native owner and names no intended consumer",
                            family.id
                        ),
                    });
                }
                let mut consumers = family.intended_consumers.clone();
                consumers.sort();
                consumers.dedup();
                consumers
            }
        };
        for slice in consuming_slices
            .iter()
            .chain(std::iter::once(&family.implementation_owner))
        {
            if !survey.depends.contains_key(slice) {
                findings.push(Finding {
                    kind: FindingKind::UnknownSlice,
                    detail: format!(
                        "family {:?} names <{slice}>, which has no slice manifest",
                        family.id
                    ),
                });
            }
        }
        let query = family.query.as_ref().map(|name| QueryRecord {
            name: name.clone(),
            present: survey.queries.contains(name),
        });
        if family.status == Status::Verified && !query.as_ref().is_some_and(|q| q.present) {
            findings.push(Finding {
                kind: FindingKind::VerifiedWithoutQuery,
                detail: format!(
                    "family {:?} is verified without a named query that exists under a slice's \
                     queries/competency or queries/verify",
                    family.id
                ),
            });
        }
        rows.push(Row {
            id: family.id.clone(),
            name: family.name.clone(),
            status: family.status,
            targets,
            native_owner,
            consuming_slices,
            query,
            intended_law: family.intended_law.clone(),
            scoped_boundary: family.scoped_boundary.clone(),
            implementation_owner: family.implementation_owner.clone(),
        });
    }
    for target in known.keys().filter(|t| !owner_of.contains_key(*t)) {
        findings.push(Finding {
            kind: FindingKind::UncoveredTarget,
            detail: format!("<{target}> belongs to no family"),
        });
    }

    let mut false_friends = Vec::new();
    for friend in &plan.false_friends {
        let loze = iri(&friend.loze);
        if !known.contains_key(&loze) || friend.reason.trim().is_empty() {
            findings.push(Finding {
                kind: FindingKind::FalseFriend,
                detail: format!(
                    "false friend <{loze}> is not an inventory target or records no failure reason"
                ),
            });
        }
        let candidate_slice = survey.declared.get(&friend.candidate).cloned();
        if candidate_slice.is_none() {
            findings.push(Finding {
                kind: FindingKind::UndeclaredNative,
                detail: format!(
                    "false-friend candidate <{}> is declared by no slice module",
                    friend.candidate
                ),
            });
        }
        false_friends.push(FalseFriend {
            loze,
            candidate: friend.candidate.clone(),
            candidate_slice,
            reason: friend.reason.clone(),
        });
    }

    let verified_targets = rows
        .iter()
        .filter(|row| row.status == Status::Verified)
        .map(|row| row.targets.len())
        .sum();
    let targets = rows.iter().map(|row| row.targets.len()).sum();
    Ok(Coverage {
        schema: SCHEMA,
        source_commit: inventory.source.commit,
        counts: Counts {
            targets,
            families: rows.len(),
            verified_targets,
            proposed_targets: targets - verified_targets,
        },
        rows,
        false_friends,
        findings,
    })
}

/// Whether to check the committed inventory or publish it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Fail when the committed inventory is not the derivation.
    Check,
    /// Publish the derived inventory.
    Write,
}

/// `gmeow-dev loze-coverage [--write]`.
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
    let read = |relative: &str| {
        std::fs::read(root.join(relative)).map_err(|e| error::source(format!("{relative}: {e}")))
    };
    let plan: Plan = serde_json::from_slice(&read(PLAN_PATH)?)
        .map_err(|e| error::source(format!("{PLAN_PATH}: {e}")))?;
    let coverage = derive(&plan, &read(INVENTORY_PATH)?, &Survey::read(root)?)?;
    if !coverage.findings().is_empty() {
        let lines: Vec<String> = coverage
            .findings()
            .iter()
            .map(ToString::to_string)
            .collect();
        return Err(error::source(format!(
            "LOZE coverage check failed:\n{}",
            lines.join("\n")
        )));
    }
    let published = coverage.render()?;
    let path = root.join(COVERAGE_PATH);
    if mode == Mode::Write {
        std::fs::write(&path, &published)
            .map_err(|e| error::source(format!("{}: {e}", path.display())))?;
    } else {
        let committed = std::fs::read_to_string(&path)
            .map_err(|e| error::source(format!("{}: {e}", path.display())))?;
        if committed != published {
            return Err(error::source(format!(
                "{COVERAGE_PATH} is not the derivation of its inputs; run \
                 `gmeow-dev loze-coverage --write`"
            )));
        }
    }
    Ok(format!(
        "{} families, {} targets, {} verified, {} proposed",
        coverage.counts.families,
        coverage.counts.targets,
        coverage.counts.verified_targets,
        coverage.counts.proposed_targets
    ))
}

#[path = "dev_loze_coverage.tests.rs"]
#[cfg(test)]
mod tests;
