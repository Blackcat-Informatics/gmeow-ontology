// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Render LinkML, TypeScript and GraphQL from this run's enriched JSON Schema.
//! Only the LinkML projection rewrites property names.

use super::schema_compile::{SCHEMA_STAGE, fresh_schema};
use std::collections::BTreeMap;

use purrdf::shapes::graphql::{
    GRAPHQL_NAME_MAP_PATH as GRAPHQL_NAME_MAP_ARTIFACT,
    GRAPHQL_SCHEMA_PATH as GRAPHQL_SCHEMA_ARTIFACT, GraphqlConfig, emit_graphql,
};
use purrdf::shapes::linkml::{LinkmlConfig, LinkmlSlotRename, SanitizePolicy, emit_linkml};
use purrdf::shapes::typescript::{
    TYPESCRIPT_DECLARATION_PATH as TYPESCRIPT_DECLARATION_ARTIFACT, TypeScriptConfig,
    emit_typescript,
};

use crate::node::{Stage, StageInput, StageOutput, StageProduct};

/// The committed logical paths of the four schema artifacts owned by this stage.
pub const LINKML_PATH: &str = "generated/schemas/gmeow.linkml.yaml";
pub const TYPESCRIPT_PATH: &str = "generated/schemas/gmeow.ts";
pub const GRAPHQL_PATH: &str = "generated/schemas/gmeow.graphql";
/// Committed logical path of the GraphQL canonical name map (`name-map.json`):
/// the source-field/enum-value → GraphQL-name codec `emit_graphql` also
/// produces. Shipped rather than dropped — a value-vocabulary field/enum name
/// the GraphQL SDL renames is otherwise unrecoverable (no-optionality forbids
/// silently discarding a produced artifact).
pub const GRAPHQL_NAME_MAP_PATH: &str = "generated/schemas/gmeow.graphql.name-map.json";
pub const SCHEMA_PATHS: [&str; 4] = [
    LINKML_PATH,
    TYPESCRIPT_PATH,
    GRAPHQL_PATH,
    GRAPHQL_NAME_MAP_PATH,
];

const DESCRIPTION: &str = "GMEOW developer schema generated from canonical OWL. Lossy by design: restrictions, reification, standpoint, inverseOf, and temporal scope are dropped.";

fn schema_error(message: impl Into<String>) -> gmeow_errors::Diag {
    gmeow_errors::Diag::of_kind(crate::error::StageFailed {
        cause: None,
        stage: "stage-export-schemas".into(),
        message: message.into(),
    })
}

/// Every prefix a `$defs` property/class CURIE in the compiled schema can use:
/// the gmeow-owned ecosystem prefixes ([`gmeow_ns::gmeow_profile`] —
/// `gmeow`/`logic`/`lang`/`math`) plus the W3C builtins
/// `purrdf::shapes::json_schema::compile` ALWAYS merges in for CURIE compaction
/// (`xsd`/`rdf`/`rdfs`/`owl`/`sh` — e.g. an annotation property compacts to
/// `rdfs:label`), plus the `linkml` metamodel prefix [`LinkmlConfig`] requires.
/// A LinkML prefix map narrower than this set hard-fails `emit_linkml` on the
/// first property/class from an unregistered namespace.
fn linkml_prefixes() -> BTreeMap<String, String> {
    let profile = gmeow_ns::gmeow_profile();
    let mut prefixes: BTreeMap<String, String> = profile.prefixes.into_iter().collect();
    prefixes.insert(profile.prefix, profile.namespace);
    prefixes.insert(
        "xsd".to_string(),
        "http://www.w3.org/2001/XMLSchema#".to_string(),
    );
    prefixes.insert(
        "rdf".to_string(),
        "http://www.w3.org/1999/02/22-rdf-syntax-ns#".to_string(),
    );
    prefixes.insert(
        "rdfs".to_string(),
        "http://www.w3.org/2000/01/rdf-schema#".to_string(),
    );
    prefixes.insert(
        "owl".to_string(),
        "http://www.w3.org/2002/07/owl#".to_string(),
    );
    prefixes.insert("sh".to_string(), "http://www.w3.org/ns/shacl#".to_string());
    prefixes.insert("linkml".to_string(), "https://w3id.org/linkml/".to_string());
    prefixes
}

/// PurRDF owns slot naming and reports the original identity of every rename.
fn linkml_config() -> Result<LinkmlConfig, gmeow_errors::Diag> {
    LinkmlConfig::new(
        "https://blackcatinformatics.ca/gmeow/linkml",
        "gmeow",
        DESCRIPTION,
        "gmeow",
        linkml_prefixes(),
    )
    .map(|config| config.with_sanitize_policy(SanitizePolicy::Rename))
    .map_err(|e| schema_error(format!("build LinkmlConfig: {e}")))
}

/// The gmeow-owned TypeScript emitter configuration.
fn typescript_config() -> Result<TypeScriptConfig, gmeow_errors::Diag> {
    TypeScriptConfig::new("@blackcatinformatics/gmeow", DESCRIPTION, DESCRIPTION)
        .map_err(|e| schema_error(format!("build TypeScriptConfig: {e}")))
}

/// The gmeow-owned GraphQL emitter configuration. `GmeowScalar` is the
/// caller-owned fallback custom scalar for a value with no exact built-in
/// GraphQL carrier.
fn graphql_config() -> Result<GraphqlConfig, gmeow_errors::Diag> {
    GraphqlConfig::new("gmeow", DESCRIPTION, DESCRIPTION, "GmeowScalar")
        .map_err(|e| schema_error(format!("build GraphqlConfig: {e}")))
}

/// Aggregate one emitter's [`purrdf::LossLedger`] into a single `tracing` event
/// per `(code, note)` pair — mirrors [`crate::stages::json_schema::report_losses`]
/// so no emitter's projection losses are ever silently dropped. `surface`
/// identifies which of the three projections (`linkml` / `typescript` /
/// `graphql`) the ledger belongs to.
fn report_losses(surface: &str, losses: &purrdf::LossLedger) {
    let mut grouped: BTreeMap<(&str, &str), Vec<&purrdf::loss::LossSubject>> = BTreeMap::new();
    for loss in losses.entries() {
        grouped
            .entry((loss.code.as_ref(), loss.note.as_ref()))
            .or_default()
            .push(&loss.subject);
    }
    for ((construct, reason), mut shapes) in grouped {
        shapes.sort_unstable();
        shapes.dedup();
        let examples = shapes
            .iter()
            .take(5)
            .map(|subject| subject.text().unwrap_or_else(|| "<unlocated>".to_owned()))
            .collect::<Vec<_>>()
            .join(", ");
        let suffix = if shapes.len() > 5 {
            format!(" (+{} more)", shapes.len() - 5)
        } else {
            String::new()
        };
        tracing::info!(
            target: "schemas_loss",
            surface = surface,
            construct = construct,
            shapes = shapes.len(),
            reason = reason,
            examples = %format!("{examples}{suffix}"),
            "lossy drop projecting compiled JSON Schema to a developer schema surface",
        );
    }
}

/// Report native slot renames alongside the projection losses.
fn report_linkml_renames(renames: &[LinkmlSlotRename]) {
    if renames.is_empty() {
        return;
    }
    let examples: Vec<String> = renames
        .iter()
        .take(5)
        .map(|row| {
            format!(
                "{}: {} -> {}",
                row.source_class, row.source_name, row.new_slot_name
            )
        })
        .collect();
    let suffix = if renames.len() > 5 {
        format!(" (+{} more)", renames.len() - 5)
    } else {
        String::new()
    };
    tracing::info!(
        target: "schemas_loss",
        surface = "linkml",
        construct = "property-name",
        shapes = renames.len(),
        reason = "LinkML slot naming policy",
        examples = %format!("{}{suffix}", examples.join(", ")),
        "renamed properties for the LinkML surface",
    );
}

/// Render the three developer surfaces. Each package owns an additional copy of
/// its source schema, so keep only the published bytes between emitters.
fn render_schemas(
    compiled: purrdf::shapes::json_schema::CompiledSchema,
) -> Result<BTreeMap<String, Vec<u8>>, gmeow_errors::Diag> {
    let mut artifacts = BTreeMap::new();
    {
        let mut package = emit_typescript(&compiled, &typescript_config()?)
            .map_err(|e| schema_error(format!("emit_typescript: {e}")))?;
        report_losses("typescript", &package.losses);
        artifacts.insert(
            TYPESCRIPT_PATH.to_string(),
            package
                .artifacts
                .remove(TYPESCRIPT_DECLARATION_ARTIFACT)
                .ok_or_else(|| {
                    schema_error(format!(
                        "emit_typescript did not produce {TYPESCRIPT_DECLARATION_ARTIFACT:?}"
                    ))
                })?,
        );
    }
    {
        let mut package = emit_graphql(&compiled, &graphql_config()?)
            .map_err(|e| schema_error(format!("emit_graphql: {e}")))?;
        report_losses("graphql", &package.losses);
        for (source, destination) in [
            (GRAPHQL_SCHEMA_ARTIFACT, GRAPHQL_PATH),
            (GRAPHQL_NAME_MAP_ARTIFACT, GRAPHQL_NAME_MAP_PATH),
        ] {
            artifacts.insert(
                destination.to_string(),
                package.artifacts.remove(source).ok_or_else(|| {
                    schema_error(format!("emit_graphql did not produce {source:?}"))
                })?,
            );
        }
    }

    let linkml_package = emit_linkml(&compiled, &linkml_config()?)
        .map_err(|e| schema_error(format!("emit_linkml: {e}")))?;
    report_linkml_renames(&linkml_package.slot_renames);
    report_losses("linkml", &linkml_package.losses);
    artifacts.insert(LINKML_PATH.to_string(), linkml_package.yaml.into_bytes());
    Ok(artifacts)
}

/// The `stage-export-schemas` export-leaf stage.
pub struct SchemasStage {
    consumes: Vec<String>,
}

impl SchemasStage {
    /// Consume the schema producer's current product.
    pub fn new() -> Self {
        Self {
            consumes: vec![SCHEMA_STAGE.into()],
        }
    }
}

impl Default for SchemasStage {
    fn default() -> Self {
        Self::new()
    }
}

impl Stage for SchemasStage {
    fn id(&self) -> &str {
        "stage-export-schemas"
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        &self.consumes
    }
    fn resources(&self) -> &[String] {
        &*crate::node::MATERIALIZATION_RESOURCES
    }
    fn impl_version(&self) -> &str {
        "schemas.v6-shared-schema-native-slots"
    }
    fn run(&self, input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        let artifacts = render_schemas(fresh_schema(input.upstream)?)?;
        Ok(StageOutput::new(StageProduct::from_artifacts(
            self.id(),
            artifacts,
        )?))
    }
}

#[path = "schemas.tests.rs"]
#[cfg(test)]
mod tests;
