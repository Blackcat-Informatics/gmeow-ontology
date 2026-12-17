// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use std::fs::File;
use std::path::{Path, PathBuf};

use gmeow_errors::{
    Diag, DiagKind, DiagLedger, Location, PreservedDiagnostic, Report, Result, StageId,
};
use gmeow_ns::GMEOW_NS;
use gmeow_validate::competency_query::{COMPETENCY_QUERY_ROOTS, is_competency_query_path};
use purrdf::{DatasetView as _, GraphMatch, TermRef};

use super::{fail, flagship_manifests, resolve_source_input, slice_test_sources};
use crate::{error::SpecCell, flagship, paths};

const TOOL: &str = "slice-source-paths";
const XSD_STRING: &str = "http://www.w3.org/2001/XMLSchema#string";

#[derive(Clone, Copy)]
enum PathBase {
    CompetencyQuery,
    Repository,
    Slice,
}

const SOURCE_PATHS: &[(&str, PathBase)] = &[
    ("cqQueryFile", PathBase::CompetencyQuery),
    ("cqProject", PathBase::Repository),
    ("cqDataFile", PathBase::Slice),
    ("cqImportFile", PathBase::Slice),
    ("exampleFile", PathBase::Slice),
    ("saFailWitness", PathBase::Slice),
    ("demonstratedByExample", PathBase::Slice),
    ("guardedByCounterExample", PathBase::Slice),
];

/// Inspect the file references in the authored slice specs and flagship manifests.
///
/// Returns every invalid declaration found in the discovered sources. Only the
/// declarations are parsed and each selected input must be a readable authored
/// file within the repository. No corpus, shapes or reasoning result is loaded.
///
/// # Errors
///
/// Returns a diagnostic if the checkout or the slice specs cannot be discovered.
pub fn check_authored_source_paths(repo_root: &Path) -> Result<Report> {
    let root = repo_root.canonicalize().map_err(|error| {
        Diag::from(error).with_context(format!("resolve repository {}", repo_root.display()))
    })?;
    let mut ledger = DiagLedger::new();
    for source in slice_test_sources(&root)? {
        check_file(&root, &paths::slice_dir(&source), &source, &mut ledger);
    }
    for (slice, _) in flagship_manifests() {
        let slice = root.join("slices/grounding").join(slice);
        check_file(&root, &slice, &flagship::manifest_file(&slice), &mut ledger);
    }
    Ok(ledger.project_report(TOOL))
}

fn check_file(root: &Path, slice: &Path, source: &Path, ledger: &mut DiagLedger) {
    let dataset = match resolve_authored_file(root, source)
        .and_then(|_| gmeow_validate::store::parse_file_dataset(source))
    {
        Ok(dataset) => dataset,
        Err(error) => {
            ledger.attach(error, StageId::new(TOOL));
            return;
        }
    };
    let dataset = dataset.as_ref();
    let string_datatype = dataset.term_id_by_iri(XSD_STRING);
    for &(field, base) in SOURCE_PATHS {
        let predicate = format!("{GMEOW_NS}{field}");
        let Some(predicate_id) = dataset.term_id_by_iri(&predicate) else {
            continue;
        };
        for row in dataset.quads_for_pattern(None, Some(predicate_id), None, GraphMatch::Default) {
            let result = match dataset.resolve(row.o) {
                TermRef::Literal {
                    lexical, datatype, ..
                } if Some(datatype) == string_datatype => {
                    check_reference(root, slice, base, lexical)
                }
                _ => Err(fail("a source path must be an xsd:string literal")),
            };
            if let Err(error) = result {
                let subject = dataset.to_owned_term(row.s);
                let value = dataset.to_owned_term(row.o);
                let label = format!("{subject} gmeow:{field} {value}");
                let base = match base {
                    PathBase::CompetencyQuery | PathBase::Repository => "repository-root-relative",
                    PathBase::Slice => "slice-relative",
                };
                let kind = SpecCell {
                    detail: format!("{label} requires a {base} authored file: {error:#}"),
                };
                let finding = Diag::new(kind.code(), kind.grade(), kind.to_string())
                    .with_location(Location::new(
                        Some(source.display().to_string()),
                        None,
                        None,
                        Some(label),
                    ))
                    .with_source(PreservedDiagnostic(error));
                ledger.attach(finding, StageId::new(TOOL));
            }
        }
    }
}

fn check_reference(root: &Path, slice: &Path, base: PathBase, value: &str) -> Result<()> {
    let relative = Path::new(value);
    if relative.is_absolute() {
        return Err(fail("an absolute path is outside the declaration contract"));
    }
    if matches!(base, PathBase::CompetencyQuery) && !is_competency_query_path(value) {
        return Err(fail(format!(
            "the query path must be under {} and contain no parent-directory component",
            COMPETENCY_QUERY_ROOTS.join(" or ")
        )));
    }
    let input = match base {
        PathBase::CompetencyQuery | PathBase::Repository => root.join(relative),
        PathBase::Slice => paths::example_file(slice, value),
    };
    let selected = resolve_authored_file(root, &input)?;
    File::open(&selected).map_err(|error| {
        Diag::from(error).with_context(format!("open selected input {}", selected.display()))
    })?;
    Ok(())
}

fn resolve_authored_file(root: &Path, input: &Path) -> Result<PathBuf> {
    let is_generated = |path: &Path| {
        ["generated", "dist", "ontology-docs"]
            .iter()
            .any(|directory| path.starts_with(root.join(directory)))
    };
    if is_generated(input) {
        return Err(fail(format!("{} is a generated output", input.display())));
    }
    let selected = resolve_source_input(root, input)?;
    if is_generated(&selected) {
        return Err(fail(format!(
            "{} resolves to a generated output",
            input.display()
        )));
    }
    Ok(selected)
}

#[cfg(test)]
#[path = "authored_paths.tests.rs"]
mod tests;
