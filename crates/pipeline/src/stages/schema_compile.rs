// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Compile the fresh shape union and OWL projection once for all schema exporters.
//! The DAG transports the enriched schema and model identities as stage artifacts.
//! Standalone model rendering uses the same compiler on the refreshed tree.

use super::json_schema::{JSON_SCHEMA_PATH, OPENAPI_PATH};
use purrdf::shapes::json_schema::CompiledSchema;
use purrdf::shapes::shapes::{Shapes, Target};
use purrdf::shapes::term::Term;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use purrdf::shapes::json_schema::{
    SchemaCompileRequest, SchemaCoverageStatus, SchemaSparseCoverageReport, SchemaSurfaceMode,
    compile_schema_relation,
};

use crate::node::StageProduct;

mod ontology;

pub(super) const SCHEMA_STAGE: &str = "stage-export-json-schema";
pub(super) const CLASSES_PATH: &str = "pipeline/schema-classes.json";

pub(super) struct EnrichedSchema {
    pub compiled: CompiledSchema,
    pub classes: SchemaClasses,
}

/// Active SHACL targets and synthesized open classes have distinct documentation rules.
/// Keep each IRI once, even when every property applies to the same class.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SchemaClasses {
    pub targets: BTreeSet<String>,
    pub synthesized: BTreeSet<String>,
}

impl SchemaClasses {
    pub(super) fn targets(shapes: &Shapes) -> gmeow_errors::Result<BTreeSet<String>> {
        let mut targets = BTreeSet::new();
        for shape in shapes.node_shapes.iter().filter(|shape| !shape.deactivated) {
            for target in &shape.targets {
                let iri = match target {
                    Target::Class(iri) => iri.as_str(),
                    Target::ImplicitClass(Term::NamedNode(iri)) => iri.as_str(),
                    Target::ImplicitClass(_) => {
                        return Err(transform_err("implicit class target is not an IRI".into()));
                    }
                    _ => continue,
                };
                targets.insert(iri.to_owned());
            }
        }
        Ok(targets)
    }

    pub(super) fn collect(
        targets: BTreeSet<String>,
        coverage: &SchemaSparseCoverageReport,
    ) -> Self {
        let synthesized = coverage
            .classes()
            .iter()
            .filter(|class| class.synthesized_open_class)
            .map(|class| class.class_iri.clone())
            .collect();
        Self {
            targets,
            synthesized,
        }
    }
}

fn fresh_artifact<'a>(
    upstream: &'a BTreeMap<String, StageProduct>,
    path: &str,
) -> gmeow_errors::Result<&'a [u8]> {
    upstream
        .get(SCHEMA_STAGE)
        .and_then(|product| product.artifact(path))
        .ok_or_else(|| transform_err(format!("{SCHEMA_STAGE} produced no {path}")))
}

/// Reuse this action's compiled documents. Compilation losses belong to the producer's
/// diagnostics graph. Each emitter reports only its own additional projection losses.
pub(super) fn fresh_schema(
    upstream: &BTreeMap<String, StageProduct>,
) -> gmeow_errors::Result<CompiledSchema> {
    let document = |path: &str| {
        std::str::from_utf8(fresh_artifact(upstream, path)?)
            .map(str::to_owned)
            .map_err(|e| transform_err(format!("read {path}: {e}")))
    };
    Ok(CompiledSchema {
        schema_json: document(JSON_SCHEMA_PATH)?,
        openapi_json: document(OPENAPI_PATH)?,
        losses: purrdf::LossLedger::new(),
    })
}

pub(super) fn fresh_classes(
    upstream: &BTreeMap<String, StageProduct>,
) -> gmeow_errors::Result<SchemaClasses> {
    serde_json::from_slice(fresh_artifact(upstream, CLASSES_PATH)?)
        .map_err(|e| transform_err(format!("read {CLASSES_PATH}: {e}")))
}

fn transform_err(message: String) -> gmeow_errors::Diag {
    gmeow_errors::Diag::of_kind(crate::error::Transform { message })
}

/// The fresh OWL 2 DL projection bytes from this run's `stage-compile-logic`
/// product. A missing product is a hard failure, never a stale disk read.
pub(crate) fn fresh_owl_projection<'a>(
    stage: &str,
    upstream: &'a BTreeMap<String, StageProduct>,
) -> Result<&'a [u8], gmeow_errors::Diag> {
    let path = crate::stages::compile_logic::OWL_DL_PATH;
    upstream
        .get("stage-compile-logic")
        .and_then(|product| product.artifact(path))
        .ok_or_else(|| {
            transform_err(format!(
                "{stage}: stage-compile-logic produced no {path} product; the ontology-complete \
                 schema surface cannot fall back to a stale disk read"
            ))
        })
}

/// The committed OWL 2 DL projection, for the standalone post-pipeline entry point
/// that runs against the already refreshed tree.
pub(crate) fn committed_owl_projection(root: &Path) -> Result<Vec<u8>, gmeow_errors::Diag> {
    let path = root.join(crate::stages::compile_logic::OWL_DL_PATH);
    std::fs::read(&path)
        .map_err(|e| transform_err(format!("read OWL projection {}: {e}", path.display())))
}

const fn status_name(status: SchemaCoverageStatus) -> &'static str {
    match status {
        SchemaCoverageStatus::HasShape => "has_shape",
        SchemaCoverageStatus::IncludedUnshaped => "included_unshaped",
        SchemaCoverageStatus::ExcludedShapedOnly => "excluded_shaped_only",
        SchemaCoverageStatus::ExcludedNamespace => "excluded_namespace",
        SchemaCoverageStatus::ExcludedDomain => "excluded_domain",
        SchemaCoverageStatus::ExcludedClosedShape => "excluded_closed_shape",
    }
}

/// Record the coverage manifest: one event per decision status, naming example
/// properties so no ontology property decision is silent.
fn report_coverage(coverage: &SchemaSparseCoverageReport) {
    let mut by_status: BTreeMap<&'static str, Vec<&str>> = BTreeMap::new();
    for property in coverage.properties() {
        if property.default.is_none() && property.classes.is_empty() {
            by_status
                .entry("no_eligible_class")
                .or_default()
                .push(property.property_iri.as_str());
            continue;
        }
        for &status in &property.outcomes {
            by_status
                .entry(status_name(status))
                .or_default()
                .push(&property.property_iri);
        }
    }
    for (status, properties) in by_status {
        let examples = properties
            .iter()
            .take(5)
            .copied()
            .collect::<Vec<_>>()
            .join(", ");
        tracing::info!(
            target: "schema_coverage",
            status,
            properties = properties.len(),
            examples = %examples,
            "ontology property coverage decision",
        );
    }
}

/// Index definitions by their borrowed JSON bytes. Validate skipped values
/// with the same reader policy as a full parse, including escaped strings.
pub(super) fn definitions<'a>(
    bytes: &'a [u8],
    path: &[&str],
) -> gmeow_errors::Result<BTreeMap<String, &'a [u8]>> {
    use purrdf_lex::json::{Limits, Reader};

    fn index<'a>(
        reader: &mut Reader<'a>,
        path: &[&str],
    ) -> gmeow_errors::Result<BTreeMap<String, &'a [u8]>> {
        let error = |e| transform_err(format!("read schema definitions: {e}"));
        reader.begin_object().map_err(error)?;
        let mut fields = BTreeMap::new();
        let mut nested = None;
        while let Some(name) = reader.next_key().map_err(error)? {
            let key = name.decode().map_err(error)?;
            if let Some((head, tail)) = path.split_first() {
                if key == *head {
                    if nested.is_some() {
                        return Err(transform_err(format!("duplicate schema member {key}")));
                    }
                    nested = Some(index(reader, tail)?);
                } else {
                    reader.check_value().map_err(error)?;
                }
            } else {
                let span = reader.check_value().map_err(error)?;
                let value = &reader.text().as_bytes()[span];
                if fields.insert(key.into_owned(), value).is_some() {
                    return Err(transform_err("duplicate schema definition".into()));
                }
            }
        }
        if let Some(head) = path.first() {
            return nested.ok_or_else(|| transform_err(format!("missing schema member {head}")));
        }
        Ok(fields)
    }

    let mut reader = Reader::from_slice(bytes, Limits::DEFAULT)
        .map_err(|e| transform_err(format!("read schema input: {e}")))?;
    let defs = index(&mut reader, path)?;
    reader
        .finish()
        .map_err(|e| transform_err(format!("finish schema input: {e}")))?;
    Ok(defs)
}

/// Compile the SHACL `shapes` graph and the OWL projection `owl_projection` to an
/// ontology-complete JSON Schema, enrich it with the ontology's open
/// value-vocabulary enums, and return the reconstructed
/// [`purrdf::shapes::json_schema::CompiledSchema`] every schema-surface emitter
/// consumes, with the class identities required for model routing.
///
/// `schema_json` is re-serialized via `serde_json::to_vec_pretty` plus a
/// trailing newline (the same byte convention `purrdf`'s own compiler uses).
///
/// # Errors
///
/// Returns a diagnostic when the OWL projection does not parse, when PurRDF refuses
/// the request (malformed or contradictory ontology axioms, key collisions, resource
/// ceilings) or when enrichment cannot read the ontology sources.
pub(super) fn enriched_compiled_schema(
    root: &Path,
    shapes: &purrdf::shapes::shapes::Shapes,
    owl_projection: &[u8],
) -> Result<EnrichedSchema, gmeow_errors::Diag> {
    let ns = gmeow_ns::gmeow_json_schema_namespaces();
    let onto = crate::stages::value_vocab::load_ontology_store(root)?;
    let targets = SchemaClasses::targets(shapes)?;
    let ontology = ontology::schema_ontology(owl_projection, &onto)?;
    let request =
        SchemaCompileRequest::new(shapes, &ns, &ontology, SchemaSurfaceMode::OntologyComplete);
    let mut control = crate::canon_control::admitted(purrdf::CANON_CORPUS_POLICY, None);
    let classes = {
        let coverage = request
            .sparse_coverage_report()
            .map_err(|e| transform_err(format!("derive ontology coverage: {e}")))?;
        report_coverage(&coverage);
        SchemaClasses::collect(targets, &coverage)
    };
    let compilation = compile_schema_relation(&request, &mut control)
        .map_err(|e| transform_err(format!("compile ontology-complete JSON Schema: {e}")))?;
    drop(ontology);
    let compiled = compilation.compiled;
    let mut schema: serde_json::Value =
        serde_json::from_str(&compiled.schema_json).map_err(|e| {
            gmeow_errors::Diag::of_kind(crate::error::Parse {
                message: format!("parse compiled JSON Schema: {e}"),
            })
        })?;
    drop(compiled.schema_json);
    crate::stages::value_vocab::enrich_value_vocab_enums(
        &mut schema,
        &ns,
        &crate::stages::export::FoldView::new(&onto),
    );
    drop(onto);
    let mut bytes = serde_json::to_vec_pretty(&schema).map_err(|e| {
        gmeow_errors::Diag::of_kind(crate::error::Parse {
            message: format!("serialize enriched JSON Schema: {e}"),
        })
    })?;
    bytes.push(b'\n');
    let schema_json = String::from_utf8(bytes).map_err(|e| {
        gmeow_errors::Diag::of_kind(crate::error::Parse {
            message: format!("enriched JSON Schema is not valid UTF-8: {e}"),
        })
    })?;
    Ok(EnrichedSchema {
        compiled: purrdf::shapes::json_schema::CompiledSchema {
            schema_json,
            openapi_json: compiled.openapi_json,
            losses: compiled.losses,
        },
        classes,
    })
}
