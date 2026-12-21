// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Caller-owned routing and ontology documentation for the native model emitter.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use gmeow_docs::model::{DocTerm, DocsModel};
use gmeow_docs::slug::{pydantic_module_slug, term_slug};
use purrdf::shapes::json_schema::{CompiledSchema, SchemaCoverageClass};
use purrdf::shapes::pydantic::{
    PydanticClassConfig, PydanticConfig, PydanticModuleConfig, PydanticPackageTopology,
};
use purrdf::shapes::shapes::{Shapes, Target};
use purrdf::shapes::term::Term;
use purrdf_lex::json::Value;

use super::{MODELS_DOCSTRING, PACKAGE_DOCSTRING, PACKAGE_NAME, err};

const SHARED_MODULE: &str = "schema_helpers";
pub(super) const MANIFEST_VOCABULARY: &str = "slices/vocabulary.ttl";

/// Read the classes and documentation owned by the slice manifest vocabulary.
pub(super) fn manifest_classes(
    bytes: &[u8],
) -> Result<BTreeMap<String, String>, gmeow_errors::Diag> {
    use gmeow_errors::abox::{RDFS_IS_DEFINED_BY, RDFS_LABEL, SKOS_DEFINITION};
    use gmeow_logic_compile::ingest::{DslTerm, DslView};

    const OWNER: &str = "https://blackcatinformatics.ca/gmeow/slice-dsl";
    let dataset = purrdf::parse_dataset(bytes, "text/turtle", None).map_err(|e| {
        gmeow_errors::Diag::from(e).with_context(format!("parse {MANIFEST_VOCABULARY}"))
    })?;
    let view = DslView::new(&dataset);
    if !view
        .subjects_of_type(gmeow_ns::LOGIC_ONTOLOGY)
        .iter()
        .any(|iri| iri == OWNER)
    {
        return Err(err(format!("{MANIFEST_VOCABULARY} must declare {OWNER}")));
    }
    let mut classes = BTreeMap::new();
    for iri in view.subjects_of_type(gmeow_ns::LOGIC_CLASS) {
        if !iri.starts_with(gmeow_ns::GMEOW_NS)
            || !matches!(view.objects_of(&iri, RDFS_IS_DEFINED_BY).as_slice(),
                [DslTerm::Iri(owner)] if owner == OWNER)
        {
            return Err(err(format!(
                "{MANIFEST_VOCABULARY} has invalid class ownership for {iri}"
            )));
        }
        let text = |predicate| {
            let values = view.object_literals(&iri, predicate);
            match values.as_slice() {
                [value] if !value.trim().is_empty() => Ok(value.clone()),
                _ => Err(err(format!(
                    "{MANIFEST_VOCABULARY} requires one nonempty {predicate} for {iri}"
                ))),
            }
        };
        let label = text(RDFS_LABEL)?;
        let definition = text(SKOS_DEFINITION)?;
        classes.insert(
            iri.clone(),
            format!("{label}.\n\n{definition}\n\nIRI: {iri}\nSource: {MANIFEST_VOCABULARY}"),
        );
    }
    Ok(classes)
}

fn class_docstring(term: &DocTerm) -> String {
    let mut text = format!("{}.\n\n", term.label.as_deref().unwrap_or(&term.curie));
    if let Some(definition) = &term.definition {
        let _ = writeln!(text, "{definition}\n");
    }
    for (heading, values) in [
        ("When to use", &term.use_when),
        ("When to avoid", &term.avoid_when),
        ("How to use", &term.how_to_use),
        ("Examples", &term.examples),
    ] {
        if !values.is_empty() {
            let _ = writeln!(text, "{heading}:");
            for value in values {
                let _ = writeln!(text, "    - {value}");
            }
            text.push('\n');
        }
    }
    let _ = writeln!(
        text,
        "Usage:\n    >>> import gmeow_models.{}\n",
        pydantic_module_slug(&term.owner_slice)
    );
    let _ = writeln!(text, "IRI: {}\nCURIE: {}", term.iri, term.curie);
    let _ = writeln!(
        text,
        "Documentation: https://blackcatinformatics.ca/gmeow/terms/{}/",
        term_slug(term)
    );
    text
}

/// Route every compiled definition. Ontology classes require real term documentation;
/// importer-owned targets, envelopes, enums and structural helpers have an explicit
/// shared home and never acquire an invented ontology identity.
pub(super) fn config(
    compiled: &CompiledSchema,
    shapes: &Shapes,
    model: &DocsModel,
    classes: &[SchemaCoverageClass],
    manifest_classes: &BTreeMap<String, String>,
) -> Result<PydanticConfig, gmeow_errors::Diag> {
    let ns = gmeow_ns::gmeow_json_schema_namespaces();
    let schema: Value = purrdf_lex::json::read(&compiled.schema_json)
        .map_err(|e| err(format!("read model definitions: {e}")))?;
    let defs = schema
        .get("$defs")
        .and_then(Value::as_object)
        .ok_or_else(|| err("compiled model schema has no $defs object"))?;
    let mut required = BTreeSet::new();
    let mut target_iris = BTreeMap::new();
    for shape in shapes.node_shapes.iter().filter(|shape| !shape.deactivated) {
        for target in &shape.targets {
            let iri = match target {
                Target::Class(iri) => Some(iri.as_str()),
                Target::ImplicitClass(Term::NamedNode(iri)) => Some(iri.as_str()),
                Target::ImplicitClass(_) => return Err(err("implicit class target is not an IRI")),
                _ => None,
            };
            if let Some(iri) = iri {
                let key = ns.def_key(iri);
                if let Some(previous) = target_iris.insert(key.clone(), iri)
                    && previous != iri
                {
                    return Err(err(format!(
                        "model target identity collision for {key}: {previous} and {iri}"
                    )));
                }
                if gmeow_ns::registered_term_namespace(iri).is_some()
                    && crate::stages::compile_logic::imported_opt_source(iri).is_none()
                {
                    required.insert(key);
                }
            }
        }
    }
    // A carrier class PurRDF synthesizes for an ontology-only class has no SHACL target.
    // It is an ontology class like any targeted one: its identity joins the target table
    // and it must resolve to a documented slice term, so none can reach the shared module.
    for class in classes.iter().filter(|class| class.synthesized_open_class) {
        let iri = class.class_iri.as_str();
        let key = ns.def_key(iri);
        if !defs.contains_key(&key) {
            return Err(err(format!(
                "synthesized carrier class {iri} has no compiled definition {key}"
            )));
        }
        if let Some(previous) = target_iris.insert(key.clone(), iri)
            && previous != iri
        {
            return Err(err(format!(
                "model target identity collision for {key}: {previous} and {iri}"
            )));
        }
        required.insert(key);
    }
    let mut terms = BTreeMap::new();
    for term in &model.terms {
        let key = ns.def_key(&term.iri);
        if let Some(previous) = terms.insert(key, term)
            && (previous.iri != term.iri || previous.owner_slice != term.owner_slice)
        {
            return Err(err(format!(
                "model definition identity collision for {}",
                term.iri
            )));
        }
    }
    let slices: BTreeMap<_, _> = model.slices.iter().map(|s| (s.iri.as_str(), s)).collect();
    let mut modules = BTreeMap::<String, (String, String)>::new();
    let mut classes = Vec::new();
    for (key, _) in defs.iter() {
        let (module, docstring, metadata) = if let Some(term) = terms.get(key) {
            if let Some(target) = target_iris.get(key)
                && *target != term.iri
            {
                return Err(err(format!(
                    "model documentation identity mismatch for {key}: target {target}, term {}",
                    term.iri
                )));
            }
            if term.content_digest.is_empty() {
                return Err(err(format!(
                    "model term {} has no definition digest",
                    term.iri
                )));
            }
            let slice = slices.get(term.owner_slice.as_str()).ok_or_else(|| {
                err(format!(
                    "model term {} has no owning slice {}",
                    term.iri, term.owner_slice
                ))
            })?;
            let module = pydantic_module_slug(&slice.iri);
            if module == SHARED_MODULE {
                return Err(err(format!(
                    "slice {} collides with the shared schema module",
                    slice.iri
                )));
            }
            let tier = slice
                .tier
                .as_ref()
                .map_or("unspecified".to_string(), |tier| format!("{tier:?}"));
            let docs = format!(
                "GMEOW models — slice {}.\n\nSlice IRI: {}\nTier: {}\nDOI: {}\n",
                slice
                    .title
                    .as_deref()
                    .or(slice.label.as_deref())
                    .unwrap_or(&slice.iri),
                slice.iri,
                tier,
                slice.identifier.as_deref().unwrap_or("not assigned")
            );
            if let Some((owner, _)) = modules.get(&module)
                && owner != &slice.iri
            {
                return Err(err(format!(
                    "slices {owner} and {} collide at model module {module}",
                    slice.iri
                )));
            }
            modules.insert(module.clone(), (slice.iri.clone(), docs));
            let docs_url = format!(
                "https://blackcatinformatics.ca/gmeow/terms/{}/",
                term_slug(term)
            );
            let metadata = BTreeMap::from([
                ("$id".into(), Value::from(term.iri.clone())),
                ("iri".into(), Value::from(term.iri.clone())),
                ("curie".into(), Value::from(term.curie.clone())),
                (
                    "definitionDigest".into(),
                    Value::from(term.content_digest.clone()),
                ),
                ("documentation".into(), Value::from(docs_url)),
            ]);
            (module, class_docstring(term), metadata)
        } else if let Some(iri) = target_iris.get(key)
            && let Some(documentation) = manifest_classes.get(*iri)
        {
            modules.entry(SHARED_MODULE.into()).or_insert_with(|| {
                (
                    String::new(),
                    "Slice manifest vocabulary and shared schema definitions.".into(),
                )
            });
            let metadata = BTreeMap::from([
                ("sourceClass".into(), Value::from(*iri)),
                ("sourceArtifact".into(), Value::from(MANIFEST_VOCABULARY)),
            ]);
            (SHARED_MODULE.into(), documentation.clone(), metadata)
        } else {
            if required.contains(key) {
                return Err(err(format!(
                    "compiled ontology class {key} has no term documentation"
                )));
            }
            modules.entry(SHARED_MODULE.into()).or_insert_with(|| {
                (
                    String::new(),
                    "Slice manifest vocabulary and shared schema definitions.".into(),
                )
            });
            let (docstring, metadata) = target_iris.get(key)
                .and_then(|iri| crate::stages::compile_logic::imported_opt_source(iri)
                    .map(|source| (*iri, source)))
                .map_or_else(
                    || (format!("Compiled schema definition {key}; see the packed JSON Schema $defs."), BTreeMap::new()),
                    |(iri, source)| (
                        format!("Imported validation class {iri}.\nSource template: {source}\nSee the packed JSON Schema $defs."),
                        BTreeMap::from([
                            ("sourceClass".into(), Value::from(iri)),
                            ("sourceArtifact".into(), Value::from(source)),
                        ]),
                    ),
                );
            (SHARED_MODULE.into(), docstring, metadata)
        };
        classes.push(
            PydanticClassConfig::new(key, module, docstring, metadata)
                .map_err(|e| err(format!("configure model {key}: {e}")))?,
        );
    }
    let modules = modules
        .into_iter()
        .map(|(path, (_, docs))| {
            PydanticModuleConfig::new(path, docs)
                .map_err(|e| err(format!("configure model module: {e}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let topology = PydanticPackageTopology::new(modules, classes)
        .map_err(|e| err(format!("configure model topology: {e}")))?;
    PydanticConfig::new(PACKAGE_NAME, PACKAGE_DOCSTRING, MODELS_DOCSTRING)
        .and_then(|base| base.with_topology(topology))
        .map_err(|e| err(format!("configure Pydantic package: {e}")))
}

/// Generate the package navigation index from the same admitted topology.
pub(super) fn readme(config: &PydanticConfig) -> Result<Vec<u8>, gmeow_errors::Diag> {
    let topology = config
        .topology()
        .ok_or_else(|| err("model package requires routed topology"))?;
    let mut text = String::from(
        "# GMEOW ontology models\n\nPydantic v2 models from the shared ontology-complete schema. Each ontology model carries\nits IRI, CURIE, definition digest and documentation link in `model_config[\"json_schema_extra\"]`.\n\nImport a slice module, for example `import gmeow_models.tags`. Root package imports\nresolve cross-module references. Generated schema helpers live in `schema_helpers`.\n\n| Module | Source |\n| --- | --- |\n",
    );
    for module in topology.modules().keys() {
        let _ = writeln!(text, "| `gmeow_models.{module}` | `{module}.py` |");
    }
    text.push_str("\nImported template classes in `schema_helpers` retain their source class IRI and template path\nin `sourceClass` and `sourceArtifact`; they do not claim a slice term definition digest.\n");
    text.push_str("\nThese models project the SHACL-shaped properties together with the OWL and RDFS\nproperties of the ontology as optional fields. Logical entailments remain in the RDF\nontology.\n");
    Ok(text.into_bytes())
}
