// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The `stage-conformance` Transform stage: the external-corpus divergence fold.
//!
//! The committed external conformance corpus
//! (`conformance/logic/cases/external/<corpus>/<case>/`) freezes, per case, both
//! the native verdict (`expected/verdicts.json`, the per-world status the native DL
//! consistency path decided at vendor time) and the published external verdict
//! (`source/manifest.ttl`, the W3C `otest:`/`mf:` declared outcome). This stage
//! grades the frozen native verdict against the frozen published verdict for every
//! case that carries a published outcome and projects each divergence into a
//! `gmeow:Finding` N-Quads graph in [`gmeow_conformance::divergence::CONFORMANCE_GRAPH`].
//!
//! The grading reuses the same divergence machinery the `ingest-external`
//! `--grade-suite` lane drives ([`gmeow_conformance::divergence::emit_divergence_nq`]
//! → [`gmeow_logic::reason::compare_external_corpus`]): an agreement folds as a
//! NON-blocking `logic:FindingCorroboration` finding (positive evidence, never
//! dropped), a native `incomplete` becomes a `DlGap` row, and a decided native verdict
//! that differs from the published expected becomes a `CorpusOnly` row. Alongside the
//! findings, every comparison is reified as a `gmeow:ConformanceComparison` individual
//! and each corpus as a `gmeow:CorpusAgreementTally` individual. The emitter sorts and
//! content-addresses every finding + individual, so the product is byte-deterministic
//! and GTS-fold-stable.
//!
//! Grading off the FROZEN committed verdicts (rather than re-running the reasoner in
//! this stage) is deterministic by construction and never couples the snapshot fold
//! to engine availability: the native token in `expected/verdicts.json` IS the
//! verdict `gmeow_logic::reason::dl_consistency` produced for that case (it is the
//! golden the conformance harness asserts). [`crate::stages::carrier`] folds this
//! stage's product into the `graph/conformance` named graph of `gmeow.gts`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gmeow_conformance::divergence::{
    AgreementTally, agreement_tally, emit_agreement_tally_nq, emit_divergence_nq,
};
use gmeow_conformance::external::{outcome_from_szs, parse_test_manifest};
use gmeow_logic::reason::ExternalComparison;
use purrdf_lex::json::record::{DecodeError, FromJson, Record, ToJson};
use purrdf_lex::json::{self, Object, Value};

use crate::node::{Stage, StageInput, StageOutput, StageProduct, measure_stage_phase};

pub(crate) mod action_policy;
pub mod advice_wing;
pub(crate) mod cl_ingest;
pub mod contextual_results;
mod diagnostics;
pub(crate) mod documentation_graph;
pub(crate) mod epistemics;
pub(crate) mod execution;
mod expression_substrate;
pub mod flagship_unwired;
pub(crate) mod glossary;
mod gmn_consume;
mod gmn_dictionary;
pub(crate) mod gmn_grounding;
mod gmn_migration;
pub(crate) mod gmn_signatures;
pub(crate) mod gmn_vectors;
mod grounding_catalogs;
pub(crate) mod gufo_superset;
pub mod heavy;
pub(crate) mod inference_validation;
mod language_catalog;
mod logic_module_contracts;
pub(crate) mod math_lowering;
mod medium_axis;
pub(crate) mod native_cases;
pub(crate) mod native_scene;
mod operator_rules;
mod operator_scenes;
pub mod production_shapes;
mod regex_observations;
pub(crate) mod registry_surface;
pub(crate) mod reviewed_translations;
mod source_admission;
mod source_glyph_legend;
mod source_lint;
mod supplemental;
mod verify_gates;
pub(crate) mod wasm_gmn;
mod wellfounded_plan;

#[cfg(test)]
mod corpus_tests;

/// The in-memory logical path of the external-corpus divergence N-Quads product
/// [`crate::stages::carrier`] folds into the `graph/conformance` named graph. The
/// `pipeline/` prefix marks it as in-memory dataflow that is never written to disk
/// (the same convention the diagnostics / composed dataflow products follow).
pub const CONFORMANCE_NQ_PATH: &str = "pipeline/conformance-divergence.nq";

/// The in-memory logical path of the per-corpus agreement-tally product
/// `stage-export-agreement` consumes to render the benchmark dashboard. Like
/// [`CONFORMANCE_NQ_PATH`] the `pipeline/` prefix marks it as in-memory dataflow
/// never written to disk — it is the single graded result, attached once, that the
/// dashboard projects (PIPELINE_SPINE §3.2: consumers read the attached result, they
/// do not re-grade).
pub const AGREEMENT_TALLIES_PATH: &str = "pipeline/agreement-tallies.json";

/// One corpus's agreement counts as they ride in [`AGREEMENT_TALLIES_PATH`]. The
/// corpus name is the JSON map key, so the record itself carries only the counts and
/// the corpus lane — serialized in a `BTreeMap` (sorted keys) with integer fields, so
/// the attached bytes are deterministic (the `bench` integer-baseline discipline;
/// no `f64`).
///
/// `lane` is the `corpus.json` lane (`"a"`/`"b"`/`"divergence"`/`"native-profiled"`). The
/// dashboard needs it to present a `divergence`-lane corpus honestly: its
/// `corpus_only` rows are the DOCUMENTED, intended native↔published divergences
/// (native EL correctly differs from the published DL/Full answer), never engine
/// defects — so they are excluded from the headline agreement rate rather than
/// counted as failures. A `native-profiled` corpus grades its semantic-operation members like Lane A.
/// Source-admission observations are counted independently and never compared as semantic verdicts, so
/// its `corpus_only`/`dl_gap` rows are real problems, never tolerated divergences —
/// [`crate::stages::agreement::render_agreement_matrix`]'s lane partition only
/// special-cases `"divergence"`, so `"native-profiled"` already falls into the
/// agreement-expected bucket alongside `"a"`/`"b"`.
///
/// The producer-owned transport is a JSON object. Native record admission does
/// not support the former Serde decoder's incidental positional-array form.
/// Unknown members are ignored; duplicate declared members are refused. A
/// missing gap-shape map defaults empty, whereas an explicit null is invalid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TallyRecord {
    pub(crate) lane: String,
    pub(crate) cases: usize,
    pub(crate) agree: usize,
    pub(crate) corpus_only: usize,
    pub(crate) dl_gap: usize,
    /// The structured capability-gap shapes recorded in the corpus's divergence-case
    /// `profile.json` (`gmeow:gapShape` tokens → counts), sorted. Present only when the
    /// corpus carries structured gaps (a divergence corpus), so non-gap corpora keep
    /// their tally bytes unchanged. This is the shipped, drift-gated consumer of the
    /// reified gap-shape data: the agreement matrix renders a per-shape breakdown from it.
    pub(crate) gap_shapes: std::collections::BTreeMap<String, usize>,
}

/// The tally wire admits unsigned integer tokens within the target's usize range.
/// This domain reader also governs each gap-shape count; signed zero, decimal
/// fractions and exponent notation are not unsigned count tokens.
struct TallyCount(usize);

impl FromJson for TallyCount {
    fn from_json(value: &Value) -> Result<Self, DecodeError> {
        value
            .as_u64()
            .and_then(|number| usize::try_from(number).ok())
            .map(Self)
            .ok_or_else(|| {
                DecodeError::invalid_value(value, "an unsigned integer token within usize range")
            })
    }
}

impl FromJson for TallyRecord {
    fn from_json(value: &Value) -> Result<Self, DecodeError> {
        let mut fields = Record::new(value, "agreement tally object")?;
        Ok(Self {
            lane: fields.required("lane")?,
            cases: fields.required::<TallyCount>("cases")?.0,
            agree: fields.required::<TallyCount>("agree")?.0,
            corpus_only: fields.required::<TallyCount>("corpus_only")?.0,
            dl_gap: fields.required::<TallyCount>("dl_gap")?.0,
            gap_shapes: fields
                .defaulted::<BTreeMap<String, TallyCount>>("gap_shapes")?
                .into_iter()
                .map(|(shape, count)| (shape, count.0))
                .collect(),
        })
        // Undeclared members remain ignored, as in the original record contract.
    }
}

impl ToJson for TallyRecord {
    fn to_json(&self) -> Value {
        let mut record = Object::new()
            .with("lane", self.lane.to_json())
            .with("cases", self.cases.to_json())
            .with("agree", self.agree.to_json())
            .with("corpus_only", self.corpus_only.to_json())
            .with("dl_gap", self.dl_gap.to_json());
        if !self.gap_shapes.is_empty() {
            record.insert("gap_shapes", self.gap_shapes.to_json());
        }
        record.into()
    }
}

/// Encode the actual sorted-corpus tally product with declaration-order record
/// members, two-space indentation, and exactly one trailing newline.
pub(crate) fn encode_agreement_tallies(records: &BTreeMap<String, TallyRecord>) -> Vec<u8> {
    let mut bytes = json::write_pretty(&records.to_json()).into_bytes();
    bytes.push(b'\n');
    bytes
}

/// Decode the actual product without normalizing away duplicate known members.
pub(crate) fn parse_agreement_tallies(
    bytes: &[u8],
) -> Result<BTreeMap<String, TallyRecord>, DecodeError> {
    json::record::from_slice(bytes)
}

/// Parse and validate one case's wire `gap_shape` token against the closed
/// [`gmeow_logic::entail::CapabilityGapShape`] taxonomy — the SINGLE validation gate
/// every producer reading a `gap_shape` string goes through (shared by
/// [`gap_shapes_for_corpus`] and [`capability_gap_cases`]), so an unrecognized token
/// hard-fails identically no matter which caller reads it first.
fn parse_gap_shape_token(
    profile_path: &Path,
    shape: &str,
) -> Result<gmeow_logic::entail::CapabilityGapShape, gmeow_errors::Diag> {
    gmeow_logic::entail::CapabilityGapShape::from_token(shape).ok_or_else(|| {
        let valid: Vec<&str> = gmeow_logic::entail::CapabilityGapShape::ALL
            .iter()
            .map(gmeow_logic::entail::CapabilityGapShape::as_token)
            .collect();
        stage_err(&format!(
            "{} carries an unrecognized gap_shape token {shape:?} — not one of the closed \
             gmeow:gapShape taxonomy ({valid:?})",
            profile_path.display()
        ))
    })
}

/// Read the structured `gmeow:gapShape` tally from a corpus directory's divergence
/// cases: for every `<case>/profile.json` carrying a `gap_shape` string, count it.
/// A metadata read (like the corpus lane), NOT a re-grade of the cases.
fn gap_shapes_for_corpus(corpus_dir: &Path) -> Result<BTreeMap<String, usize>, gmeow_errors::Diag> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for case_dir in sorted_dirs(corpus_dir)? {
        let profile_path = case_dir.join("profile.json");
        if !profile_path.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(&profile_path)
            .map_err(|e| stage_err(&format!("read {}: {e}", profile_path.display())))?;
        let value: serde_json::Value = serde_json::from_str(&text)
            .map_err(|e| stage_err(&format!("parse {}: {e}", profile_path.display())))?;
        if let Some(shape) = value.get("gap_shape").and_then(|v| v.as_str()) {
            let shape = parse_gap_shape_token(&profile_path, shape)?;
            *counts.entry(shape.as_token().to_owned()).or_insert(0) += 1;
        }
    }
    Ok(counts)
}

/// Walk every committed external corpus case under `root`/[`EXTERNAL_ROOT`] and collect
/// the `(corpus, case, shape)` triple for every case whose `profile.json` carries a
/// valid `gap_shape` token — the per-CASE identity [`capability_gaps_nq`] reifies as a
/// `gmeow:CapabilityGap` individual (distinct from [`gap_shapes_for_corpus`]'s per-corpus
/// aggregate count). Reuses [`parse_gap_shape_token`], the SAME validation
/// `gap_shapes_for_corpus` runs, so an unrecognized token hard-fails identically from
/// either producer. Sorted by `(corpus, case, token)` for a deterministic fold.
fn capability_gap_cases(
    root: &Path,
) -> Result<Vec<(String, String, gmeow_logic::entail::CapabilityGapShape)>, gmeow_errors::Diag> {
    let external = root.join(EXTERNAL_ROOT);
    let mut out: Vec<(String, String, gmeow_logic::entail::CapabilityGapShape)> = Vec::new();
    if !external.is_dir() {
        return Ok(out);
    }
    for corpus_dir in sorted_dirs(&external)? {
        let corpus = dir_name(&corpus_dir)?;
        for case_dir in sorted_dirs(&corpus_dir)? {
            let case = dir_name(&case_dir)?;
            let profile_path = case_dir.join("profile.json");
            if !profile_path.is_file() {
                continue;
            }
            let text = std::fs::read_to_string(&profile_path)
                .map_err(|e| stage_err(&format!("read {}: {e}", profile_path.display())))?;
            let value: serde_json::Value = serde_json::from_str(&text)
                .map_err(|e| stage_err(&format!("parse {}: {e}", profile_path.display())))?;
            if let Some(shape) = value.get("gap_shape").and_then(|v| v.as_str()) {
                let shape = parse_gap_shape_token(&profile_path, shape)?;
                out.push((corpus.clone(), case, shape));
            }
        }
    }
    out.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.as_token().cmp(b.2.as_token()))
    });
    Ok(out)
}

/// Project every [`capability_gap_cases`] entry into a reified `gmeow:CapabilityGap`
/// N-Quads block via [`gmeow_conformance::divergence::emit_capability_gap_nq`], sorted
/// by IRI so the concatenated product is byte-stable regardless of directory-walk
/// order — the ontological image of the agreement-matrix "Capability gaps (by shape)"
/// breakdown, riding in `graph/conformance` beside the divergence findings and the
/// reified comparisons.
fn capability_gaps_nq(root: &Path) -> Result<String, gmeow_errors::Diag> {
    let mut blocks: Vec<(String, String)> = capability_gap_cases(root)?
        .into_iter()
        .map(|(corpus, case, shape)| {
            gmeow_conformance::divergence::emit_capability_gap_nq(&corpus, &case, shape)
        })
        .collect();
    blocks.sort();
    Ok(blocks.into_iter().map(|(_, block)| block).collect())
}

/// The committed external-corpus root: one `<corpus>/<case>/` subtree per vendored
/// suite (`w3c-owl2-el`, `w3c-mini`, `szs-mini`, …).
const EXTERNAL_ROOT: &str = "conformance/logic/cases/external";

/// One graded external case: its corpus, case id, world IRI, and the two verdict
/// tokens (native = frozen `expected/verdicts.json` status; published = the
/// `source/manifest.ttl` `otest:`/`mf:` declared outcome).
struct GradedCase {
    corpus: String,
    comparison: ExternalComparison,
}

/// Grade every committed external corpus case that carries a published verdict and
/// emit the divergences as one `graph/conformance` N-Quads document.
///
/// Cases are discovered generically under [`EXTERNAL_ROOT`]: each `<corpus>/<case>/`
/// directory carrying both an `expected/verdicts.json` and a `source/manifest.ttl`
/// is graded. A case dir that carries a `source/manifest.ttl` this stage cannot
/// parse — or an `expected/verdicts.json` it cannot read — is a HARD failure (no
/// silent skip): the corpus is a committed, drift-gated surface.
///
/// Returns the per-corpus conformance N-Quads, concatenated in corpus order (each
/// corpus's emitter output is itself sorted + content-addressed). Every comparison
/// folds (corroboration findings + reified comparison + tally individuals), so an
/// all-agree corpus now contributes a non-empty graph.
pub fn build_conformance_divergence(
    root: &Path,
    admissions: &native_cases::Admissions,
) -> Result<Vec<u8>, gmeow_errors::Diag> {
    full_conformance_nq(root, &grade_external_corpora(root, admissions)?)
}

/// Grade every committed external corpus case once, grouped by corpus and sorted
/// deterministically within each corpus. This is the SINGLE grading walk the stage
/// runs; both the divergence findings graph and the agreement-tally dashboard project
/// from its result, never re-grading (PIPELINE_SPINE §3.2/§8, the razor).
pub fn grade_external_corpora(
    root: &Path,
    admissions: &native_cases::Admissions,
) -> Result<GradedCorpora, gmeow_errors::Diag> {
    let external = root.join(EXTERNAL_ROOT);
    let mut by_corpus: BTreeMap<String, Vec<ExternalComparison>> = BTreeMap::new();
    let (semantic, source_admissions) = grade_external_cases(root, &external, admissions)?;
    for graded in semantic {
        by_corpus
            .entry(graded.corpus)
            .or_default()
            .push(graded.comparison);
    }
    // Deterministic per-corpus order (the case id is unique within a corpus).
    for comparisons in by_corpus.values_mut() {
        comparisons.sort_by(|a, b| a.case.cmp(&b.case).then(a.world.cmp(&b.world)));
    }
    Ok(GradedCorpora {
        comparisons: by_corpus,
        source_admissions,
    })
}

/// Complete selected-operation grading, kept native until its terminal projections.
pub struct GradedCorpora {
    comparisons: BTreeMap<String, Vec<ExternalComparison>>,
    source_admissions: Vec<source_admission::GradedAdmission>,
}

/// Append `nq` onto `out`, ensuring a newline separator between blocks — the shared
/// newline discipline every conformance N-Quads producer uses, so blocks concatenate
/// cleanly (never glomming two lines together) and an empty block contributes nothing
/// (no phantom blank line).
fn push_nq_block(nq: &str, out: &mut String) {
    if !nq.is_empty() {
        out.push_str(nq);
        if !out.ends_with('\n') {
            out.push('\n');
        }
    }
}

/// Project the graded corpora into the `graph/conformance` N-Quads, concatenated in
/// corpus order. EVERY comparison folds: the divergence `gmeow:Finding` graph (now
/// including non-blocking corroboration findings for agreements), one reified
/// `gmeow:ConformanceComparison` individual per comparison, and one aggregate
/// `gmeow:CorpusAgreementTally` individual per corpus — so an all-agree corpus now
/// contributes a non-empty graph rather than nothing.
fn divergence_nq_from_corpora(by_corpus: &BTreeMap<String, Vec<ExternalComparison>>) -> String {
    let mut out = String::new();
    for (corpus, comparisons) in by_corpus {
        // The per-case findings + reified comparison individuals.
        push_nq_block(&emit_divergence_nq(corpus, comparisons), &mut out);
        // The aggregate per-corpus tally individual (computed via the same grading the
        // dashboard tally JSON uses — a pure classification, not a second disk walk).
        push_nq_block(
            &emit_agreement_tally_nq(&agreement_tally(corpus, comparisons)),
            &mut out,
        );
    }
    out
}

/// The FULL `graph/conformance` N-Quads product every consumer of this stage's fold must
/// see identically: the per-corpus divergence findings + reified comparisons + tallies
/// ([`divergence_nq_from_corpora`]), distinct native source-admission observations,
/// and the reified `gmeow:CapabilityGap` individuals ([`capability_gaps_nq`]). This is the SINGLE shared producer both
/// [`ConformanceStage::run`] and [`build_conformance_divergence`] call, so the
/// [`CONFORMANCE_NQ_PATH`] byte artifact and the parsed `GRAPH_CONFORMANCE` dataset are
/// always built from identical bytes.
fn full_conformance_nq(root: &Path, graded: &GradedCorpora) -> Result<Vec<u8>, gmeow_errors::Diag> {
    let mut out = divergence_nq_from_corpora(&graded.comparisons);
    push_nq_block(
        &source_admission::emit(&graded.source_admissions)?,
        &mut out,
    );
    push_nq_block(&capability_gaps_nq(root)?, &mut out);
    Ok(out.into_bytes())
}

/// Project the graded corpora into the deterministic per-corpus agreement-tally JSON
/// ([`AGREEMENT_TALLIES_PATH`]) `stage-export-agreement` consumes. Keyed by corpus
/// (a `BTreeMap`, so sorted), integer counts only — no `f64`, no re-grade. The corpus
/// lane is read from each `corpus.json` (a metadata read, not a re-grade of the cases).
/// Cases here count semantic comparisons only; source-admission records remain
/// distinct in graph/conformance and the exact authenticated operation inventory.
pub(crate) fn agreement_tallies_json(
    root: &Path,
    graded: &GradedCorpora,
) -> Result<Vec<u8>, gmeow_errors::Diag> {
    let by_corpus = &graded.comparisons;
    let external = root.join(EXTERNAL_ROOT);
    let mut records: BTreeMap<String, TallyRecord> = BTreeMap::new();
    for (corpus, comparisons) in by_corpus {
        let AgreementTally {
            corpus: _,
            cases,
            agree,
            corpus_only,
            dl_gap,
        } = agreement_tally(corpus, comparisons);
        let corpus_dir = external.join(corpus);
        let meta = gmeow_conformance::vendored::load_corpus_meta(&corpus_dir.join("corpus.json"))
            .map_err(|e| stage_err(&format!("load corpus.json lane for {corpus}: {e}")))?;
        let gap_shapes = gap_shapes_for_corpus(&corpus_dir)?;
        records.insert(
            corpus.clone(),
            TallyRecord {
                lane: meta.lane.as_str().to_string(),
                cases,
                agree,
                corpus_only,
                dl_gap,
                gap_shapes,
            },
        );
    }
    Ok(encode_agreement_tallies(&records))
}

/// Discover and grade every committed external case under `external`, sorted by
/// `(corpus, case)`. A case's *published* verdict comes from whichever source it
/// carries: a W3C `source/manifest.ttl` (`otest:`/`mf:` outcome) OR a TPTP
/// `source/problem.p` (`% SZS status` outcome). A case dir carrying neither — or a
/// TPTP source-only divergence case with no frozen `expected/verdicts.json` — has
/// no native/published pair to grade and is skipped (not a defect). A source that
/// is present but unparsable, or a verdicts file present but malformed, HARD-fails.
fn grade_external_cases(
    root: &Path,
    external: &Path,
    admissions: &native_cases::Admissions,
) -> Result<(Vec<GradedCase>, Vec<source_admission::GradedAdmission>), gmeow_errors::Diag> {
    let mut graded: Vec<GradedCase> = Vec::new();
    let mut observed = Vec::new();
    let mut admission_inventory = std::collections::BTreeSet::new();
    if !external.is_dir() {
        return Err(stage_err(&format!(
            "external corpus root {} is missing",
            external.display()
        )));
    }
    for corpus_dir in sorted_dirs(external)? {
        let corpus = dir_name(&corpus_dir)?;
        for case_dir in sorted_dirs(&corpus_dir)? {
            let case = dir_name(&case_dir)?;

            // OntoUML foundation-discipline cases (source/model.ttl) grade the fired
            // discipline set against the documented anti-pattern, not a consistency
            // verdict. An agreeing Lane-A case yields native == published (no row); a
            // real divergence folds as a gmeow:Finding.
            if case_dir.join("source").join("model.ttl").is_file() {
                if let Some(comparison) = ontouml_graded(&case_dir, &case)? {
                    graded.push(GradedCase {
                        corpus: corpus.clone(),
                        comparison,
                    });
                }
                continue;
            }

            let Some(published) = published_outcome(&case_dir)? else {
                // No published external verdict to grade against (README/fixture dir,
                // or a source-only divergence case) — nothing to compare, not a defect.
                continue;
            };
            // A published outcome with no frozen native verdict (e.g. a source-only
            // divergence case) has nothing to compare — skip rather than hard-fail.
            if !case_dir.join("expected").join("verdicts.json").is_file() {
                continue;
            }
            let profile_path = case_dir.join("profile.json");
            let profile: serde_json::Value = serde_json::from_slice(
                &std::fs::read(&profile_path).map_err(|error| stage_err(&error.to_string()))?,
            )
            .map_err(|error| stage_err(&error.to_string()))?;
            let typed = gmeow_conformance::profile::parse_profile(&case, &profile)?;
            if typed.verdict_mode == gmeow_conformance::profile::VerdictMode::ClassSourceAdmission {
                let key = case_dir
                    .join("input.nq")
                    .strip_prefix(root)
                    .map_err(|error| stage_err(&error.to_string()))?
                    .to_string_lossy()
                    .into_owned();
                let observation = admissions
                    .get(&key)
                    .ok_or_else(|| {
                        stage_err(&format!(
                            "missing producer source-admission observation for {key}"
                        ))
                    })?
                    .as_ref()
                    .map_err(|error| stage_err(&error.to_string()))?;
                if let Some(expected) = profile
                    .get("source_admission_status")
                    .and_then(serde_json::Value::as_str)
                    && expected != observation.admission.observation_status()
                {
                    return Err(stage_err(
                        "source-admission observation violates its declared expected status",
                    ));
                }
                observed.push(source_admission::grade(
                    &corpus,
                    &case,
                    &case_dir,
                    published,
                    observation,
                )?);
                admission_inventory.insert(key);
                continue;
            }
            let (world, native) = native_verdict(&case_dir, &case)?;
            graded.push(GradedCase {
                corpus: corpus.clone(),
                comparison: ExternalComparison {
                    case,
                    world,
                    native,
                    published,
                },
            });
        }
    }
    if admission_inventory != admissions.keys().cloned().collect() {
        return Err(stage_err(
            "source-admission grading must consume its exact producer-selected inventory",
        ));
    }
    Ok((graded, observed))
}

/// Grade one OntoUML foundation-discipline case (`source/model.ttl`) into an
/// [`ExternalComparison`]. The published verdict is the model's documented
/// anti-pattern (or `"clean"` for a clean control); the native verdict is the fired
/// `logic:Discipline` set projected to the canonical comparison string — so an
/// agreeing Lane-A case has `native == published` (dropped as `Agree`), and a real
/// divergence folds as a `gmeow:Finding`.
///
/// Returns `None` for a source-only case with no frozen `expected/materialized.nq`
/// (nothing to grade — not a defect).
fn ontouml_graded(
    case_dir: &Path,
    case: &str,
) -> Result<Option<ExternalComparison>, gmeow_errors::Diag> {
    let materialized = case_dir.join("expected").join("materialized.nq");
    if !materialized.is_file() {
        return Ok(None);
    }
    // The documented anti-pattern is the verbatim provenance in profile.json; absent
    // for a clean control (the null hypothesis "clean").
    let documented = documented_antipattern(case_dir)?;
    let fired = fired_disciplines_in_golden(&materialized)?;
    let native =
        gmeow_conformance::external::ontouml::native_verdict_string(documented.as_deref(), &fired);
    let published = documented.unwrap_or_else(|| "clean".to_string());
    // The world scope: the single world in the frozen verdicts.json.
    let (world, _status) = native_verdict(case_dir, case)?;
    Ok(Some(ExternalComparison {
        case: case.to_string(),
        world,
        native,
        published,
    }))
}

/// The verbatim `documented_antipattern` provenance in a case's `profile.json`, or
/// `None` when the key is absent (a clean control). A malformed profile HARD-fails.
fn documented_antipattern(case_dir: &Path) -> Result<Option<String>, gmeow_errors::Diag> {
    let path = case_dir.join("profile.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| stage_err(&format!("read {}: {e}", path.display())))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| stage_err(&format!("parse {}: {e}", path.display())))?;
    match value.get("documented_antipattern") {
        None => Ok(None),
        Some(serde_json::Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(stage_err(&format!(
            "{}: documented_antipattern must be a string",
            path.display()
        ))),
    }
}

/// The fired `logic:Discipline` local names in a committed `expected/materialized.nq`
/// (`<s> <logic:violation> <logic:{Discipline}> <g> .`).
fn fired_disciplines_in_golden(
    materialized: &Path,
) -> Result<std::collections::BTreeSet<String>, gmeow_errors::Diag> {
    const VIOLATION: &str = "<https://blackcatinformatics.ca/logic/violation>";
    use gmeow_ns::LOGIC_NS;
    let text = std::fs::read_to_string(materialized)
        .map_err(|e| stage_err(&format!("read {}: {e}", materialized.display())))?;
    let mut fired = std::collections::BTreeSet::new();
    for line in text.lines() {
        let mut toks = line.split_whitespace();
        let (_s, p, o) = (toks.next(), toks.next(), toks.next());
        if p != Some(VIOLATION) {
            continue;
        }
        if let Some(obj) = o {
            let iri = obj.trim_start_matches('<').trim_end_matches('>');
            if let Some(local) = iri.strip_prefix(LOGIC_NS) {
                fired.insert(local.to_owned());
            }
        }
    }
    Ok(fired)
}

/// The published external verdict for a case, from whichever committed source it
/// carries: a W3C `source/manifest.ttl` or a TPTP `source/problem.p`. Returns
/// `None` when the case carries neither recognized source.
fn published_outcome(case_dir: &Path) -> Result<Option<String>, gmeow_errors::Diag> {
    let manifest_path = case_dir.join("source").join("manifest.ttl");
    if manifest_path.is_file() {
        return Ok(Some(published_verdict(&manifest_path)?));
    }
    let szs_path = case_dir.join("source").join("problem.p");
    if szs_path.is_file() {
        let text = std::fs::read_to_string(&szs_path)
            .map_err(|e| stage_err(&format!("read {}: {e}", szs_path.display())))?;
        let outcome = outcome_from_szs(&text)
            .map_err(|e| stage_err(&format!("parse SZS {}: {e}", szs_path.display())))?;
        return Ok(Some(outcome.verdict_status().as_str().to_string()));
    }
    Ok(None)
}

/// The published external verdict: parse the case's `source/manifest.ttl` (the
/// committed W3C `otest:`/`mf:` declaration) and return its lowercase verdict token.
///
/// The manifest carries exactly one recognized test entry per committed case; a
/// parse failure, a zero-entry manifest, or a multi-entry manifest all HARD-fail
/// (the committed corpus is a single-test-per-case surface).
fn published_verdict(manifest_path: &Path) -> Result<String, gmeow_errors::Diag> {
    let text = std::fs::read_to_string(manifest_path)
        .map_err(|e| stage_err(&format!("read {}: {e}", manifest_path.display())))?;
    let abs = std::path::absolute(manifest_path)
        .map_err(|e| stage_err(&format!("resolve {}: {e}", manifest_path.display())))?;
    let base = format!("file://{}", abs.display());
    let entries = parse_test_manifest(&text, Some(&base))
        .map_err(|e| stage_err(&format!("parse manifest {}: {e}", manifest_path.display())))?;
    let [entry] = entries.as_slice() else {
        return Err(stage_err(&format!(
            "manifest {} carries {} recognized test entries; a committed external case is a single-test surface",
            manifest_path.display(),
            entries.len()
        )));
    };
    Ok(entry.outcome().verdict_status().as_str().to_string())
}

/// The native verdict: read the case's frozen `expected/verdicts.json` (the
/// per-world status the native DL consistency path decided at vendor time) and
/// return its single `(world, status)` pair.
///
/// `expected/verdicts.json` is a `{ "<world-iri>": { "status": "<token>", … } }`
/// object. A committed external case scopes its premises to exactly one world, so a
/// missing file, a parse failure, a zero-world object, a multi-world object, or a
/// missing/non-string `status` all HARD-fail (no silent skip).
fn native_verdict(case_dir: &Path, case: &str) -> Result<(String, String), gmeow_errors::Diag> {
    let path = case_dir.join("expected").join("verdicts.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| stage_err(&format!("read {}: {e}", path.display())))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| stage_err(&format!("parse {}: {e}", path.display())))?;
    let obj = value.as_object().ok_or_else(|| {
        stage_err(&format!(
            "{} is not a JSON object of world→verdict",
            path.display()
        ))
    })?;
    let [(world, world_verdict)] = obj.iter().collect::<Vec<_>>()[..] else {
        return Err(stage_err(&format!(
            "{} carries {} worlds; case {case} must scope to exactly one world",
            path.display(),
            obj.len()
        )));
    };
    let status = world_verdict
        .get("status")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| {
            stage_err(&format!(
                "{} world {world} has no string \"status\"",
                path.display()
            ))
        })?;
    Ok((world.clone(), status.to_string()))
}

/// The immediate subdirectories of `dir`, sorted by path.
fn sorted_dirs(dir: &Path) -> Result<Vec<PathBuf>, gmeow_errors::Diag> {
    let mut out: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(dir)
        .map_err(|e| stage_err(&format!("read_dir {}: {e}", dir.display())))?
    {
        let path = entry
            .map_err(|e| stage_err(&format!("read_dir entry under {}: {e}", dir.display())))?
            .path();
        if path.is_dir() {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}

/// The final path component as an owned `String` (HARD-fails on a non-UTF-8 name).
fn dir_name(dir: &Path) -> Result<String, gmeow_errors::Diag> {
    dir.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .ok_or_else(|| stage_err(&format!("directory {} has no UTF-8 name", dir.display())))
}

/// Preserve an independently observed rejection as typed artifact data. Live
/// diagnostics cross this boundary once; cached records are never rehydrated as
/// operational errors or treated as execution certificates.
fn record_failure(error: impl Into<gmeow_errors::Diag>) -> gmeow_errors::RecordedDiag {
    gmeow_errors::DiagLedger::new().record(
        &error.into(),
        gmeow_errors::StageId::new("stage-conformance"),
    )
}

fn stage_err(message: &str) -> gmeow_errors::Diag {
    gmeow_errors::Diag::of_kind(crate::error::StageFailed {
        cause: None,
        stage: "stage-conformance".to_string(),
        message: message.to_string(),
    })
}

/// Raw external-case inputs whose edits invalidate the producer verdict.
fn external_case_input_files(root: &Path) -> Result<Vec<PathBuf>, gmeow_errors::Diag> {
    // The committed external corpus is a raw source read: every case's
    // published source (W3C `source/manifest.ttl`, TPTP `source/problem.p`, or
    // OntoUML `source/model.ttl`) plus its frozen native verdict busts this
    // stage's cache (a corpus edit re-grades + re-folds the bundle). EVERY case
    // dir's `profile.json` — not just an OntoUML one — also busts the cache: since
    // `capability_gap_cases` reads it for the `gap_shape` token that now folds a
    // `gmeow:CapabilityGap` individual, a manifest/SZS divergence case's
    // `profile.json` edit must re-grade + re-fold the bundle too (previously only
    // the OntoUML branch carried it, leaving that case's `profile.json` out of the
    // cache key — a latent stale-fold bug).
    let external = root.join(EXTERNAL_ROOT);
    let mut files: Vec<PathBuf> = Vec::new();
    if external.is_dir() {
        for corpus_dir in sorted_dirs(&external)? {
            for case_dir in sorted_dirs(&corpus_dir)? {
                let manifest = case_dir.join("source").join("manifest.ttl");
                let szs = case_dir.join("source").join("problem.p");
                let model = case_dir.join("source").join("model.ttl");
                let verdicts = case_dir.join("expected").join("verdicts.json");
                let mut matched = true;
                if manifest.is_file() {
                    files.push(manifest);
                } else if szs.is_file() {
                    files.push(szs);
                } else if model.is_file() {
                    // An OntoUML foundation-discipline case grades `source/model.ttl`
                    // against its documented anti-pattern. The model and its frozen
                    // `expected/materialized.nq` golden (absent for a source-only
                    // divergence case) bust the cache too.
                    files.push(model);
                    let materialized = case_dir.join("expected").join("materialized.nq");
                    if materialized.is_file() {
                        files.push(materialized);
                    }
                } else {
                    matched = false;
                }
                if matched && verdicts.is_file() {
                    files.push(verdicts);
                }
                // Every case dir's `profile.json` provenance (`gap_shape`,
                // `documented_antipattern`, …) busts the cache, regardless of which
                // source branch the case matched.
                let profile = case_dir.join("profile.json");
                if profile.is_file() {
                    files.push(profile);
                }
            }
        }
    }
    Ok(files)
}

/// Run the independent math/lint chain beside the preceding recorders, then
/// admit both complete results at the original boundary. Earlier recorder errors
/// win; no branch may replace another branch's logical artifact, even byte-for-byte.
fn record_parallel_math<T: Send>(
    preceding: impl FnOnce() -> gmeow_errors::Result<(T, BTreeMap<String, Vec<u8>>)> + Send,
    math: impl FnOnce() -> gmeow_errors::Result<BTreeMap<String, Vec<u8>>> + Send,
) -> gmeow_errors::Result<(T, BTreeMap<String, Vec<u8>>)> {
    let (preceding, math) = rayon::join(preceding, math);
    let (recorded, mut artifacts) = preceding?;
    let math = math?;
    if let Some(path) = math.keys().find(|path| artifacts.contains_key(*path)) {
        return Err(stage_err(&format!(
            "independent conformance recorders both own logical artifact {path:?}"
        )));
    }
    artifacts.extend(math);
    Ok((recorded, artifacts))
}

// ── Stage impl ───────────────────────────────────────────────────────────────────

/// The `stage-conformance` Transform stage: grades the committed external corpus
/// (native frozen verdict vs published external verdict) and emits the divergences
/// as the in-memory `graph/conformance` N-Quads product
/// [`crate::stages::carrier`] folds into `gmeow.gts`. It consumes the upstream
/// native source catalog for the shared shipped rule library; case execution is
/// producer-owned and its authenticated observations feed the golden consumer.
pub struct ConformanceStage;

impl Stage for ConformanceStage {
    fn id(&self) -> &str {
        "stage-conformance"
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        static DEPS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
        DEPS.get_or_init(|| vec![crate::stages::parse_sources::STAGE_ID.to_owned()])
    }
    /// The named graphs this stage attaches to the carrier (its delta), from the
    /// single Rust-side attach table; mirrored by the slice module.ttl gmeow:attachesGraph
    /// declarations and verified against the run-time delta by the scheduler.
    fn attaches_graphs(&self) -> &[String] {
        crate::stages::attach::graphs(self.id())
    }
    /// The blob-representation lanes this stage attaches (its delta), from the single
    /// Rust-side attach table; mirrored by gmeow:attachesBlobRep and run-time-verified.
    fn attaches_blob_reps(&self) -> &[String] {
        crate::stages::attach::blob_reps(self.id())
    }
    fn impl_version(&self) -> &str {
        "conformance.v18-regex-observations"
    }
    fn input_files(&self, root: &Path) -> Result<Vec<PathBuf>, gmeow_errors::Diag> {
        let mut files = external_case_input_files(root)?;
        files.extend(execution::input_files(root)?);
        files.extend(supplemental::input_files(root)?);
        files.extend(diagnostics::input_files(root));
        files.extend(glossary::input_files(root));
        files.extend(cl_ingest::input_files(root));
        files.extend(gmn_vectors::input_files(root)?);
        files.extend(gmn_grounding::input_files(root)?);
        files.extend(operator_scenes::input_files(root)?);
        files.extend(gmn_signatures::input_files(root));
        files.extend(native_scene::input_files(root));
        files.extend(verify_gates::input_files(root));
        files.extend(expression_substrate::input_files(root));
        files.extend(logic_module_contracts::input_files(root));
        files.extend(gufo_superset::input_files(root));
        files.extend(math_lowering::input_files(root)?);
        files.extend(wasm_gmn::input_files(root));
        files.extend(wellfounded_plan::input_files(root));
        files.extend(grounding_catalogs::input_files(root));
        files.extend(action_policy::input_files(root));
        files.extend(medium_axis::input_files(root));
        files.extend(source_lint::input_files(root));
        files.extend(reviewed_translations::input_files(root)?);
        files.extend(crate::stages::superset::source_contracts::input_files(root));
        files.push(root.join(crate::stages::yaml_ld::source_observation::SOURCE));
        files.sort();
        files.dedup();
        Ok(files)
    }
    fn run(&self, input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        // Math lowering and its lint handoff are independent of the earlier
        // recorders. Join at their original boundary before running the tail.
        let ((dataset, prepared_operators), mut artifacts) = record_parallel_math(
            || {
                // Complete native observations before the single selected-operation grading
                // pass publishes semantic comparisons and source-admission evidence.
                let mut artifacts: BTreeMap<String, Vec<u8>> = BTreeMap::new();
                measure_stage_phase(self.id(), "record-glossary", || {
                    glossary::record(input.root, &mut artifacts)
                })?;
                measure_stage_phase(self.id(), "record-cl-ingest", || {
                    cl_ingest::record(input.root, &mut artifacts)
                })?;
                measure_stage_phase(self.id(), "record-epistemics", || {
                    epistemics::record(
                        input.root,
                        crate::stages::parse_sources::catalog(&input)?,
                        &mut artifacts,
                    )
                })?;
                // Launch case execution before consumers that need the standalone logic
                // module. Execution overlaps that one shared compilation with its native
                // observation set; the consumers below then borrow the completed value.
                let admissions = measure_stage_phase(self.id(), "record-execution", || {
                    execution::record(
                        input.root,
                        crate::stages::parse_sources::catalog(&input)?,
                        &mut artifacts,
                    )
                })?;
                let prepared_operators =
                    measure_stage_phase(self.id(), "record-operator-rules", || {
                        operator_rules::record(
                            crate::stages::parse_sources::catalog(&input)?,
                            &mut artifacts,
                        )
                    })?;
                measure_stage_phase(self.id(), "record-registry-surface", || {
                    registry_surface::record(
                        crate::stages::parse_sources::catalog(&input)?
                            .document(crate::stages::compile_logic::SOURCE_PATH)?,
                        &mut artifacts,
                    )
                })?;
                let graded = measure_stage_phase(self.id(), "grade-external-corpora", || {
                    grade_external_corpora(input.root, &admissions)
                })?;
                let nq = measure_stage_phase(self.id(), "render-conformance-nq", || {
                    full_conformance_nq(input.root, &graded)
                })?;
                let tallies = measure_stage_phase(self.id(), "render-agreement-tallies", || {
                    agreement_tallies_json(input.root, &graded)
                })?;
                // Attach the conformance graph (divergence findings + reified comparison and
                // tally individuals) as the carrier's `graph/conformance` named graph so the
                // presenter reads it as a pure keyed fold (PIPELINE_SPINE §4), never re-parses the
                // byte artifact. Every graded comparison now folds, so the graph is non-empty
                // whenever the committed corpus grades anything. The byte lane is kept for readers.
                let dataset = measure_stage_phase(self.id(), "parse-conformance-graph", || {
                    crate::stages::carrier::parse_into_graph(
                        &nq,
                        "application/n-quads",
                        crate::stages::carrier::GRAPH_CONFORMANCE,
                    )
                })?;
                artifacts.insert(CONFORMANCE_NQ_PATH.to_string(), nq);
                artifacts.insert(AGREEMENT_TALLIES_PATH.to_string(), tallies);
                measure_stage_phase(self.id(), "record-gmn-vectors", || {
                    gmn_vectors::record(
                        input.root,
                        crate::stages::parse_sources::catalog(&input)?,
                        &mut artifacts,
                    )
                })?;
                measure_stage_phase(self.id(), "record-supplemental", || {
                    supplemental::record(input.root, &mut artifacts)
                })?;
                measure_stage_phase(self.id(), "record-diagnostics", || {
                    diagnostics::record(
                        input.root,
                        crate::stages::parse_sources::catalog(&input)?,
                        &mut artifacts,
                    )
                })?;
                measure_stage_phase(self.id(), "record-language-catalog", || {
                    language_catalog::record(
                        crate::stages::parse_sources::catalog(&input)?,
                        &mut artifacts,
                    )
                })?;
                measure_stage_phase(self.id(), "record-documentation-graph", || {
                    documentation_graph::record(
                        crate::stages::parse_sources::catalog(&input)?,
                        &mut artifacts,
                    )
                })?;
                measure_stage_phase(self.id(), "record-source-glyph-legend", || {
                    source_glyph_legend::record(
                        crate::stages::parse_sources::catalog(&input)?,
                        &mut artifacts,
                    )
                })?;
                measure_stage_phase(self.id(), "record-source-medium", || {
                    crate::medium::source_observation::record(
                        crate::stages::parse_sources::catalog(&input)?,
                        &mut artifacts,
                    )
                })?;
                measure_stage_phase(self.id(), "record-native-scene", || {
                    native_scene::record(input.root, &mut artifacts)
                })?;
                measure_stage_phase(self.id(), "record-verify-gates", || {
                    verify_gates::record(
                        input.root,
                        crate::stages::parse_sources::catalog(&input)?,
                        &mut artifacts,
                    )
                })?;
                measure_stage_phase(self.id(), "record-expression-substrate", || {
                    expression_substrate::record(
                        input.root,
                        crate::stages::parse_sources::catalog(&input)?,
                        &mut artifacts,
                    )
                })?;
                measure_stage_phase(self.id(), "record-logic-module-contracts", || {
                    logic_module_contracts::record(
                        input.root,
                        crate::stages::parse_sources::catalog(&input)?,
                        &mut artifacts,
                    )
                })?;
                measure_stage_phase(self.id(), "record-gufo-superset", || {
                    gufo_superset::record(
                        input.root,
                        crate::stages::parse_sources::catalog(&input)?,
                        &mut artifacts,
                    )
                })?;
                Ok(((dataset, prepared_operators), artifacts))
            },
            || {
                let mut artifacts = BTreeMap::new();
                let lint_math = measure_stage_phase(self.id(), "record-math-lowering", || {
                    math_lowering::record(input.root, &mut artifacts)
                })?;
                measure_stage_phase(self.id(), "record-source-lint", || {
                    source_lint::record(input.root, lint_math, &mut artifacts)
                })?;
                Ok(artifacts)
            },
        )?;
        measure_stage_phase(self.id(), "record-reviewed-translations", || {
            reviewed_translations::record(input.root, &mut artifacts)
        })?;
        measure_stage_phase(self.id(), "record-wasm-gmn", || {
            wasm_gmn::record(
                input.root,
                crate::stages::parse_sources::catalog(&input)?,
                &mut artifacts,
            )
        })?;
        measure_stage_phase(self.id(), "record-wellfounded-plan", || {
            wellfounded_plan::record(
                input.root,
                crate::stages::parse_sources::catalog(&input)?,
                &mut artifacts,
            )
        })?;
        measure_stage_phase(self.id(), "record-grounding-catalogs", || {
            grounding_catalogs::record(
                input.root,
                crate::stages::parse_sources::catalog(&input)?,
                &mut artifacts,
            )
        })?;
        measure_stage_phase(self.id(), "record-action-policy", || {
            action_policy::record(input.root, &mut artifacts)
        })?;
        measure_stage_phase(self.id(), "record-medium-axis", || {
            medium_axis::record(
                input.root,
                crate::stages::parse_sources::catalog(&input)?,
                &mut artifacts,
            )
        })?;
        measure_stage_phase(self.id(), "record-source-contracts", || {
            crate::stages::superset::source_contracts::record(
                crate::stages::parse_sources::catalog(&input)?,
                &mut artifacts,
            )
        })?;
        measure_stage_phase(self.id(), "record-yaml-ld-source", || {
            crate::stages::yaml_ld::source_observation::record(input.root, &mut artifacts)
        })?;
        let gmn_started = std::time::Instant::now();
        measure_stage_phase(self.id(), "record-gmn-dictionary", || {
            gmn_dictionary::record(
                crate::stages::parse_sources::catalog(&input)?,
                &mut artifacts,
            )
        })?;
        measure_stage_phase(self.id(), "record-gmn-signatures", || {
            gmn_signatures::record(
                input.root,
                crate::stages::parse_sources::catalog(&input)?,
                &mut artifacts,
            )
        })?;
        let grounding_operators = measure_stage_phase(self.id(), "record-gmn-grounding", || {
            gmn_grounding::record(
                input.root,
                crate::stages::parse_sources::catalog(&input)?,
                &prepared_operators,
                &mut artifacts,
            )
        })?;
        measure_stage_phase(self.id(), "record-operator-scenes", || {
            operator_scenes::record(
                input.root,
                &prepared_operators,
                grounding_operators,
                &mut artifacts,
            )
        })?;
        let gmn_timing = crate::node::StageRunTiming {
            phase: "gmn-grounding-observations".to_owned(),
            elapsed_ms: gmn_started.elapsed().as_millis(),
            metadata: Some(format!(
                "observation_bytes={}",
                artifacts[gmn_grounding::CHANNEL].len() + artifacts[gmn_dictionary::CHANNEL].len()
            )),
        };
        let mut output = StageOutput::new(StageProduct::from_artifacts_over(
            self.id(),
            dataset,
            artifacts,
        )?);
        output.timings.push(gmn_timing);
        Ok(output)
    }
}

#[path = "conformance.tests.rs"]
#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "conformance_test_support.rs"]
mod test_support;
#[cfg(test)]
pub(crate) use test_support::diagnostic_observations;
