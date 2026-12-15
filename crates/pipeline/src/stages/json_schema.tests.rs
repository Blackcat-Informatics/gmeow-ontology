// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

/// A lifted restriction still constrains the named class and exposes its property.
/// An authored domain excludes unrelated classes, while a domainless field stays open.
#[test]
fn schema_publication_preserves_restrictions_and_authored_property_scope() {
    let root = tempfile::tempdir().expect("isolated schema sources");
    let slice = root.path().join("slices/core/example");
    std::fs::create_dir_all(&slice).expect("synthetic slice");
    std::fs::write(
        slice.join("module.ttl"),
        br#"
        @prefix g: <https://blackcatinformatics.ca/gmeow/> .
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
        @prefix l: <https://blackcatinformatics.ca/logic/> .
        g:owner rdfs:domain g:Cat ; rdfs:range g:Person .
        g:tag l:domain l:Thing .
        g:member rdfs:domain [ a l:Class ; l:unionOf ( g:Cat g:Person ) ] .
    "#,
    )
    .expect("authored property signature");
    let owl = br#"
        @prefix g: <https://blackcatinformatics.ca/gmeow/> .
        @prefix r: <https://blackcatinformatics.ca/logic/restriction/> .
        @prefix owl: <http://www.w3.org/2002/07/owl#> .
        @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
        g:Cat a owl:Class ; rdfs:subClassOf r:012345abcdef .
        r:012345abcdef a owl:Restriction ; owl:onProperty g:owner ; owl:someValuesFrom g:Person .
        g:Person a owl:Class .
        g:Place a owl:Class .
        g:friend a owl:ObjectProperty .
        g:tag a owl:ObjectProperty ; rdfs:domain owl:Thing ; owl:inverseOf g:taggedBy .
        g:taggedBy a owl:ObjectProperty ; rdfs:range owl:Thing .
        g:member a owl:ObjectProperty .
    "#;
    let result = crate::stages::schema_compile::enriched_compiled_schema(
        root.path(),
        &purrdf::shapes::shapes::Shapes::default(),
        owl,
    )
    .expect("compile the synthetic ontology");
    assert_eq!(result.classes.synthesized.len(), 3);
    let schema: serde_json::Value =
        serde_json::from_str(&result.compiled.schema_json).expect("valid schema");
    let defs = &schema["$defs"];
    assert!(defs["Cat"]["properties"].get("gmeow:owner").is_some());
    assert!(defs["Person"]["properties"].get("gmeow:owner").is_none());
    for class in ["Cat", "Person", "Place"] {
        let fields = &defs[class]["properties"];
        assert!(fields.get("gmeow:friend").is_some());
        assert!(fields.get("gmeow:tag").is_some());
        assert_eq!(fields.get("gmeow:member").is_some(), class != "Place");
    }
}

/// Changing only the OWL bytes invalidates schema compilation on both live and
/// receipt-only admission. Unrelated reports from the same producer stay out of the key.
#[test]
fn schema_publication_keys_the_fresh_owl_projection() {
    use crate::cache::{PipelineCache, ReceiptOutputSelection, StageKeyContext};
    use crate::node::{CachePolicy, StageStability};
    use crate::scheduler::{action_key_context, action_key_context_from_receipts};
    use crate::stages::compile_logic::{
        OWL_DL_PATH, PROCEDURAL_CONSTRAINTS_PATH, VALIDATION_SHAPES_TTL_PATH,
    };

    let spec = crate::run::full_spec();
    let bound = crate::loader::bind(
        &spec,
        &spec.validate().expect("valid pipeline"),
        &crate::registry::default_registry(),
    )
    .expect("the production stages agree with the dataflow");
    let stage = bound
        .iter()
        .find(|stage| stage.id() == SCHEMA_STAGE)
        .expect("schema stage");
    let root = tempfile::tempdir().expect("scratch input tree");
    std::fs::create_dir(root.path().join("slices")).expect("empty ontology sources");
    let graphs = crate::stages::compile_logic::carrier_entity_list();
    let mut builder = purrdf::RdfDatasetBuilder::new();
    for graph in &graphs {
        let name = builder.intern_iri(graph).expect("carrier graph name");
        builder.declare_named_graph(name).expect("carrier graph");
    }
    let dataset = builder.freeze().expect("fixed logical graphs");
    let context = |owl: u8, report: u8| {
        let producer = "stage-compile-logic";
        let artifacts = BTreeMap::from([
            (OWL_DL_PATH.to_owned(), vec![owl]),
            (PROCEDURAL_CONSTRAINTS_PATH.to_owned(), vec![]),
            (VALIDATION_SHAPES_TTL_PATH.to_owned(), vec![]),
            ("generated/report.txt".to_owned(), vec![report]),
        ]);
        let selection = ReceiptOutputSelection {
            graphs: graphs.clone(),
            logical_artifacts: artifacts.keys().cloned().collect(),
            ..Default::default()
        };
        let product = StageProduct::from_artifacts_over(producer, dataset.clone(), artifacts)
            .expect("logic product");
        let receipt = PipelineCache::receipt_only(
            &StageKeyContext::new(producer, "test", Vec::new(), Vec::new()),
            StageStability::StablePrefix.iri(),
            CachePolicy::Persistent.iri(),
            &selection,
            &product,
        )
        .expect("authenticated logic receipt");
        let live = action_key_context(
            stage.as_ref(),
            root.path(),
            &BTreeMap::from([(producer.into(), product)]),
        )
        .expect("live key");
        let stored = action_key_context_from_receipts(
            stage.as_ref(),
            root.path(),
            &BTreeMap::from([(producer.into(), receipt)]),
        )
        .expect("receipt key");
        assert_eq!(live, stored);
        live
    };
    let initial = context(1, 1);
    assert_ne!(initial, context(2, 1));
    assert_eq!(initial, context(1, 2));
}

#[test]
fn schema_publication_carries_located_losses_and_exact_artifacts() {
    use std::borrow::Cow;
    let mut losses = purrdf::LossLedger::new();
    for subject in ["urn:constraint:a", "urn:constraint:b"] {
        losses.record(purrdf::LossEntry {
            code: Cow::Borrowed("schema.unrepresentable"),
            from: Cow::Borrowed("shacl"),
            to: Cow::Borrowed("json-schema"),
            note: Cow::Borrowed("cross-node constraint is not representable"),
            site: purrdf::loss::LossSite::Document {
                path: Some("authored.ttl".into()),
                line: None,
                column: None,
            },
            subject: purrdf::loss::LossSubject::Term(purrdf::loss::LossTerm::Iri(subject.into())),
            detail: Vec::new(),
        });
    }
    let output = publish_schema(
        "stage-export-json-schema",
        purrdf::shapes::json_schema::CompiledSchema {
            schema_json: "{\"$defs\":{}}\n".into(),
            openapi_json: "{\"openapi\":\"3.1.0\"}\n".into(),
            losses,
        },
        &SchemaClasses {
            targets: Default::default(),
            synthesized: Default::default(),
        },
    )
    .unwrap();
    assert_eq!(
        output.product.artifacts()[JSON_SCHEMA_PATH],
        b"{\"$defs\":{}}\n"
    );
    assert_eq!(
        output.product.artifacts()[OPENAPI_PATH],
        b"{\"openapi\":\"3.1.0\"}\n"
    );
    assert_eq!(output.diags.len(), 2);
    assert_eq!(
        serde_json::to_vec(&output.diags).unwrap(),
        serde_json::to_vec(&output.product.diag_nodes()).unwrap()
    );
    let mut replay = gmeow_errors::DiagLedger::new();
    replay.replay(output.product.diag_nodes());
    assert_ne!(replay.verdict(), gmeow_errors::GateVerdict::Fatal);
    let report = replay.project_report("json-schema");
    let subjects: std::collections::BTreeSet<_> = report
        .findings
        .iter()
        .map(|finding| finding.source_focus.as_deref().unwrap())
        .collect();
    assert_eq!(
        subjects,
        std::collections::BTreeSet::from(["urn:constraint:a", "urn:constraint:b"])
    );
    for finding in &report.findings {
        assert!(
            finding
                .detail
                .as_ref()
                .unwrap()
                .contains("shacl → json-schema")
        );
    }
    let rdf = gmeow_errors::render::to_gmeow_rdf(&report);
    let quads: Vec<_> = output.product.dataset().owned_quads().collect();
    assert!(!quads.is_empty());
    for subject in ["urn:constraint:a", "urn:constraint:b"] {
        let value = purrdf::RdfTerm::literal(purrdf::RdfLiteral::simple(subject));
        assert!(quads.iter().any(|quad| {
            quad.predicate == "https://blackcatinformatics.ca/gmeow/findingSourceFocusIdentity"
                && quad.object == value
        }));
    }
    assert!(quads.iter().any(|quad| {
        quad.predicate == "https://blackcatinformatics.ca/gmeow/findingLocationPath"
            && quad.object == purrdf::RdfTerm::literal(purrdf::RdfLiteral::simple("authored.ttl"))
    }));
    assert!(rdf.contains("schema.unrepresentable"));
    assert!(rdf.contains("shacl → json-schema"));
    let message = "shacl → json-schema: cross-node constraint is not representable";
    assert!(quads.iter().any(|quad| {
        quad.predicate == "https://blackcatinformatics.ca/gmeow/findingMessage"
            && matches!(&quad.object, purrdf::RdfTerm::Literal(literal)
                if literal.lexical_form.starts_with(message))
    }));
    assert!(quads.iter().all(|quad| quad.graph_name.as_ref()
        == Some(&purrdf::RdfTerm::iri(
            crate::stages::carrier::GRAPH_DIAGNOSTICS
        ))));
}

#[test]
fn schema_publication_attests_empty_diagnostics_without_synthetic_findings() {
    let output = publish_schema(
        "stage-export-json-schema",
        purrdf::shapes::json_schema::CompiledSchema {
            schema_json: "{}\n".into(),
            openapi_json: "{}\n".into(),
            losses: purrdf::LossLedger::new(),
        },
        &SchemaClasses {
            targets: Default::default(),
            synthesized: Default::default(),
        },
    )
    .unwrap();
    assert!(output.diags.is_empty());
    assert!(output.product.diag_nodes().is_empty());
    assert!(
        crate::bundle::bundle_rep_blob(
            output.product.bundle(),
            crate::stages::carrier::REP_DIAG_NODES
        )
        .is_some()
    );
    assert!(
        output
            .product
            .dataset()
            .owned_named_graphs()
            .any(|graph| graph == purrdf::RdfTerm::iri(crate::stages::carrier::GRAPH_DIAGNOSTICS))
    );
}

#[test]
fn schema_publication_matches_authored_dataflow_and_attachments() {
    let declared = crate::loader::PipelineSpec::from_turtle(&[include_str!(
        "../../../../slices/core/pipeline/module.ttl"
    )])
    .unwrap();
    let declared = declared.stage("stage-export-json-schema").unwrap();
    let implementation = JsonSchemaStage::new();
    let mut actual = declared.dataflow_entities.clone();
    let mut expected = implementation.consumed_entities().to_vec();
    for (_, entities) in actual.iter_mut().chain(expected.iter_mut()) {
        entities.sort();
    }
    actual.sort();
    expected.sort();
    assert_eq!(actual, expected);
    assert_eq!(
        declared.attaches_graphs.as_slice(),
        implementation.attaches_graphs()
    );
    assert_eq!(
        declared.attaches_blob_reps.as_slice(),
        implementation.attaches_blob_reps()
    );
}

#[test]
fn schema_publication_preserves_distinct_loss_targets_in_rdf() {
    let mut losses = purrdf::LossLedger::new();
    for target in ["json-schema", "openapi"] {
        losses.record(purrdf::LossEntry {
            code: "schema.unrepresentable".into(),
            from: "shacl".into(),
            to: target.into(),
            note: "cross-node constraint is not representable".into(),
            site: purrdf::loss::LossSite::Document {
                path: Some("authored.ttl".into()),
                line: None,
                column: None,
            },
            subject: purrdf::loss::LossSubject::Term(purrdf::loss::LossTerm::Iri(
                "urn:constraint".into(),
            )),
            detail: Vec::new(),
        });
    }
    let output = publish_schema(
        "stage-export-json-schema",
        purrdf::shapes::json_schema::CompiledSchema {
            schema_json: "{}\n".into(),
            openapi_json: "{}\n".into(),
            losses,
        },
        &SchemaClasses {
            targets: Default::default(),
            synthesized: Default::default(),
        },
    )
    .unwrap();
    assert_eq!(output.diags.len(), 2, "one witness per loss target");
    assert!(output.diags.iter().all(|node| node.observations.len() == 1));
    let quads: Vec<_> = output.product.dataset().owned_quads().collect();
    for target in ["json-schema", "openapi"] {
        let message = format!("shacl → {target}: cross-node constraint is not representable");
        assert!(quads.iter().any(|quad| {
            quad.predicate == "https://blackcatinformatics.ca/gmeow/findingMessage"
                && matches!(&quad.object, purrdf::RdfTerm::Literal(literal)
                    if literal.lexical_form.starts_with(&message))
        }));
    }
}

#[test]
fn schema_publication_preserves_opaque_locator_values_in_both_rdf_surfaces() {
    let graph = crate::stages::carrier::GRAPH_DIAGNOSTICS;
    let logical = "constraint role: <literal> \"quoted\"";
    let focus = "not an IRI [_:scope]";
    let mut finding = gmeow_errors::Finding::new(
        gmeow_errors::Severity::Note,
        "schema.locator",
        "source context",
    );
    finding.source_focus = Some(focus.into());
    finding.add_location(gmeow_errors::Location::new(
        None,
        Some(0),
        Some(0),
        Some(logical.into()),
    ));
    let mut report = gmeow_errors::Report::new("json-schema");
    report.add_finding(finding);
    let text = gmeow_errors::render::to_gmeow_rdf_in_graph(&report, graph);
    let parsed = purrdf::parse_dataset(text.as_bytes(), "application/n-quads", None).unwrap();
    let mut builder = purrdf::RdfDatasetBuilder::new();
    gmeow_errors::render::append_gmeow_findings(&report, graph, &mut builder).unwrap();
    let native = builder.freeze().unwrap();
    let rows: Vec<_> = native.owned_quads().collect();
    for (predicate, value) in [
        ("findingLocationLogical", logical),
        ("findingSourceFocusIdentity", focus),
    ] {
        assert!(rows.iter().any(|row| {
            row.predicate == format!("https://blackcatinformatics.ca/gmeow/{predicate}")
                && row.object == purrdf::RdfTerm::literal(purrdf::RdfLiteral::simple(value))
        }));
    }
    let parsed_rows: Vec<_> = parsed.owned_quads().collect();
    assert_eq!(rows.len(), parsed_rows.len());
    for row in rows {
        assert!(parsed_rows.contains(&row));
    }
}

fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .unwrap()
}

#[test]
fn json_schema_stage_emits_valid_authenticated_artifacts() {
    let root = repo_root();
    let first = crate::fixture::stage_artifacts(&root, 1, "stage-export-json-schema")
        .expect("authenticated JSON Schema projection");

    let schema_bytes = first
        .get(JSON_SCHEMA_PATH)
        .expect("schema artifact present");
    let openapi_bytes = first.get(OPENAPI_PATH).expect("openapi artifact present");

    // Both parse as JSON.
    let schema: serde_json::Value =
        serde_json::from_slice(schema_bytes).expect("schema is valid JSON");
    let _openapi: serde_json::Value =
        serde_json::from_slice(openapi_bytes).expect("openapi is valid JSON");

    // The schema has a non-empty `$defs` object.
    let defs = schema
        .get("$defs")
        .and_then(|v| v.as_object())
        .expect("schema has a $defs object");
    assert!(!defs.is_empty(), "$defs must be non-empty");

    for path in [CARD_SCHEMA_PATH, FINDING_SCHEMA_PATH] {
        assert!(first.contains_key(path), "missing {path}");
    }
}

/// Recursively collect every `#/$defs/<name>` ref reachable from a value.
fn collect_def_refs(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::String(r)) = map.get("$ref")
                && let Some(name) = r.strip_prefix("#/$defs/")
            {
                out.push(name.to_owned());
            }
            for child in map.values() {
                collect_def_refs(child, out);
            }
        }
        serde_json::Value::Array(items) => {
            for child in items {
                collect_def_refs(child, out);
            }
        }
        _ => {}
    }
}

/// Corpus self-consistency invariant: compiling over the REAL repo
/// shape union must produce ZERO dangling `$ref`s — every `#/$defs/<name>`
/// the schema references must resolve to an emitted `$def`. This guards the
/// real corpus against the dangling-ref bug a draft-2020-12 validator rejects
/// (`Pointer '/$defs/<name>' does not exist`).
#[test]
fn json_schema_corpus_has_no_dangling_refs() {
    let root = repo_root();
    let artifacts = crate::fixture::stage_artifacts(&root, 1, "stage-export-json-schema")
        .expect("authenticated JSON Schema projection");
    let schema: serde_json::Value = serde_json::from_slice(
        artifacts
            .get(JSON_SCHEMA_PATH)
            .expect("schema artifact present"),
    )
    .expect("schema is valid JSON");

    let defs: std::collections::BTreeSet<String> = schema
        .get("$defs")
        .and_then(|v| v.as_object())
        .expect("$defs object")
        .keys()
        .cloned()
        .collect();

    let mut refs = Vec::new();
    collect_def_refs(&schema, &mut refs);
    assert!(!refs.is_empty(), "expected refs in the real corpus schema");

    let dangling: Vec<&String> = refs.iter().filter(|r| !defs.contains(*r)).collect();
    assert!(
        dangling.is_empty(),
        "schema references {} dangling $defs over the real corpus: {:?}",
        dangling.len(),
        dangling
    );
}
