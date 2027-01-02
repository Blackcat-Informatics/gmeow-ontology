// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The graphs competency questions run over.
//!
//! A repository question selects its lane's shared source graph. An external
//! question selects only the declared data and imports. For either selection,
//! apply overlays before computing any closure. Turtle sources are distinct
//! blank scopes in the default logical world. TriG retains its named worlds.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use gmeow_errors::{Diag, Result};
use purrdf::{RdfDataset, SparqlResult};

use crate::dsl::{CompetencyQuestion, ReasoningProfile};
use crate::error::{LogicReasoning, MergedGraph, RdfsClosure, UnexpectedResultForm};
use crate::native_query::{self, merge_preserving_blanks};
use crate::paths;

enum CachedStore<T = Arc<RdfDataset>> {
    Ready(T),
    Failed(Box<str>),
}

impl<T> CachedStore<T> {
    fn capture(result: Result<T>) -> Self {
        match result {
            Ok(store) => Self::Ready(store),
            Err(error) => Self::Failed(error.to_string().into_boxed_str()),
        }
    }
}

// The explicit repository producer is one process. Share each repository-scale
// construction across every declarative spec file in that process instead of rebuilding
// the same graph once per file (or, historically under nextest, once per process).
static MERGED_STORE: OnceLock<CachedStore> = OnceLock::new();
static RDFS_STORE: OnceLock<CachedStore> = OnceLock::new();
static NATIVE_STORE: OnceLock<CachedStore<CompetencyStore>> = OnceLock::new();

/// Build the **asserted** merged ontology dataset (no materialized entailment).
///
/// # Errors
///
/// Hard-fails if a source file fails to read or parse.
pub fn merged_store() -> Result<Arc<RdfDataset>> {
    match MERGED_STORE.get_or_init(|| CachedStore::capture(build_merged_store())) {
        CachedStore::Ready(store) => Ok(Arc::clone(store)),
        CachedStore::Failed(detail) => Err(Diag::of_kind(MergedGraph {
            detail: format!("shared merged ontology construction failed: {detail}"),
        })),
    }
}

fn build_merged_store() -> Result<Arc<RdfDataset>> {
    let raw = native_query::dataset_from_files(&source_files()?).map_err(|e| {
        Diag::of_kind(MergedGraph {
            detail: format!("merging ontology sources: {e}"),
        })
    })?;
    // Competency questions are authored against the OWL/RDFS surface (they filter on
    // `owl:Class` / `owl:ObjectProperty` and walk `rdfs:subClassOf*`), so materialize
    // the complete `owl:`/`rdfs:` projection of the canonical `logic:` merged graph.
    // The projection is dual-write (the canonical `logic:` edges are kept), so a
    // question that queries either surface sees its answer. Doing it here also feeds
    // the projected `rdfs:subClassOf` / `rdfs:domain` edges to the RDFS-closure lane
    // ([`rdfs_closed_store`]), so rdfs2/3/9/11 fire on re-authored subsumption/typing.
    native_query::with_owl_rdfs_projection(&raw)
}

/// Build the merged ontology and return it closed under **RDFS**.
///
/// # Errors
///
/// Hard-fails if the merged dataset cannot be built or the closure fails to reach
/// a fixpoint within the safety bound.
pub fn rdfs_closed_store() -> Result<Arc<RdfDataset>> {
    match RDFS_STORE.get_or_init(|| CachedStore::capture(merged_store().and_then(rdfs_close))) {
        CachedStore::Ready(store) => Ok(Arc::clone(store)),
        CachedStore::Failed(detail) => Err(Diag::of_kind(RdfsClosure {
            detail: format!("shared RDFS closure construction failed: {detail}"),
        })),
    }
}

/// The exact query graph and observed verdict from its selected execution.
#[derive(Clone)]
pub(crate) struct CompetencyStore {
    pub(crate) dataset: Arc<RdfDataset>,
    pub(crate) verdict: &'static str,
    pub(crate) unsupported: Vec<String>,
    pub(crate) gaps: Vec<String>,
}

/// Select the repository graph lazily. An external corpus must never call into
/// the repository graph builders, even when its import list is empty.
pub(crate) fn selected_store(cq: &CompetencyQuestion, slice_dir: &Path) -> Result<CompetencyStore> {
    let Some(data) = &cq.data_file else {
        if cq.external_corpus.is_some() || !cq.import_files.is_empty() {
            return Err(Diag::of_kind(MergedGraph {
                detail: format!("{}: external corpus needs cqDataFile", cq.iri),
            }));
        }
        return match cq.reasoning {
            ReasoningProfile::None => Ok(CompetencyStore::simple(merged_store()?, "asserted")),
            ReasoningProfile::Rdfs => Ok(CompetencyStore::simple(
                rdfs_closed_store()?,
                "rdfs-fixpoint",
            )),
            ReasoningProfile::Native if cq.theory_terms.is_empty() => native_closed_store(),
            ReasoningProfile::Native => theory_closed_store(&cq.theory_terms),
        };
    };
    let mut files = Vec::new();
    let mut sources = Vec::new();
    if cq.external_corpus.is_none() {
        match cq.reasoning {
            ReasoningProfile::Native => {
                files.extend(native_reasoning_source_files(&paths::repo_root()))
            }
            ReasoningProfile::None | ReasoningProfile::Rdfs => sources.push(merged_store()?),
        }
    }
    files.push(slice_dir.join(data));
    files.extend(cq.import_files.iter().map(|file| slice_dir.join(file)));
    for path in files {
        sources.push(native_query::dataset_from_file(&path)?);
    }
    let dataset = if let [only] = sources.as_slice() {
        Arc::clone(only)
    } else {
        native_query::union(&sources.iter().map(AsRef::as_ref).collect::<Vec<_>>())?
    };
    match cq.reasoning {
        ReasoningProfile::None => Ok(CompetencyStore::simple(dataset, "asserted")),
        ReasoningProfile::Rdfs => Ok(CompetencyStore::simple(
            rdfs_close(native_query::with_owl_rdfs_projection(&dataset)?)?,
            "rdfs-fixpoint",
        )),
        ReasoningProfile::Native => native_close(&dataset),
    }
}

impl CompetencyStore {
    pub(crate) fn simple(dataset: Arc<RdfDataset>, verdict: &'static str) -> Self {
        Self {
            dataset,
            verdict,
            unsupported: Vec::new(),
            gaps: Vec::new(),
        }
    }
}

fn native_closed_store() -> Result<CompetencyStore> {
    match NATIVE_STORE.get_or_init(|| CachedStore::capture(build_native_closed_store())) {
        CachedStore::Ready(store) => Ok(store.clone()),
        CachedStore::Failed(detail) => Err(Diag::of_kind(LogicReasoning {
            detail: format!("shared native closure construction failed: {detail}"),
        })),
    }
}

/// Close only the named theory of the native-reasoning sources. The theory's gaps and
/// unsupported constructs come from the same closure, so an exact cell over it refuses
/// exactly when a gap lies inside that theory.
fn theory_closed_store(terms: &std::collections::BTreeSet<String>) -> Result<CompetencyStore> {
    let roots: Vec<String> = terms.iter().cloned().collect();
    let sources =
        native_query::dataset_from_files(&native_reasoning_source_files(&paths::repo_root()))
            .map_err(|e| {
                Diag::of_kind(LogicReasoning {
                    detail: format!("loading the native-reasoning source files: {e}"),
                })
            })?;
    let theory = native_query::select_theory(&sources, &roots)?;
    native_close(&theory)
}

fn build_native_closed_store() -> Result<CompetencyStore> {
    let files = native_reasoning_source_files(&paths::repo_root());
    let store = native_query::dataset_from_files(&files).map_err(|e| {
        Diag::of_kind(LogicReasoning {
            detail: format!("loading the native-reasoning source files: {e}"),
        })
    })?;
    native_close(&store)
}

fn native_close(store: &Arc<RdfDataset>) -> Result<CompetencyStore> {
    // The compiler and reasoner consume the same world-preserving dataset.
    let (program, diagnostics) =
        gmeow_logic_compile::frontend::parse_logic_dataset(store.as_ref(), None)
            .map_err(|error| error.with_context("compile selected native-reasoning sources"))?;
    // The front-end is fail-soft (a malformed cell becomes a WARNING and is skipped), but a
    // Severity::Error diagnostic is a hard, non-recoverable fault — refuse to reason over a
    // program the compiler flagged as erroneous rather than silently under-reasoning.
    let errors: Vec<String> = diagnostics
        .iter()
        .filter(|d| d.severity == gmeow_logic_compile::frontend::Severity::Error)
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect();
    if !errors.is_empty() {
        return Err(Diag::of_kind(LogicReasoning {
            detail: format!(
                "the native-reasoning sources did not compile to a clean logic program ({} error diagnostic(s)): {}",
                errors.len(),
                errors.join("; ")
            ),
        }));
    }
    let input = world_scoped(store)?;
    let domains = input
        .source_contexts()
        .values()
        .map(|graph| {
            gmeow_logic::reason::SelectedLogicalWorld::new(
                gmeow_logic::reason::LogicalGraph::from_graph(graph.clone()),
                gmeow_logic::reason::DomainProfile::NonemptyObjectDomainV1,
                "gmeow.slicetest.competency-theory.v2".to_owned(),
                *input.ingress_contract(),
            )
        })
        .collect::<Result<Vec<_>>>()?;
    let domains = gmeow_logic::reason::SelectedDomains::new(domains)?;
    let result = gmeow_logic::reason::reason_program(&program, input, &domains).map_err(|e| {
        Diag::of_kind(LogicReasoning {
            detail: format!("native logic reasoning over the native-reasoning sources: {e}"),
        })
    })?;
    let verdict = result.native_verdict()?;
    let closure = gmeow_logic::reason::native_closure_to_dataset(&result)?;
    // Goal receipts are terminal observations, excluded from inference. Select
    // their canonical RDF projection only after reasoning has completed.
    let goals = if result.native_execution()?.goal_assessments.is_empty() {
        None
    } else {
        Some(gmeow_logic::result_rdf::project_reasoning_dataset(&result)?.0)
    };
    let mut readers = vec![store.as_ref(), closure.as_ref()];
    readers.extend(goals.as_deref());
    let mut gaps: Vec<_> = verdict.gaps.iter().map(|gap| gap.code.clone()).collect();
    gaps.extend(
        diagnostics
            .iter()
            .filter(|entry| entry.severity == gmeow_logic_compile::frontend::Severity::Warning)
            .map(|entry| {
                format!(
                    "compiler:{}:{}: {}",
                    entry.code,
                    entry.subject.as_deref().unwrap_or("dataset"),
                    entry.message
                )
            }),
    );
    gaps.extend(
        verdict
            .coverage
            .present
            .iter()
            .filter(|entry| !verdict.coverage.decided.contains(entry))
            .map(|entry| format!("undecided:{entry}")),
    );
    if !matches!(
        result.native_execution()?.status,
        gmeow_logic::reason::refute::NativeClosureStatus::Completed
    ) {
        gaps.push("native-closure-incomplete".to_owned());
    }
    let mut unsupported = verdict.coverage.unsupported.clone();
    unsupported.extend(result.preservation.unsupported_constructs.iter().cloned());
    unsupported.sort();
    unsupported.dedup();
    gaps.sort();
    gaps.dedup();
    Ok(CompetencyStore {
        // Inferred rows alone omit asserted blank subjects and RDF 1.2
        // reifiers. The closure shares the input's blank scope.
        dataset: native_query::with_owl_rdfs_projection(&native_query::merge_preserving_blanks(
            &readers,
        )?)?,
        verdict: if verdict.consistent && (!unsupported.is_empty() || !gaps.is_empty()) {
            "undetermined"
        } else {
            verdict.information_state().wire()
        },
        unsupported,
        gaps,
    })
}

/// Preserve every selected source context, including empty declared worlds,
/// reifier and annotation sidecars, and scoped blank identities.
fn world_scoped(dataset: &RdfDataset) -> Result<gmeow_logic::reason::PreparedReasoningInput> {
    gmeow_logic::reason::prepare_reasoning_input(dataset)
}

#[cfg(test)]
#[path = "stores_world_routing_tests.rs"]
mod world_routing_tests;

/// The four authored algebra-law example files — the `math:` component of
/// [`native_reasoning_source_files`]. Each carries one of the four `math:` laws as a real
/// logic:Formula AST plus its pre-reified operation-table witness EDB.
///
/// `algebra-axioms.ttl` (associativity), `algebra-homomorphisms.ttl` (the determinant
/// homomorphism), `e8-symmetry.ttl` (the E8 group action), and `homomorphic-encryption.ttl`
/// (the homomorphic-encryption law).
fn algebra_law_files(root: &Path) -> Vec<PathBuf> {
    let examples = root
        .join("slices")
        .join("grounding")
        .join("math")
        .join("examples");
    [
        "algebra-axioms.ttl",
        "algebra-homomorphisms.ttl",
        "e8-symmetry.ttl",
        "homomorphic-encryption.ttl",
    ]
    .iter()
    .map(|f| examples.join(f))
    .collect()
}

/// The `gmeow:reasoningLogic` source-set, extended (per the module-doc "a future
/// question extends the source set here" note) with the GMN security-ring lattice's
/// `logic:Rule` derivation: `gmeow:ruleGmnRingWithinDerive` /
/// `gmeow:ruleGmnRingCompartmentGap`, authored directly in the lang slice's module —
/// the same canonical-TBox location `logic:ruleProjectIsAwareOf` uses (logic/module.ttl)
/// — plus their EDB witness, the default-preset and NATO ring individuals' authored
/// `gmeow:gmnRingLevel` / `gmeow:gmnRingCompartment` coordinates. The whole lang module
/// is ~3k triples (small relative to the ~37k-quad full-ontology closure this lane
/// avoids), so it stays within the per-test time budget.
pub(crate) fn native_reasoning_source_files(root: &Path) -> Vec<PathBuf> {
    let mut files = algebra_law_files(root);
    files.push(
        root.join("slices")
            .join("grounding")
            .join("lang")
            .join("module.ttl"),
    );
    // The chain/cochain square-zero laws (math:boundarySquareZeroLaw /
    // math:coboundarySquareZeroLaw) are canonical `logic:Formula`s in the math module,
    // referenced by `math:definingLaw`; their live-entailment witness EDB (the pre-authored
    // triangle diamond relations) lives in `examples/chain-complex.ttl`. Both are added so
    // the boundary/coboundary-square-zero competency questions fire the real law and read
    // back the derived math:cancellingPairRel / math:coCancellingPairRel — exactly as the
    // algebra laws fire from their example files.
    let math = root.join("slices/grounding/math");
    files.push(math.join("module.ttl"));
    files.push(math.join("examples").join("chain-complex.ttl"));
    files
}

/// The reasoned source-set: `ontology/gmeow.ttl` followed by every slice module,
/// imports excluded — identical to `iter_source_files(include_imports=False)`.
fn source_files() -> Result<Vec<PathBuf>> {
    // The ontology root is REQUIRED — silently filtering it out would build a
    // partial merged graph against which competency questions could falsely pass.
    let root = paths::repo_root().join("ontology/gmeow.ttl");
    if !root.is_file() {
        return Err(Diag::of_kind(MergedGraph {
            detail: format!(
                "missing required ontology root {} — refusing to build a partial merged graph",
                root.display()
            ),
        }));
    }
    let mut files = vec![root];
    files.extend(module_files()?);
    Ok(files)
}

/// Every `slices/<group>/<name>/module.ttl`, in sorted (deterministic) order.
fn module_files() -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for group in sorted_subdirs(&paths::slices_root())? {
        for slice in sorted_subdirs(&group)? {
            let module = slice.join("module.ttl");
            if module.is_file() {
                out.push(module);
            }
        }
    }
    Ok(out)
}

fn sorted_subdirs(dir: &std::path::Path) -> Result<Vec<PathBuf>> {
    // Propagate per-entry read errors rather than `filter_map(Result::ok)`: an
    // unreadable entry must surface, not silently shrink the discovered slice set.
    let mut dirs: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| {
        Diag::of_kind(MergedGraph {
            detail: format!("read_dir {}: {e}", dir.display()),
        })
    })? {
        let entry = entry.map_err(|e| {
            Diag::of_kind(MergedGraph {
                detail: format!("read_dir entry under {}: {e}", dir.display()),
            })
        })?;
        let path = entry.path();
        if path.is_dir() {
            dirs.push(path);
        }
    }
    dirs.sort();
    Ok(dirs)
}

// ── RDFS closure ────────────────────────────────────────────────────────────────

/// A generous bound on closure rounds; RDFS converges in a handful (the depth of
/// the subclass/subproperty hierarchy). Hitting it signals a bug, not slow data.
const MAX_ROUNDS: usize = 64;

/// The RDFS entailment rules as SPARQL `CONSTRUCT` queries (the type/subsumption
/// subset that matters to competency questions). Iterated to fixpoint.
const RDFS_RULES: &[&str] = &[
    // rdfs9: type propagation up the class hierarchy.
    "PREFIX rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#>
     PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#>
     CONSTRUCT { ?s rdf:type ?d } WHERE { ?s rdf:type ?c . ?c rdfs:subClassOf ?d }",
    // rdfs11: subclass transitivity.
    "PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#>
     CONSTRUCT { ?c rdfs:subClassOf ?e } WHERE { ?c rdfs:subClassOf ?d . ?d rdfs:subClassOf ?e }",
    // rdfs5: subproperty transitivity.
    "PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#>
     CONSTRUCT { ?p rdfs:subPropertyOf ?r } WHERE { ?p rdfs:subPropertyOf ?q . ?q rdfs:subPropertyOf ?r }",
    // rdfs7: property propagation along subPropertyOf.
    "PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#>
     CONSTRUCT { ?s ?q ?o } WHERE { ?s ?p ?o . ?p rdfs:subPropertyOf ?q }",
    // rdfs2: domain typing.
    "PREFIX rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#>
     PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#>
     CONSTRUCT { ?s rdf:type ?c } WHERE { ?p rdfs:domain ?c . ?s ?p ?o }",
    // rdfs3: range typing.
    "PREFIX rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#>
     PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#>
     CONSTRUCT { ?o rdf:type ?c } WHERE { ?p rdfs:range ?c . ?s ?p ?o }",
];

/// Close `dataset` under [`RDFS_RULES`] to fixpoint, returning the closed dataset.
///
/// Each round materializes every rule's CONSTRUCT over the current dataset and merges
/// the derived graphs back into it via [`merge_preserving_blanks`] — which, unlike
/// `RdfDataset::union`, does NOT re-scope blank nodes, so a re-derived quad over a
/// blank-bearing subject dedups against its prior copy rather than minting a fresh
/// blank every round (the property the count-stable fixpoint depends on). Fixpoint is
/// reached when a round adds no new quads.
fn rdfs_close(mut dataset: Arc<RdfDataset>) -> Result<Arc<RdfDataset>> {
    for _ in 0..MAX_ROUNDS {
        let before = dataset.quad_count();
        // Materialize every rule's CONSTRUCT graph, then merge them all (plus the
        // base) into one re-frozen dataset, preserving blank identity so identical
        // derived quads collapse and the count is stable at fixpoint.
        let mut round = Vec::with_capacity(RDFS_RULES.len());
        for rule in RDFS_RULES {
            round.push(construct(&dataset, rule)?);
        }
        let refs: Vec<&RdfDataset> = std::iter::once(dataset.as_ref())
            .chain(round.iter().map(AsRef::as_ref))
            .collect();
        dataset = merge_preserving_blanks(&refs)?;
        if dataset.quad_count() == before {
            return Ok(dataset);
        }
    }
    Err(Diag::of_kind(RdfsClosure {
        detail: format!("RDFS closure did not reach a fixpoint within {MAX_ROUNDS} rounds"),
    }))
}

/// Run a CONSTRUCT query and return its derived graph as a frozen dataset.
fn construct(dataset: &Arc<RdfDataset>, query: &str) -> Result<purrdf::backend::DatasetHandle> {
    match native_query::query(dataset, query).map_err(|e| {
        Diag::of_kind(RdfsClosure {
            detail: format!("RDFS rule error: {e}"),
        })
    })? {
        SparqlResult::Graph(graph) => Ok(graph),
        SparqlResult::Solutions { .. } | SparqlResult::Boolean(_) => {
            Err(Diag::of_kind(UnexpectedResultForm {
                detail: "RDFS rule must be a CONSTRUCT".to_owned(),
            }))
        }
    }
}

#[path = "stores.tests.rs"]
#[cfg(test)]
mod tests;
