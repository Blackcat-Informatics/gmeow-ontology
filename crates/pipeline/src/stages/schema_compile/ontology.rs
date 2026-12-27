// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Prepare the ontology input for the schema compiler. The shipped OWL projection
//! retains its original identifiers and the authored modules retain their signatures.

use std::collections::BTreeSet;
use std::sync::Arc;

use gmeow_logic_compile::graphutil::default_graph_pattern;
use gmeow_logic_compile::ingest::{DslTerm, DslView};
use gmeow_logic_compile::lists::{
    CLASS_EXPRESSION_PREFIX, ENUMERATION_PREFIX, RDF_FIRST, RDF_NIL, RDF_REST,
};
use gmeow_logic_compile::projections::rdf::owl_class_iri;
use gmeow_ns::{
    RDFS_DOMAIN, RDFS_RANGE, RDFS_SUB_PROPERTY_OF, SchemaPredicateRole, schema_predicate_role,
};
use purrdf::{BlankScope, GraphMatch, RdfDataset, RdfDatasetBuilder, TermId, TermRef};
use purrdf_core::blank_label::first_free_scope_after;
use purrdf_core::{ListVocab, collections::try_build_rdf_list};
use purrdf_lex::allocation::{CapacitySpace, StorageError};

use super::transform_err;

const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const OWL_ON_PROPERTY: &str = "http://www.w3.org/2002/07/owl#onProperty";
const RDFS_DATATYPE: &str = "http://www.w3.org/2000/01/rdf-schema#Datatype";
const OWL_EQUIVALENT_CLASS: &str = "http://www.w3.org/2002/07/owl#equivalentClass";

/// Identify the compiler's content-addressed names for anonymous expressions.
fn expression_label(iri: &str) -> Option<String> {
    let key = iri
        .strip_prefix(CLASS_EXPRESSION_PREFIX)
        .or_else(|| iri.strip_prefix(ENUMERATION_PREFIX))
        .or_else(|| {
            iri.strip_prefix(gmeow_ns::LOGIC_NS)?
                .strip_prefix("restriction/")
        })
        .or_else(|| {
            iri.strip_prefix(gmeow_ns::LOGIC_NS)?
                .strip_prefix("datarange/")
        })
        .or_else(|| {
            iri.strip_prefix(gmeow_ns::GMEOW_NS)?
                .strip_prefix("owl/covering/")?
                .strip_suffix("/union")
        })?;
    (key.len() == 12
        && key
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)))
    .then(|| {
        iri.trim_start_matches("https://blackcatinformatics.ca/")
            .replace('/', "-")
    })
}

/// Select the named properties of the projection. A reference from a restriction,
/// inverse or subproperty axiom can be the only mention of a declared property.
fn projected_properties(owl: &RdfDataset) -> BTreeSet<&str> {
    let mut properties = BTreeSet::new();
    for row in owl.quads() {
        let TermRef::Iri(predicate) = owl.resolve(row.p) else {
            continue;
        };
        let subject = owl.resolve(row.s);
        let object = owl.resolve(row.o);
        let relation = matches!(
            predicate,
            RDFS_SUB_PROPERTY_OF
                | "http://www.w3.org/2002/07/owl#inverseOf"
                | "http://www.w3.org/2002/07/owl#equivalentProperty"
        );
        if (relation || predicate == OWL_ON_PROPERTY)
            && let TermRef::Iri(property) = object
        {
            properties.insert(property);
        }
        let declaration = predicate == RDF_TYPE
            && matches!(
                object,
                TermRef::Iri(
                    gmeow_ns::OWL_OBJECT_PROPERTY
                        | gmeow_ns::OWL_DATATYPE_PROPERTY
                        | gmeow_ns::OWL_ANNOTATION_PROPERTY
                        | "http://www.w3.org/1999/02/22-rdf-syntax-ns#Property"
                        | "http://www.w3.org/2002/07/owl#FunctionalProperty"
                        | "http://www.w3.org/2002/07/owl#InverseFunctionalProperty"
                )
            );
        if (declaration || relation || matches!(predicate, RDFS_DOMAIN | RDFS_RANGE))
            && let TermRef::Iri(property) = subject
        {
            properties.insert(property);
        }
    }
    properties
}

/// Lower one class-valued list without modifying cells shared by value lists.
fn add_signature_class_list(
    modules: &RdfDataset,
    builder: &mut RdfDatasetBuilder,
    head: TermId,
    pending: &mut Vec<TermId>,
) -> gmeow_errors::Result<TermId> {
    let members = purrdf::DatasetView::rdf_list_strict(modules, head, GraphMatch::Default)
        .map_err(|error| {
            gmeow_errors::Diag::from(error).with_context("read signature class list")
        })?;
    let mut values = Vec::with_capacity(members.len());
    for member in members {
        let value = match modules.resolve(member) {
            TermRef::Iri(iri) => builder.intern_iri(owl_class_iri(iri))?,
            TermRef::Blank { .. } => {
                pending.push(member);
                builder.intern_owned_term(&modules.to_owned_term(member))?
            }
            _ => {
                return Err(transform_err(
                    "signature class list member is not a resource".into(),
                ));
            }
        };
        values.push(value);
    }
    let vocab = ListVocab {
        first: builder.intern_iri(RDF_FIRST)?,
        rest: builder.intern_iri(RDF_REST)?,
        nil: builder.intern_iri(RDF_NIL)?,
    };
    let cells = (0..values.len())
        .map(|index| {
            let scope = BlankScope::DEFAULT;
            let mut label = format!("signature-list-{}-{index}", head.index());
            while modules.term_id_by_blank(&label, scope).is_some() {
                label.push('_');
            }
            builder.intern_blank(&label, scope)
        })
        .collect::<Result<Vec<_>, _>>()?;
    // The signature dataset is imported with a fresh blank scope.
    let head = try_build_rdf_list(
        values,
        &vocab,
        |index| Ok(cells[index]),
        |s, p, o| builder.push_quad(s, p, o, None),
    )?;
    Ok(head)
}

/// Copy the anonymous part of an RDFS signature, keeping RDF collections intact.
/// A union must remain one domain. Multiple domain statements mean intersection.
fn add_signature_expression(
    modules: &RdfDataset,
    builder: &mut RdfDatasetBuilder,
    head: TermId,
) -> gmeow_errors::Result<TermId> {
    let mut pending = vec![head];
    let mut seen = BTreeSet::new();
    while let Some(subject) = pending.pop() {
        if !seen.insert(subject) {
            continue;
        }
        let s = builder.intern_owned_term(&modules.to_owned_term(subject))?;
        for row in default_graph_pattern(modules, Some(subject), None, None) {
            let TermRef::Iri(pred) = modules.resolve(row.p) else {
                return Err(transform_err("signature predicate is not an IRI".into()));
            };
            let p = builder.intern_iri(gmeow_ns::owl_view_of_predicate(pred).unwrap_or(pred))?;
            let o = if schema_predicate_role(pred) == Some(SchemaPredicateRole::ClassList) {
                add_signature_class_list(modules, builder, row.o, &mut pending)?
            } else {
                match modules.resolve(row.o) {
                    TermRef::Iri(iri) if pred == RDF_TYPE => {
                        builder.intern_iri(gmeow_ns::owl_view_of_type_marker(iri).unwrap_or(iri))?
                    }
                    TermRef::Iri(iri) if gmeow_ns::is_class_position_predicate(pred) => {
                        builder.intern_iri(owl_class_iri(iri))?
                    }
                    TermRef::Blank { .. } => {
                        pending.push(row.o);
                        builder.intern_owned_term(&modules.to_owned_term(row.o))?
                    }
                    _ => builder.intern_owned_term(&modules.to_owned_term(row.o))?,
                }
            };
            builder.push_quad(s, p, o, None)?;
        }
    }
    Ok(builder.intern_owned_term(&modules.to_owned_term(head))?)
}

/// Select the datatype names defined through a separate OWL data range.
fn named_datatype_definitions(owl: &RdfDataset) -> BTreeSet<TermId> {
    let (Some(rdf_type), Some(datatype), Some(equivalent)) = (
        owl.term_id_by_iri(RDF_TYPE),
        owl.term_id_by_iri(RDFS_DATATYPE),
        owl.term_id_by_iri(OWL_EQUIVALENT_CLASS),
    ) else {
        return BTreeSet::new();
    };
    default_graph_pattern(owl, None, Some(rdf_type), Some(datatype))
        .map(|row| row.s)
        .filter(|&id| {
            default_graph_pattern(owl, Some(id), Some(equivalent), None)
                .next()
                .is_some()
        })
        .collect()
}

pub(super) fn schema_ontology(
    bytes: &[u8],
    modules: &RdfDataset,
) -> gmeow_errors::Result<Arc<RdfDataset>> {
    let owl = purrdf::parse_dataset(bytes, "text/turtle", None).map_err(|error| {
        gmeow_errors::Diag::from_rdf(error).with_context("parse OWL projection")
    })?;
    let mut builder = RdfDatasetBuilder::new();
    let referenced: BTreeSet<_> = owl.quads().map(|row| row.o).collect();
    let datatype_definitions = named_datatype_definitions(&owl);
    let term_count = u32::try_from(owl.term_count()).map_err(|_| {
        transform_err("OWL projection exceeds the native term identifier space".into())
    })?;
    let mut occupied_scopes = BTreeSet::new();
    for index in 0..term_count {
        let id = TermId::from_index(index).map_err(StorageError::from)?;
        if let TermRef::Blank { scope, .. } = owl.resolve(id) {
            occupied_scopes.insert(scope);
        }
    }
    let mut expression_scope = BlankScope(1);
    while occupied_scopes.contains(&expression_scope) {
        expression_scope = first_free_scope_after(CapacitySpace::BlankScopes, expression_scope.0)?;
    }
    let mut terms = vec![None; owl.term_count()];
    for row in owl.quads() {
        let mut intern = |id: TermId| -> gmeow_errors::Result<TermId> {
            if let Some(mapped) = terms[id.index()] {
                return Ok(mapped);
            }
            let mapped = match owl.resolve(id) {
                TermRef::Iri(iri) => match expression_label(iri) {
                    Some(_) if datatype_definitions.contains(&id) => builder.intern_iri(iri)?,
                    // The native emitter reads blank OWL endpoints structurally.
                    Some(label) if referenced.contains(&id) => {
                        builder.intern_blank(&label, expression_scope)?
                    }
                    // Detached restrictions remain readable as property declarations.
                    Some(_) => {
                        let scoped = format!("urn:gmeow:schema:{iri}");
                        if owl.term_id_by_iri(&scoped).is_some()
                            || modules.term_id_by_iri(&scoped).is_some()
                        {
                            return Err(transform_err(format!(
                                "schema expression identity collision for <{scoped}>"
                            )));
                        }
                        builder.intern_iri(&scoped)?
                    }
                    None => builder.intern_iri(iri)?,
                },
                TermRef::Blank { label, scope } => builder.intern_blank(label, scope)?,
                _ => builder.intern_owned_term(&owl.to_owned_term(id))?,
            };
            terms[id.index()] = Some(mapped);
            Ok(mapped)
        };
        let (s, p, o) = (intern(row.s)?, intern(row.p)?, intern(row.o)?);
        builder.push_quad(s, p, o, None)?;
    }

    drop(terms);
    // The logic-only projection omits signatures still authored with RDFS
    // predicates and named datatype declarations. Carry this type evidence
    // through so the schema compiler can classify anonymous datatype unions.
    let view = DslView::new(modules);
    let mut signatures = RdfDatasetBuilder::new();
    let mut properties = projected_properties(&owl)
        .into_iter()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    let rdf_type = signatures.intern_iri(RDF_TYPE)?;
    let datatype_type = signatures.intern_iri(RDFS_DATATYPE)?;
    for datatype in view.subjects_of_type(RDFS_DATATYPE) {
        let subject = signatures.intern_iri(&datatype)?;
        signatures.push_quad(subject, rdf_type, datatype_type, None)?;
    }
    for (source, target) in [
        (
            gmeow_ns::LOGIC_OBJECT_PROPERTY,
            gmeow_ns::OWL_OBJECT_PROPERTY,
        ),
        (
            gmeow_ns::LOGIC_DATATYPE_PROPERTY,
            gmeow_ns::OWL_DATATYPE_PROPERTY,
        ),
        (
            gmeow_ns::LOGIC_ANNOTATION_PROPERTY,
            gmeow_ns::OWL_ANNOTATION_PROPERTY,
        ),
    ] {
        let target = signatures.intern_iri(target)?;
        for property in view.subjects_of_type(source) {
            if gmeow_ns::registered_term_namespace(&property).is_some() {
                let subject = signatures.intern_iri(&property)?;
                signatures.push_quad(subject, rdf_type, target, None)?;
                properties.insert(property);
            }
        }
    }
    // Resolve both signature spellings. An absent domain admits every eligible class.
    for property in &properties {
        // The reader refuses conflicting spellings and unsupported domain
        // expressions. Its endpoints are alternatives, while several domain
        // statements intersect, so the triples come from the authored values.
        let _ = view.named_property_signature(property)?;
        let s = signatures.intern_iri(property)?;
        for (predicate, canonical) in [
            (RDFS_DOMAIN, gmeow_ns::LOGIC_DOMAIN),
            (RDFS_RANGE, gmeow_ns::LOGIC_RANGE),
        ] {
            let p = signatures.intern_iri(predicate)?;
            let is_canonical = view.first_object(property, canonical).is_some();
            let authored = if is_canonical { canonical } else { predicate };
            for endpoint in view.objects_of(property, authored) {
                let o = match &endpoint {
                    DslTerm::Iri(iri) => signatures.intern_iri(owl_class_iri(iri))?,
                    DslTerm::Blank { .. } if !is_canonical => {
                        let head = modules.term_id_by_value(&endpoint).ok_or_else(|| {
                            transform_err(format!("missing {predicate} expression on {property}"))
                        })?;
                        add_signature_expression(modules, &mut signatures, head)?
                    }
                    // The OWL projection carries the canonical anonymous expressions.
                    _ => continue,
                };
                signatures.push_quad(s, p, o, None)?;
            }
        }
    }
    let signatures = signatures.freeze()?;
    builder.push_dataset(&signatures)?;
    Ok(builder.freeze()?)
}

#[cfg(test)]
#[path = "ontology.tests.rs"]
mod tests;
