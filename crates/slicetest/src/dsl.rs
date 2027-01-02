// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Load a slice-resident test-DSL spec file and introspect its cells.
//!
//! A `tests/*.ttl` spec is itself ontology data in the `gmeow:` test-DSL
//! vocabulary (`dsl/tests/vocabulary.ttl`). Rather than keep a hand-written
//! deserializer in lockstep with that vocabulary, the harness loads each spec
//! into a native [`RdfDataset`] (the canonical codec, lenient parsing, the same
//! primitive the validation path uses) and SPARQL-introspects the three cell types
//! into typed Rust structs. The nested `ExpectedRow -> rowCell -> ExpectedCell`
//! shape of a SELECT competency question is pulled out declaratively in one join
//! and grouped in Rust.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use gmeow_errors::{Diag, Result};
use gmeow_logic_compile::result_shape::{
    ColumnBinding, ColumnKind, ResultColumn, ResultShape, RowCardinality, TermKind,
};
use purrdf::{RdfDataset, TermValue};

use crate::error::{ResultShapeParse, SparqlEval, SpecCell, SpecLoad, TypedBinding};
use crate::native_query::{self, render_term};

/// The GMEOW namespace; the test-DSL terms live directly under it.
pub const NS: &str = "https://blackcatinformatics.ca/gmeow/";

/// The `logic:` namespace; the result-shape terms live directly under it.
pub use gmeow_ns::LOGIC_NS;

/// The three cell collections parsed out of one `tests/*.ttl` spec file.
#[derive(Debug, Clone, Default)]
pub struct SpecFile {
    pub competency: Vec<CompetencyQuestion>,
    pub structural: Vec<StructuralAssertion>,
    pub conformance: Vec<ExampleConformance>,
}

/// A `gmeow:CompetencyQuestion` cell.
#[derive(Debug, Clone, PartialEq)]
pub struct CompetencyQuestion {
    pub iri: String,
    /// Inline `gmeow:cqQuery` (mutually exclusive with `query_file`).
    pub query_inline: Option<String>,
    /// `gmeow:cqQueryFile` — REPO-ROOT-relative path to a `.rq` file.
    pub query_file: Option<String>,
    /// `gmeow:cqProject` — REPO-ROOT-relative path to a CONSTRUCT `.rq` file that
    /// MATERIALIZES a computed projection over the overlaid canon BEFORE the cqQuery
    /// runs. The harness runs the CONSTRUCT and unions its triples into the dataset
    /// the question is answered against, so a projection-agreement question compares
    /// the flat shortcut against a materialized collapse of the canon rather than a
    /// second hand-asserted copy of the same IRI (defeating the circular gate).
    pub project_query_file: Option<String>,
    /// `gmeow:cqExpectAsk` — expected ASK boolean (ASK questions only).
    pub expect_ask: Option<bool>,
    /// `gmeow:cqExpectRowCount` — coarse expected SELECT row count.
    pub expect_row_count: Option<u64>,
    /// `gmeow:cqExactRows` — whether the enumerated rows are the COMPLETE set.
    pub exact_rows: bool,
    /// `gmeow:cqExpectRow` — enumerated expected SELECT rows.
    pub expected_rows: Vec<ExpectedRow>,
    /// `gmeow:cqReasoning` — the entailment lane (defaults to [`ReasoningProfile::None`]).
    pub reasoning: ReasoningProfile,
    /// Slice-relative Turtle or TriG dataset admitted before computing the selected closure.
    pub data_file: Option<String>,
    /// A named external corpus selects only its required data file and explicit imports.
    pub external_corpus: Option<String>,
    /// Mandatory, slice-relative Turtle inputs of an external corpus, in stable order.
    pub import_files: BTreeSet<String>,
    /// `gmeow:cqTheoryTerm` — the named theory the native lane reasons over: the IRIs whose
    /// statements, with the blank nodes they reach, form the theory. Empty means the whole
    /// native-reasoning source set. A non-empty theory is the cell's complete premise set.
    pub theory_terms: BTreeSet<String>,
    /// `gmeow:cqResultShape` — the typed [`ResultShape`] the SELECT result is
    /// contracted to (the OUTPUT contract). The actual bindings are validated
    /// against it after execution.
    pub result_shape: Option<ResultShape>,
    /// `gmeow:cqInputShape` — the typed [`ResultShape`] the question's input is
    /// expected to satisfy (the INPUT contract), checked before execution against
    /// the upstream producer named by `gmeow:cqConsumes`.
    pub input_shape: Option<ResultShape>,
    /// `gmeow:cqConsumes` — the IRI of the upstream [`CompetencyQuestion`] whose
    /// declared output (`gmeow:cqResultShape`) must satisfy this question's
    /// `gmeow:cqInputShape` before execution (composition pre-check).
    pub consumes: Option<String>,
    /// All coexisting rationale literals, sorted by complete RDF term identity.
    pub rationales: Vec<purrdf::RdfLiteral>,
}

/// One enumerated SELECT result row (`gmeow:ExpectedRow`).
#[derive(Debug, Clone, PartialEq)]
pub struct ExpectedRow {
    /// One cell per projected variable.
    pub cells: Vec<ExpectedCell>,
}

/// One variable-to-value binding within an [`ExpectedRow`] (`gmeow:ExpectedCell`).
#[derive(Debug, Clone, PartialEq)]
pub struct ExpectedCell {
    /// The SPARQL variable name, WITHOUT the leading `?`.
    pub var: String,
    /// The expected bound value — an IRI (`gmeow:cellValueIri`) or a literal
    /// (`gmeow:cellValueLiteral`), kept as a native [`TermValue`] so it compares
    /// directly (via [`render_term`]) against a query solution binding.
    pub value: TermValue,
}

/// A `gmeow:StructuralAssertion` cell.
#[derive(Debug, Clone)]
pub struct StructuralAssertion {
    pub iri: String,
    pub polarity: Polarity,
    /// `gmeow:saPattern` — a SPARQL ASK (mutually exclusive with `shape`).
    pub pattern: Option<String>,
    /// `gmeow:saShape` — an `sh:NodeShape` IRI (mutually exclusive with `pattern`).
    pub shape: Option<String>,
    /// `gmeow:saScope` — defaults to [`Scope::ModuleAndExamples`] when omitted.
    pub scope: Scope,
    /// `gmeow:saFailWitness` — OPTIONAL SLICE-relative fixture whose triples SUPPLY
    /// the banned pattern, so the assertion has demonstrable teeth. When present, the
    /// harness runs the assertion's `pattern` a SECOND time over module ∪ fixture and
    /// requires the polarity to be VIOLATED there (a `mustNot` ban must now HOLD; a
    /// `must` ban must now FAIL). A fixture that does not trip the ban is a hard fail —
    /// it proves the ban is vacuous. This is how a `scopeModule` ban (an ASK over the
    /// slice's own module, which by construction never carries the banned triple) gets
    /// a fail-witness: the fixture injects the violation the real module must never hold.
    pub fail_witness: Option<String>,
    /// All coexisting rationale literals, sorted by complete RDF term identity.
    pub rationales: Vec<purrdf::RdfLiteral>,
}

/// A `gmeow:ExampleConformance` cell.
#[derive(Debug, Clone)]
pub struct ExampleConformance {
    pub iri: String,
    /// `gmeow:exampleFile` — SLICE-relative path to the example/counter-example.
    pub file: String,
    pub outcome: Outcome,
    /// `gmeow:expectedViolationCode` — the `shacl.<LocalName>` code (violates only).
    pub violation_code: Option<String>,
    /// `gmeow:expectedSourceShape` — OPTIONAL (violates cells only). The SHACL
    /// shape IRI the matching finding must originate from, either directly or
    /// through a property shape with that unique owner. Every
    /// `logic:Constraint` projects to the SAME generic finding component
    /// (`shacl.SPARQLConstraintComponent`), so the component code alone cannot
    /// prove the SPECIFIC named rule fired. When present, the harness additionally
    /// requires the finding that matched `expectedViolationCode` to carry this
    /// source identity. Namespace suffixes and ambiguous property ownership never
    /// satisfy a pin. Without a pin the cell checks its declared component code.
    pub expected_source_shape: Option<String>,
    /// `gmeow:expectedFailureClass` — OPTIONAL (violates cells only). The semantic
    /// `math:<Class>` (or other slice-owned) failure-class IRI the counter-example is
    /// expected to raise, and ISOLATION at the class level: when set, the harness
    /// additionally requires that EVERY finding produced across BOTH channels (native
    /// SHACL violations, resolved to a class through the generated shape's own
    /// `gmeow:enforcesFailureClass` annotation, AND native Rust findings such as
    /// [`gmeow_logic::math_expression::check_math_expression_findings`], resolved by the
    /// `math:<Class>:` message-token convention) names THIS class — never a bare
    /// component-code match that a same-coded but semantically different finding could
    /// also satisfy. This is strictly stronger than `expectedSourceShape` (which pins one
    /// derived shape but does not exclude an UNRELATED extra finding from firing
    /// alongside it) and is the only mechanism that reaches native (non-SHACL) failure
    /// classes at all.
    pub expected_failure_class: Option<String>,

    /// `gmeow:expectedSoleFinding` — OPTIONAL (violates cells only). The
    /// EXHAUSTIVENESS half, which neither of the two fields above can express: they
    /// pin that a particular law DID fire, and the harness's violates branch asks
    /// only that SOME finding match, so a rationale claiming the fixture isolates
    /// one defect is unfalsifiable while this is absent. When `Some(true)`, EVERY
    /// violation-severity result must originate from `expected_source_shape` —
    /// several rows of the SAME law still conform, one finding from another law is a
    /// hard failure. Absent → unchanged behaviour, so no cell that omits it is
    /// affected.
    ///
    /// `expected_source_shape` is REQUIRED whenever this is `Some(true)`: soleness is
    /// a claim about WHICH law is the only one, and an unnamed law cannot carry it.
    /// A `Some(true)` with no pinned shape is a cell-configuration HARD FAIL in
    /// [`crate::exec`], and `shapes/test-dsl-shapes.ttl` rejects the same pairing
    /// declaratively.
    pub expected_sole_finding: Option<bool>,
    /// All coexisting rationale literals, sorted by complete RDF term identity.
    pub rationales: Vec<purrdf::RdfLiteral>,
}

/// `gmeow:saPolarity` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polarity {
    Must,
    MustNot,
}

/// `gmeow:saScope` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Module,
    ModuleAndExamples,
}

/// `gmeow:expectedOutcome` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Conforms,
    Violates,
}

/// `gmeow:cqReasoning` value — the entailment lane a competency question runs under.
///
/// Three lanes: [`None`](ReasoningProfile::None) (asserted graph, SPARQL property paths),
/// [`Rdfs`](ReasoningProfile::Rdfs) (RDFS closure), and [`Native`](ReasoningProfile::Native)
/// (the full native `logic:` reasoner — the lane the n-ary `math:` algebra laws entail
/// their consequents through).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum ReasoningProfile {
    /// `gmeow:reasoningNone` (the default): the asserted merged graph; SPARQL
    /// property paths supply transitive subclass/subproperty closure.
    #[default]
    None,
    /// `gmeow:reasoningRdfs`: the merged graph closed under RDFS (domain/range
    /// typing + type/subclass/subproperty propagation).
    Rdfs,
    /// `gmeow:reasoningLogic`: the merged graph closed under the NATIVE `logic:` reasoner
    /// (`gmeow_logic::reason::reason_program`) — the canonical entailment engine, run over
    /// the `LogicProgram` compiled from the slice sources plus the authored law examples.
    /// This is the lane the four `math:` algebra laws (associativity, the determinant
    /// homomorphism, the E8 group action, and homomorphic encryption) run under as LIVE
    /// entailment consumers: each competency question queries a consequent the law DERIVES
    /// through fixed-arity n-ary predication, not an asserted fact.
    Native,
}

// ── Introspection queries ──────────────────────────────────────────────────────

const PREFIX: &str = "PREFIX gmeow: <https://blackcatinformatics.ca/gmeow/>\n";

const Q_COMPETENCY: &str = "
SELECT ?cq ?queryFile ?query ?project ?expectAsk ?rowCount ?exactRows ?reasoning ?dataFile ?external ?resultShape ?inputShape ?consumes WHERE {
  ?cq a gmeow:CompetencyQuestion .
  OPTIONAL { ?cq gmeow:cqQueryFile ?queryFile }
  OPTIONAL { ?cq gmeow:cqQuery ?query }
  OPTIONAL { ?cq gmeow:cqProject ?project }
  OPTIONAL { ?cq gmeow:cqExpectAsk ?expectAsk }
  OPTIONAL { ?cq gmeow:cqExpectRowCount ?rowCount }
  OPTIONAL { ?cq gmeow:cqExactRows ?exactRows }
  OPTIONAL { ?cq gmeow:cqReasoning ?reasoning }
  OPTIONAL { ?cq gmeow:cqDataFile ?dataFile }
  OPTIONAL { ?cq gmeow:cqExternalCorpus ?external }
  OPTIONAL { ?cq gmeow:cqResultShape ?resultShape }
  OPTIONAL { ?cq gmeow:cqInputShape ?inputShape }
  OPTIONAL { ?cq gmeow:cqConsumes ?consumes }
}";

const Q_ROWS: &str = "
SELECT ?cq ?row ?var ?iri ?lit WHERE {
  ?cq gmeow:cqExpectRow ?row .
  ?row gmeow:rowCell ?cell .
  ?cell gmeow:cellVar ?var .
  OPTIONAL { ?cell gmeow:cellValueIri ?iri }
  OPTIONAL { ?cell gmeow:cellValueLiteral ?lit }
}";

const Q_STRUCTURAL: &str = "
SELECT ?sa ?polarity ?pattern ?shape ?scope ?failWitness WHERE {
  ?sa a gmeow:StructuralAssertion ;
      gmeow:saPolarity ?polarity .
  OPTIONAL { ?sa gmeow:saPattern ?pattern }
  OPTIONAL { ?sa gmeow:saShape ?shape }
  OPTIONAL { ?sa gmeow:saScope ?scope }
  OPTIONAL { ?sa gmeow:saFailWitness ?failWitness }
}";

const Q_CONFORMANCE: &str = "
SELECT ?ec ?file ?outcome ?code ?shape ?failureClass ?sole WHERE {
  ?ec a gmeow:ExampleConformance ;
      gmeow:exampleFile ?file ;
      gmeow:expectedOutcome ?outcome .
  OPTIONAL { ?ec gmeow:expectedViolationCode ?code }
  OPTIONAL { ?ec gmeow:expectedSourceShape ?shape }
  OPTIONAL { ?ec gmeow:expectedFailureClass ?failureClass }
  OPTIONAL { ?ec gmeow:expectedSoleFinding ?sole }
}";

// ── Public entry point ─────────────────────────────────────────────────────────

/// Load one `tests/*.ttl` spec file and introspect every cell it declares.
///
/// # Errors
///
/// Hard-fails if the file cannot be parsed, an introspection query fails, or a cell
/// declares an unrecognized controlled-vocabulary value.
pub fn load_spec(path: &Path) -> Result<SpecFile> {
    let dataset = native_query::dataset_from_file(path).map_err(|e| {
        Diag::of_kind(SpecLoad {
            detail: format!("failed to load spec {}: {e}", path.display()),
        })
    })?;
    Ok(SpecFile {
        competency: parse_competency(&dataset)?,
        structural: parse_structural(&dataset)?,
        conformance: parse_conformance(&dataset)?,
    })
}

// ── Parsers ────────────────────────────────────────────────────────────────────

/// The declared dataset consists of relative Turtle or TriG sources. Reject file
/// system roots and non-string values before selecting any producer input.
fn source_file(sol: &Sol, var: &str) -> Result<String> {
    if let Some(TermValue::Literal {
        lexical_form,
        datatype,
        ..
    }) = sol.get(var)
        && datatype == "http://www.w3.org/2001/XMLSchema#string"
        && (lexical_form.ends_with(".ttl")
            || (var == "dataFile" && lexical_form.ends_with(".trig")))
        && Path::new(lexical_form).is_relative()
    {
        return Ok(lexical_form.clone());
    }
    Err(Diag::of_kind(SpecCell {
        detail: format!(
            "?{var} requires a relative Turtle path or a TriG data file for an external native or asserted corpus"
        ),
    }))
}

fn parse_competency(store: &Arc<RdfDataset>) -> Result<Vec<CompetencyQuestion>> {
    // 1. Scalars: one solution per CompetencyQuestion (all OPTIONALs single-valued).
    let mut by_iri: BTreeMap<String, CompetencyQuestion> = BTreeMap::new();
    select(store, &with_prefix(Q_COMPETENCY), |sol| {
        let iri = require_iri(sol, "cq")?;
        let candidate = CompetencyQuestion {
            iri: iri.clone(),
            query_inline: opt_string(sol, "query"),
            query_file: opt_string(sol, "queryFile"),
            project_query_file: opt_string(sol, "project"),
            expect_ask: opt_bool(sol, "expectAsk")?,
            expect_row_count: opt_u64(sol, "rowCount")?,
            exact_rows: opt_bool(sol, "exactRows")?.unwrap_or(false),
            expected_rows: Vec::new(),
            reasoning: match sol.get("reasoning") {
                None => ReasoningProfile::None,
                Some(TermValue::Iri(name)) if name == &format!("{NS}reasoningNone") => {
                    ReasoningProfile::None
                }
                Some(TermValue::Iri(name)) if name == &format!("{NS}reasoningRdfs") => {
                    ReasoningProfile::Rdfs
                }
                Some(TermValue::Iri(name)) if name == &format!("{NS}reasoningLogic") => {
                    ReasoningProfile::Native
                }
                Some(other) => {
                    return Err(Diag::of_kind(SpecCell {
                        detail: format!("unknown cqReasoning {}", render_term(other)),
                    }));
                }
            },
            data_file: sol
                .get("dataFile")
                .map(|_| source_file(sol, "dataFile"))
                .transpose()?,
            external_corpus: sol
                .get("external")
                .map(|_| require_iri(sol, "external"))
                .transpose()?,
            import_files: BTreeSet::new(),
            theory_terms: BTreeSet::new(),
            result_shape: opt_shape(store, sol, "resultShape")?,
            input_shape: opt_shape(store, sol, "inputShape")?,
            consumes: opt_string(sol, "consumes"),
            rationales: Vec::new(),
        };
        // A multi-valued OPTIONAL (or a duplicated triple) can yield more than one
        // ?cq solution for the same question. Identical repeats are harmless, but
        // conflicting scalar fields would otherwise overwrite silently — making the
        // parsed spec depend on SPARQL solution order. Hard-fail on conflict.
        match by_iri.entry(iri) {
            std::collections::btree_map::Entry::Vacant(slot) => {
                slot.insert(candidate);
            }
            std::collections::btree_map::Entry::Occupied(existing) => {
                if *existing.get() != candidate {
                    return Err(Diag::of_kind(SpecCell {
                        detail: format!(
                            "competency question {} has conflicting duplicate definitions \
                             (multiple solutions with differing scalar fields)",
                            existing.key()
                        ),
                    }));
                }
            }
        }
        Ok(())
    })?;

    select(
        store,
        &with_prefix("SELECT ?cq ?file WHERE { ?cq gmeow:cqImportFile ?file }"),
        |sol| {
            let iri = require_iri(sol, "cq")?;
            let question = by_iri.get_mut(&iri).ok_or_else(|| {
                Diag::of_kind(SpecCell {
                    detail: format!("cqImportFile subject <{iri}> has no competency definition"),
                })
            })?;
            let file = source_file(sol, "file")?;
            if question.external_corpus.is_none() || question.data_file.as_ref() == Some(&file) {
                return Err(Diag::of_kind(SpecCell {
                    detail: format!(
                        "<{iri}> requires a cqExternalCorpus and distinct cqImportFile sources"
                    ),
                }));
            }
            question.import_files.insert(file);
            Ok(())
        },
    )?;
    for question in by_iri.values() {
        if question
            .data_file
            .as_deref()
            .is_some_and(|path| path.ends_with(".trig"))
            && (question.external_corpus.is_none() || question.reasoning == ReasoningProfile::Rdfs)
        {
            return Err(Diag::of_kind(SpecCell {
                detail: format!(
                    "<{}> needs an external asserted or native lane for named TriG worlds",
                    question.iri
                ),
            }));
        }
        if question.external_corpus.is_some() && question.data_file.is_none() {
            return Err(Diag::of_kind(SpecCell {
                detail: format!(
                    "<{}> requires cqDataFile for its cqExternalCorpus",
                    question.iri
                ),
            }));
        }
    }

    select(
        store,
        &with_prefix("SELECT ?cq ?term WHERE { ?cq gmeow:cqTheoryTerm ?term }"),
        |sol| {
            let iri = require_iri(sol, "cq")?;
            let term = require_iri(sol, "term")?;
            let question = by_iri.get_mut(&iri).ok_or_else(|| {
                Diag::of_kind(SpecCell {
                    detail: format!("cqTheoryTerm subject <{iri}> has no competency definition"),
                })
            })?;
            if question.reasoning != ReasoningProfile::Native
                || question.data_file.is_some()
                || question.external_corpus.is_some()
            {
                return Err(Diag::of_kind(SpecCell {
                    detail: format!(
                        "<{iri}> declares cqTheoryTerm, which needs cqReasoning gmeow:reasoningLogic \
                         over the repository sources and no cqDataFile or cqExternalCorpus"
                    ),
                }));
            }
            question.theory_terms.insert(term);
            Ok(())
        },
    )?;

    let rationales = rationale_literals(store, "CompetencyQuestion", "cqRationale")?;
    for (cq, values) in rationales {
        let Some(question) = by_iri.get_mut(&cq) else {
            return Err(Diag::of_kind(SpecCell {
                detail: format!("cqRationale subject <{cq}> has no competency definition"),
            }));
        };
        question.rationales = values;
    }

    // 2. Rows: group cells by (cq, row), preserving one cell per variable.
    //    rows_by_cq: cq IRI -> (row term-string -> Vec<ExpectedCell>).
    let mut rows_by_cq: BTreeMap<String, BTreeMap<String, Vec<ExpectedCell>>> = BTreeMap::new();
    select(store, &with_prefix(Q_ROWS), |sol| {
        let cq = require_iri(sol, "cq")?;
        let row_key = sol.get("row").map(render_term).ok_or_else(|| {
            Diag::of_kind(SpecCell {
                detail: "cqExpectRow row missing ?row binding".to_owned(),
            })
        })?;
        let var = opt_string(sol, "var").ok_or_else(|| {
            Diag::of_kind(SpecCell {
                detail: "ExpectedCell missing gmeow:cellVar".to_owned(),
            })
        })?;
        let value = match (sol.get("iri"), sol.get("lit")) {
            (Some(iri), None) => iri.clone(),
            (None, Some(lit)) => lit.clone(),
            (Some(_), Some(_)) => {
                return Err(Diag::of_kind(SpecCell {
                    detail: format!(
                        "ExpectedCell ?{var} binds both cellValueIri and cellValueLiteral (exactly one allowed)"
                    ),
                }));
            }
            (None, None) => {
                return Err(Diag::of_kind(SpecCell {
                    detail: format!(
                        "ExpectedCell ?{var} binds neither cellValueIri nor cellValueLiteral"
                    ),
                }));
            }
        };
        rows_by_cq
            .entry(cq)
            .or_default()
            .entry(row_key)
            .or_default()
            .push(ExpectedCell { var, value });
        Ok(())
    })?;
    for (cq, rows) in rows_by_cq {
        // A gmeow:cqExpectRow whose ?cq matches no CompetencyQuestion is a spec
        // typo — fail loudly rather than silently dropping the rows, which could
        // leave a subset-check question passing against an empty expectation.
        let Some(question) = by_iri.get_mut(&cq) else {
            return Err(Diag::of_kind(SpecCell {
                detail: format!("gmeow:cqExpectRow references unknown competency question {cq}"),
            }));
        };
        question.expected_rows = rows
            .into_values()
            .map(|cells| ExpectedRow { cells })
            .collect();
    }

    Ok(by_iri.into_values().collect())
}

fn parse_structural(store: &Arc<RdfDataset>) -> Result<Vec<StructuralAssertion>> {
    let mut out = Vec::new();
    let rationales = rationale_literals(store, "StructuralAssertion", "saRationale")?;
    select(store, &with_prefix(Q_STRUCTURAL), |sol| {
        let iri = require_iri(sol, "sa")?;
        let polarity = match local_name(&require_iri(sol, "polarity")?) {
            "must" => Polarity::Must,
            "mustNot" => Polarity::MustNot,
            other => {
                return Err(Diag::of_kind(SpecCell {
                    detail: format!("{iri}: unknown saPolarity gmeow:{other}"),
                }));
            }
        };
        let scope = match sol.get("scope").and_then(term_iri) {
            None => Scope::ModuleAndExamples, // default per the DSL vocabulary
            Some(iri) => match local_name(&iri) {
                "scopeModule" => Scope::Module,
                "scopeModuleAndExamples" => Scope::ModuleAndExamples,
                other => {
                    return Err(Diag::of_kind(SpecCell {
                        detail: format!("unknown saScope gmeow:{other}"),
                    }));
                }
            },
        };
        let values = rationales.get(&iri).cloned().unwrap_or_default();
        out.push(StructuralAssertion {
            iri,
            polarity,
            pattern: opt_string(sol, "pattern"),
            shape: sol.get("shape").and_then(term_iri),
            scope,
            fail_witness: opt_string(sol, "failWitness"),
            rationales: values,
        });
        Ok(())
    })?;
    Ok(out)
}

fn rationale_literals(
    store: &Arc<RdfDataset>,
    class: &str,
    path: &str,
) -> Result<BTreeMap<String, Vec<purrdf::RdfLiteral>>> {
    let mut rationales = BTreeMap::<String, BTreeMap<_, purrdf::RdfLiteral>>::new();
    select(
        store,
        &with_prefix(&format!(
            "SELECT ?cq ?value WHERE {{ ?cq a gmeow:{class} ; gmeow:{path} ?value . }}"
        )),
        |solution| {
            let cq = require_iri(solution, "cq")?;
            let Some(value) = solution.get("value") else {
                return Err(Diag::of_kind(SpecCell {
                    detail: format!("{class} <{cq}> has an unbound {path}"),
                }));
            };
            let purrdf::RdfTerm::Literal(literal) = value.to_rdf_term().map_err(|error| {
                Diag::of_kind(SpecCell {
                    detail: error.to_string(),
                })
            })?
            else {
                return Err(Diag::of_kind(SpecCell {
                    detail: format!("{class} <{cq}> {path} must be a literal"),
                }));
            };
            let key = (
                literal.lexical_form.clone(),
                literal.datatype_iri().to_owned(),
                literal.language.clone(),
                literal
                    .direction
                    .map(|direction| direction.as_str().to_owned()),
            );
            rationales.entry(cq).or_default().insert(key, literal);
            Ok(())
        },
    )?;
    Ok(rationales
        .into_iter()
        .map(|(iri, values)| (iri, values.into_values().collect()))
        .collect())
}

fn parse_conformance(store: &Arc<RdfDataset>) -> Result<Vec<ExampleConformance>> {
    let mut out = Vec::new();
    let rationales = rationale_literals(store, "ExampleConformance", "conformanceRationale")?;
    select(store, &with_prefix(Q_CONFORMANCE), |sol| {
        let iri = require_iri(sol, "ec")?;
        let outcome = match local_name(&require_iri(sol, "outcome")?) {
            "conforms" => Outcome::Conforms,
            "violates" => Outcome::Violates,
            other => {
                return Err(Diag::of_kind(SpecCell {
                    detail: format!("{iri}: unknown expectedOutcome gmeow:{other}"),
                }));
            }
        };
        let values = rationales.get(&iri).cloned().unwrap_or_default();
        out.push(ExampleConformance {
            iri,
            file: opt_string(sol, "file").ok_or_else(|| {
                Diag::of_kind(SpecCell {
                    detail: "ExampleConformance missing gmeow:exampleFile".to_owned(),
                })
            })?,
            outcome,
            violation_code: opt_string(sol, "code"),
            // An IRI object; term_iri keeps it as the resolved absolute IRI so it
            // compares directly against the finding's `sh:sourceShape` term.
            expected_source_shape: sol.get("shape").and_then(term_iri),
            expected_failure_class: sol.get("failureClass").and_then(term_iri),
            expected_sole_finding: opt_bool(sol, "sole")?,
            rationales: values,
        });
        Ok(())
    })?;
    Ok(out)
}

// ── logic:ResultShape parsing ────────────────────────────────────────────────────

/// The local name of a `logic:` IRI (the part after the namespace).
fn logic_local(iri: &str) -> &str {
    iri.strip_prefix(LOGIC_NS).unwrap_or(iri)
}

/// Resolve an optional `gmeow:cqResultShape` / `gmeow:cqInputShape` IRI binding into
/// the typed [`ResultShape`] it points at, parsed from the same spec store.
fn opt_shape(store: &Arc<RdfDataset>, sol: &Sol, var: &str) -> Result<Option<ResultShape>> {
    match sol.get(var).and_then(term_iri) {
        None => Ok(None),
        Some(iri) => Ok(Some(parse_result_shape(store, &iri)?)),
    }
}

/// Introspect a `logic:ResultShape` individual out of the spec store into the
/// canonical [`ResultShape`] type (the same authority the contract check uses).
///
/// # Errors
/// Hard-fails on an empty shape, a `logic:declaresColumn` node missing any of
/// the three required fields (`columnVariable`, `columnTermKind`, `columnBinding`),
/// an unknown term-kind / binding / cardinality value, or a `logic:RowsCount`
/// shape missing its `logic:shapeRowCount`.
///
/// The three required fields are fetched with OPTIONAL so that every declared
/// column node yields exactly one solution row — a missing required field becomes
/// an observable NULL rather than silently dropping the row and narrowing the
/// contract without error.
fn parse_result_shape(store: &Arc<RdfDataset>, shape_iri: &str) -> Result<ResultShape> {
    // Match every declared column node unconditionally, then OPTIONAL the three
    // required fields.  This guarantees one solution row per declared column,
    // so a missing required field is an observable NULL that we can name precisely
    // rather than a silently-vanishing row that shrinks the contract undetected.
    let cols_q = format!(
        "PREFIX logic: <{LOGIC_NS}>\n\
         SELECT ?col ?var ?kind ?datatype ?binding WHERE {{\n\
         \x20 <{shape_iri}> logic:declaresColumn ?col .\n\
         \x20 OPTIONAL {{ ?col logic:columnVariable ?var }}\n\
         \x20 OPTIONAL {{ ?col logic:columnTermKind ?kind }}\n\
         \x20 OPTIONAL {{ ?col logic:columnBinding ?binding }}\n\
         \x20 OPTIONAL {{ ?col logic:columnDatatype ?datatype }}\n\
         }}"
    );
    let mut columns: Vec<ResultColumn> = Vec::new();
    select(store, &cols_q, |sol| {
        // Name the column node in every error so the spec author can locate the
        // offending blank node or IRI in their Turtle source.
        let col = sol
            .get("col")
            .map(render_term)
            .unwrap_or_else(|| "<unknown>".to_owned());

        // All three fields are required; their absence is a hard-fail with a
        // precise per-field error naming both the shape and the column node.
        let var = opt_string(sol, "var").ok_or_else(|| {
            Diag::of_kind(ResultShapeParse {
                detail: format!(
                    "ResultShape <{shape_iri}>: logic:declaresColumn {col} \
                     is missing logic:columnVariable"
                ),
            })
        })?;
        let kind_iri = sol.get("kind").and_then(term_iri).ok_or_else(|| {
            Diag::of_kind(ResultShapeParse {
                detail: format!(
                    "ResultShape <{shape_iri}>: logic:declaresColumn {col} \
                     is missing logic:columnTermKind"
                ),
            })
        })?;
        let kind_local = logic_local(&kind_iri).to_owned();
        let term_kind = TermKind::from_local(&kind_local).ok_or_else(|| {
            Diag::of_kind(ResultShapeParse {
                detail: format!(
                    "ResultShape <{shape_iri}>: unknown logic:columnTermKind logic:{kind_local}"
                ),
            })
        })?;
        let binding_iri = sol.get("binding").and_then(term_iri).ok_or_else(|| {
            Diag::of_kind(ResultShapeParse {
                detail: format!(
                    "ResultShape <{shape_iri}>: logic:declaresColumn {col} \
                     is missing logic:columnBinding"
                ),
            })
        })?;
        let binding_local = logic_local(&binding_iri).to_owned();
        let binding = ColumnBinding::from_local(&binding_local).ok_or_else(|| {
            Diag::of_kind(ResultShapeParse {
                detail: format!(
                    "ResultShape <{shape_iri}>: unknown logic:columnBinding logic:{binding_local}"
                ),
            })
        })?;
        // columnDatatype is genuinely optional — absent for IRI/blank-node columns
        // and for untyped-literal columns.
        let datatype = sol.get("datatype").and_then(term_iri);
        let kind = match term_kind {
            TermKind::Iri => ColumnKind::Iri,
            TermKind::BlankNode => ColumnKind::BlankNode,
            TermKind::Literal => ColumnKind::Literal { datatype },
            TermKind::TripleTerm => ColumnKind::TripleTerm,
        };
        columns.push(ResultColumn { var, kind, binding });
        Ok(())
    })?;
    if columns.is_empty() {
        return Err(Diag::of_kind(ResultShapeParse {
            detail: format!(
                "ResultShape <{shape_iri}> declares no logic:declaresColumn — an empty result shape types nothing"
            ),
        }));
    }

    let card_q = format!(
        "PREFIX logic: <{LOGIC_NS}>\n\
         SELECT ?card ?count WHERE {{\n\
         \x20 <{shape_iri}> logic:shapeCardinality ?card .\n\
         \x20 OPTIONAL {{ <{shape_iri}> logic:shapeRowCount ?count }}\n\
         }}"
    );
    // Only the first cardinality row is read; later rows stream past without being kept.
    let mut card_first: Option<(Vec<String>, Vec<Option<TermValue>>)> = None;
    select(store, &card_q, |sol| {
        if card_first.is_none() {
            card_first = Some((sol.variables.to_vec(), sol.row.to_vec()));
        }
        Ok(())
    })?;
    let (card_variables, card_cells) = card_first.ok_or_else(|| {
        Diag::of_kind(ResultShapeParse {
            detail: format!("ResultShape <{shape_iri}> has no logic:shapeCardinality"),
        })
    })?;
    let card_sol = &Sol {
        variables: &card_variables,
        row: &card_cells,
    };
    let card_local = logic_local(&require_iri(card_sol, "card")?).to_owned();
    let cardinality = match card_local.as_str() {
        "RowsExact" => RowCardinality::Exact,
        "RowsContains" => RowCardinality::Contains,
        "RowsCount" => {
            let count = opt_u64(card_sol, "count")?.ok_or_else(|| {
                Diag::of_kind(ResultShapeParse {
                    detail: format!(
                        "ResultShape <{shape_iri}>: logic:RowsCount requires logic:shapeRowCount"
                    ),
                })
            })?;
            RowCardinality::Count(count)
        }
        other => {
            return Err(Diag::of_kind(ResultShapeParse {
                detail: format!(
                    "ResultShape <{shape_iri}>: unknown logic:shapeCardinality logic:{other}"
                ),
            }));
        }
    };
    Ok(ResultShape::new(columns, cardinality))
}

// ── SPARQL + term helpers ──────────────────────────────────────────────────────

fn with_prefix(body: &str) -> String {
    format!("{PREFIX}{body}")
}

/// One introspection solution: a variable→term view over a single native result row,
/// the native replacement for the oxigraph `QuerySolution`.
pub struct Sol<'a> {
    variables: &'a [String],
    row: &'a [Option<TermValue>],
}

impl Sol<'_> {
    /// The bound term for `var`, if any (an unbound OPTIONAL column reads `None`).
    fn get(&self, var: &str) -> Option<&TermValue> {
        let idx = self.variables.iter().position(|v| v == var)?;
        self.row.get(idx).and_then(Option::as_ref)
    }
}

/// Run a SELECT introspection query and hand each solution to `each` as a [`Sol`] view.
fn select(
    store: &Arc<RdfDataset>,
    query: &str,
    mut each: impl FnMut(&Sol<'_>) -> Result<()>,
) -> Result<()> {
    native_query::select_each(store, query, |columns, row| {
        each(&Sol {
            variables: columns.names(),
            row,
        })
    })
    .map_err(|e| {
        Diag::of_kind(SparqlEval {
            detail: format!("introspection query error: {e}"),
        })
    })
}

/// The local name of a `gmeow:` IRI (the part after the namespace).
fn local_name(iri: &str) -> &str {
    iri.strip_prefix(NS).unwrap_or(iri)
}

fn term_iri(term: &TermValue) -> Option<String> {
    match term {
        TermValue::Iri(iri) => Some(iri.clone()),
        _ => None,
    }
}

fn require_iri(sol: &Sol, var: &str) -> Result<String> {
    sol.get(var).and_then(term_iri).ok_or_else(|| {
        Diag::of_kind(TypedBinding {
            detail: format!("expected ?{var} to bind an IRI"),
        })
    })
}

/// The lexical value of a bound literal (or the IRI string of a named node).
fn opt_string(sol: &Sol, var: &str) -> Option<String> {
    sol.get(var).map(|term| match term {
        TermValue::Literal { lexical_form, .. } => lexical_form.clone(),
        TermValue::Iri(iri) => iri.clone(),
        other => render_term(other),
    })
}

fn opt_bool(sol: &Sol, var: &str) -> Result<Option<bool>> {
    match sol.get(var) {
        None => Ok(None),
        // xsd:boolean lexical space: true/false plus the 1/0 alternatives. Anything
        // else is a malformed literal that would silently read as `false` if coerced
        // — hard-fail instead (a typoed boolean must never quietly weaken a guard).
        Some(TermValue::Literal { lexical_form, .. }) => match lexical_form.as_str() {
            "true" | "1" => Ok(Some(true)),
            "false" | "0" => Ok(Some(false)),
            other => Err(Diag::of_kind(TypedBinding {
                detail: format!("?{var} is not an xsd:boolean (true/false): {other:?}"),
            })),
        },
        Some(other) => Err(Diag::of_kind(TypedBinding {
            detail: format!("?{var} expected a literal, got {}", render_term(other)),
        })),
    }
}

fn opt_u64(sol: &Sol, var: &str) -> Result<Option<u64>> {
    match sol.get(var) {
        None => Ok(None),
        Some(TermValue::Literal { lexical_form, .. }) => {
            lexical_form.parse::<u64>().map(Some).map_err(|e| {
                Diag::of_kind(TypedBinding {
                    detail: format!("?{var} is not a non-negative integer: {e}"),
                })
            })
        }
        Some(other) => Err(Diag::of_kind(TypedBinding {
            detail: format!("?{var} expected a literal, got {}", render_term(other)),
        })),
    }
}

#[path = "dsl.tests.rs"]
#[cfg(test)]
mod tests;
