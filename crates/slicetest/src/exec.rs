// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The three cell executors and their per-file aggregators.
//!
//! The explicit repository producer invokes one aggregator per discovered
//! `tests/*.ttl` spec file. Each aggregator runs every cell in the file and
//! collects every failure (anchored to its cell IRI) rather than stopping at the
//! first. The cached repository verdict, not a nextest case, owns the result.
//!
//! * Competency questions run over the selected asserted graph or its RDFS
//!   or native closure, including every declared data source and import.
//! * Structural assertions run a SPARQL ASK over the slice module alone, or the
//!   module plus its `examples/`, per `gmeow:saScope`.
//! * Example-conformance fixtures validate the bound example against the slice
//!   module + shapes via the native SHACL engine and compare finding codes. The
//!   grounding kernel is the sole data-scope exception: its three co-foundational
//!   modules are visible together, while shape authority remains slice-owned.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gmeow_errors::{Diag, Result, Severity};
use gmeow_logic::math_expression::check_math_expression_findings;
use gmeow_logic::reason::math_gate::dimension_gate_markers;
use gmeow_logic_compile::result_shape::{ObservedBinding, ObservedTerm};
use gmeow_select_rows::{SelectFoldError, fold_select_rows};
use gmeow_validate::findings::{FailureClassIndex, finding_from_shacl};
use gmeow_validate::lint::{LintConfig, structural_lint_dataset};
use purrdf::shapes::engine::parse_shapes;
use purrdf::shapes::shapes::Shapes;
use purrdf::sparql::{NativeSparqlEngine, Query, QueryOptions};
use purrdf::{DatasetView, GraphMatch, RdfDataset, RdfTerm, SparqlResult, TermValue};

use crate::dsl::{
    self, CompetencyQuestion, ExampleConformance, ExpectedRow, Outcome, Polarity, ReasoningProfile,
    Scope, StructuralAssertion,
};
use crate::error::{
    CellAggregate, CompetencyMismatch, ConformanceCell, DatasetRead, ExampleDiscovery, QueryLoad,
    ShapeValidation, SparqlEval, StructuralCell,
};
use crate::native_query::{self, render_term, union};
use crate::paths;
use crate::stores::{CompetencyStore, selected_store};

/// A canonical (variable-name, term-N-Triples) binding set for one result row,
/// sorted so row identity is independent of projection/iteration order.
type CanonRow = Vec<(String, String)>;

// ── Per-file aggregators (the explicit producer entry points) ──────────────────

/// One successful check with the verdict observed on the selected graph. The
/// containing task receipt authenticates all source bytes and query selections.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct CompetencyResult {
    pub(crate) question: String,
    pub(crate) corpus: String,
    pub(crate) lane: String,
    pub(crate) verdict: String,
    pub(crate) unsupported: Vec<String>,
    pub(crate) gaps: Vec<String>,
}

impl CompetencyResult {
    fn observed(cq: &CompetencyQuestion, store: &CompetencyStore) -> Self {
        let lane = match cq.reasoning {
            ReasoningProfile::None => "reasoningNone",
            ReasoningProfile::Rdfs => "reasoningRdfs",
            ReasoningProfile::Native => "reasoningLogic",
        };
        Self {
            question: cq.iri.clone(),
            corpus: cq
                .external_corpus
                .clone()
                .unwrap_or_else(|| "repository".to_owned()),
            lane: format!("{}{lane}", dsl::NS),
            verdict: store.verdict.to_owned(),
            unsupported: store.unsupported.clone(),
            gaps: store.gaps.clone(),
        }
    }
}

/// Run every competency question in one slice's `tests/competency.ttl` against the
/// checkout at `root` and return how many questions were run. The run writes nothing and
/// records no verdict or receipt. Each question is evaluated in the lane it declares,
/// over `root`'s repository graph plus the question's own data and import files (an
/// external-corpus question uses only its own data and imports). Every
/// failing question is aggregated into one error rather than counted.
///
/// # Errors
///
/// Returns an error when `root` is not a directory, is not the checkout already bound
/// for this process, or does not contain `path`; when the spec does not load; or the
/// aggregated diagnostic of each failing question.
pub fn check_competency_file(root: &Path, path: &Path) -> Result<usize> {
    let root = paths::bind_repo_root(root)?;
    let spec = path.canonicalize().map_err(|error| {
        gmeow_errors::Diag::of_kind(crate::error::CellAggregate {
            detail: format!("canonicalize competency spec {}: {error}", path.display()),
        })
    })?;
    if !spec.starts_with(root) {
        return Err(gmeow_errors::Diag::of_kind(crate::error::CellAggregate {
            detail: format!(
                "competency spec {} is outside the bound checkout {}",
                spec.display(),
                root.display()
            ),
        }));
    }
    run_competency_file(&spec).map(|results| results.len())
}

/// Run every competency question in a `competency.ttl` spec file.
///
/// # Errors
///
/// Hard-fails with a diagnostic aggregating each failing cell's diagnostic.
pub(crate) fn run_competency_file(path: &Path) -> Result<Vec<CompetencyResult>> {
    let spec = dsl::load_spec(path)?;
    let slice_dir = paths::slice_dir(path);
    let mut observations = Vec::with_capacity(spec.competency.len());
    // One bounded native plan cache per spec. Group by all input selectors so
    // each distinct closure is built once and released after its last consumer.
    let engine = NativeSparqlEngine::new();
    let mut selections = BTreeMap::new();

    // Build an IRI→question index so gmeow:cqConsumes can resolve its producer
    // within this spec file. Built once outside the loop (O(n log n)), reused
    // per-cell (O(log n) lookup).
    let by_iri: std::collections::BTreeMap<&str, &CompetencyQuestion> = spec
        .competency
        .iter()
        .map(|cq| (cq.iri.as_str(), cq))
        .collect();

    let mut results: Vec<(&str, Result<()>)> = Vec::with_capacity(spec.competency.len());
    for cq in &spec.competency {
        // Composition pre-check: if this question declares a gmeow:cqConsumes
        // dependency, verify the producer's output satisfies this question's
        // declared input contract BEFORE running the query. Hard-fail, surfaced.
        if let Some(producer_iri) = &cq.consumes {
            let pre_check = (|| -> Result<()> {
                let producer = by_iri.get(producer_iri.as_str()).ok_or_else(|| {
                    Diag::of_kind(CompetencyMismatch {
                        detail: format!(
                            "gmeow:cqConsumes references unknown question <{producer_iri}> (not declared in this spec file)"
                        ),
                    })
                })?;
                let producer_shape = producer.result_shape.as_ref().ok_or_else(|| {
                    Diag::of_kind(CompetencyMismatch {
                        detail: format!(
                            "producer <{producer_iri}> has no gmeow:cqResultShape — cannot satisfy the input contract"
                        ),
                    })
                })?;
                let input_shape = cq.input_shape.as_ref().ok_or_else(|| {
                    Diag::of_kind(CompetencyMismatch {
                        detail: format!(
                            "gmeow:cqConsumes requires a paired gmeow:cqInputShape on <{}>",
                            cq.iri
                        ),
                    })
                })?;
                input_shape.is_satisfiable_by(producer_shape).map_err(|e| {
                    Diag::of_kind(CompetencyMismatch {
                        detail: format!(
                            "input-shape composition contract (checked before execution): {e}"
                        ),
                    })
                })
            })();
            if let Err(e) = pre_check {
                results.push((cq.iri.as_str(), Err(e)));
                continue;
            }
        }

        let key = (
            &cq.external_corpus,
            &cq.data_file,
            &cq.import_files,
            cq.reasoning,
        );
        selections.entry(key).or_insert_with(Vec::new).push(cq);
    }
    for group in selections.values() {
        let store = selected_store(group[0], &slice_dir).map_err(|e| {
            e.with_context(format!("select competency inputs for <{}>", group[0].iri))
        })?;
        for cq in group {
            let result = run_competency_cell(&engine, &store, cq);
            if result.is_ok() {
                observations.push(CompetencyResult::observed(cq, &store));
            }
            results.push((cq.iri.as_str(), result));
        }
    }
    aggregate(path, "competency", results.into_iter())?;
    observations.sort_by(|a, b| a.question.cmp(&b.question));
    Ok(observations)
}

/// Run every structural assertion in a `structural.ttl` spec file.
///
/// # Errors
///
/// Hard-fails with a diagnostic aggregating each failing cell's diagnostic.
pub fn run_structural_file(path: &Path) -> Result<()> {
    let spec = dsl::load_spec(path)?;
    let slice_dir = paths::slice_dir(path);
    // Every cell in a spec file draws its dataset from one of exactly two scopes
    // (`gmeow:scopeModule` or `gmeow:scopeModuleAndExamples`), and a large rubric
    // module can carry many structural cells over the SAME scope. Build each
    // scoped dataset at most once per file and reuse it across cells (the same
    // lazy-cache-across-cells shape `run_competency_file` already uses for its
    // RDFS/native closures above) rather than re-unioning + re-planning the
    // identical dataset once per cell.
    let mut module_only: Option<Arc<RdfDataset>> = None;
    let mut module_and_examples: Option<Arc<RdfDataset>> = None;
    aggregate(
        path,
        "structural",
        spec.structural.iter().map(|sa| {
            (
                sa.iri.as_str(),
                run_structural_cell(sa, &slice_dir, &mut module_only, &mut module_and_examples),
            )
        }),
    )
}

/// Run every example-conformance fixture in an `example-conformance.ttl` file.
///
/// # Errors
///
/// Hard-fails with a diagnostic aggregating each failing cell's diagnostic.
pub fn run_conformance_file(path: &Path) -> Result<()> {
    let spec = dsl::load_spec(path)?;
    let slice_dir = paths::slice_dir(path);
    // Every cell validates against the SAME enforcing surface (the slice's conformance
    // data + the
    // canonical shape set), and a migrated slice's surface is the whole generated
    // validation/constraint/procedural projection, so the per-cell whole-surface SHACL
    // runs dominate the file's wall time. The cells are independent, so fan them across
    // a bounded set of worker threads. The parsed shape set and module dataset are
    // built ONCE and shared by reference: both are frozen, `Sync` values (the purrdf
    // SPARQL layer's caches live in thread-local engine state, not in `Shapes` /
    // `RdfDataset`, whose lazy indexes are `OnceLock`-guarded), so re-parsing the
    // whole generated surface once per worker would only multiply setup cost —
    // measured as the dominant term on a many-core box, where a migrated slice's
    // ~0.7 MB three-file surface was re-parsed by every one of N workers.
    let shape_paths = paths::shapes_files(&slice_dir);
    let shapes_ttl = shape_paths
        .iter()
        .map(|path| {
            std::fs::read_to_string(path).map_err(|e| {
                Diag::of_kind(DatasetRead {
                    detail: format!("cannot read {}: {e}", path.display()),
                })
            })
        })
        .collect::<Result<Vec<_>>>()?
        .join("\n");
    // Surface a malformed shape set / module ONCE, as a typed diagnostic, before fanning out.
    let shapes = parse_shapes(&shapes_ttl, None).map_err(|e| {
        Diag::of_kind(ShapeValidation {
            detail: format!("parsing slice shapes: {e}"),
        })
    })?;
    // Shape ownership is recovered from the tested slice's own module. Validation
    // data is normally that same module, except that the grounding contract makes
    // logic:, lang:, and math: one co-foundational kernel. Their conformance cells
    // therefore see all three canonical modules, which lets a lang: denotation of a
    // math:-owned class observe its authoritative owl:Class type without duplicating
    // that declaration in lang: (Principle 4).
    // `scope_shapes_to_slice` recovers the slice's ontology authority by scanning the
    // module for `?s a owl:Ontology`, and the generated shape set is written against
    // the OWL/RDFS surface — so this owning module, like the conformance data below,
    // must carry the `owl:`/`rdfs:` projection of its canonical `logic:` vocabulary
    // (the authored surface spells the header `logic:Ontology`).
    let owned_module = native_query::with_owl_rdfs_projection(
        &native_query::dataset_from_file(&paths::module_file(&slice_dir)).map_err(|e| {
            Diag::of_kind(DatasetRead {
                detail: format!("building module dataset: {e}"),
            })
        })?,
    )?;
    // The shape set is the GENERATED SHACL projection, written against the OWL/RDFS
    // surface; the module is the CANONICAL authored surface. Lower the module's
    // canonical `logic:` vocabulary into its complete `owl:`/`rdfs:` projection
    // (once, shared by every cell) so both sides of the validation speak the same
    // surface — see `native_query::with_owl_rdfs_projection`.
    let module = native_query::with_owl_rdfs_projection(
        &native_query::dataset_from_files(&paths::conformance_module_files(&slice_dir)).map_err(
            |e| {
                Diag::of_kind(DatasetRead {
                    detail: format!("building conformance module dataset: {e}"),
                })
            },
        )?,
    )?;
    // The module's own constant reading of the two whole-dataset native channels,
    // measured ONCE and subtracted per cell (see `NativeChannelBaseline`).
    let baseline = NativeChannelBaseline::measure(&module)?;
    let local_shapes = slice_dir.join("shapes.ttl");
    let shapes = scope_shapes_to_slice(
        shapes,
        &owned_module,
        local_shapes.is_file().then_some(local_shapes.as_path()),
    )?;
    let shapes = ConformanceShapes::new(shapes);
    let workers = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1)
        .min(spec.conformance.len().max(1));
    let cells: Vec<&ExampleConformance> = spec.conformance.iter().collect();
    let mut results: Vec<(usize, Result<()>)> = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers);
        for w in 0..workers {
            let cells = &cells;
            let slice_dir = &slice_dir;
            let shapes = &shapes;
            let module = &module;
            let baseline = &baseline;
            handles.push(scope.spawn(move || {
                let mut out = Vec::new();
                for (i, ec) in cells.iter().enumerate() {
                    if i % workers == w {
                        out.push((
                            i,
                            run_conformance_cell(ec, slice_dir, module, shapes, baseline),
                        ));
                    }
                }
                out
            }));
        }
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("conformance worker thread joins"))
            .collect()
    });
    results.sort_by_key(|(i, _)| *i);
    aggregate(
        path,
        "example-conformance",
        results
            .into_iter()
            .map(|(i, r)| (spec.conformance[i].iri.as_str(), r)),
    )
}

/// Collect per-cell results, returning one aggregated error if any failed.
fn aggregate<'a>(
    path: &Path,
    kind: &str,
    cells: impl Iterator<Item = (&'a str, Result<()>)>,
) -> Result<()> {
    let mut count = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for (iri, result) in cells {
        count += 1;
        if let Err(e) = result {
            failures.push(format!("  • [{iri}] {e}"));
        }
    }
    if failures.is_empty() {
        return Ok(());
    }
    Err(Diag::of_kind(CellAggregate {
        detail: format!(
            "{} of {count} {kind} cell(s) failed in {}:\n{}",
            failures.len(),
            path.display(),
            failures.join("\n")
        ),
    }))
}

// ── Competency ──────────────────────────────────────────────────────────────────

/// Coverage gaps permit witnessed answers only. Check the parsed algebra so
/// nested absence tests, aggregates and bounded result sets cannot pass as
/// proofs of presence merely because the outer form is ASK or SELECT.
fn positive_pattern(pattern: &purrdf::sparql::GraphPattern) -> bool {
    use purrdf::sparql::{Expression as E, GraphPattern as P};
    fn local(expression: &E) -> bool {
        match expression {
            E::NamedNode(_) | E::Literal(_) | E::Variable(_) | E::Bound(_) => true,
            E::Not(inner) | E::UnaryMinus(inner) | E::UnaryPlus(inner) => local(inner),
            E::Equal(left, right)
            | E::SameTerm(left, right)
            | E::Greater(left, right)
            | E::GreaterOrEqual(left, right)
            | E::Less(left, right)
            | E::LessOrEqual(left, right) => local(left) && local(right),
            E::Or(items) | E::And(items) => items.iter().all(local),
            E::FunctionCall(_, args) | E::Coalesce(args) => args.iter().all(local),
            E::In(value, items) => local(value) && items.iter().all(local),
            E::If(condition, yes, no) => local(condition) && local(yes) && local(no),
            E::Arithmetic(first, rest) => local(first) && rest.iter().all(|(_, item)| local(item)),
            E::Exists(_) => false,
        }
    }
    match pattern {
        P::Bgp { .. } | P::Path { .. } | P::Values { .. } => true,
        P::Join { left, right } => positive_pattern(left) && positive_pattern(right),
        P::Union { arms } => arms.iter().all(positive_pattern),
        P::Graph { inner, .. }
        | P::Project { inner, .. }
        | P::ProjectStar { inner, .. }
        | P::Distinct { inner }
        | P::Reduced { inner }
        | P::OrderBy { inner, .. } => positive_pattern(inner),
        P::Filter { expr, inner } => local(expr) && positive_pattern(inner),
        P::Extend {
            expression, inner, ..
        } => local(expression) && positive_pattern(inner),
        _ => false,
    }
}

fn run_competency_cell(
    engine: &NativeSparqlEngine,
    store: &CompetencyStore,
    cq: &CompetencyQuestion,
) -> Result<()> {
    let query = load_query(cq)?;
    if !store.gaps.is_empty() || !store.unsupported.is_empty() {
        let exact = cq.expect_ask == Some(false)
            || cq.expect_row_count.is_some()
            || cq.exact_rows
            || cq.result_shape.as_ref().is_some_and(|shape| {
                !matches!(
                    shape.cardinality,
                    gmeow_logic_compile::result_shape::RowCardinality::Contains
                )
            });
        let prepared = engine.prepare_query(&query, None).map_err(|error| {
            Diag::of_kind(SparqlEval {
                detail: format!("query error: {error}"),
            })
        })?;
        if exact || cq.project_query_file.is_some() || !positive_pattern(prepared.query().pattern())
        {
            return Err(Diag::of_kind(CompetencyMismatch {
                detail: format!(
                    "{} requires complete evidence for absence, exact answers or projection: gaps {:?}, unsupported {:?}",
                    cq.iri, store.gaps, store.unsupported
                ),
            }));
        }
    }
    let base = Arc::clone(&store.dataset);

    // Optional projection step: a gmeow:cqProject names a CONSTRUCT query that
    // MATERIALIZES a computed projection (e.g. the flat upper-projection edges that
    // are the one-hop collapse of the de-conflation canon) over the overlaid dataset
    // BEFORE the cqQuery runs. Its constructed triples are UNIONED in, so the question
    // is answered against the materialized projection rather than a hand-asserted copy
    // — which is what makes the projection-agreement gate non-circular.
    let dataset: Arc<RdfDataset> = match &cq.project_query_file {
        None => base,
        Some(rel) => {
            let path = paths::query_file(rel);
            let construct = std::fs::read_to_string(&path).map_err(|e| {
                Diag::of_kind(DatasetRead {
                    detail: format!("cannot read cqProject {}: {e}", path.display()),
                })
            })?;
            match native_query::query(&base, &construct).map_err(|e| {
                Diag::of_kind(SparqlEval {
                    detail: format!("cqProject query error: {e}"),
                })
            })? {
                SparqlResult::Graph(g) => union(&[base.as_ref(), g.as_ref()])?,
                _ => {
                    return Err(Diag::of_kind(CompetencyMismatch {
                        detail: format!(
                            "{}: gmeow:cqProject must be a CONSTRUCT query (returning a graph)",
                            cq.iri
                        ),
                    }));
                }
            }
        }
    };

    execute_competency_query(engine, &dataset, cq, &query)
}

/// Execute a competency question's (already-resolved) query over `store` and
/// check the result against its expectation.
fn execute_competency_query(
    engine: &NativeSparqlEngine,
    store: &Arc<RdfDataset>,
    cq: &CompetencyQuestion,
    query: &str,
) -> Result<()> {
    let query_error = |detail: String| {
        Diag::of_kind(SparqlEval {
            detail: format!("query error: {detail}"),
        })
    };
    let prepared = engine
        .prepare_query(query, None)
        .map_err(|e| query_error(e.to_string()))?;

    match prepared.query() {
        Query::Ask { .. } => {
            let SparqlResult::Boolean(actual) = engine
                .query_prepared(store, &prepared, &[], &QueryOptions::EMPTY)
                .map_err(|e| query_error(e.to_string()))?
            else {
                return Err(query_error("ASK query did not return a boolean".to_owned()));
            };
            let expected = cq.expect_ask.ok_or_else(|| {
                Diag::of_kind(CompetencyMismatch {
                    detail: "ASK query but no gmeow:cqExpectAsk on the question".to_owned(),
                })
            })?;
            if actual != expected {
                return Err(Diag::of_kind(CompetencyMismatch {
                    detail: format!("ASK expected {expected}, got {actual}"),
                }));
            }
            Ok(())
        }
        Query::Select { .. } => {
            // The canonical rows, kept alongside the observed (var, term-kind) bindings so
            // the declared output shape can type-check them.
            let (actual, observed) = fold_select_rows(
                engine,
                store,
                &prepared,
                &[],
                &[],
                (Vec::<CanonRow>::new(), Vec::<Vec<ObservedBinding>>::new()),
                |(actual, observed), columns, cells| -> Result<()> {
                    let mut row: CanonRow = Vec::new();
                    let mut obs: Vec<ObservedBinding> = Vec::new();
                    for (v, cell) in columns.names().iter().zip(cells) {
                        if let Some(t) = cell {
                            row.push((v.clone(), render_term(t)));
                            obs.push(ObservedBinding::new(
                                v.clone(),
                                observed_term(&cq.iri, v, t)?,
                            ));
                        }
                    }
                    row.sort();
                    actual.push(row);
                    observed.push(obs);
                    Ok(())
                },
            )
            .map_err(|error| match error {
                SelectFoldError::Step(diag) => diag,
                other => query_error(other.to_string()),
            })?;
            // Output contract: type-check the bindings against the declared result
            // shape (term-kind / datatype / requiredness / cardinality) BEFORE the
            // example-row comparison. Hard-fail, surfaced.
            if let Some(shape) = &cq.result_shape {
                shape.validate_bindings(&observed).map_err(|e| {
                    Diag::of_kind(CompetencyMismatch {
                        detail: format!("result-shape contract: {e}"),
                    })
                })?;
            }
            check_select(cq, &actual)
        }
        Query::Construct { .. } | Query::Describe { .. } => {
            Err(Diag::of_kind(CompetencyMismatch {
                detail: "competency query must be ASK or SELECT, got CONSTRUCT/DESCRIBE".to_owned(),
            }))
        }
    }
}

/// Compare a SELECT competency question's actual rows against its expectation.
fn check_select(cq: &CompetencyQuestion, actual: &[CanonRow]) -> Result<()> {
    let actual_set: BTreeSet<CanonRow> = actual.iter().cloned().collect();
    let expected_set: BTreeSet<CanonRow> =
        cq.expected_rows.iter().map(canon_expected_row).collect();

    if let Some(want) = cq.expect_row_count {
        // Escape-hatch tier: pin the count, and any enumerated sample rows must
        // be a subset of the actual result.
        let got = actual.len() as u64;
        if got != want {
            return Err(Diag::of_kind(CompetencyMismatch {
                detail: format!("expected {want} rows, got {got}"),
            }));
        }
        return missing_rows(&expected_set, &actual_set).map_err(|m| {
            Diag::of_kind(CompetencyMismatch {
                detail: format!("sample row(s) absent from result: {m}"),
            })
        });
    }

    // Enumerated tier: the question must carry expected rows.
    if cq.expected_rows.is_empty() {
        return Err(Diag::of_kind(CompetencyMismatch {
            detail:
                "SELECT competency question has neither gmeow:cqExpectRowCount nor gmeow:cqExpectRow"
                    .to_owned(),
        }));
    }
    if cq.exact_rows {
        if actual_set != expected_set {
            let missing = set_diff(&expected_set, &actual_set);
            let extra = set_diff(&actual_set, &expected_set);
            return Err(Diag::of_kind(CompetencyMismatch {
                detail: format!(
                    "exact-row mismatch: {} expected-but-absent, {} unexpected (missing={missing}; extra={extra})",
                    expected_set.difference(&actual_set).count(),
                    actual_set.difference(&expected_set).count(),
                ),
            }));
        }
        Ok(())
    } else {
        missing_rows(&expected_set, &actual_set).map_err(|m| {
            Diag::of_kind(CompetencyMismatch {
                detail: format!("expected row(s) absent from result: {m}"),
            })
        })
    }
}

fn missing_rows(expected: &BTreeSet<CanonRow>, actual: &BTreeSet<CanonRow>) -> Result<()> {
    let missing = set_diff(expected, actual);
    if missing.is_empty() {
        Ok(())
    } else {
        Err(Diag::of_kind(CompetencyMismatch { detail: missing }))
    }
}

fn set_diff(a: &BTreeSet<CanonRow>, b: &BTreeSet<CanonRow>) -> String {
    a.difference(b)
        .map(|row| {
            let cells: Vec<String> = row.iter().map(|(v, t)| format!("?{v}={t}")).collect();
            format!("{{{}}}", cells.join(", "))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `rdf:langString` — the stable identity datatype of a language-tagged literal.
const LANG_STRING: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#langString";
/// `rdf:dirLangString` — the RDF-1.2 effective datatype of a *directional*
/// language-tagged literal; normalised to [`LANG_STRING`] for contract checking.
const DIR_LANG_STRING: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#dirLangString";

/// Project one native RDF 1.2 result binding into the pure-data [`ObservedTerm`]
/// the result-shape contract checks.
fn observed_term(_cq_iri: &str, _var: &str, term: &TermValue) -> Result<ObservedTerm> {
    Ok(match term {
        TermValue::Iri(_) => ObservedTerm::Iri,
        TermValue::Blank { .. } => ObservedTerm::BlankNode,
        TermValue::Literal { datatype, .. } => {
            // An RDF-1.2 directional language-tagged literal reports the effective
            // datatype rdf:dirLangString, but a column declares the stable identity
            // datatype rdf:langString (the same convention the purrdf wasm bindings use):
            // normalise so a directional literal conforms to a langString column
            // rather than false-positiving a DatatypeMismatch.
            let datatype = if datatype == DIR_LANG_STRING {
                LANG_STRING.to_owned()
            } else {
                datatype.clone()
            };
            ObservedTerm::Literal { datatype }
        }
        TermValue::Triple { .. } => ObservedTerm::TripleTerm,
    })
}

fn canon_expected_row(row: &ExpectedRow) -> CanonRow {
    let mut cells: CanonRow = row
        .cells
        .iter()
        .map(|c| (c.var.clone(), render_term(&c.value)))
        .collect();
    cells.sort();
    cells
}

fn load_query(cq: &CompetencyQuestion) -> Result<String> {
    match (&cq.query_inline, &cq.query_file) {
        (Some(q), None) => Ok(q.clone()),
        (None, Some(rel)) => {
            let p = paths::query_file(rel);
            std::fs::read_to_string(&p).map_err(|e| {
                Diag::of_kind(QueryLoad {
                    detail: format!("cannot read cqQueryFile {}: {e}", p.display()),
                })
            })
        }
        (Some(_), Some(_)) => Err(Diag::of_kind(QueryLoad {
            detail: "competency question sets both cqQuery and cqQueryFile".to_owned(),
        })),
        (None, None) => Err(Diag::of_kind(QueryLoad {
            detail: "competency question sets neither cqQuery nor cqQueryFile".to_owned(),
        })),
    }
}

// ── Structural ──────────────────────────────────────────────────────────────────

fn run_structural_cell(
    sa: &StructuralAssertion,
    slice_dir: &Path,
    module_only: &mut Option<Arc<RdfDataset>>,
    module_and_examples: &mut Option<Arc<RdfDataset>>,
) -> Result<()> {
    let pattern = match (&sa.pattern, &sa.shape) {
        (Some(p), None) => p,
        (None, Some(shape)) => {
            // No T2 exemplar exercises saShape; fail loudly rather than silently
            // pass (the no-optionality / hard-fail doctrine).
            return Err(Diag::of_kind(StructuralCell {
                detail: format!(
                    "saShape execution is not yet implemented (shape {shape}); refusing to silently pass"
                ),
            }));
        }
        (Some(_), Some(_)) => {
            return Err(Diag::of_kind(StructuralCell {
                detail: "assertion sets both saPattern and saShape".to_owned(),
            }));
        }
        (None, None) => {
            return Err(Diag::of_kind(StructuralCell {
                detail: "assertion sets neither saPattern nor saShape".to_owned(),
            }));
        }
    };

    let cache = match sa.scope {
        Scope::Module => &mut *module_only,
        Scope::ModuleAndExamples => &mut *module_and_examples,
    };
    let store = match cache {
        Some(store) => Arc::clone(store),
        None => {
            let mut sources = vec![paths::module_file(slice_dir)];
            if sa.scope == Scope::ModuleAndExamples {
                sources.extend(example_ttls(&paths::examples_dir(slice_dir))?);
            }
            let raw = native_query::dataset_from_files(&sources).map_err(|e| {
                Diag::of_kind(DatasetRead {
                    detail: format!("building scoped dataset for structural assertion: {e}"),
                })
            })?;
            // Structural ASK patterns are authored against the OWL/RDFS surface
            // (`gmeow:Agreement a owl:Class ; rdfs:subClassOf …`), so lower the
            // canonical `logic:` module onto its complete `owl:`/`rdfs:` projection —
            // the same view the conformance cells validate against.
            let built = native_query::with_owl_rdfs_projection(&raw)?;
            *cache = Some(Arc::clone(&built));
            built
        }
    };
    let holds = run_ask(&store, pattern)?;

    match (sa.polarity, holds) {
        (Polarity::Must, false) => {
            return Err(Diag::of_kind(StructuralCell {
                detail: "polarity 'must' but the ASK pattern did NOT hold".to_owned(),
            }));
        }
        (Polarity::MustNot, true) => {
            return Err(Diag::of_kind(StructuralCell {
                detail: "polarity 'mustNot' but the ASK pattern HELD".to_owned(),
            }));
        }
        _ => {}
    }

    // Teeth check (gmeow:saFailWitness): a `scopeModule` ban is an ASK over the slice's
    // own module, which by construction never carries the banned triple — so the ban
    // could be a typo or a dead pattern and still pass vacuously. When a fail-witness
    // fixture is declared, run the SAME pattern over module ∪ fixture and REQUIRE the
    // polarity to be violated there (a `mustNot` ban must now HOLD; a `must` ban must
    // now FAIL). The fixture supplies exactly the banned pattern the real module must
    // never hold; if it fails to trip the ban, the ban is vacuous and this is a hard
    // fail. This is deliberately independent of `sa.scope`: the witness is always
    // unioned with the module only (never examples), isolating the injected violation.
    if let Some(witness_rel) = &sa.fail_witness {
        let witness_path = slice_dir.join(witness_rel);
        let witnessed_raw = native_query::dataset_from_files(&[
            paths::module_file(slice_dir),
            witness_path.clone(),
        ])
        .map_err(|e| {
            Diag::of_kind(DatasetRead {
                detail: format!(
                    "building module+fail-witness dataset ({}): {e}",
                    witness_path.display()
                ),
            })
        })?;
        // Same OWL/RDFS projection the module cell uses, so the witnessed run and the
        // primary run evaluate the ASK over the SAME surface (an owl:/rdfs:-spelled
        // ban must trip on the projected witness, not read a bare `logic:` graph).
        let witnessed = native_query::with_owl_rdfs_projection(&witnessed_raw)?;
        let witness_holds = run_ask(&witnessed, pattern)?;
        let tripped = match sa.polarity {
            Polarity::Must => !witness_holds,
            Polarity::MustNot => witness_holds,
        };
        if !tripped {
            let pol = match sa.polarity {
                Polarity::Must => "must",
                Polarity::MustNot => "mustNot",
            };
            return Err(Diag::of_kind(StructuralCell {
                detail: format!(
                    "fail-witness {witness_rel} did NOT trip the '{pol}' ban — the assertion \
                     is vacuous: the fixture must supply the banned pattern so the ban \
                     demonstrably has teeth"
                ),
            }));
        }
    }

    Ok(())
}

fn run_ask(store: &Arc<RdfDataset>, query: &str) -> Result<bool> {
    match native_query::query(store, query).map_err(|e| {
        Diag::of_kind(SparqlEval {
            detail: format!("saPattern error: {e}"),
        })
    })? {
        SparqlResult::Boolean(b) => Ok(b),
        SparqlResult::Solutions { .. } | SparqlResult::Graph(_) => {
            Err(Diag::of_kind(StructuralCell {
                detail: "saPattern must be a SPARQL ASK query".to_owned(),
            }))
        }
    }
}

/// Every `*.ttl` directly under a slice's `examples/` dir (sorted; empty if the
/// directory is absent).
fn example_ttls(examples_dir: &Path) -> Result<Vec<PathBuf>> {
    // An absent examples/ dir is normal (→ no examples). Any OTHER read error
    // (permissions, I/O) must propagate, not masquerade as "no examples": that
    // would silently run a scopeModuleAndExamples assertion against module-only
    // data and could pass spuriously.
    let entries = match std::fs::read_dir(examples_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(Diag::of_kind(ExampleDiscovery {
                detail: format!("read_dir {}: {e}", examples_dir.display()),
            }));
        }
    };
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| {
            Diag::of_kind(ExampleDiscovery {
                detail: format!("read_dir entry under {}: {e}", examples_dir.display()),
            })
        })?;
        let path = entry.path();
        if path.is_file() && path.extension().is_some_and(|x| x == "ttl") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

// ── Example conformance ─────────────────────────────────────────────────────────

/// One parsed enforcing surface and the analyses of its exact resource identities.
/// Scoping retains the complete source dataset, including co-foundational metadata.
struct ConformanceShapes {
    shapes: Shapes,
    failure_classes: FailureClassIndex,
    unique_property_owners: BTreeMap<String, String>,
}

impl ConformanceShapes {
    fn new(shapes: Shapes) -> Self {
        let dataset = shapes.dataset();
        let failure_classes = FailureClassIndex::from_shapes_dataset(dataset);
        let mut owners: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        if let Some(property) = dataset
            .as_ref()
            .term_id_by_value(&TermValue::iri("http://www.w3.org/ns/shacl#property"))
        {
            for quad in dataset.quads_for_pattern(None, Some(property), None, GraphMatch::Any) {
                let resource = |id| {
                    let term = purrdf::shapes::term::term_id_to_native(dataset.as_ref(), id);
                    strip_angle(&term.to_string()).to_owned()
                };
                owners
                    .entry(resource(quad.o))
                    .or_default()
                    .insert(resource(quad.s));
            }
        }
        let unique_property_owners = owners
            .into_iter()
            .filter_map(|(property, owners)| {
                (owners.len() == 1).then(|| (property, owners.into_iter().next().unwrap()))
            })
            .collect();
        Self {
            shapes,
            failure_classes,
            unique_property_owners,
        }
    }

    /// Pins exact shape identity or its unique owning law. A shared property cannot
    /// prove which parent law fired, and an unrelated namespace cannot satisfy a pin.
    fn matches_source(&self, actual: &str, expected: &str) -> bool {
        actual == expected
            || self
                .unique_property_owners
                .get(actual)
                .is_some_and(|owner| owner == expected)
    }
}

fn run_conformance_cell(
    ec: &ExampleConformance,
    slice_dir: &Path,
    module: &Arc<RdfDataset>,
    surface: &ConformanceShapes,
    baseline: &NativeChannelBaseline,
) -> Result<()> {
    let shapes = &surface.shapes;
    let failure_class_index = &surface.failure_classes;
    let example_path = paths::example_file(slice_dir, &ec.file);
    // Lowered onto the shape set's own OWL/RDFS surface for the same reason the
    // module is (`native_query::with_owl_rdfs_projection`): an example that authors
    // a canonical `logic:` edge (subsumption, restriction, axiom) must be visible to
    // a shape written against the projection.
    let example = native_query::with_owl_rdfs_projection(
        &native_query::dataset_from_file(&example_path).map_err(|e| {
            Diag::of_kind(DatasetRead {
                detail: format!("parsing example {}: {e}", example_path.display()),
            })
        })?,
    )?;

    // Validate (module + example) against the slice shapes. The IR is immutable, so
    // instead of an in-place insert/remove overlay we UNION the module and example
    // into a fresh dataset (blanks standardized apart) and validate that — exactly
    // the validation-path example idiom, no shared store to restore.
    let data = union(&[module.as_ref(), example.as_ref()])?;
    // The shipped validator's own door: the statement-lowering view of the cell's data,
    // so a constraint over a reified statement's components sees them, and the collapsed
    // result SET a cell's rationale counts ("MUST emit exactly one …").
    let validation = gmeow_validate::store::shacl_validate_dataset(&data, shapes).map_err(|e| {
        Diag::of_kind(ShapeValidation {
            detail: format!("native SHACL validation failed: {e}"),
        })
    })?;
    let nested = validation.nested;
    let report = validation.report;

    let codes: BTreeSet<String> = report
        .results
        .iter()
        .map(|r| finding_from_shacl(r, failure_class_index).code)
        .collect();

    match ec.outcome {
        Outcome::Conforms if !nested.is_empty() => Err(Diag::of_kind(ConformanceCell {
            detail: format!(
                "expected conformance, but the cell reifies {} statement(s) that nest a triple \
                 term ({}); the lowering cannot decompose them, so no constraint over a \
                 reified statement's components was evaluated against them \
                 (logic:rdf12-nested-triple-term)",
                nested.len(),
                nested
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        })),
        Outcome::Conforms => {
            // SHACL conformance is gated by `sh:Violation` results ONLY — `Info`/
            // `Warning` results (e.g. the advisory-tier `logic:severity "Info"`
            // constraints) are non-gating per spec, so an advisory finding must
            // NOT turn an "expected conformance" cell into a failure. Filter to
            // Violation-severity results before deciding (mirrors the shipped
            // `gmeow_validate::advisory::split_advisory_results` recomputation).
            let violations = || {
                report
                    .results
                    .iter()
                    .filter(|r| matches!(r.severity, purrdf::shapes::report::Severity::Violation))
            };
            // The NATIVE channel counts here too. A "conforms" cell that consults only
            // SHACL is green while `check_math_expression_findings` reports an error over
            // the very same fixture — which is how three positive fixtures for the
            // content-key contract shipped carrying hand-guessed `math:structuralKey`
            // literals that `gmeow validate --deep` rejects. A fixture the native
            // expression-identity gate ERRORS on does not conform, whichever channel
            // decided it — this arm adds that channel, and claims nothing about SHACL
            // parity between the harness's module-unioned graph and a bare CLI run.
            let native: Vec<gmeow_errors::Finding> = check_math_expression_findings(&data, &data)
                .into_iter()
                .filter(|f| f.severity == Severity::Error)
                .collect();
            if violations().next().is_none() && native.is_empty() {
                Ok(())
            } else if violations().next().is_none() {
                Err(Diag::of_kind(ConformanceCell {
                    detail: format!(
                        "expected conformance, and SHACL agrees, but the native math: \
                         expression gate reports {} error(s): {}",
                        native.len(),
                        native
                            .iter()
                            .map(|f| format!("{} {}", f.code, f.message))
                            .collect::<Vec<_>>()
                            .join("; ")
                    ),
                }))
            } else {
                let codes: BTreeSet<String> = violations()
                    .map(|r| finding_from_shacl(r, failure_class_index).code)
                    .collect();
                let locations = violations()
                    .map(|result| {
                        let finding = finding_from_shacl(result, failure_class_index);
                        let path = result
                            .result_path
                            .as_ref()
                            .map_or_else(|| "<node>".to_owned(), ToString::to_string);
                        format!(
                            "{} at {} on {} (shape {})",
                            finding.code, result.focus_node, path, result.source_shape
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                let native_detail = if native.is_empty() {
                    String::new()
                } else {
                    format!(
                        "; native math: expression gate also reports: {}",
                        native
                            .iter()
                            .map(|f| format!("{} {}", f.code, f.message))
                            .collect::<Vec<_>>()
                            .join("; ")
                    )
                };
                Err(Diag::of_kind(ConformanceCell {
                    detail: format!(
                        "expected conformance, got finding(s): {}; {}{native_detail}",
                        join_codes(&codes),
                        locations
                    ),
                }))
            }
        }
        Outcome::Violates => {
            // `gmeow:expectedFailureClass` is a wholly alternative, STRONGER check: it
            // reaches native (non-SHACL) failure classes that carry no finding code at
            // all, and it requires ISOLATION across BOTH channels (no unmatched finding
            // anywhere), not merely "the expected code is present somewhere". A cell
            // that sets it does not also need `gmeow:expectedViolationCode`.
            if let Some(expected_class) = ec.expected_failure_class.as_deref() {
                return check_failure_class_isolation(
                    ec,
                    &report,
                    &data,
                    expected_class,
                    failure_class_index,
                    baseline,
                );
            }
            let expected = ec.violation_code.as_deref().ok_or_else(|| {
                Diag::of_kind(ConformanceCell {
                    detail: "outcome 'violates' but no gmeow:expectedViolationCode".to_owned(),
                })
            })?;
            if !codes.contains(expected) {
                return Err(Diag::of_kind(ConformanceCell {
                    detail: format!(
                        "expected violation {expected}, got finding(s): {}",
                        join_codes(&codes)
                    ),
                }));
            }
            // Every `logic:Constraint` projects to the SAME generic finding
            // component (`shacl.SPARQLConstraintComponent`), so a component-code match
            // alone cannot prove the SPECIFIC named rule fired — the counter-example
            // could be tripping a DIFFERENT constraint that happens to share the code.
            // When the cell pins `gmeow:expectedSourceShape`, additionally require that
            // at least one finding carrying the expected code ALSO originates from that
            // source shape. A cell that omits it keeps the legacy component-only behaviour (the
            // component-code match above is conclusive) — so no other slice's cells,
            // which never set it, are affected.
            if let Some(expected_shape) = ec.expected_source_shape.as_deref() {
                let from_shapes: Vec<String> = report
                    .results
                    .iter()
                    .filter(|r| finding_from_shacl(r, failure_class_index).code == expected)
                    .map(|r| strip_angle(&r.source_shape.to_string()).to_owned())
                    .collect();
                if !from_shapes
                    .iter()
                    .any(|shape| surface.matches_source(shape, expected_shape))
                {
                    return Err(Diag::of_kind(ConformanceCell {
                        detail: format!(
                            "cell {} expected a {expected} finding from shape {expected_shape}, \
                             but the {expected} finding(s) came from shape(s): [{}]",
                            ec.iri,
                            from_shapes.join(", ")
                        ),
                    }));
                }
            }
            // EXHAUSTIVENESS. Everything above is an EXISTENCE check: some finding
            // carries the expected code, and some finding carrying it comes from the
            // pinned shape. Neither can fail on a fixture that ALSO trips three other
            // laws — which is exactly what a rationale saying "and NO other finding"
            // claims it does not. That claim was therefore unfalsifiable: it could
            // only ever have been established by measuring the fixture once, by hand,
            // and nothing kept it true afterwards. `gmeow:expectedSoleFinding true`
            // makes it checkable. Deliberately opt-in: the phrase appeared on 238 cells
            // across nine slices, and turning the check on for all of them by default
            // would red slices whose fixtures were never measured — the check has to be
            // adopted cell by cell, with the finding set actually read.
            //
            // "Sole" is per-LAW, and the LAW is the `sh:sourceShape` — not the finding
            // code and not the result count. The unit matters:
            //
            // * Per-RESULT would forbid ONE shape from reporting one defect at several
            //   focus nodes, which a class shape targeting a class legitimately does.
            // * Per-CODE would split ONE shape's report of ONE defect into a failure
            //   whenever the shape raises two components over it (a class shape reporting
            //   a missing member as both sh:minCount and sh:qualifiedMinCount is one law
            //   saying one thing twice).
            //
            // Per-SHAPE is therefore the STRICTEST unit that does not misfire on one law
            // speaking more than once, and it is deliberately strict in the other
            // direction: when one defect is reported by a class shape AND by that class's
            // superclass shape, or by a derived shape AND by the residual hand-authored
            // twin a partially-migrated slice still ships in its `shapes.ttl`, that IS two
            // shapes and the cell may not claim soleness. Those are real duplications of
            // authority, and a cell that wants to stay honest about them pins the law with
            // `gmeow:expectedSourceShape` and says in its rationale what else speaks.
            //
            // So: every violation-severity result must originate from the ONE shape the
            // cell names. Any second shape is a second authored law, which is exactly the
            // claim "and NO other finding" makes and could not previously fail on.
            //
            // NAMING THE LAW IS PART OF THE CLAIM, so `gmeow:expectedSourceShape` is
            // REQUIRED here rather than optional. The first cut let an unpinned cell fall
            // back to "no OTHER shape raised a finding carrying the expected code", and
            // that reading is vacuous on every generic component: `MinCountConstraintComponent`
            // and `SPARQLConstraintComponent` are each raised by dozens of shapes, so the
            // fallback accepted any second law that happened to raise the same code — it
            // asserted almost nothing on 151 of the 175 cells that had adopted the flag,
            // and 30 of those cells were in fact tripping two or three distinct laws. Two
            // further reasons the fallback had to go rather than be repaired into "any
            // second shape is an intruder":
            //
            // * A soleness claim is a claim about WHICH law is the only one. "Exactly one
            //   law fired" without naming it still cannot fail when a fixture drifts onto
            //   a DIFFERENT single law raising the same generic component — precisely the
            //   source-shape invariant that `gmeow:expectedSourceShape` enforces.
            // * It would give one term two meanings, selected silently by whether a
            //   sibling property happens to be bound. A declared claim whose strength
            //   depends on an absent input is exactly the silent degradation the
            //   no-optionality rule forbids: a missing input is a HARD FAIL.
            //
            // `shapes/test-dsl-shapes.ttl` states the same requirement declaratively, so
            // the pairing is rejected at DSL-lint time as well as here.
            if ec.expected_sole_finding == Some(true) {
                let pinned = ec.expected_source_shape.as_deref().ok_or_else(|| {
                    Diag::of_kind(ConformanceCell {
                        detail: format!(
                            "cell {} declares gmeow:expectedSoleFinding true without \
                             gmeow:expectedSourceShape: soleness is a claim about WHICH law is \
                             the only one, so the law must be named. Bind \
                             gmeow:expectedSourceShape to the sh:sourceShape IRI the {expected} \
                             finding originates from.",
                            ec.iri
                        ),
                    })
                })?;
                let intruders: Vec<String> = report
                    .results
                    .iter()
                    .filter(|r| matches!(r.severity, purrdf::shapes::report::Severity::Violation))
                    .filter(|r| {
                        !surface.matches_source(strip_angle(&r.source_shape.to_string()), pinned)
                    })
                    .map(|r| {
                        format!(
                            "{} on {} (shape {})",
                            finding_from_shacl(r, failure_class_index).code,
                            r.focus_node,
                            r.source_shape
                        )
                    })
                    .collect();
                if !intruders.is_empty() {
                    return Err(Diag::of_kind(ConformanceCell {
                        detail: format!(
                            "cell {} declares gmeow:expectedSoleFinding, so the shape raising \
                             {expected} ({pinned}) must be the ONLY law this fixture trips; it \
                             also raised: [{}]",
                            ec.iri,
                            intruders.join(", "),
                        ),
                    }));
                }
            }
            Ok(())
        }
    }
}

/// Strip the surrounding `<>` from a rendered IRI term (`<https://…>` → `https://…`).
fn strip_angle(term: &str) -> &str {
    term.strip_prefix('<')
        .and_then(|t| t.strip_suffix('>'))
        .unwrap_or(term)
}

/// The MODULE's own contribution to the two whole-dataset native channels, computed
/// ONCE per spec file and subtracted from every cell's reading of them.
///
/// Both the native structural lint and the reasoner-derived dimension gate are run over
/// the validated graph — `module ∪ example` — because that is the graph the other two
/// channels see and the graph a native check needs in order to resolve a fixture node's
/// peer-owned types. But the module is in that union for EVERY cell, so whatever those
/// channels say about the module alone is a constant, identical for all 286 cells, and
/// says nothing whatever about the fixture under test. (The `math:` module's own
/// structural lint reports eight dangling-subsumption-target diagnostics about
/// `gmeow:`-owned superclasses it does not itself declare; counted per cell, they would
/// red every isolation claim in the slice while naming a defect no fixture caused.)
///
/// Subtracting a measured baseline is the exact way to attribute the remainder to the
/// fixture: it is not a token filter, a severity carve-out, or an allow-list — it drops
/// EXACTLY the findings the module produces with no example loaded at all, so a fixture
/// that genuinely trips one of those same checks still shows up (its finding names the
/// fixture's own node, so it is a different message and survives the difference).
struct NativeChannelBaseline {
    /// Error-severity structural-lint messages the module alone produces.
    lint_errors: BTreeSet<String>,
    /// `(subject, failure-class)` dimension-gate markers the module alone produces.
    dimension_markers: BTreeSet<(String, String)>,
}

impl NativeChannelBaseline {
    /// Measure the module-only reading of both native channels.
    ///
    /// # Errors
    ///
    /// Propagates a dimension-gate chase failure, which its own contract defines as a
    /// genuine internal-invariant violation (non-stratifiable rules, or a declined native
    /// forward chase) rather than a missing-data condition — never silently swallowed,
    /// because an empty baseline would over-report every cell instead of under-reporting.
    fn measure(module: &Arc<RdfDataset>) -> Result<Self> {
        Ok(Self {
            lint_errors: structural_lint_dataset(module, &conformance_lint_config())
                .errors()
                .into_iter()
                .collect(),
            dimension_markers: dimension_gate_markers(module, &[])
                .map_err(|e| {
                    Diag::of_kind(ShapeValidation {
                        detail: format!(
                            "the reasoner-derived math: dimension gate failed over the slice \
                             module alone: {e}"
                        ),
                    })
                })?
                .into_iter()
                .collect(),
        })
    }
}

/// The lint configuration the conformance channel runs under: the GMEOW vocabulary
/// namespace and ontology IRI, and no selector-token / core-slice grading.
///
/// The checks this channel exists to reach — the `math:` probability, distribution,
/// dependency-model, projection and ingest invariants — are decided from the data's own
/// asserted types and values, so they are namespace-grading-independent and a bare config
/// exercises them fully. The explicit slice-spec producer owns this configuration;
/// test binaries cannot invoke the repository sweep.
fn conformance_lint_config() -> LintConfig {
    LintConfig {
        namespace: gmeow_ns::GMEOW_NS.to_owned(),
        ontology_iri: "https://blackcatinformatics.ca/gmeow".to_owned(),
        selector_tokens: BTreeSet::new(),
        core_slice_iris: std::collections::HashSet::new(),
        annotation_predicates: std::collections::HashSet::new(),
    }
}

/// Every `<prefix>:<ClassName>:` class-token embedded in a native Rust finding's
/// message, resolved to full IRIs against the namespace prefixes the native
/// validators (`crates/logic/src/math_expression.rs`, `crates/validate/src/lint.rs`)
/// use in their `<prefix>:<LocalName>: ` message-token convention documented on
/// `crate::math_expression::failure_class_local_name` — the ONLY place a native
/// (non-SHACL) finding names the semantic failure class(es) it decided, since its
/// `Finding::code` is one stable string per gate FUNCTION, shared by every class that
/// function can raise (e.g. `math:StructuralKeyOnRejectedExpression`'s code is shared
/// with whichever `MathLoweringError` variant rejected the underlying expression, so a
/// finding routed through that gate embeds BOTH its own class token and the inner
/// rejection's class token).
fn message_class_tokens(message: &str) -> BTreeSet<String> {
    const PREFIXES: &[(&str, &str)] = &[
        ("math:", "https://blackcatinformatics.ca/math/"),
        ("logic:", "https://blackcatinformatics.ca/logic/"),
        ("lang:", "https://blackcatinformatics.ca/lang/"),
        ("gmeow:", "https://blackcatinformatics.ca/gmeow/"),
    ];
    let mut tokens = BTreeSet::new();
    for (prefix, ns) in PREFIXES {
        let mut rest = message;
        while let Some(idx) = rest.find(prefix) {
            let after = &rest[idx + prefix.len()..];
            let end = after
                .find(|c: char| !c.is_ascii_alphanumeric())
                .unwrap_or(after.len());
            let name = &after[..end];
            let starts_upper = name.chars().next().is_some_and(|c| c.is_ascii_uppercase());
            if starts_upper && after[end..].starts_with(':') {
                tokens.insert(format!("{ns}{name}"));
            }
            rest = if end < after.len() {
                &after[end + 1..]
            } else {
                ""
            };
            if rest.is_empty() {
                break;
            }
        }
    }
    tokens
}

/// `gmeow:expectedFailureClass` isolation check: EVERY finding produced across ALL FOUR
/// executed channels must name `expected_class`. This is the ONLY conformance-cell
/// mechanism that reaches native (non-SHACL) failure classes, and it closes two gaps at
/// once: a SPARQL-derived gate's shared generic component code letting an unrelated
/// cross-fire finding hide beside the intended one, and a purely native class (no SHACL
/// derivation exists at all, e.g. `math:StructuralKeyDrift`) having no
/// conformance-cell mechanism to assert against whatsoever.
///
/// The four channels, and why each is here:
///
/// 1. **native SHACL** Violation-severity results, resolved to a class through the
///    generated shape's own `gmeow:enforcesFailureClass` (`failure_class_index`).
/// 2. **the native `math:` expression-identity gate**
///    ([`check_math_expression_findings`]), resolved via [`message_class_tokens`] — the
///    only reader of `math:structuralKey` / normal-form identity, which carries no SHACL
///    derivation at all.
/// 3. **the native structural lint** (`gmeow_validate::lint::structural_lint_dataset`),
///    resolved the same way. Without it a whole tier of the slice's authored rules —
///    every obligation decided by arithmetic or by a cross-node join with no SHACL target
///    shape: probability-magnitude bounds, distribution-parameter positivity and
///    dimension, dependency-model completeness, exact-preservation mass, the projection
///    loss ledger, ingest liftability — was invisible to the isolation authority. Their
///    counter-examples could therefore not be celled AT ALL: no SHACL finding exists to
///    pin, so a cell naming their class would have failed with "no finding matched it"
///    while the rule was in fact firing, one channel over.
/// 4. **the reasoner-derived measure-and-dimension gate**
///    (`gmeow_logic::reason::math_gate::dimension_gate_markers`), which decides
///    `math:DimensionalInhomogeneity` by exact ℚ⁷ exponent arithmetic. Its projected
///    SHACL shape targets `math:homogeneousOperandRel`, a reified relation that exists
///    only in a reasoned closure, so over asserted fixture data it can never fire and the
///    class was likewise uncellable.
///
/// Channels 3 and 4 read the validated `module ∪ example` graph, with the module's own
/// constant contribution subtracted ([`NativeChannelBaseline`]); channel 2 reads the
/// asserted graph as both substrates, because conformance cells pin the fixture AS
/// AUTHORED and a cell expecting a derived surface leak would be pinning an entailment
/// rather than a fixture. Channel 4 is likewise given no derived edges for the same
/// reason: the marker it credits must be one the fixture's own asserted structure
/// entails.
fn check_failure_class_isolation(
    ec: &ExampleConformance,
    report: &purrdf::shapes::report::ValidationReport,
    data: &Arc<RdfDataset>,
    expected_class: &str,
    failure_class_index: &FailureClassIndex,
    baseline: &NativeChannelBaseline,
) -> Result<()> {
    // One (description, matches-expected) pair per finding across every channel.
    let mut findings: Vec<(String, bool)> = Vec::new();

    for r in report
        .results
        .iter()
        .filter(|r| matches!(r.severity, purrdf::shapes::report::Severity::Violation))
    {
        let finding = finding_from_shacl(r, failure_class_index);
        let shape = strip_angle(&r.source_shape.to_string()).to_owned();
        let class = failure_class_index
            .for_shape(&shape)
            .map(std::borrow::ToOwned::to_owned);
        let matches = class.as_deref() == Some(expected_class);
        findings.push((
            format!(
                "shacl {} at {} (shape {shape}, class {})",
                finding.code,
                r.focus_node,
                class.as_deref().unwrap_or("<unmapped>")
            ),
            matches,
        ));
    }

    // Conformance cells validate the fixture as AUTHORED, so the asserted graph is both
    // substrates here: the grammar half is what these cells pin, and a cell that expected a
    // derived surface leak would be pinning an entailment, not a fixture.
    for finding in check_math_expression_findings(data, data) {
        if finding.severity != Severity::Error {
            continue;
        }
        let tokens = message_class_tokens(&finding.message);
        let matches = tokens.contains(expected_class);
        let token_list = if tokens.is_empty() {
            "<no class token>".to_owned()
        } else {
            tokens.into_iter().collect::<Vec<_>>().join(", ")
        };
        findings.push((
            format!(
                "native {} ({token_list}): {}",
                finding.code, finding.message
            ),
            matches,
        ));
    }

    // The native structural lint: the slice's arithmetic / cross-node-join tier. Only the
    // messages the EXAMPLE adds over the module's own constant reading are the fixture's.
    for message in structural_lint_dataset(data, &conformance_lint_config()).errors() {
        if baseline.lint_errors.contains(&message) {
            continue;
        }
        let tokens = message_class_tokens(&message);
        let matches = tokens.contains(expected_class);
        let token_list = if tokens.is_empty() {
            "<no class token>".to_owned()
        } else {
            tokens.into_iter().collect::<Vec<_>>().join(", ")
        };
        findings.push((format!("lint ({token_list}): {message}"), matches));
    }

    // The reasoner-derived measure-and-dimension gate. Each marker IS a failure-class
    // IRI, so it needs no message-token convention to resolve.
    let markers = dimension_gate_markers(data, &[]).map_err(|e| {
        Diag::of_kind(ShapeValidation {
            detail: format!(
                "cell {}: the reasoner-derived math: dimension gate failed — its own contract \
                 makes this a genuine internal-invariant violation (non-stratifiable rules or a \
                 declined native forward chase), never a missing-fixture condition, so it is a \
                 hard failure rather than an empty marker set the isolation check would read as \
                 \"the gate found nothing\": {e}",
                ec.iri
            ),
        })
    })?;
    for (subject, class) in markers {
        if baseline
            .dimension_markers
            .contains(&(subject.clone(), class.clone()))
        {
            continue;
        }
        let matches = class == expected_class;
        findings.push((format!("dimension-gate {subject} (class {class})"), matches));
    }

    let matched = findings.iter().filter(|(_, m)| *m).count();
    let unmatched: Vec<&str> = findings
        .iter()
        .filter(|(_, m)| !*m)
        .map(|(d, _)| d.as_str())
        .collect();

    if matched == 0 {
        return Err(Diag::of_kind(ConformanceCell {
            detail: format!(
                "cell {} expected failure class {expected_class}, but no finding (SHACL, native \
                 expression gate, structural lint, or dimension gate) matched it; findings \
                 observed: [{}]",
                ec.iri,
                findings
                    .iter()
                    .map(|(d, _)| d.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
        }));
    }
    if !unmatched.is_empty() {
        return Err(Diag::of_kind(ConformanceCell {
            detail: format!(
                "cell {} expected ONLY failure class {expected_class}, but {} other finding(s) \
                 also fired: [{}]",
                ec.iri,
                unmatched.len(),
                unmatched.join("; ")
            ),
        }));
    }
    Ok(())
}

/// Restrict the repository-wide generated shape union to the authority owned by
/// one slice, plus that slice's residual authored shapes.
///
/// Generated validation files are deliberately repository-wide.  A partially
/// migrated slice must load them so migrated constraints remain live alongside
/// its residual `shapes.ttl`, but applying every other slice's shapes to this
/// slice's module would violate the documented slice-scoped conformance contract.
/// The grounding kernel may expose all three peer modules as validation data, but
/// that does not broaden shape ownership: a lang test still enforces lang shapes,
/// never every math or logic shape.
/// Ownership is recovered without filename heuristics from the canonical graph:
/// module terms name their ontology through `rdfs:isDefinedBy`, generated shapes
/// either derive from one of those terms (`*-shape` / `*-domain-shape`) or carry
/// `logic:formalizes` / `gmeow:enforcesFailureClass` back to one, and every local
/// residual node shape is owned by construction.
///
/// # Errors
///
/// Returns a typed validation diagnostic when the module has no recoverable
/// ontology authority, or when the generated/local shape metadata cannot be parsed.
pub fn scope_shapes_to_slice(
    mut shapes: Shapes,
    module: &RdfDataset,
    local_shapes_path: Option<&Path>,
) -> Result<Shapes> {
    const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
    const RDFS_IS_DEFINED_BY: &str = "http://www.w3.org/2000/01/rdf-schema#isDefinedBy";
    const OWL_ONTOLOGY: &str = "http://www.w3.org/2002/07/owl#Ontology";
    const SH_NODE_SHAPE: &str = "http://www.w3.org/ns/shacl#NodeShape";
    const LOGIC_FORMALIZES: &str = "https://blackcatinformatics.ca/logic/formalizes";
    const ENFORCES_FAILURE_CLASS: &str =
        "https://blackcatinformatics.ca/gmeow/enforcesFailureClass";

    let module_quads: Vec<_> = module.owned_quads().collect();
    let ontology_iris: BTreeSet<String> = module_quads
        .iter()
        .filter(|q| q.predicate.as_str() == RDF_TYPE)
        .filter_map(|q| match (&q.subject, &q.object) {
            (RdfTerm::Iri(subject), RdfTerm::Iri(object)) if object == OWL_ONTOLOGY => {
                Some(subject.clone())
            }
            _ => None,
        })
        .collect();
    if ontology_iris.is_empty() {
        return Err(Diag::of_kind(ShapeValidation {
            detail: "slice module declares no owl:Ontology authority".to_owned(),
        }));
    }

    let owned_terms: BTreeSet<String> = module_quads
        .iter()
        .filter(|q| q.predicate.as_str() == RDFS_IS_DEFINED_BY)
        .filter_map(|q| match (&q.subject, &q.object) {
            (RdfTerm::Iri(subject), RdfTerm::Iri(owner)) if ontology_iris.contains(owner) => {
                Some(subject.clone())
            }
            _ => None,
        })
        .collect();
    if owned_terms.is_empty() {
        return Err(Diag::of_kind(ShapeValidation {
            detail: "slice module authority owns no rdfs:isDefinedBy terms".to_owned(),
        }));
    }

    // A canonical logic:Constraint is owned through rdfs:isDefinedBy, while its
    // projected shape authority is the object of logic:formalizes and need not be
    // declared as a standalone ontology term. Include that one-hop projection
    // identity in the ownership set so the generated shape is not discarded.
    let mut owned_authorities = owned_terms.clone();
    owned_authorities.extend(module_quads.iter().filter_map(|q| {
        if q.predicate.as_str() != LOGIC_FORMALIZES {
            return None;
        }
        match (&q.subject, &q.object) {
            (RdfTerm::Iri(source), RdfTerm::Iri(authority)) if owned_terms.contains(source) => {
                Some(authority.clone())
            }
            _ => None,
        }
    }));

    let shape_graph = shapes.dataset();
    let metadata_owned_shapes: BTreeSet<String> = shape_graph
        .owned_quads()
        .filter(|q| {
            matches!(
                q.predicate.as_str(),
                LOGIC_FORMALIZES | ENFORCES_FAILURE_CLASS
            )
        })
        .filter_map(|q| match (q.subject, q.object) {
            (RdfTerm::Iri(shape), RdfTerm::Iri(authority))
                if owned_authorities.contains(&authority) =>
            {
                Some(shape)
            }
            _ => None,
        })
        .collect();

    let local_shape_ids = match local_shapes_path {
        None => BTreeSet::new(),
        Some(path) => native_query::dataset_from_file(path)?
            .owned_quads()
            .filter(|q| q.predicate.as_str() == RDF_TYPE)
            .filter_map(|q| match (q.subject, q.object) {
                (RdfTerm::Iri(shape), RdfTerm::Iri(kind)) if kind == SH_NODE_SHAPE => Some(shape),
                _ => None,
            })
            .collect(),
    };

    shapes.node_shapes.retain(|shape| {
        let rendered = shape.id.to_string();
        let Some(shape_iri) = rendered
            .strip_prefix('<')
            .and_then(|value| value.strip_suffix('>'))
        else {
            return false;
        };
        if local_shape_ids.contains(shape_iri) || metadata_owned_shapes.contains(shape_iri) {
            return true;
        }
        generated_shape_source(shape_iri).is_some_and(|source| owned_terms.contains(source))
    });

    Ok(shapes)
}

fn generated_shape_source(shape_iri: &str) -> Option<&str> {
    shape_iri
        .strip_suffix("-domain-shape")
        .or_else(|| shape_iri.strip_suffix("-shape"))
}

fn join_codes(codes: &BTreeSet<String>) -> String {
    if codes.is_empty() {
        "<none>".to_owned()
    } else {
        codes.iter().cloned().collect::<Vec<_>>().join(", ")
    }
}

#[path = "exec.tests.rs"]
#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "exec.cq_rationale.tests.rs"]
mod cq_rationale_tests;
