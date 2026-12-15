// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Properties the class model decides by their empty interpretation.
//!
//! A property admits the empty interpretation when nothing in the world can make it hold
//! between two elements: no source statement uses it and no writer of the native closure
//! can produce it. Its premises then never change which class memberships are satisfiable,
//! and the class model decides them without modelling property successors.
//!
//! A property `p` admits the empty interpretation when it is not a used predicate of the
//! world (a source statement's predicate or a predicate some closure writer can produce)
//! and every premise that names it is one of:
//!
//! * an `rdf:type` declaration as an object, datatype or annotation property;
//! * `rdfs:domain`, `rdfs:range`, `p rdfs:subPropertyOf q` or `owl:propertyDisjointWith`;
//! * a characteristic that the empty relation satisfies: functional, inverse functional,
//!   transitive, symmetric, asymmetric or irreflexive;
//! * `owl:inverseOf`, `owl:equivalentProperty` or `q rdfs:subPropertyOf p` with a property
//!   `q` that itself admits the empty interpretation;
//! * `owl:onProperty` from a restriction node with one qualifier, which is either
//!   universal (it holds for every element when `p` is empty) and occurs only positively,
//!   or existential (it holds for no element when `p` is empty) and occurs only negatively.
//!   A positive occurrence is a `rdfs:subClassOf` target or an `rdf:type` object; a
//!   negative occurrence is a `rdfs:subClassOf` subject or an `owl:disjointWith` operand.
//!   An existential restriction may also be a superclass or a member of a class
//!   union when it is already empty in a complete open model, including any
//!   element tested outside all enumerations. Making the property empty then
//!   preserves the restriction's extension exactly.
//!
//! The set is the greatest such set, so mutually dependent properties enter together.
//!
//! Soundness. The class model treats each restriction node as a free atom and ignores the
//! property premises above. Take any model of that view and make every property of the set
//! empty: each universal node grows to every element and each existential node shrinks to
//! none. A node that grows occurs only positively and a node that shrinks only negatively,
//! so every class axiom still holds by monotonicity. Each node now has the value its
//! definition gives under the empty property, and each property premise above holds
//! vacuously. Because no statement and no writer produces an edge of these properties, the
//! result is a model of the full world, so the world is consistent exactly when the class
//! model's view is, and no conclusion is hidden by deciding these premises. A used or
//! writable property, a reflexive one, one in a property chain or a list, or one under a
//! restriction of the wrong polarity stays outside the set, and its premises stay retained
//! obstructions.

use std::collections::{BTreeMap, BTreeSet};

use purrdf::TermValue;

use super::{
    OWL_CLASS, OWL_DISJOINT_WITH, RDF_TYPE, RDFS_DOMAIN, RDFS_RANGE, RDFS_SUBCLASSOF,
    RDFS_SUBPROPERTYOF, Resolver, WorldData, WriterCheck, restriction, semantic_predicate,
};

const OWL: &str = "http://www.w3.org/2002/07/owl#";
const ON_PROPERTY: &str = "http://www.w3.org/2002/07/owl#onProperty";
const ON_CLASS: &str = "http://www.w3.org/2002/07/owl#onClass";
const ON_DATA_RANGE: &str = "http://www.w3.org/2002/07/owl#onDataRange";
const INVERSE_OF: &str = "http://www.w3.org/2002/07/owl#inverseOf";
const EQUIVALENT_PROPERTY: &str = "http://www.w3.org/2002/07/owl#equivalentProperty";
const PROPERTY_DISJOINT_WITH: &str = "http://www.w3.org/2002/07/owl#propertyDisjointWith";
const RESTRICTION: &str = "http://www.w3.org/2002/07/owl#Restriction";

/// Declarations that add no constraint to the property they declare.
const NEUTRAL_DECLARATIONS: &[&str] = &[
    "http://www.w3.org/2002/07/owl#ObjectProperty",
    "http://www.w3.org/2002/07/owl#DatatypeProperty",
    "http://www.w3.org/2002/07/owl#AnnotationProperty",
];

/// Property characteristics that the empty relation satisfies.
const VACUOUS_CHARACTERISTICS: &[&str] = &[
    "http://www.w3.org/2002/07/owl#FunctionalProperty",
    "http://www.w3.org/2002/07/owl#InverseFunctionalProperty",
    "http://www.w3.org/2002/07/owl#TransitiveProperty",
    "http://www.w3.org/2002/07/owl#SymmetricProperty",
    "http://www.w3.org/2002/07/owl#AsymmetricProperty",
    "http://www.w3.org/2002/07/owl#IrreflexiveProperty",
];

/// Properties whose interpretation is fixed and never empty.
const TOP_PROPERTIES: &[&str] = &[
    "http://www.w3.org/2002/07/owl#topObjectProperty",
    "http://www.w3.org/2002/07/owl#topDataProperty",
];

/// The premises the class model decides by the empty interpretation of their property.
#[derive(Default)]
pub(super) struct EmptyInterpretation {
    /// Properties that admit the empty interpretation.
    properties: BTreeSet<String>,
    /// Restriction nodes over those properties.
    restrictions: BTreeSet<String>,
}

impl EmptyInterpretation {
    /// True when the premise `subject predicate object` holds in every model once the
    /// properties of this set are empty, so the class model completes it.
    #[must_use]
    pub(super) fn decides(&self, subject: &str, predicate: &str, object: &TermValue) -> bool {
        if self.restrictions.contains(subject) {
            return restriction::is_structural(predicate)
                || predicate == ON_DATA_RANGE
                || (predicate == RDF_TYPE
                    && object
                        .as_iri()
                        .is_some_and(|marker| [RESTRICTION, OWL_CLASS].contains(&marker)));
        }
        if predicate == PROPERTY_DISJOINT_WITH
            && object
                .as_iri()
                .is_some_and(|other| self.properties.contains(other))
        {
            return true;
        }
        self.properties.contains(subject)
            && (matches!(
                predicate,
                RDFS_DOMAIN
                    | RDFS_RANGE
                    | INVERSE_OF
                    | EQUIVALENT_PROPERTY
                    | PROPERTY_DISJOINT_WITH
            ) || (predicate == RDF_TYPE
                && object
                    .as_iri()
                    .is_some_and(|marker| VACUOUS_CHARACTERISTICS.contains(&marker))))
    }
}

/// What making the restricted property empty does to a restriction node.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Under {
    /// The node holds for every element.
    Everything,
    /// The node holds for no element.
    Nothing,
}

impl WorldData {
    /// True when `property` can hold between two elements of the world: a source statement
    /// uses it, a closure writer produces it, it is a top property, or it is a property term
    /// that was never checked against the writers. An unchecked term fails closed.
    #[must_use]
    pub(super) fn used_predicate(&self, property: &str) -> bool {
        self.predicates.contains(property)
            || self.predicates.contains(&semantic_predicate(property))
            || TOP_PROPERTIES.contains(&property)
            || match &self.writers {
                WriterCheck::SourceOnly => false,
                WriterCheck::Checked(terms) => !terms.contains(property),
            }
    }

    /// Every term in a property position of a premise: the restricted property of a
    /// restriction, the subject of a signature or characteristic, and both sides of a
    /// property axiom. These are the properties whose use decides which restriction and
    /// property premises the class model completes.
    #[must_use]
    pub(super) fn property_terms(&self) -> BTreeSet<&str> {
        let mut terms = BTreeSet::new();
        for (subject, predicate, object) in self.source_premises.keys() {
            match predicate.as_str() {
                ON_PROPERTY => terms.extend(object.as_iri()),
                RDFS_DOMAIN | RDFS_RANGE => {
                    terms.insert(subject.as_str());
                }
                INVERSE_OF | EQUIVALENT_PROPERTY | PROPERTY_DISJOINT_WITH | RDFS_SUBPROPERTYOF => {
                    terms.insert(subject.as_str());
                    terms.extend(object.as_iri());
                }
                RDF_TYPE
                    if object
                        .as_iri()
                        .is_some_and(|marker| VACUOUS_CHARACTERISTICS.contains(&marker)) =>
                {
                    terms.insert(subject.as_str());
                }
                _ => {}
            }
        }
        terms
    }

    /// The greatest set of properties that admit the empty interpretation, with the
    /// restriction nodes over them.
    #[must_use]
    pub(super) fn empty_interpretation(
        &self,
        resolver: &Resolver<'_>,
        populated: Option<&BTreeSet<String>>,
    ) -> EmptyInterpretation {
        let mut by_term = BTreeMap::<&str, Vec<(&str, &str, &TermValue)>>::new();
        for (subject, predicate, object) in self.source_premises.keys() {
            let premise = (subject.as_str(), predicate.as_str(), object);
            by_term.entry(subject).or_default().push(premise);
            if let Some(object) = object.as_iri()
                && object != subject
            {
                by_term.entry(object).or_default().push(premise);
            }
        }
        // Each candidate's dependencies: properties that must be empty with it.
        let mut candidates = BTreeMap::<&str, BTreeSet<&str>>::new();
        let mut excluded = BTreeSet::<&str>::new();
        let mut restrictions = BTreeMap::<&str, BTreeSet<&str>>::new();
        for property in self.property_terms() {
            let mut dependencies = BTreeSet::new();
            let premises = by_term.get(property).map_or(&[][..], Vec::as_slice);
            let admitted = !self.used_predicate(property)
                && premises.iter().all(|&(s, p, o)| {
                    let object = o.as_iri();
                    if s == property {
                        match p {
                            RDFS_DOMAIN
                            | RDFS_RANGE
                            | RDFS_SUBPROPERTYOF
                            | PROPERTY_DISJOINT_WITH => true,
                            INVERSE_OF | EQUIVALENT_PROPERTY => object.is_some_and(|other| {
                                dependencies.insert(other);
                                true
                            }),
                            RDF_TYPE => object.is_some_and(|marker| {
                                NEUTRAL_DECLARATIONS.contains(&marker)
                                    || VACUOUS_CHARACTERISTICS.contains(&marker)
                            }),
                            _ => false,
                        }
                    } else {
                        match p {
                            PROPERTY_DISJOINT_WITH => true,
                            INVERSE_OF | EQUIVALENT_PROPERTY | RDFS_SUBPROPERTYOF => {
                                dependencies.insert(s);
                                true
                            }
                            ON_PROPERTY => {
                                let fits = self.restriction_fits(s, &by_term, resolver, populated);
                                if fits {
                                    restrictions.entry(property).or_default().insert(s);
                                }
                                fits
                            }
                            _ => false,
                        }
                    }
                });
            if !admitted {
                excluded.insert(property);
            }
            candidates.insert(property, dependencies);
        }
        // Remove every candidate that depends on a property outside the set, to the fixpoint.
        let mut changed = true;
        while changed {
            changed = false;
            for (property, dependencies) in &candidates {
                if !excluded.contains(property)
                    && dependencies
                        .iter()
                        .any(|other| excluded.contains(other) || !candidates.contains_key(other))
                {
                    excluded.insert(property);
                    changed = true;
                }
            }
        }
        let properties: BTreeSet<String> = candidates
            .into_keys()
            .filter(|property| !excluded.contains(property))
            .map(str::to_owned)
            .collect();
        let restrictions = restrictions
            .into_iter()
            .filter(|(property, _)| properties.contains(*property))
            .flat_map(|(_, nodes)| nodes)
            .map(str::to_owned)
            .collect();
        EmptyInterpretation {
            properties,
            restrictions,
        }
    }

    /// True when `node` is a restriction with one property and one qualifier whose every
    /// occurrence keeps the world's axioms true once its property is empty.
    fn restriction_fits(
        &self,
        node: &str,
        by_term: &BTreeMap<&str, Vec<(&str, &str, &TermValue)>>,
        resolver: &Resolver<'_>,
        populated: Option<&BTreeSet<String>>,
    ) -> bool {
        if resolver.is_expression(node)
            || super::is_class_marker(node)
            || crate::reason::value::NativeValues::is_named_datatype(node)
        {
            return false;
        }
        let premises = by_term.get(node).map_or(&[][..], Vec::as_slice);
        let own = |wanted: &str| {
            premises
                .iter()
                .filter(|&&(s, p, _)| s == node && p == wanted)
                .count()
        };
        if own(ON_PROPERTY) != 1 {
            return false;
        }
        let qualifiers: Vec<_> = premises
            .iter()
            .filter(|&&(s, p, _)| {
                s == node && restriction::is_structural(p) && ![ON_PROPERTY, ON_CLASS].contains(&p)
            })
            .collect();
        let &[&(_, qualifier, value)] = qualifiers.as_slice() else {
            return false;
        };
        let count = match value {
            TermValue::Literal { lexical_form, .. } => lexical_form.parse::<u64>().ok(),
            _ => None,
        };
        let under = match qualifier.strip_prefix(OWL) {
            Some("allValuesFrom") => Under::Everything,
            Some("someValuesFrom" | "hasValue") => Under::Nothing,
            Some("maxCardinality" | "maxQualifiedCardinality") if count.is_some() => {
                Under::Everything
            }
            Some(
                "minCardinality"
                | "minQualifiedCardinality"
                | "cardinality"
                | "qualifiedCardinality",
            ) => match count {
                Some(0) => Under::Everything,
                Some(_) => Under::Nothing,
                None => return false,
            },
            _ => return false,
        };
        let qualified = qualifier.ends_with("QualifiedCardinality")
            || qualifier.ends_with("#qualifiedCardinality");
        if own(ON_CLASS) + own(ON_DATA_RANGE) != usize::from(qualified) {
            return false;
        }
        let already_empty =
            under == Under::Nothing && populated.is_some_and(|classes| !classes.contains(node));
        premises.iter().all(|&(s, p, o)| {
            if s == node {
                match p {
                    RDFS_SUBCLASSOF | OWL_DISJOINT_WITH => under == Under::Nothing,
                    RDF_TYPE => o
                        .as_iri()
                        .is_some_and(|marker| [RESTRICTION, OWL_CLASS].contains(&marker)),
                    _ => restriction::is_structural(p) || p == ON_DATA_RANGE,
                }
            } else {
                match p {
                    RDFS_SUBCLASSOF => under == Under::Everything || already_empty,
                    RDF_TYPE => under == Under::Everything,
                    super::RDF_FIRST if already_empty => self.union_of.values().any(|head| {
                        self.lists.contains_key(head)
                            && self
                                .list_nodes
                                .get(head)
                                .is_some_and(|nodes| nodes.contains(s))
                    }),
                    OWL_DISJOINT_WITH => under == Under::Nothing,
                    _ => false,
                }
            }
        })
    }
}
