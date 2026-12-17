// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Graph-local traversal of authored claims, readings and evidence.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::Path;

use gmeow_cli_core::Reporter;
use purrdf::{DatasetView, GraphMatch, RdfDataset, TermId, TermRef};
use serde::Serialize;

use super::{OutputFormat, fail, scoped_dataset};

const REIFIES: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies";
const LIMIT: usize = 16_384;

// Traverse only semantic links. In particular, do not expand the instances of
// a type, the users of a shared unit or all claims from the same standpoint.
fn follows(predicate: &str, reverse: bool) -> bool {
    let Some(path) = predicate.strip_prefix("https://blackcatinformatics.ca/") else {
        return false;
    };
    match path {
        "lang/realizes"
        | "lang/denotedForm"
        | "lang/denotationTarget"
        | "lang/performedOn"
        | "lang/projectsSource"
        | "lang/renderedContent"
        | "logic/termIri"
        | "logic/argument"
        | "logic/goalRequest"
        | "logic/evaluatesGoal"
        | "logic/hasGoalCondition"
        | "logic/goalEvidence"
        | "math/compilesToLogicFormula"
        | "math/hasConclusion"
        | "math/pValue"
        | "gmeow/observationResult"
        | "gmeow/observedFeature"
        | "math/projectsSource"
        | "math/sourceObject"
        | "math/targetObject"
        | "math/composesWith"
        | "logic/sourceEndpoint"
        | "logic/targetEndpoint" => true,
        "lang/formSlot"
        | "lang/slotForm"
        | "lang/formHead"
        | "lang/lexemeOf"
        | "lang/inAnalysis"
        | "lang/viaSense"
        | "lang/denotationContext"
        | "logic/body"
        | "logic/operand"
        | "logic/antecedent"
        | "logic/consequent"
        | "logic/left"
        | "logic/right"
        | "logic/subject"
        | "logic/object"
        | "logic/objectiveQuantity"
        | "logic/attainmentThreshold"
        | "logic/evaluationPath"
        | "logic/evaluationAnchor"
        | "logic/evaluationCriterion"
        | "logic/evaluatedAgainst"
        | "logic/probabilityModel"
        | "logic/jointOutcome"
        | "logic/correlates"
        | "logic/outcomeAssignment"
        | "logic/getLeg"
        | "logic/putLeg"
        | "math/testStatistic"
        | "math/nullHypothesis"
        | "math/nullDistribution"
        | "math/distributionFamily"
        | "math/distributionParameterization"
        | "math/hasDistributionParameter"
        | "math/quantityValue"
        | "math/hasDimension"
        | "math/hasUnit"
        | "math/argumentSlot"
        | "math/slotExpression"
        | "math/compilesToLogicTerm"
        | "gmeow/wasGeneratedBy"
        | "gmeow/used"
        | "gmeow/vantage"
        | "gmeow/accordingTo"
        | "gmeow/hasReferenceFrame" => !reverse,
        _ => false,
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Term {
    Iri {
        iri: String,
    },
    Blank {
        id: usize,
    },
    Literal {
        lexical: String,
        datatype: String,
        language: Option<String>,
        direction: Option<String>,
    },
    Triple {
        subject: Box<Term>,
        predicate: String,
        object: Box<Term>,
    },
}

fn iri(ds: &RdfDataset, id: TermId) -> &str {
    let TermRef::Iri(value) = ds.resolve(id) else {
        unreachable!("a frozen predicate or literal datatype is an IRI")
    };
    value
}

fn term(ds: &RdfDataset, id: TermId) -> Term {
    match ds.resolve(id) {
        TermRef::Iri(value) => Term::Iri {
            iri: value.to_owned(),
        },
        TermRef::Blank { .. } => Term::Blank { id: id.index() },
        TermRef::Literal {
            lexical,
            datatype,
            language,
            direction,
        } => Term::Literal {
            lexical: lexical.to_owned(),
            datatype: iri(ds, datatype).to_owned(),
            language: language.map(str::to_owned),
            direction: direction.map(|d| d.as_str().to_owned()),
        },
        TermRef::Triple { s, p, o } => Term::Triple {
            subject: Box::new(term(ds, s)),
            predicate: iri(ds, p).to_owned(),
            object: Box::new(term(ds, o)),
        },
    }
}

impl std::fmt::Display for Term {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Iri { iri } => write!(f, "<{iri}>"),
            Self::Blank { id } => write!(f, "_:b{id}"),
            Self::Literal {
                lexical,
                datatype,
                language,
                direction,
            } => {
                write!(f, "{lexical:?}")?;
                if let Some(lang) = language {
                    write!(f, "@{lang}")?;
                    if let Some(dir) = direction {
                        write!(f, "--{dir}")?;
                    }
                    Ok(())
                } else {
                    write!(f, "^^<{datatype}>")
                }
            }
            Self::Triple {
                subject,
                predicate,
                object,
            } => write!(f, "<<( {subject} <{predicate}> {object} )>>"),
        }
    }
}

#[derive(Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
struct Edge {
    graph: Option<Term>,
    subject: Term,
    predicate: String,
    object: Term,
}

fn collect(ds: &RdfDataset, root: &str) -> gmeow_errors::Result<BTreeSet<Edge>> {
    let missing = || {
        gmeow_errors::Diag::modeling_error(
            "gmeow-cli.trace.missing",
            format!("no claim or evidence for <{root}>"),
        )
    };
    let start = ds.term_id_by_iri(root).ok_or_else(missing)?;
    let mut pending = VecDeque::from([(start, GraphMatch::Any)]);
    let mut visited = HashSet::with_hasher(purrdf_hash::fixed::FixedState::new());
    let mut rows = BTreeSet::new();
    let mut statements: HashMap<_, Vec<_>, _> =
        HashMap::with_hasher(purrdf_hash::fixed::FixedState::new());
    for (r, triple, graph) in ds.reifiers_with_graph() {
        statements
            .entry(r)
            .or_default()
            .push((REIFIES, triple, graph));
        if let TermRef::Triple { s, o, .. } = ds.resolve(triple) {
            for endpoint in [s, o] {
                statements
                    .entry(endpoint)
                    .or_default()
                    .push((REIFIES, r, graph));
            }
        }
    }
    for (r, p, o, graph) in ds.annotations_with_graph() {
        statements
            .entry(r)
            .or_default()
            .push((iri(ds, p), o, graph));
    }
    while let Some((id, scope)) = pending.pop_front() {
        let graph_key = match scope {
            GraphMatch::Any => None,
            GraphMatch::Default => Some(None),
            GraphMatch::Named(graph) => Some(Some(graph)),
        };
        if !visited.insert((id, graph_key)) {
            continue;
        }
        for &(p, o, graph) in statements.get(&id).into_iter().flatten() {
            if scope.matches(graph)
                && p == REIFIES
                && !matches!(ds.resolve(o), TermRef::Triple { .. })
            {
                pending.push_back((o, graph.map_or(GraphMatch::Default, GraphMatch::Named)));
            }
        }
        let mut record =
            |s, predicate: &str, o, graph: Option<TermId>, next| -> gmeow_errors::Result<()> {
                rows.insert(Edge {
                    graph: graph.map(|g| term(ds, g)),
                    subject: term(ds, s),
                    predicate: predicate.to_owned(),
                    object: term(ds, o),
                });
                if rows.len() > LIMIT {
                    return Err(gmeow_errors::Diag::modeling_error(
                        "gmeow-cli.trace.limit",
                        format!("trace exceeds {LIMIT} statements for <{root}>"),
                    ));
                }
                if let Some(target) = next
                    && matches!(ds.resolve(target), TermRef::Iri(_) | TermRef::Blank { .. })
                {
                    pending
                        .push_back((target, graph.map_or(GraphMatch::Default, GraphMatch::Named)));
                }
                Ok(())
            };
        for q in ds.quads_for_pattern(Some(id), None, None, scope) {
            let p = iri(ds, q.p);
            record(id, p, q.o, q.g, follows(p, false).then_some(q.o))?;
        }
        for q in ds.quads_for_pattern(None, None, Some(id), scope) {
            let p = iri(ds, q.p);
            if follows(p, true) {
                record(q.s, p, id, q.g, Some(q.s))?;
            }
        }
        for &(p, o, graph) in statements.get(&id).into_iter().flatten() {
            if !scope.matches(graph) {
                continue;
            }
            if p != REIFIES || matches!(ds.resolve(o), TermRef::Triple { .. }) {
                record(id, p, o, graph, follows(p, false).then_some(o))?;
            }
        }
    }
    if rows.is_empty() {
        return Err(missing());
    }
    Ok(rows)
}

pub(crate) fn trace(
    reporter: &dyn Reporter,
    root: &str,
    gts: Option<&Path>,
    format: OutputFormat,
) -> i32 {
    let dataset = match scoped_dataset(reporter, gts) {
        Ok(ds) => ds,
        Err(code) => return code,
    };
    let edges = match collect(&dataset, root) {
        Ok(edges) => edges,
        Err(err) => return fail(reporter, "gmeow-cli.trace", err.to_string()),
    };
    match format {
        OutputFormat::Json => {
            #[derive(Serialize)]
            struct Trace<'a> {
                root: &'a str,
                edges: BTreeSet<Edge>,
            }
            match serde_json::to_string_pretty(&Trace { root, edges }) {
                Ok(json) => println!("{json}"),
                Err(err) => return fail(reporter, "gmeow-cli.trace.json", err.to_string()),
            }
        }
        OutputFormat::Text => {
            println!("Trace <{root}>");
            for edge in edges {
                let graph = edge
                    .graph
                    .map_or_else(|| "default".to_owned(), |g| g.to_string());
                println!(
                    "[{graph}] {} <{}> {}",
                    edge.subject, edge.predicate, edge.object
                );
            }
        }
    }
    0
}

#[cfg(test)]
#[path = "trace.tests.rs"]
mod tests;
