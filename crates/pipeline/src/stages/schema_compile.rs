// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The ONE shared enriched-[`CompiledSchema`] builder every SHACL-derived schema
//! surface compiles through.
//!
//! [`crate::stages::json_schema`] and [`crate::stages::schemas`] (LinkML/TypeScript/
//! GraphQL, via `purrdf::shapes::{linkml,typescript,graphql}`) and
//! [`crate::stages::pydantic`] all need the SAME compiled-and-enriched JSON Schema:
//! the native `purrdf::shapes::json_schema::compile_schema` pass over the fresh SHACL
//! shape union, with the ontology's open value vocabularies folded in by
//! [`crate::stages::value_vocab::enrich_value_vocab_enums`]. Lifting the
//! compile+enrich+reserialize sequence here keeps ONE copy of the byte convention
//! (serde pretty + trailing LF) so every downstream emitter reads byte-identical
//! `$defs`.
//!
//! The compilation is ontology-complete: besides the SHACL-shaped properties it
//! projects the OWL/RDFS properties and open carrier classes of the run's OWL 2 DL
//! projection, which is the fresh `stage-compile-logic` product, never a disk read.
//!
//! [`CompiledSchema`]: purrdf::shapes::json_schema::CompiledSchema

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use purrdf::shapes::json_schema::{
    CompiledSchema, SchemaCompileRequest, SchemaCoverageClass, SchemaCoverageStatus,
    SchemaSparseCoverageReport, SchemaSurfaceMode, compile_schema_relation,
};

use crate::node::StageProduct;

mod ontology;

/// The enriched compiled schema and the eligible classes used for routing.
pub(crate) struct EnrichedSchema {
    /// The shared compiled and enriched schema every emitter consumes.
    pub(crate) compiled: CompiledSchema,
    /// Classes represented in the ontology coverage relation.
    pub(crate) classes: Vec<SchemaCoverageClass>,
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
    let mut by_status: BTreeMap<&'static str, BTreeSet<&str>> = BTreeMap::new();
    for property in coverage.properties() {
        if property.default.is_none() && property.classes.is_empty() {
            by_status
                .entry("no_eligible_class")
                .or_default()
                .insert(property.property_iri.as_str());
            continue;
        }
        for &status in &property.outcomes {
            by_status
                .entry(status_name(status))
                .or_default()
                .insert(property.property_iri.as_str());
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

/// Compile the SHACL `shapes` graph and the OWL projection `owl_projection` to an
/// ontology-complete JSON Schema, enrich it with the ontology's open
/// value-vocabulary enums, and return the reconstructed
/// [`purrdf::shapes::json_schema::CompiledSchema`] every schema-surface emitter
/// consumes, with its eligible classes.
///
/// `schema_json` is re-serialized via `serde_json::to_vec_pretty` plus a
/// trailing newline (the same byte convention `purrdf`'s own compiler uses).
///
/// # Errors
///
/// Returns a diagnostic when the OWL projection does not parse, when PurRDF refuses
/// the request (malformed or contradictory ontology axioms, key collisions, resource
/// ceilings) or when enrichment cannot read the ontology sources.
pub(crate) fn enriched_compiled_schema(
    root: &Path,
    shapes: &purrdf::shapes::shapes::Shapes,
    owl_projection: &[u8],
) -> Result<EnrichedSchema, gmeow_errors::Diag> {
    let ns = gmeow_ns::gmeow_json_schema_namespaces();
    let modules = crate::stages::value_vocab::load_ontology_store(root)?;
    let ontology = ontology::schema_ontology(owl_projection, &modules)?;
    let request =
        SchemaCompileRequest::new(shapes, &ns, &ontology, SchemaSurfaceMode::OntologyComplete);
    let mut control = crate::canon_control::admitted(purrdf::CANON_CORPUS_POLICY, None);
    let classes = {
        let coverage = request.sparse_coverage_report().map_err(|e| {
            gmeow_errors::Diag::from(e).with_context("derive ontology schema coverage")
        })?;
        report_coverage(&coverage);
        if coverage.properties().is_empty() {
            Vec::new()
        } else {
            coverage.classes().to_vec()
        }
    };
    let compilation = compile_schema_relation(&request, &mut control).map_err(|e| {
        gmeow_errors::Diag::from(e).with_context("compile ontology-complete JSON Schema")
    })?;
    drop(ontology);
    let CompiledSchema {
        schema_json,
        openapi_json,
        losses,
    } = compilation.compiled;
    let mut schema: serde_json::Value = serde_json::from_str(&schema_json).map_err(|e| {
        gmeow_errors::Diag::of_kind(crate::error::Parse {
            message: format!("parse compiled JSON Schema: {e}"),
        })
    })?;
    drop(schema_json);
    let onto_view = crate::stages::export::FoldView::new(&modules);
    crate::stages::value_vocab::enrich_value_vocab_enums(&mut schema, &ns, &onto_view);
    drop(modules);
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
        compiled: CompiledSchema {
            schema_json,
            openapi_json,
            losses,
        },
        classes,
    })
}
