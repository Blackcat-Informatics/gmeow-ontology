// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Traces of LOZE grounding through the GMEOW identity into the other bridge catalogs.
//!
//! A LOZE bridge row grounds a GMEOW term `M` in a LOZE target. Every other grounding row
//! whose source is the same `M` reaches an external target through the same intermediate
//! identity. [`trace`] composes each such pair of legs into a LOZE-to-external correspondence
//! under three rules:
//!
//! * a shared external target proves nothing: only legs that share their GMEOW source compose,
//!   and two LOZE targets bridged onto one external target from different identities yield no
//!   row;
//! * the composed relation is computed from the two legs' relations to `M`, never assumed. It is
//!   `exactMatch` only when both legs are `exactMatch` rows with `ExactPreservation`; a
//!   commitment-shifting or validation-only leg yields at most a subsumption, and two legs that
//!   both sit above or both below `M` yield `relatedMatch`;
//! * each composed row names the intermediate identity, the guard under which it holds, and the
//!   union of the legs' stated losses.
//!
//! A sibling leg is composed only when its target belongs to a traced catalog family (gUFO, BFO,
//! DUL and the process-model catalogs) and its preservation judgment is not `Unsupported`;
//! every other sibling is listed as excluded with its reason, so each sibling is either composed
//! or excluded. The published inventory is `imports/loze/composition-trace.json`.

use std::collections::BTreeSet;
use std::path::Path;

use gmeow_errors::Diag;
use gmeow_logic_compile::ingest::DslView;
use gmeow_logic_compile::projections::sssom;
use gmeow_pipeline::catalog_families::{CatalogFamily, families_for_target, load_catalog_registry};
use serde::Serialize;

use crate::dev_loze_coverage::Survey;
use gmeow_dev_support::error;

/// The generated trace inventory, relative to the repository root.
pub(crate) const TRACE_PATH: &str = "imports/loze/composition-trace.json";
const MAPPINGS_DIR: &str = "slices/grounding/logic/mappings";
const LOZE_NAMESPACE: &str = "https://loze-ontology.org/";
const EXACT_PRESERVATION: &str = "ExactPreservation";
const UNSUPPORTED: &str = "Unsupported";
const SCHEMA: &str = "gmeow.loze-composition-trace/1";
/// Catalog families whose bridge rows are traced into.
const TRACED_FAMILIES: [&str; 15] = [
    "gUFO",
    "BFO",
    "DUL",
    "P-Plan",
    "PROV-O",
    "schema.org HowTo",
    "OPMW",
    "BPMN",
    "RO-Crate",
    "Apache Airflow",
    "CWL",
    "WDL",
    "Temporal",
    "Nextflow",
    "openEHR Task Planning",
];

/// One grounding row, reduced to what composition reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Leg {
    pub source: String,
    pub relation: String,
    pub target: String,
    pub preservation: String,
    pub morphism_kind: String,
    pub loss: Option<String>,
}

/// How a target relates to the shared intermediate identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Position {
    /// The target is equivalent to the intermediate.
    Equal,
    /// The target is narrower than the intermediate.
    Below,
    /// The target is broader than the intermediate.
    Above,
    /// The target is merely near the intermediate.
    Near,
}

impl Leg {
    fn exact(&self) -> bool {
        self.relation == "exactMatch" && self.preservation == EXACT_PRESERVATION
    }

    fn position(&self) -> Position {
        match self.relation.as_str() {
            "exactMatch" if self.exact() => Position::Equal,
            "broadMatch" => Position::Above,
            "narrowMatch" => Position::Below,
            _ => Position::Near,
        }
    }
}

/// The relation of the composed row, oriented from the LOZE target to the external target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) enum Relation {
    #[serde(rename = "exactMatch")]
    Exact,
    #[serde(rename = "narrowMatch")]
    Narrow,
    #[serde(rename = "broadMatch")]
    Broad,
    #[serde(rename = "relatedMatch")]
    Related,
}

impl Relation {
    /// The SKOS mapping predicate's local name, as an authored alignment cell spells it.
    const fn match_name(self) -> &'static str {
        match self {
            Self::Exact => "exactMatch",
            Self::Narrow => "narrowMatch",
            Self::Broad => "broadMatch",
            Self::Related => "relatedMatch",
        }
    }
}

/// One composed correspondence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Composed {
    pub intermediate: String,
    pub loze_target: String,
    pub external_target: String,
    pub external_family: String,
    pub relation: Relation,
    pub exact: bool,
    pub guard: String,
    pub loss: Vec<String>,
    pub loze_leg: Leg,
    pub external_leg: Leg,
}

/// One sibling leg that is not composed, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Excluded {
    pub intermediate: String,
    pub external_target: String,
    pub external_family: Option<String>,
    pub preservation: String,
    pub reason: String,
}

/// Compose a LOZE leg with a sibling leg over their shared source.
///
/// Returns the relation from the LOZE target to the sibling's target and the guard under which
/// it holds. Only two exact legs compose to an exact match.
fn compose(loze: &Leg, other: &Leg) -> (Relation, String) {
    let (a, b) = (loze.position(), other.position());
    let m = &loze.source;
    let judgments = format!(
        "{} on the LOZE leg and {} on the external leg",
        loze.preservation, other.preservation
    );
    match (a, b) {
        (Position::Equal, Position::Equal) => (
            Relation::Exact,
            format!(
                "both legs are exactMatch rows with ExactPreservation at <{m}>, so equivalence \
                 is transitive through it"
            ),
        ),
        (Position::Equal | Position::Below, Position::Equal | Position::Above) => (
            Relation::Narrow,
            format!(
                "<{m}> bounds the LOZE target from above and the external target from below; \
                 the subsumption holds only to the extent of {judgments}"
            ),
        ),
        (Position::Equal | Position::Above, Position::Equal | Position::Below) => (
            Relation::Broad,
            format!(
                "<{m}> bounds the LOZE target from below and the external target from above; \
                 the subsumption holds only to the extent of {judgments}"
            ),
        ),
        (Position::Above, Position::Above) => (
            Relation::Related,
            format!(
                "both targets subsume <{m}>, so they overlap only while <{m}> is inhabited; no \
                 subsumption between them is entailed, under {judgments}"
            ),
        ),
        _ => (
            Relation::Related,
            format!(
                "the legs share <{m}> but at least one leg is near rather than ordered, so no \
                 subsumption or equivalence between the targets is entailed, under {judgments}"
            ),
        ),
    }
}

/// The union of the stated losses and commitment shifts of both legs, in a fixed order.
fn losses(loze: &Leg, other: &Leg) -> Vec<String> {
    let mut out = Vec::new();
    for (side, leg) in [("LOZE leg", loze), ("external leg", other)] {
        if let Some(loss) = &leg.loss {
            out.push(format!("{side}: {loss}"));
        }
        if leg.morphism_kind != "none" && !leg.exact() {
            out.push(format!(
                "{side}: {} is not an identity-strength link",
                leg.morphism_kind
            ));
        }
    }
    out
}

/// The composed and excluded rows of a set of grounding legs.
#[derive(Debug, Serialize)]
pub(crate) struct Trace {
    schema: &'static str,
    pub composed: Vec<Composed>,
    pub excluded: Vec<Excluded>,
}

/// Compose every LOZE leg with the other legs that share its source.
///
/// `family_of` names the catalog family of a target IRI, if it has one.
pub(crate) fn trace(legs: &[Leg], family_of: impl Fn(&str) -> Option<String>) -> Trace {
    let traced: BTreeSet<&str> = TRACED_FAMILIES.into_iter().collect();
    let mut composed = Vec::new();
    let mut excluded = Vec::new();
    for loze in legs.iter().filter(|l| l.target.starts_with(LOZE_NAMESPACE)) {
        for other in legs
            .iter()
            .filter(|l| l.source == loze.source && l.target != loze.target)
            .filter(|l| !l.target.starts_with(LOZE_NAMESPACE))
        {
            let family = family_of(&other.target);
            let reason = match &family {
                None => Some("the target belongs to no registered catalog family".to_owned()),
                Some(name) if !traced.contains(name.as_str()) => Some(format!(
                    "{name} is not among the traced bridge families (gUFO, BFO, DUL and the \
                     process-model catalogs)"
                )),
                Some(_) if other.preservation == UNSUPPORTED => Some(
                    "its preservation judgment is Unsupported, so composing it would assert a \
                     projection the leg disclaims"
                        .to_owned(),
                ),
                Some(_) => None,
            };
            if let Some(reason) = reason {
                excluded.push(Excluded {
                    intermediate: loze.source.clone(),
                    external_target: other.target.clone(),
                    external_family: family,
                    preservation: other.preservation.clone(),
                    reason,
                });
                continue;
            }
            let (relation, guard) = compose(loze, other);
            composed.push(Composed {
                intermediate: loze.source.clone(),
                loze_target: loze.target.clone(),
                external_target: other.target.clone(),
                external_family: family.unwrap_or_default(),
                relation,
                exact: relation == Relation::Exact,
                guard,
                loss: losses(loze, other),
                loze_leg: loze.clone(),
                external_leg: other.clone(),
            });
        }
    }
    composed.sort_by(|a, b| {
        (&a.intermediate, &a.loze_target, &a.external_target).cmp(&(
            &b.intermediate,
            &b.loze_target,
            &b.external_target,
        ))
    });
    excluded.sort_by(|a, b| {
        (&a.intermediate, &a.external_target).cmp(&(&b.intermediate, &b.external_target))
    });
    Trace {
        schema: SCHEMA,
        composed,
        excluded,
    }
}

/// What the trace check found wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum FindingKind {
    /// A composed row is exact without two exact legs.
    UnwarrantedExact,
    /// A composed row names no guard or an intermediate no slice declares.
    Unguarded,
    /// A LOZE leg targets a construct outside the inventory.
    UnknownLozeTarget,
    /// A sibling leg is neither composed nor excluded.
    Unaccounted,
    /// A composed row has no authored composite correspondence in the mapping sources, so the
    /// correspondence-laws graph does not carry it.
    Unshipped,
}

/// An authored LOZE-sourced composite: `(LOZE target, external target, relation)`.
pub(crate) type Composite = (String, String, String);

/// One failed trace check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Finding {
    pub kind: FindingKind,
    pub detail: String,
}

/// Check a trace against its legs, the inventory's named constructs and the declared terms.
pub(crate) fn findings(
    trace: &Trace,
    legs: &[Leg],
    named: &BTreeSet<String>,
    survey: &Survey,
    shipped: &BTreeSet<Composite>,
) -> Vec<Finding> {
    let mut out = Vec::new();
    for row in &trace.composed {
        let key = (
            row.loze_target.clone(),
            row.external_target.clone(),
            row.relation.match_name(),
        );
        let authored = shipped
            .iter()
            .any(|(l, e, r)| *l == key.0 && *e == key.1 && r == key.2);
        if !authored {
            out.push(Finding {
                kind: FindingKind::Unshipped,
                detail: format!(
                    "<{}> to <{}> ({}) has no authored composite in the mapping sources",
                    row.loze_target, row.external_target, key.2
                ),
            });
        }
        if row.exact && !(row.loze_leg.exact() && row.external_leg.exact()) {
            out.push(Finding {
                kind: FindingKind::UnwarrantedExact,
                detail: format!(
                    "<{}> to <{}> via <{}> is exact without two exact legs",
                    row.loze_target, row.external_target, row.intermediate
                ),
            });
        }
        if row.guard.trim().is_empty() || !survey.declared.contains_key(&row.intermediate) {
            out.push(Finding {
                kind: FindingKind::Unguarded,
                detail: format!(
                    "<{}> to <{}> names no guard or an undeclared intermediate <{}>",
                    row.loze_target, row.external_target, row.intermediate
                ),
            });
        }
    }
    for leg in legs.iter().filter(|l| l.target.starts_with(LOZE_NAMESPACE)) {
        if !named.contains(&leg.target) {
            out.push(Finding {
                kind: FindingKind::UnknownLozeTarget,
                detail: format!("<{}> is not a named construct of the inventory", leg.target),
            });
        }
        let siblings: BTreeSet<&str> = legs
            .iter()
            .filter(|l| l.source == leg.source && !l.target.starts_with(LOZE_NAMESPACE))
            .map(|l| l.target.as_str())
            .collect();
        let accounted: BTreeSet<&str> = trace
            .composed
            .iter()
            .filter(|c| c.intermediate == leg.source)
            .map(|c| c.external_target.as_str())
            .chain(
                trace
                    .excluded
                    .iter()
                    .filter(|e| e.intermediate == leg.source)
                    .map(|e| e.external_target.as_str()),
            )
            .collect();
        for missing in siblings.difference(&accounted) {
            out.push(Finding {
                kind: FindingKind::Unaccounted,
                detail: format!(
                    "<{missing}> shares <{}> with a LOZE leg but is neither composed nor excluded",
                    leg.source
                ),
            });
        }
    }
    out
}

fn local(iri: &str) -> String {
    iri.rsplit(['#', '/']).next().unwrap_or(iri).to_owned()
}

/// Read every grounding row of the `logic:` mapping catalogs under `root`, and the authored
/// composites: the alignment cells that are not groundings and start at a LOZE target.
pub(crate) fn read_legs(root: &Path) -> Result<(Vec<Leg>, BTreeSet<Composite>), Diag> {
    let dir = root.join(MAPPINGS_DIR);
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .map_err(|e| error::source(format!("{}: {e}", dir.display())))?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<_, _>>()
        .map_err(|e| error::source(format!("{}: {e}", dir.display())))?;
    files.sort();
    let mut legs = Vec::new();
    let mut composites = BTreeSet::new();
    for path in files
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "ttl"))
    {
        let bytes =
            std::fs::read(path).map_err(|e| error::source(format!("{}: {e}", path.display())))?;
        let dataset = purrdf::parse_dataset(&bytes, "text/turtle", None)
            .map_err(|e| error::source(format!("{}: {e}", path.display())))?;
        for cell in sssom::equivalence_cells(&DslView::new(&dataset)).map_err(error::rdf)? {
            if !cell.grounding {
                if cell.subject.starts_with(LOZE_NAMESPACE) {
                    composites.insert((cell.subject, cell.obj, local(&cell.predicate)));
                }
                continue;
            }
            legs.push(Leg {
                source: cell.subject.clone(),
                relation: local(&cell.predicate),
                target: cell.obj.clone(),
                preservation: cell
                    .preservation
                    .as_deref()
                    .map_or_else(|| "none".to_owned(), local),
                morphism_kind: cell
                    .morphism_kind
                    .as_deref()
                    .map_or_else(|| "none".to_owned(), local),
                loss: cell.stated_loss(),
            });
        }
    }
    Ok((legs, composites))
}

fn family_name(families: &[CatalogFamily], target: &str) -> Option<String> {
    families_for_target(families, target)
        .first()
        .map(|family| family.name.clone())
}

/// Whether to check the committed trace or publish it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Fail when the committed trace is not the derivation.
    Check,
    /// Publish the derived trace.
    Write,
}

fn named_constructs(root: &Path) -> Result<BTreeSet<String>, Diag> {
    #[derive(serde::Deserialize)]
    struct File {
        rows: Vec<Row>,
    }
    #[derive(serde::Deserialize)]
    struct Row {
        target: String,
        owner: String,
    }
    let path = root.join(crate::dev_loze_inventory::INVENTORY_PATH);
    let file: File = serde_json::from_slice(
        &std::fs::read(&path).map_err(|e| error::source(format!("{}: {e}", path.display())))?,
    )
    .map_err(|e| error::source(format!("{}: {e}", path.display())))?;
    Ok(file
        .rows
        .into_iter()
        .filter(|row| row.target == "named")
        .map(|row| row.owner)
        .collect())
}

/// `gmeow-dev loze-trace [--write]`.
pub(crate) fn execute(root: &Path, mode: Mode) -> Result<String, Diag> {
    let (legs, shipped) = read_legs(root)?;
    let registry = load_catalog_registry(root)?;
    let trace = trace(&legs, |target| family_name(&registry.families, target));
    let problems = findings(
        &trace,
        &legs,
        &named_constructs(root)?,
        &Survey::read(root)?,
        &shipped,
    );
    if !problems.is_empty() {
        let lines: Vec<String> = problems
            .iter()
            .map(|f| format!("{:?}: {}", f.kind, f.detail))
            .collect();
        return Err(error::source(format!(
            "LOZE composition trace failed:\n{}",
            lines.join("\n")
        )));
    }
    let published = gmeow_dev_support::dev_common::pretty_json(&trace, "trace")?;
    let path = root.join(TRACE_PATH);
    if mode == Mode::Write {
        std::fs::write(&path, &published)
            .map_err(|e| error::source(format!("{}: {e}", path.display())))?;
    } else {
        let committed = std::fs::read_to_string(&path)
            .map_err(|e| error::source(format!("{}: {e}", path.display())))?;
        if committed != published {
            return Err(error::source(format!(
                "{TRACE_PATH} is not the derivation of the bridge catalogs; run \
                 `gmeow-dev loze-trace --write`"
            )));
        }
    }
    Ok(format!(
        "{} composed, {} excluded",
        trace.composed.len(),
        trace.excluded.len()
    ))
}

#[path = "dev_loze_trace.tests.rs"]
#[cfg(test)]
mod tests;
