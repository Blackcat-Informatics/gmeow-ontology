// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

/// A lifted path must retain its RDF identity and requiredness through
/// LinkML slot naming. The other emitters still see the original key.
#[test]
fn lifted_path_retains_its_required_slot_and_original_identity() {
    let property = "gmeow:openehr/bloodpressure/existence/at0000";
    let compiled = purrdf::shapes::json_schema::CompiledSchema {
        schema_json: serde_json::json!({
            "$defs": { "Measurement": {
                "type": "object",
                "properties": { (property): { "type": "string" } },
                "required": [property]
            } }
        })
        .to_string(),
        openapi_json: String::new(),
        losses: purrdf::LossLedger::new(),
    };
    // gmeow-test-input: synthetic-only. One in-memory class with one required field.
    let artifacts = render_schemas(compiled).expect("all three developer projections");
    let yaml = std::str::from_utf8(&artifacts[LINKML_PATH]).expect("LinkML UTF-8");
    let document = purrdf::shapes::linkml::parse_linkml(yaml).expect("valid LinkML");
    let attributes = document.as_value()["classes"]["Measurement"]["attributes"]
        .as_object()
        .expect("measurement attributes");
    let (name, slot) = attributes.iter().next().expect("one renamed field");
    assert_ne!(name, property);
    assert_eq!(slot["slot_uri"], property);
    assert_eq!(slot["required"], true);
    for path in [TYPESCRIPT_PATH, GRAPHQL_NAME_MAP_PATH] {
        assert!(
            std::str::from_utf8(&artifacts[path])
                .expect("UTF-8 schema artifact")
                .contains(property)
        );
    }
}

fn repo_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .unwrap()
}

/// Authenticate all four published surfaces once. The actual LinkML document
/// must preserve value vocabulary enrichment and the multiplicity of the
/// operands of a rights constraint.
#[test]
fn schemas_stage_emits_all_authenticated_artifacts() {
    let stage = SchemasStage::new();
    assert_eq!(stage.id(), "stage-export-schemas");
    let mut artifacts = crate::fixture::stage_artifacts(&repo_root(), 1, stage.id())
        .expect("authenticated developer-schema projection");
    for path in SCHEMA_PATHS {
        assert!(!artifacts[path].is_empty(), "{path} is empty");
    }
    let bytes = artifacts.remove(LINKML_PATH).expect("authenticated LinkML");
    drop(artifacts);
    let text = std::str::from_utf8(&bytes).expect("LinkML UTF-8");
    let document = purrdf::shapes::linkml::parse_linkml(text).expect("valid LinkML");
    let schema = document.as_value();
    let stability = &schema["enums"]["TermStabilityEnum"]["permissible_values"];
    assert!(
        stability.get("gmeow:stabilityStable").is_some(),
        "missing stability vocabulary"
    );
    let member =
        &schema["classes"]["LogicalConstraint"]["attributes"]["gmeow:logicConstraintMember"];
    assert_eq!(
        member["multivalued"].as_bool(),
        Some(true),
        "LogicalConstraint.logicConstraintMember must allow multiple operands"
    );
}
