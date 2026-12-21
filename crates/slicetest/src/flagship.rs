// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The flagship acceptance-manifest cross-check — the third gate surface, shared
//! across grounding layers.
//!
//! A grounding layer's depth bar is a `<ns>:FlagshipScenario` manifest gated on three
//! surfaces. SHACL (`<ns>:FlagshipScenarioShape`) and a structural ASK
//! (`ex:saFlagshipCoverage`) prove the scenarios are present and fully linked to a real
//! `<ns>:…ConformanceFailure` subclass — but neither can resolve the
//! `<ns>:demonstratedByCompetency` reference, because the `gmeow:CompetencyQuestion`
//! individuals live in `tests/competency.ttl`, which the module/examples-scoped
//! validators never load (the dataset split, documented in each manifest).
//!
//! [`validate_flagship_manifest`] is that missing surface. It unions the flagship manifest
//! with the competency corpus and asserts, for each scenario:
//!
//! * its competency reference resolves to a real `gmeow:CompetencyQuestion` that carries a
//!   `gmeow:cqExpectRow` expectation (a PINNED gate whose green execution the competency
//!   lane proves, not a dangling IRI), and its `gmeow:cqQueryFile` exists on disk;
//! * its worked example and its counter-example both exist on disk.
//!
//! It also pins the coverage set to EXACTLY the canonical scenarios passed in — no more,
//! no fewer. The flagship manifest vocabulary is HOISTED to the shared `gmeow:` namespace
//! (`gmeow:FlagshipScenario`, `gmeow:demonstratedBy*`, `gmeow:guardedByCounterExample`,
//! `gmeow:enforcesFailureClass`), so this one implementation binds every grounding slice
//! by its slice directory alone — a copy-paste mirror cannot silently re-assert the wrong
//! layer's coverage array, and there is no per-layer namespace parameter to get wrong.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gmeow_errors::{Diag, Result};

use crate::error::SpecCell;
use crate::native_query::{dataset_from_file, render_term, select_each, union};
use crate::paths::{example_file, query_file};

/// The structural producer contract pins each guard to its owning stage.
fn structural_contract(scenario: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(
        match scenario.strip_prefix("https://blackcatinformatics.ca/gmeow/examples/")? {
            "lang/acceptance/sentenceToFormula" => (
                "pipeline::stages::lang_lowering::build_corpus",
                "tests/counter-examples/meaning-underspecified-denotation.ttl",
                "https://blackcatinformatics.ca/lang/UnderspecifiedDenotation",
            ),
            "lang/acceptance/proseSelfReading" => (
                "pipeline::stages::lang_form::build_corpus",
                "tests/counter-examples/surface-unhashable.ttl",
                "https://blackcatinformatics.ca/lang/UnhashableSurface",
            ),
            "lang/acceptance/docsAsTranslation" => (
                "pipeline::stages::lang_translation::build_corpus",
                "tests/counter-examples/translation-unit-underspecified.ttl",
                "https://blackcatinformatics.ca/lang/UnderspecifiedTranslationUnit",
            ),
            "lang/acceptance/serializationsAsGrammars" => (
                "pipeline::stages::lang_projection::build_corpus",
                "tests/counter-examples/projection-exact-preservation-violated.ttl",
                "https://blackcatinformatics.ca/lang/ExactPreservationViolated",
            ),
            "lang/acceptance/ambiguityHeldHonestly" => (
                "pipeline::stages::lang_projection::build_corpus",
                "tests/counter-examples/meaning-unrouted-ambiguous.ttl",
                "https://blackcatinformatics.ca/lang/UnroutedAmbiguousDenotation",
            ),
            "math/acceptance/e8Symmetry" => (
                "math::producers::e8_weyl_order",
                "tests/counter-examples/e8-wrong-weyl-order.ttl",
                "https://blackcatinformatics.ca/math/WrongE8WeylOrder",
            ),
            "math/acceptance/homomorphicEncryption" => (
                "math::producers::additive_he_demo",
                "tests/counter-examples/he-scheme-missing-noise-model.ttl",
                "https://blackcatinformatics.ca/math/UnderspecifiedEncryptionScheme",
            ),
            "math/acceptance/proofAsProcess" => (
                "math::producers::proof_ingest",
                "tests/counter-examples/verification-result-ungrounded.ttl",
                "https://blackcatinformatics.ca/math/UngroundedVerificationResult",
            ),
            "math/acceptance/rBridge" => (
                "math::producers::r_lift",
                "tests/counter-examples/ingest-run-unliftable.ttl",
                "https://blackcatinformatics.ca/math/UnliftableIngest",
            ),
            "math/acceptance/aiSelfStructure" => (
                "math::producers::exact_pca_residual",
                "tests/counter-examples/pca-analysis-missing-covariance.ttl",
                "https://blackcatinformatics.ca/math/IncompletePCAAnalysis",
            ),
            _ => return None,
        },
    )
}

/// The shared `gmeow:` namespace the flagship acceptance manifest vocabulary lives under.
use gmeow_ns::GMEOW_NS;

fn fail(detail: impl Into<String>) -> Diag {
    Diag::of_kind(SpecCell {
        detail: detail.into(),
    })
}

/// Render one bound cell to its N-Triples lexical form, hard-failing on an unbound slot —
/// every column projected below is required, so an unbound cell is a bug in the manifest,
/// not an expected optional.
fn rendered(cell: &Option<purrdf::TermValue>) -> Result<String> {
    cell.as_ref()
        .map(render_term)
        .ok_or_else(|| fail("required flagship-manifest column was unbound"))
}

/// Strip the `<...>` of a rendered IRI, failing if the term is not an IRI.
fn as_iri(rendered: &str) -> Result<String> {
    rendered
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
        .map(str::to_owned)
        .ok_or_else(|| fail(format!("expected an IRI term, got {rendered}")))
}

/// Extract the lexical form of a rendered string literal (`"lexical"^^<datatype>`). The
/// manifest's path literals contain no quotes or escapes, so the first closing quote is
/// the lexical boundary.
fn as_literal(rendered: &str) -> Result<String> {
    let inner = rendered
        .strip_prefix('"')
        .ok_or_else(|| fail(format!("expected a literal term, got {rendered}")))?;
    inner
        .split_once('"')
        .map(|(lexical, _)| lexical.to_owned())
        .ok_or_else(|| fail(format!("literal term missing closing quote: {rendered}")))
}

pub(crate) fn manifest_file(slice_dir: &Path) -> PathBuf {
    slice_dir.join("examples/flagship-acceptance.ttl")
}

/// Cross-check the flagship acceptance manifest of the slice at `slice_dir`, whose
/// scenarios are typed `gmeow:FlagshipScenario` (the shared, hoisted vocabulary) and whose
/// coverage set is EXACTLY `canonical`.
///
/// Unions `examples/flagship-acceptance.ttl` with `tests/competency.ttl` and asserts, per
/// scenario, that its competency resolves to a pinned green `gmeow:CompetencyQuestion`, its
/// query file exists, its worked example and counter-example exist on disk, and it names a
/// producer (`gmeow:demonstratedByProducer`, a REQUIRED column — a scenario missing it is
/// not bound by the SELECT and so drops out of the coverage set, failing the pin below).
/// Then pins the coverage set to `canonical` — a 6th or dropped scenario fails the
/// assertion.
pub fn validate_flagship_manifest(
    slice_dir: &Path,
    canonical: &[&str],
) -> Result<Vec<gmeow_logic::flagship::Receipt>> {
    let manifest_path = manifest_file(slice_dir);
    let competency_path = slice_dir.join("tests").join("competency.ttl");

    let manifest = dataset_from_file(&manifest_path)
        .map_err(|error| fail(format!("parse {}: {error}", manifest_path.display())))?;
    let competency = dataset_from_file(&competency_path)
        .map_err(|error| fail(format!("parse {}: {error}", competency_path.display())))?;
    let dataset = union(&[manifest.as_ref(), competency.as_ref()])?;

    // Every scenario and its five realizing/enforcing links, in one pass. The producer is a
    // REQUIRED column: a scenario missing gmeow:demonstratedByProducer will not bind and so
    // never enters `seen`, failing the exact coverage-set pin — the acceptance bar is
    // discharged by a runnable producer, not by an unrun label.
    let mut seen = BTreeSet::new();
    let mut receipts = Vec::new();
    // A scenario row that fails its checks is reported as itself, never as a query failure:
    // the first failure is kept and the remaining rows stream past unchecked.
    let mut row_failure: Option<gmeow_errors::Diag> = None;
    let mut check_row = |row: &[Option<purrdf::TermValue>]| -> Result<()> {
        let scenario = as_iri(&rendered(&row[0])?)?;
        let example = as_literal(&rendered(&row[1])?)?;
        let competency_iri = as_iri(&rendered(&row[2])?)?;
        let producer = as_literal(&rendered(&row[3])?)?;
        let counter_example = as_literal(&rendered(&row[4])?)?;
        let failure = as_iri(&rendered(&row[5])?)?;
        let method = as_iri(&rendered(&row[6])?)?;

        // The worked example and the counter-example must exist on disk.
        let example_abs = example_file(slice_dir, &example);
        if !example_abs.exists() {
            return Err(fail(format!(
                "{scenario}: gmeow:demonstratedByExample {example} does not exist at {}",
                example_abs.display()
            )));
        }
        let counter_abs = example_file(slice_dir, &counter_example);
        if !counter_abs.exists() {
            return Err(fail(format!(
                "{scenario}: gmeow:guardedByCounterExample {counter_example} does not exist at {}",
                counter_abs.display()
            )));
        }

        if let Some(expected) = structural_contract(&scenario) {
            if method != format!("{GMEOW_NS}structuralDischarge")
                || (
                    producer.as_str(),
                    counter_example.as_str(),
                    failure.as_str(),
                ) != expected
            {
                return Err(fail(format!(
                    "wrong structural producer, counterexample or failure for {scenario}"
                )));
            }
        } else {
            if method != format!("{GMEOW_NS}reasonerDrivenDischarge") {
                return Err(fail(format!("{scenario} requires native execution")));
            }
            let bytes = std::fs::read(&counter_abs)
                .map_err(|error| fail(format!("cannot read {}: {error}", counter_abs.display())))?;
            receipts.push(gmeow_logic::flagship::discharge(
                &scenario, &producer, &failure, &bytes,
            )?);
        }

        // The competency reference must resolve to a real, pinned (cqExpectRow) competency
        // question whose query file exists.
        validate_competency_is_green(&dataset, &scenario, &competency_iri)?;

        if !seen.insert(scenario.clone()) {
            return Err(fail(format!("duplicate scenario {scenario}")));
        }
        Ok(())
    };
    select_each(
        &dataset,
        &format!(
            r"
            SELECT ?s ?ex ?cq ?prod ?ce ?fc ?method WHERE {{
                ?s a <{GMEOW_NS}FlagshipScenario> ;
                   <{GMEOW_NS}demonstratedByExample>    ?ex ;
                   <{GMEOW_NS}demonstratedByCompetency> ?cq ;
                   <{GMEOW_NS}demonstratedByProducer>   ?prod ;
                   <{GMEOW_NS}guardedByCounterExample>  ?ce ;
                   <{GMEOW_NS}enforcesFailureClass>     ?fc ;
                   <{GMEOW_NS}counterExampleDischarge>  ?method .
            }}"
        ),
        |_, row| {
            if row_failure.is_none()
                && let Err(error) = check_row(row)
            {
                row_failure = Some(error);
            }
            Ok(())
        },
    )
    .map_err(|error| {
        fail(format!(
            "query flagship scenarios in {}: {error}",
            manifest_path.display()
        ))
    })?;
    if let Some(error) = row_failure {
        return Err(error);
    }

    let expected: BTreeSet<String> = canonical.iter().map(|s| (*s).to_owned()).collect();
    if seen != expected {
        return Err(fail(format!(
            "the flagship coverage set must be EXACTLY the canonical scenarios; expected {expected:?}, got {seen:?}"
        )));
    }
    receipts.sort();
    Ok(receipts)
}

/// Assert `competency_iri` names a `gmeow:CompetencyQuestion` carrying at least one
/// `gmeow:cqExpectRow` and a `gmeow:cqQueryFile` that exists on disk.
fn validate_competency_is_green(
    dataset: &std::sync::Arc<purrdf::RdfDataset>,
    scenario: &str,
    competency_iri: &str,
) -> Result<()> {
    let q = format!(
        r"
        PREFIX gmeow: <https://blackcatinformatics.ca/gmeow/>
        SELECT ?qf ?row WHERE {{
            <{competency_iri}> a gmeow:CompetencyQuestion ;
                gmeow:cqQueryFile ?qf ;
                gmeow:cqExpectRow ?row .
        }}"
    );
    // Every row shares the same cqQueryFile; read the first and stream past the rest.
    let mut first_query_file: Option<String> = None;
    select_each(dataset, &q, |_, row| {
        if first_query_file.is_none() {
            first_query_file = Some(as_literal(&rendered(&row[0])?)?);
        }
        Ok(())
    })
    .map_err(|error| {
        fail(format!(
            "{scenario}: resolve demonstrated competency {competency_iri}: {error}"
        ))
    })?;
    let Some(query_rel) = first_query_file else {
        return Err(fail(format!(
            "{scenario}: demonstratedByCompetency {competency_iri} does not resolve to a \
             gmeow:CompetencyQuestion carrying gmeow:cqQueryFile + gmeow:cqExpectRow \
             (a dangling or unpinned competency reference)"
        )));
    };
    let query_abs = query_file(&query_rel);
    if !query_abs.exists() {
        return Err(fail(format!(
            "{scenario}: cqQueryFile {query_rel} for {competency_iri} does not exist at {}",
            query_abs.display()
        )));
    }
    Ok(())
}
