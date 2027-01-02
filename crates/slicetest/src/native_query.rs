// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The oxigraph-free native SPARQL substrate for the slice-test harness.
//!
//! Every store the harness ran over was an oxigraph in-memory `Store` queried via
//! `SparqlEvaluator`; this module replaces both with the native stack:
//!
//! * the data graph is a frozen [`Arc<RdfDataset>`](RdfDataset), built by parsing
//!   each Turtle or TriG source through the canonical native codec
//!   (`purrdf::parse_dataset`) and `RdfDataset::union`-ing them into one — the
//!   same merge `gmeow_validate::store::build_store` did, but in the IR, never an
//!   oxigraph `Store`;
//! * queries run through [`NativeSparqlEngine`] (`purrdf::sparql`), the single
//!   required impl of the `purrdf` `SparqlEngine` seam;
//! * result terms are dataset-independent [`TermValue`]s, rendered to a canonical
//!   N-Triples lexical form so a competency question's expected rows compare on the
//!   SAME string both sides.
//!
//! Turtle contributes to the default graph. An external TriG dataset
//! preserves the named worlds used by explicit attributed goal requests.

use std::path::PathBuf;
use std::sync::Arc;

use gmeow_errors::{Diag, Result};
use gmeow_select_rows::{SelectColumns, SelectFoldError, fold_select_rows};
use purrdf::ir::RdfDatasetBuilder;
use purrdf::parse_dataset;
use purrdf::sparql::NativeSparqlEngine;
use purrdf::{RdfDataset, RdfTerm, SparqlEngine, SparqlRequest, SparqlResult, TermValue};
use sha2::{Digest, Sha256};

use crate::error::{DatasetRead, SparqlEval, UnexpectedResultForm};

#[cfg(test)]
#[path = "native_query.projection_fixtures.tests.rs"]
mod projection_fixtures_tests;

struct ParsedFile {
    digest: [u8; 32],
    dataset: Arc<RdfDataset>,
}

/// One parse per unchanged file content. Every lookup reads the selected source
/// before checking its digest, so a changed, malformed or deleted source cannot
/// retain stale success. The frozen dataset remains shared across unchanged reads.
static PARSE_CACHE: std::sync::LazyLock<
    std::sync::Mutex<std::collections::BTreeMap<std::path::PathBuf, ParsedFile>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::BTreeMap::new()));

/// Parse one Turtle or TriG file into a frozen dataset (the native codec, lenient on the
/// private-use `@x-gmeow-*` language tags, exactly as `gmeow_validate`'s `parse_file`).
/// Unchanged content reuses its frozen parse (see [`PARSE_CACHE`]).
///
/// # Errors
/// Hard-fails if the file cannot be read or parsed.
pub fn dataset_from_file(path: &std::path::Path) -> Result<Arc<RdfDataset>> {
    let key = path.to_path_buf();
    let bytes = std::fs::read(path).map_err(|e| {
        Diag::of_kind(DatasetRead {
            detail: format!("read {}: {e}", path.display()),
        })
    })?;
    let digest = Sha256::digest(&bytes).into();
    if let Some(parsed) = PARSE_CACHE.lock().expect("parse cache mutex").get(&key)
        && parsed.digest == digest
    {
        return Ok(Arc::clone(&parsed.dataset));
    }
    let media = if path
        .extension()
        .is_some_and(|extension| extension == "trig")
    {
        "application/trig"
    } else {
        "text/turtle"
    };
    let ds = parse_dataset(&bytes, media, None).map_err(|e| {
        Diag::of_kind(DatasetRead {
            detail: format!("parse {}: {e}", path.display()),
        })
    })?;
    PARSE_CACHE.lock().expect("parse cache mutex").insert(
        key,
        ParsedFile {
            digest,
            dataset: Arc::clone(&ds),
        },
    );
    Ok(ds)
}

/// Build one merged dataset from a set of Turtle sources by parsing each and unioning
/// them — the IR-native twin of `gmeow_validate::store::build_store`.
///
/// # Errors
/// Hard-fails if any file fails to read or parse.
pub fn dataset_from_files(paths: &[PathBuf]) -> Result<Arc<RdfDataset>> {
    let parsed: Vec<Arc<RdfDataset>> = paths
        .iter()
        .map(|p| dataset_from_file(p))
        .collect::<Result<_>>()?;
    let refs: Vec<&RdfDataset> = parsed.iter().map(AsRef::as_ref).collect();
    union(&refs)
}

/// Union a set of frozen datasets into one (blank scopes are standardized apart by
/// `RdfDataset::union`). An empty input yields an empty dataset.
///
/// # Errors
/// Returns the native diagnostic if union construction fails.
pub fn union(datasets: &[&RdfDataset]) -> Result<Arc<RdfDataset>> {
    Ok(Arc::new(RdfDataset::union(datasets)?))
}

/// Materialize the shared canonical-axiom OWL/RDFS reader view.
///
/// # Errors
/// Returns the original storage failure if projection construction fails.
pub fn with_owl_rdfs_projection(dataset: &Arc<RdfDataset>) -> Result<Arc<RdfDataset>> {
    gmeow_logic_compile::projections::reader_view::with_owl_rdfs_projection(dataset)
}

/// Merge frozen datasets into one **preserving blank-node identity** across inputs.
///
/// Unlike [`union`] (which standardizes every input's blanks APART under a fresh
/// merge scope), this folds each dataset's already-scope-qualified owned terms into a
/// single builder at the default scope. A blank that appears in several inputs with
/// the same scope-qualified label therefore stays ONE node, and identical quads dedup
/// — the property the RDFS fixpoint depends on (re-deriving an existing quad must NOT
/// mint a fresh blank each round, which `union`'s re-scoping does, defeating
/// termination). The inputs here are all derived FROM one base dataset (its blanks
/// share a scope), so their qualified labels coincide and identity is preserved.
///
/// # Errors
/// Returns the first native insertion or freeze diagnostic.
pub fn merge_preserving_blanks(datasets: &[&RdfDataset]) -> Result<Arc<RdfDataset>> {
    let mut builder = RdfDatasetBuilder::new();
    for ds in datasets {
        for graph in ds.owned_named_graphs() {
            let id = builder.intern_owned_term(&graph)?;
            builder.declare_named_graph(id)?;
        }
        for quad in ds.owned_quads() {
            builder.push_owned_quad(&quad)?;
        }
        for reifier in ds.owned_reifiers() {
            builder.push_owned_reifier(&reifier)?;
        }
        for annotation in ds.owned_annotations() {
            builder.push_owned_annotation(&annotation)?;
        }
    }
    builder.freeze().map_err(Diag::from)
}

/// Select a named theory: the statements whose subjects are the `roots` IRIs, closed over
/// the blank nodes and triple-term components they reach, and over the IRIs they reach
/// that are typed `logic:Formula` (named sub-formulas of a law). Reifier and annotation
/// records follow the reifier they are about. Other reached IRIs are not expanded, so a
/// theory names its individuals and laws and nothing more.
///
/// Fails closed when a root IRI is the subject of no statement in `dataset`: a theory that
/// names an absent term would otherwise be exact over an empty answer.
///
/// # Errors
/// Returns `DatasetRead` for an absent root and the native diagnostic for a failed build.
pub fn select_theory(dataset: &RdfDataset, roots: &[String]) -> Result<Arc<RdfDataset>> {
    use std::collections::{BTreeSet, HashMap};

    /// Identity key of a term that can be a subject: IRIs and blank nodes only.
    fn key(term: &RdfTerm) -> Option<String> {
        match term {
            RdfTerm::Iri(iri) => Some(format!("I{iri}")),
            RdfTerm::BlankNode(label) => Some(format!("B{label}")),
            RdfTerm::Literal(_) | RdfTerm::Triple(_) => None,
        }
    }
    /// The subject keys a term contributes once its statement is selected: the keys of its
    /// IRI and blank components, descending into triple terms.
    fn component_keys(term: &RdfTerm, out: &mut Vec<String>) {
        match term {
            RdfTerm::BlankNode(label) => out.push(format!("B{label}")),
            RdfTerm::Iri(iri) => out.push(format!("I{iri}")),
            RdfTerm::Triple(triple) => {
                component_keys(&triple.subject, out);
                component_keys(&triple.object, out);
            }
            RdfTerm::Literal(_) => {}
        }
    }
    const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
    const LOGIC_FORMULA: &str = "https://blackcatinformatics.ca/logic/Formula";

    // One pass indexes each statement under its subject, with the keys it reaches, and
    // records which IRIs are formulas.
    let mut formula_iris: BTreeSet<String> = BTreeSet::new();
    let mut quads_by_subject: HashMap<String, Vec<(usize, Vec<String>)>> = HashMap::new();
    for (index, quad) in dataset.owned_quads().enumerate() {
        if quad.predicate == RDF_TYPE
            && matches!(&quad.object, RdfTerm::Iri(class) if class == LOGIC_FORMULA)
            && let Some(subject) = key(&quad.subject)
        {
            formula_iris.insert(subject);
        }
        if let Some(subject) = key(&quad.subject) {
            let mut reached = Vec::new();
            component_keys(&quad.object, &mut reached);
            quads_by_subject
                .entry(subject)
                .or_default()
                .push((index, reached));
        }
    }
    let mut reifiers_by_subject: HashMap<String, Vec<(usize, Vec<String>)>> = HashMap::new();
    for (index, reifier) in dataset.owned_reifiers().enumerate() {
        if let Some(subject) = key(&reifier.reifier) {
            let mut reached = Vec::new();
            component_keys(&reifier.statement.subject, &mut reached);
            component_keys(&reifier.statement.object, &mut reached);
            reifiers_by_subject
                .entry(subject)
                .or_default()
                .push((index, reached));
        }
    }

    // Every reached blank node is followed: a rule head's reifier has a reifier record and
    // no quad. A reached IRI is followed only when it is typed `logic:Formula`.
    let follow = |k: &String| k.starts_with('B') || formula_iris.contains(k);
    let mut queue: Vec<String> = Vec::new();
    for root in roots {
        let k = format!("I{root}");
        if !quads_by_subject.contains_key(&k) {
            return Err(Diag::of_kind(DatasetRead {
                detail: format!(
                    "theory term <{root}> is the subject of no statement in the sources"
                ),
            }));
        }
        queue.push(k);
    }

    // A selected subject admits its statements; the blank keys they reach are selected in
    // turn. A term reached only through an excluded statement never enters the theory.
    let mut selected: BTreeSet<String> = BTreeSet::new();
    let mut quads: BTreeSet<usize> = BTreeSet::new();
    let mut reifiers: BTreeSet<usize> = BTreeSet::new();
    while let Some(k) = queue.pop() {
        if !selected.insert(k.clone()) {
            continue;
        }
        for (index, reached) in quads_by_subject.get(&k).into_iter().flatten() {
            quads.insert(*index);
            queue.extend(reached.iter().filter(|k| follow(k)).cloned());
        }
        for (index, reached) in reifiers_by_subject.get(&k).into_iter().flatten() {
            reifiers.insert(*index);
            queue.extend(reached.iter().filter(|k| follow(k)).cloned());
        }
    }

    let mut builder = RdfDatasetBuilder::new();
    for (index, quad) in dataset.owned_quads().enumerate() {
        if quads.contains(&index) {
            builder.push_owned_quad(&quad)?;
        }
    }
    for (index, reifier) in dataset.owned_reifiers().enumerate() {
        if reifiers.contains(&index) {
            builder.push_owned_reifier(&reifier)?;
        }
    }
    for annotation in dataset.owned_annotations() {
        if key(&annotation.reifier).is_some_and(|k| selected.contains(&k)) {
            builder.push_owned_annotation(&annotation)?;
        }
    }
    builder.freeze().map_err(Diag::from)
}

/// Parse inline Turtle into a frozen dataset (the native codec).
///
/// # Errors
/// Hard-fails if the Turtle fails to parse.
pub fn dataset_from_turtle(ttl: &str) -> Result<Arc<RdfDataset>> {
    parse_dataset(ttl.as_bytes(), "text/turtle", None).map_err(|e| {
        Diag::of_kind(DatasetRead {
            detail: format!("parse turtle: {e}"),
        })
    })
}

/// Run a SPARQL query over `dataset`, returning the native result.
///
/// # Errors
/// Hard-fails on a parse or evaluation error (carrying the diagnostic message).
pub fn query(dataset: &Arc<RdfDataset>, sparql: &str) -> Result<SparqlResult> {
    let engine = NativeSparqlEngine::new();
    engine
        .query(
            dataset,
            SparqlRequest {
                query: sparql,
                base_iri: None,
                substitutions: &[],
            },
        )
        .map_err(|e| {
            Diag::of_kind(SparqlEval {
                detail: e.to_string(),
            })
        })
}

/// Run a SELECT query and hand each solution row to `each` as the native cursor yields it,
/// hard-failing if the query is not a SELECT. `each` may already have run for earlier rows
/// when a later row or the settlement fails, so a caller keeps nothing it folded on `Err`.
///
/// # Errors
/// Hard-fails on a parse/eval error, if the form is not SELECT, or with `each`'s own error.
pub fn select_each(
    dataset: &Arc<RdfDataset>,
    sparql: &str,
    mut each: impl FnMut(&SelectColumns, &[Option<TermValue>]) -> Result<()>,
) -> Result<()> {
    let engine = NativeSparqlEngine::new();
    let eval = |e: String| Diag::of_kind(SparqlEval { detail: e });
    let prepared = engine
        .prepare_query(sparql, None)
        .map_err(|e| eval(e.to_string()))?;
    fold_select_rows(
        &engine,
        dataset,
        &prepared,
        &[],
        &[],
        (),
        |(), columns, cells| each(columns, cells),
    )
    .map_err(|error| match error {
        SelectFoldError::Step(diag) => diag,
        SelectFoldError::Open(_) => Diag::of_kind(UnexpectedResultForm {
            detail: "query must be a SELECT".to_owned(),
        }),
        other => eval(other.to_string()),
    })
}

/// Render a [`TermValue`] to a canonical N-Triples lexical form. Used on BOTH the
/// actual binding and the expected cell value so a competency row compares on the
/// same string regardless of binding/iteration order.
#[must_use]
pub fn render_term(term: &TermValue) -> String {
    match term {
        TermValue::Iri(iri) => format!("<{iri}>"),
        TermValue::Blank { label, .. } => format!("_:{label}"),
        TermValue::Literal {
            lexical_form,
            datatype,
            language,
            ..
        } => {
            let escaped = escape_literal(lexical_form);
            match language {
                Some(lang) => format!("\"{escaped}\"@{lang}"),
                None => format!("\"{escaped}\"^^<{datatype}>"),
            }
        }
        TermValue::Triple { s, p, o } => {
            format!(
                "<< {} {} {} >>",
                render_term(s),
                render_term(p),
                render_term(o)
            )
        }
    }
}

/// Escape a literal lexical form for the N-Triples quoted-string rendering used by
/// [`render_term`].
fn escape_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}
