// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! One native execution boundary for typed forward projection programs. Every
//! required SELECT finishes and admits all matched values before CONSTRUCT runs.

use std::sync::Arc;

use gmeow_errors::{Diag, ResultExt};
use gmeow_logic::correspondence_exec::{CellInputs, CellReport};
use gmeow_logic_compile::projections::{
    grounding_catalog::GroundingCatalog,
    profile_program::{ProjectionInputCheck, ProjectionProfileProgram},
};
use gmeow_select_rows::{SelectFoldError, fold_select_rows};
use purrdf::sparql::{NativeSparqlEngine, PreparedQuery, QueryOptions};
use purrdf::{RdfDataset, SparqlResult, TermValue};

/// Prepared native programs retain the complete selected capability/proof input.
#[derive(Debug, Clone)]
pub struct PreparedProjectionProfile {
    profile: String,
    identity: String,
    forward: Arc<PreparedQuery>,
    checks: Vec<(ProjectionInputCheck, Arc<PreparedQuery>)>,
}

/// Capability token for one immutable input. Only complete native input
/// admission can create it; construction cannot bypass or weaken those checks.
#[derive(Debug)]
pub(crate) struct AdmittedProjection<'a> {
    program: &'a PreparedProjectionProfile,
    source: &'a RdfDataset,
}

impl AdmittedProjection<'_> {
    pub(crate) fn profile(&self) -> &str {
        self.program.profile()
    }
    pub(crate) fn identity(&self) -> &str {
        self.program.identity()
    }

    pub(crate) fn execute(self) -> gmeow_errors::Result<SparqlResult> {
        let result = NativeSparqlEngine::new()
            .query_prepared_view(
                self.source,
                &self.program.forward,
                &[],
                &QueryOptions::EMPTY,
            )
            .with_ctx(|| format!("execute required projection {}", self.identity()))?;
        if !matches!(result, SparqlResult::Graph(_)) {
            return Err(Diag::of_kind(crate::error::Projection {
                cause: None,
                message: format!(
                    "{}: forward projection did not return a graph",
                    self.identity()
                ),
            }));
        }
        Ok(result)
    }
}

impl PreparedProjectionProfile {
    pub fn from_bundle(bytes: &[u8], profile: &str) -> gmeow_errors::Result<Self> {
        prepared_from_bundle(bytes, &[profile])
            .with_ctx(|| format!("prepare required installed projection {profile:?} from {profile}.projection.json"))?.into_iter().next()
            .ok_or_else(|| Diag::of_kind(crate::error::Projection::new(format!("selected projection {profile:?} lost its required typed product"))))
    }

    pub fn prepare(
        program: &ProjectionProfileProgram,
        catalog: &GroundingCatalog,
    ) -> gmeow_errors::Result<Self> {
        program.validate(catalog)?;
        let forward = NativeSparqlEngine::new()
            .prepare_query(&program.payload.forward, None)
            .with_ctx(|| format!("prepare required projection {}", program.id))?;
        Self::compile(
            &program.payload.profile,
            &program.id,
            forward,
            &program.payload.checks,
        )
    }

    fn compile<'a>(
        profile: &str,
        identity: &str,
        forward: Arc<PreparedQuery>,
        checks: impl IntoIterator<Item = &'a ProjectionInputCheck>,
    ) -> gmeow_errors::Result<Self> {
        let engine = NativeSparqlEngine::new();
        let checks = checks
            .into_iter()
            .map(|check| {
                engine
                    .prepare_query(&check.query, None)
                    .with_ctx(|| format!("prepare required native input check {}", check.id))
                    .map(|query| (check.clone(), query))
            })
            .collect::<gmeow_errors::Result<_>>()?;
        Ok(Self {
            profile: profile.to_owned(),
            identity: identity.to_owned(),
            forward,
            checks,
        })
    }

    pub fn profile(&self) -> &str {
        &self.profile
    }
    pub fn identity(&self) -> &str {
        &self.identity
    }

    /// A single malformed matched value refuses the whole selected projection.
    /// No value is filtered, converted, dropped or partially constructed.
    pub fn execute(&self, source: &RdfDataset) -> gmeow_errors::Result<SparqlResult> {
        self.admit(source)?.execute()
    }

    fn admit<'a>(&'a self, source: &'a RdfDataset) -> gmeow_errors::Result<AdmittedProjection<'a>> {
        let engine = NativeSparqlEngine::new();
        for (check, query) in &self.checks {
            let variable = check.checked_variable();
            let subject_variable = check.checked_subject();
            // Each matched row is admitted as the cursor yields it; the first malformed value
            // refuses the whole projection and no prefix is ever accepted.
            fold_select_rows(
                &engine,
                source,
                query,
                &[],
                &[variable.as_str(), subject_variable.as_str()],
                0usize,
                |row_index, columns, cells| -> gmeow_errors::Result<()> {
                    let &[column, subject_column] = columns.required() else {
                        return Err(Diag::of_kind(crate::error::Projection {
                            cause: None,
                            message: format!("{}: required columns were not resolved", check.id),
                        }));
                    };
                    let Some(Some(TermValue::Literal {
                        datatype,
                        language,
                        direction,
                        ..
                    })) = cells.get(column)
                    else {
                        let subject = diagnostic_term(cells[subject_column].as_ref())?;
                        let value = diagnostic_term(cells[column].as_ref())?;
                        return Err(Diag::of_kind(crate::error::Projection {
                            cause: None,
                            message: format!(
                                "profile {} mapping <{}> binding <{}>: subject {} <{}> value {} for ?{} in row {} must be a complete RDF literal; IRI, blank, quoted and unbound values are refused before projection",
                                self.profile,
                                check.source_mapping,
                                check.binding_iri,
                                subject,
                                check.selected.support.source_property,
                                value,
                                check.selected.object_variable,
                                row_index
                            ),
                        }));
                    };
                    purrdf::RdfLiteral::validate_components(
                        datatype,
                        language.as_deref(),
                        *direction,
                    )
                    .map_err(|why| {
                        Diag::of_kind(crate::error::Projection::caused_by(
                            format!(
                                "{}: malformed native RDF literal in row {row_index}: {why}",
                                check.id
                            ),
                            why,
                        ))
                    })?;
                    *row_index += 1;
                    Ok(())
                },
            )
            .map_err(|error| match error {
                SelectFoldError::Step(diag) => diag,
                SelectFoldError::MissingColumn(name) => {
                    let owner = if name == variable {
                        &check.id
                    } else {
                        &check.source_mapping
                    };
                    Diag::of_kind(crate::error::Projection {
                        cause: None,
                        message: format!("{owner}: required source variable ?{name} is absent"),
                    })
                }
                other => Diag::of_kind(crate::error::Projection {
                    cause: None,
                    message: format!("execute required native input check {}: {other}", check.id),
                }),
            })?;
        }
        Ok(AdmittedProjection {
            program: self,
            source,
        })
    }
}

/// Acquire one forward mapping view by its exact correspondence IRI. The
/// profile product and source authority must come from the same selected bundle.
///
/// # Errors
/// Refuses an absent binding, damaged product, named source graph, invalid
/// matched input or request for a reverse operation.
pub fn execute_projection_cell(
    graph: &purrdf::gts::model::Graph,
    correspondence: &str,
    inputs: &CellInputs,
) -> gmeow_errors::Result<(CellReport, purrdf::backend::DatasetHandle)> {
    let catalog = GroundingCatalog::from_graph(graph)?;
    let archive = gmeow_gts_profile::archive::required_blob(graph, "queries-archive")?;
    execute_binding(&catalog, correspondence, &archive, inputs)
}

fn execute_binding(
    catalog: &GroundingCatalog,
    correspondence: &str,
    archive: &[u8],
    inputs: &CellInputs,
) -> gmeow_errors::Result<(CellReport, purrdf::backend::DatasetHandle)> {
    let binding = catalog
        .program()
        .projection_bindings
        .iter()
        .find(|binding| binding.correspondence == correspondence)
        .ok_or_else(|| {
            Diag::of_kind(crate::error::Projection::new(format!(
                "no admitted projection binding for <{correspondence}>"
            )))
        })?;
    if inputs.prior.is_some()
        || inputs.first_edit.is_some()
        || inputs.second_edit.is_some()
        || inputs.complement.is_some()
    {
        return Err(Diag::of_kind(crate::error::Projection::new(format!(
            "<{}> supplies only a forward mapping. Recovery and updates require an executable inverse",
            binding.correspondence
        ))));
    }
    if inputs.source.owned_named_graphs().next().is_some() {
        return Err(Diag::of_kind(crate::error::Projection::new(format!(
            "<{}> requires a default-graph source",
            binding.correspondence
        ))));
    }
    // Admit the complete profile, then select only this binding's body and checks.
    let profiles = programs_from_required_archive(archive, &[&binding.profile], catalog)?;
    let [program] = profiles.as_slice() else {
        return Err(Diag::of_kind(crate::error::Projection::new(format!(
            "expected one profile for binding <{correspondence}>"
        ))));
    };
    let forward = NativeSparqlEngine::new()
        .prepare_algebra(binding.forward_cell()?, &QueryOptions::EMPTY)
        .with_ctx(|| format!("prepare projection binding {}", binding.id))?;
    let prepared = PreparedProjectionProfile::compile(
        &binding.profile,
        &binding.id,
        forward,
        program
            .payload
            .checks
            .iter()
            .filter(|check| check.binding_program == binding.id),
    )?;
    if binding.profile == "dcat"
        && binding.source_mapping == "https://blackcatinformatics.ca/gmeow/mapDcatChecksum"
    {
        crate::projections::admit_dcat_digest_sources(&inputs.source)?;
    }
    let SparqlResult::Graph(view) = prepared.execute(&inputs.source)? else {
        return Err(Diag::of_kind(crate::error::Projection::new(format!(
            "binding {} returned no graph",
            binding.id
        ))));
    };
    let report = CellReport::projection(
        catalog.program(),
        binding,
        &program.id,
        &inputs.source,
        &view,
    )?;
    Ok((report, view))
}

fn diagnostic_term(value: Option<&TermValue>) -> gmeow_errors::Result<String> {
    match value {
        Some(value) => value
            .to_rdf_term()
            .map(|term| term.to_string())
            .map_err(|why| {
                Diag::of_kind(crate::error::Projection {
                    cause: None,
                    message: format!("malformed native matched term: {why}"),
                })
            }),
        None => Ok("UNBOUND".to_owned()),
    }
}

/// Admit every selected program before handing out any construction capability.
pub(crate) fn admit_all<'a>(
    programs: &'a [PreparedProjectionProfile],
    source: &'a RdfDataset,
) -> gmeow_errors::Result<Vec<AdmittedProjection<'a>>> {
    programs
        .iter()
        .map(|program| program.admit(source))
        .collect()
}

/// Select exact typed products, never archive-wide `.rq` filename inference.
pub fn programs_from_archive(
    archive: &std::collections::BTreeMap<String, Vec<u8>>,
    profiles: &[&str],
    catalog: &GroundingCatalog,
) -> gmeow_errors::Result<Vec<ProjectionProfileProgram>> {
    profiles
        .iter()
        .map(|profile| {
            let filename = format!("{profile}.projection.json");
            let matches: Vec<_> = archive
                .iter()
                .filter(|(name, _)| {
                    name.as_str() == filename || name.ends_with(&format!("/{filename}"))
                })
                .collect();
            let [(_, bytes)] = matches.as_slice() else {
                return Err(Diag::of_kind(crate::error::Projection {
                    cause: None,
                    message: format!(
                        "selected projection {profile:?} requires exactly one {filename} product"
                    ),
                }));
            };
            let program = ProjectionProfileProgram::from_bytes(bytes, catalog)?;
            if program.payload.profile != *profile {
                return Err(Diag::of_kind(crate::error::Projection {
                    cause: None,
                    message: format!("{filename}: product declares a different profile"),
                }));
            }
            Ok(program)
        })
        .collect()
}

/// Installed consumers load exact native catalog evidence and explicitly named
/// typed products from the same authenticated bundle bytes.
pub fn prepared_from_bundle(
    bytes: &[u8],
    profiles: &[&str],
) -> gmeow_errors::Result<Vec<PreparedProjectionProfile>> {
    let graph = purrdf::gts::read_graph(bytes, true)?;
    let catalog = GroundingCatalog::from_graph(&graph)?;
    let archive = gmeow_gts_profile::archive::required_blob(&graph, "queries-archive").map_err(
        |mut diagnostic| {
            let operation = format!(
                "load required selected projection products {}",
                profiles
                    .iter()
                    .map(|profile| format!("{profile}.projection.json"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            diagnostic.inner_mut().message = format!("{operation}: {}", diagnostic.message());
            diagnostic.with_context(operation)
        },
    )?;
    programs_from_required_archive(&archive, profiles, &catalog)?
        .iter()
        .map(|program| PreparedProjectionProfile::prepare(program, &catalog))
        .collect()
}

/// Select exact shipped product occurrences through the existing bounded native
/// archive owner. A map would lose duplicate same-path occurrence evidence.
pub fn programs_from_required_archive(
    archive: &[u8],
    profiles: &[&str],
    catalog: &GroundingCatalog,
) -> gmeow_errors::Result<Vec<ProjectionProfileProgram>> {
    profiles
        .iter()
        .map(|profile| {
            let path = format!("{profile}.projection.json");
            let bytes = gmeow_gts_profile::archive::archive_member(
                archive,
                &path,
                gmeow_gts_profile::archive::MAX_NATIVE_MEMBER_BYTES,
            )?;
            let program = ProjectionProfileProgram::from_bytes(bytes, catalog)?;
            if program.payload.profile != *profile {
                return Err(Diag::of_kind(crate::error::Projection {
                    cause: None,
                    message: format!("{path}: product declares a different profile"),
                }));
            }
            Ok(program)
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests;
