// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Explicit authenticated comparison of the authored scope query and executable plan.
//! Reads only the pipeline description and query; never schedules stage bodies.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use gmeow_errors::{Diag, Result};
use gmeow_pipeline::registry::registry_for;
use gmeow_pipeline::run::{BuildProfile, RunOutputScope, spec_for_scope};
use gmeow_pipeline::{PipelineSpec, bind, full_spec};
use gmeow_select_rows::{SelectFoldError, fold_select_rows};
use purrdf::sparql::NativeSparqlEngine;
use purrdf::{RdfDataset, TermValue, parse_dataset};

const MODULE: &str = "slices/core/pipeline/module.ttl";
const QUERY: &str = "slices/core/pipeline/queries/competency/output-scope-stages.rq";
const SCOPES: [(&str, RunOutputScope); 2] = [
    ("all", RunOutputScope::All),
    ("committed", RunOutputScope::Committed),
];

fn invalid(message: impl Into<String>) -> Diag {
    Diag::of_kind(gmeow_pipeline::error::InvalidDeclaration {
        message: message.into(),
    })
}

fn read_source(root: &Path, relative: &str) -> Result<String> {
    std::fs::read_to_string(root.join(relative)).map_err(|error| {
        gmeow_dev_support::error::source(format!("cannot read {relative}")).with_source(error)
    })
}

fn query_rows(dataset: &Arc<RdfDataset>, query: &str) -> Result<BTreeSet<(String, String)>> {
    let engine = NativeSparqlEngine::new();
    let prepared = engine.prepare_query(query, None).map_err(|error| {
        gmeow_dev_support::error::rdf("execute pipeline scope query").with_source(error)
    })?;
    fold_select_rows(
        &engine,
        dataset,
        &prepared,
        &[],
        &["scope", "stage"],
        BTreeSet::new(),
        |selected, columns, cells| -> Result<()> {
            let &[scope, stage] = columns.required() else {
                return Err(invalid("pipeline scope query lost a required column"));
            };
            if columns.names().len() != 2 {
                return Err(invalid(format!(
                    "pipeline scope query needs exactly scope/stage columns; got {:?}",
                    columns.names()
                )));
            }
            let Some(TermValue::Literal {
                lexical_form,
                datatype,
                language: None,
                direction: None,
            }) = &cells[scope]
            else {
                return Err(invalid(format!(
                    "pipeline scope query needs a bound untagged scope string; got {:?}",
                    cells[scope]
                )));
            };
            if datatype.as_str() != "http://www.w3.org/2001/XMLSchema#string"
                || !SCOPES
                    .iter()
                    .any(|(label, _)| *label == lexical_form.as_str())
            {
                return Err(invalid(format!(
                    "pipeline scope query has unknown or ill-typed scope {:?}",
                    cells[scope]
                )));
            }
            let Some(TermValue::Iri(iri)) = &cells[stage] else {
                return Err(invalid(format!(
                    "pipeline scope query needs a bound stage IRI; got {:?}",
                    cells[stage]
                )));
            };
            let id = iri
                .strip_prefix(gmeow_dev_support::dev_common::NAMESPACE)
                .filter(|id| !id.is_empty())
                .ok_or_else(|| {
                    invalid(format!(
                        "pipeline scope query stage {iri} is outside the build namespace"
                    ))
                })?;
            if !selected.insert((lexical_form.clone(), id.to_owned())) {
                return Err(invalid(format!(
                    "pipeline scope query repeats ({lexical_form}, {iri}) despite DISTINCT"
                )));
            }
            Ok(())
        },
    )
    .map_err(|error| match error {
        SelectFoldError::Step(diag) => diag,
        SelectFoldError::MissingColumn(name) => {
            invalid(format!("pipeline scope query is missing ?{name}"))
        }
        SelectFoldError::Open(error) => {
            gmeow_dev_support::error::rdf("execute pipeline scope query").with_source(error)
        }
        other => invalid(format!("pipeline scope query failed: {other}")),
    })
}

fn check(root: &Path) -> Result<Vec<(String, &'static str, String)>> {
    let source = read_source(root, MODULE)?;
    let dataset = parse_dataset(source.as_bytes(), "text/turtle", None).map_err(|error| {
        gmeow_dev_support::error::rdf("parse pipeline description").with_source(error)
    })?;
    let spec = PipelineSpec::from_dataset(&dataset)?;
    if spec != full_spec() {
        return Err(invalid(
            "authored pipeline description differs from the compiled executable spec",
        ));
    }
    let graph = spec.validate()?;
    let observed = query_rows(&dataset, &read_source(root, QUERY)?)?;
    let mut output = Vec::new();
    for profile in [BuildProfile::Ordinary, BuildProfile::Release] {
        let registry = registry_for(profile);
        let _bound = bind(&spec, &graph, &registry)?;
        for (label, scope) in SCOPES {
            let selected = spec_for_scope(spec.clone(), scope, &registry)?;
            selected.validate()?;
            let expected: BTreeSet<_> = selected
                .stages
                .into_iter()
                .map(|stage| (label.to_owned(), stage.id))
                .collect();
            let actual: BTreeSet<_> = observed
                .iter()
                .filter(|(row_scope, _)| row_scope.as_str() == label)
                .cloned()
                .collect();
            if actual != expected {
                let missing: Vec<_> = expected.difference(&actual).collect();
                let extra: Vec<_> = actual.difference(&expected).collect();
                return Err(invalid(format!(
                    "pipeline scope query disagrees for profile {} scope {label}: missing {missing:?}; extra {extra:?}",
                    profile.as_str()
                )));
            }
            output.extend(
                expected
                    .into_iter()
                    .map(|(_, stage)| (profile.as_str().to_owned(), label, stage)),
            );
        }
    }
    Ok(output)
}

/// Check every profile/scope before publishing deterministic tab-separated rows.
/// Producer admission is required by the command dispatcher before this function runs.
pub(crate) fn run() -> i32 {
    let outcome = check(&gmeow_dev_support::dev_common::project_root()).and_then(|rows| {
        let mut stdout = std::io::stdout().lock();
        writeln!(stdout, "profile\tscope\tstage").map_err(|error| {
            gmeow_dev_support::error::encoding("write pipeline scope header").with_source(error)
        })?;
        for (profile, scope, stage) in rows {
            writeln!(stdout, "{profile}\t{scope}\t{stage}").map_err(|error| {
                gmeow_dev_support::error::encoding("write pipeline scope row").with_source(error)
            })?;
        }
        Ok(())
    });
    if let Err(error) = outcome {
        gmeow_dev_support::dev_common::emit_report(&gmeow_cli_core::report_diag(
            error,
            "pipeline-scope-check",
        ));
        return 1;
    }
    0
}
