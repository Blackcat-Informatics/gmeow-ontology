// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Datatype obligations over completed world-local native stores. Definitions,
//! lists and values use the same compiler as the authored-rule fixed point.
//! Universal restrictions constrain existing values; each existential requests
//! its own witness. Undefined capacity never becomes a consistency certificate.

use super::BoundKind;
use super::native::{
    NativeBoundEvidence, NativeFamilyCompletion, NativeFamilyInput, NativeFamilyLedger,
    NativeFamilyOutcome, NativeObligationScope, NativeObstructionKind, NativeRead, NativeReadKind,
    NativeRefutationFamily, NativeSupportedClash, world_completion_reads,
};
use crate::facts::TermId;
use crate::physical::SchemaValues;
use crate::physical::{Bound, DatatypeCache, DatatypePlan, LogicalListCache, RelationStore};
use crate::reason::value::{LiteralMeaning, NativeValues};
use crate::rule_ir::Fact;
use purrdf::TermValue;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

const TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const RANGE: &str = "http://www.w3.org/2000/01/rdf-schema#range";
const SUBCLASS: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";
const PROPERTY: &str = "http://www.w3.org/2002/07/owl#onProperty";
const DATATYPE_PROPERTY: &str = "http://www.w3.org/2002/07/owl#DatatypeProperty";
const SOME: &str = "http://www.w3.org/2002/07/owl#someValuesFrom";
const ALL: &str = "http://www.w3.org/2002/07/owl#allValuesFrom";
const QUALIFIER: &str = "http://www.w3.org/2002/07/owl#onDataRange";
const ONE_OF: &str = "http://www.w3.org/2002/07/owl#oneOf";
const ON_DATATYPE: &str = "http://www.w3.org/2002/07/owl#onDatatype";
const DATATYPE_COMPLEMENT: &str = "http://www.w3.org/2002/07/owl#datatypeComplementOf";
const DATATYPE: &str = "http://www.w3.org/2000/01/rdf-schema#Datatype";
const EXACT: &str = "http://www.w3.org/2002/07/owl#cardinality";
const MIN: &str = "http://www.w3.org/2002/07/owl#minCardinality";
const MAX: &str = "http://www.w3.org/2002/07/owl#maxCardinality";
const QUALIFIED_EXACT: &str = "http://www.w3.org/2002/07/owl#qualifiedCardinality";
const QUALIFIED_MIN: &str = "http://www.w3.org/2002/07/owl#minQualifiedCardinality";
const QUALIFIED_MAX: &str = "http://www.w3.org/2002/07/owl#maxQualifiedCardinality";
const SUBPROPERTY: &str = "http://www.w3.org/2000/01/rdf-schema#subPropertyOf";
const EQUIVALENT_PROPERTY: &str = "http://www.w3.org/2002/07/owl#equivalentProperty";
const EQUIVALENT_CLASS: &str = "http://www.w3.org/2002/07/owl#equivalentClass";
const TOP_DATA_PROPERTY: &str = "http://www.w3.org/2002/07/owl#topDataProperty";
const BOTTOM_DATA_PROPERTY: &str = "http://www.w3.org/2002/07/owl#bottomDataProperty";
const SAME_AS: &str = "http://www.w3.org/2002/07/owl#sameAs";
const RULE_NAME: &str = "refute:datatype-value-space";
const WITH_RESTRICTIONS: &str = "http://www.w3.org/2002/07/owl#withRestrictions";
const INTERSECTION: &str = "http://www.w3.org/2002/07/owl#intersectionOf";
const UNION: &str = "http://www.w3.org/2002/07/owl#unionOf";
const DEFINITION_FIELDS: &[&str] = &[
    ON_DATATYPE,
    WITH_RESTRICTIONS,
    DATATYPE_COMPLEMENT,
    ONE_OF,
    INTERSECTION,
    UNION,
];
const RESTRICTION_FIELDS: &[&str] = &[
    PROPERTY,
    SOME,
    ALL,
    QUALIFIER,
    EXACT,
    MIN,
    MAX,
    QUALIFIED_EXACT,
    QUALIFIED_MIN,
    QUALIFIED_MAX,
];

struct Model<'a> {
    input: &'a NativeFamilyInput<'a>,
    rel: &'a RelationStore,
    datatypes: &'a mut DatatypeCache,
    lists: &'a mut LogicalListCache,
    values: &'a mut NativeValues,
    types: BTreeMap<TermId, BTreeSet<TermId>>,
    properties: BTreeSet<TermId>,
    restrictions: BTreeSet<TermId>,
    definitions: BTreeSet<TermId>,
    enumerations: BTreeSet<TermId>,
}

impl<'a> Model<'a> {
    fn new(
        input: &'a NativeFamilyInput<'a>,
        values: &'a mut SchemaValues,
        lists: &'a mut LogicalListCache,
    ) -> Self {
        let semantics = input.rel.semantics;
        let (values, datatypes) = values.parts();
        let mut model = Self {
            input,
            rel: input.rel,
            datatypes,
            lists,
            values,
            types: BTreeMap::new(),
            properties: BTreeSet::new(),
            restrictions: BTreeSet::new(),
            definitions: BTreeSet::new(),
            enumerations: BTreeSet::new(),
        };
        let mut data_qualified = BTreeSet::new();
        for fact in input.store.facts() {
            let subject = model
                .rel
                .term_id(&fact.subject)
                .expect("shared native subject");
            let object = model
                .rel
                .term_id(&fact.object)
                .expect("shared native object");
            let predicate = semantics.predicate(&fact.predicate);
            if predicate == semantics.predicate(TYPE) {
                model.types.entry(subject).or_default().insert(object);
                if let TermValue::Iri(class) = &fact.object {
                    let marker = |expected| {
                        class == expected
                            || semantics.alternate_marker(&fact.predicate, class) == Some(expected)
                    };
                    if marker(DATATYPE_PROPERTY) {
                        model.properties.insert(subject);
                    }
                }
            }
            if RESTRICTION_FIELDS
                .iter()
                .any(|field| semantics.predicate(field) == predicate)
            {
                model.restrictions.insert(subject);
            }
            if predicate == semantics.predicate(QUALIFIER) {
                data_qualified.insert(subject);
            }
            if predicate == semantics.predicate(ONE_OF) {
                model.enumerations.insert(subject);
            }
            if DEFINITION_FIELDS
                .iter()
                .any(|field| semantics.predicate(field) == predicate)
            {
                model.definitions.insert(subject);
            }
        }
        // OWL 2 DL requires the property of a data-range-qualified restriction to
        // be a data property, so the restriction declares its property's kind even
        // when no `owl:DatatypeProperty` typing is asserted.
        for restriction in data_qualified {
            let properties = model.objects(restriction, PROPERTY);
            model.properties.extend(properties);
        }
        model
    }

    /// Whether the individual can hold fillers of the property that are not
    /// asserted directly on it: values of a sub-property or equivalent property,
    /// or values of an individual identified with it.
    fn fillers_may_be_hidden(&self, individual: TermId, property: TermId) -> bool {
        [
            (SUBPROPERTY, Bound::Object(property)),
            (EQUIVALENT_PROPERTY, Bound::Subject(property)),
            (EQUIVALENT_PROPERTY, Bound::Object(property)),
            (SAME_AS, Bound::Subject(individual)),
            (SAME_AS, Bound::Object(individual)),
        ]
        .into_iter()
        .any(|(predicate, bound)| self.rel.select_semantic(predicate, bound).any_remaining())
    }

    fn objects(&self, subject: TermId, predicate: &str) -> BTreeSet<TermId> {
        let mut result = BTreeSet::new();
        let mut rows = self.rel.select_semantic(predicate, Bound::Subject(subject));
        while let Some((_, object, _, _)) = rows.next() {
            result.insert(object);
        }
        result
    }

    fn facts(&self, subject: TermId, predicate: &str) -> Vec<Fact> {
        let mut result = Vec::new();
        let mut rows = self.rel.select_semantic(predicate, Bound::Subject(subject));
        while let Some((subject, object, _, predicate)) = rows.next() {
            result.push(Fact {
                subject: self.term(subject).clone(),
                predicate: predicate.to_owned(),
                object: self.term(object).clone(),
            });
        }
        result
    }

    fn term(&self, id: TermId) -> &TermValue {
        self.rel.interner().resolve(id)
    }

    fn name(&self, id: TermId) -> String {
        match self.term(id) {
            TermValue::Iri(iri) => iri.clone(),
            other => crate::provenance::term_display(other),
        }
    }

    /// True when `root` is a class expression, not a datatype definition: it carries no
    /// datatype-only constructor (`owl:onDatatype`, `owl:withRestrictions`,
    /// `owl:datatypeComplementOf`), and it has either exactly one `owl:oneOf`, with any number
    /// of `owl:unionOf` and `owl:intersectionOf` definitions beside it, or exactly one
    /// `owl:unionOf` or `owl:intersectionOf`. Each of those constructors takes a complete,
    /// nonempty list of resources, and neither `root` nor a member of a union or intersection
    /// is a data range (see `Model::is_data_range`).
    /// Classes and data ranges share those three constructors; a data range enumerates
    /// literals and combines data ranges, so such a root is a class and the class model
    /// owns it with every other definition it has. A data range is still prepared as one,
    /// so a resource enumeration or a class operand inside it is refused.
    fn class_expression(&mut self, root: TermId) -> bool {
        if [ON_DATATYPE, WITH_RESTRICTIONS, DATATYPE_COMPLEMENT]
            .into_iter()
            .any(|field| !self.objects(root, field).is_empty())
        {
            return false;
        }
        let constructors = [ONE_OF, UNION, INTERSECTION]
            .into_iter()
            .flat_map(|field| {
                self.objects(root, field)
                    .into_iter()
                    .map(move |head| (field, head))
            })
            .collect::<Vec<_>>();
        let enumerations = constructors
            .iter()
            .filter(|(field, _)| *field == ONE_OF)
            .count();
        if enumerations != 1 && (enumerations != 0 || constructors.len() != 1) {
            return false;
        }
        for (field, head) in constructors {
            let head = self.rel.interner().resolve(head).clone();
            let Ok(Some(list)) = self.lists.read(self.rel, &head) else {
                return false;
            };
            let resources = !list.members.is_empty()
                && list.members.iter().all(|member| {
                    matches!(
                        self.rel.interner().resolve(*member),
                        TermValue::Iri(_) | TermValue::Blank { .. }
                    ) && (field == ONE_OF || !self.is_data_range(*member))
                });
            if !resources {
                return false;
            }
        }
        !self.is_data_range(root)
    }

    /// True when `root` is a data range: an intrinsic datatype, or a resource that a source
    /// uses as one, is equivalent to one, or reaches one through its superclasses or
    /// through its subclasses (`rdfs:subClassOf`, transitively, with `owl:equivalentClass`
    /// in either direction). A class axiom between a data range and a class is outside
    /// OWL 2 DL, so such a resource is read as a data range and refused, never decided as a
    /// class. A resource is used as a data range when it is typed `rdfs:Datatype`, is the
    /// range of a data property, is the `owl:onDataRange`, `owl:onDatatype` or
    /// `owl:datatypeComplementOf` object, or fills an existential or universal restriction
    /// on a data property. A data range nested in a list is checked where its enclosing
    /// data range is prepared.
    fn is_data_range(&self, root: TermId) -> bool {
        let data_properties = self.data_properties();
        let data_property = |property: &TermId| data_properties.contains(property);
        let subjects = |node: TermId, predicate: &str| {
            let mut result = BTreeSet::new();
            let mut rows = self.rel.select_semantic(predicate, Bound::Object(node));
            while let Some((subject, _, _, _)) = rows.next() {
                result.insert(subject);
            }
            result
        };
        let used = |node: TermId| {
            matches!(self.term(node), TermValue::Iri(iri) if NativeValues::is_named_datatype(iri))
                || self.objects(node, TYPE).iter().any(
                    |class| matches!(self.term(*class), TermValue::Iri(iri) if iri == DATATYPE),
                )
                || subjects(node, RANGE).iter().any(data_property)
                || [QUALIFIER, ON_DATATYPE, DATATYPE_COMPLEMENT]
                    .into_iter()
                    .any(|predicate| !subjects(node, predicate).is_empty())
                || [SOME, ALL].into_iter().any(|predicate| {
                    subjects(node, predicate).iter().any(|restriction| {
                        self.objects(*restriction, PROPERTY)
                            .iter()
                            .any(data_property)
                    })
                })
        };
        // A superclass of `root` that is a data range makes `root` one, and a data range
        // below `root` puts data values in it; equivalences hold in both walks.
        for upward in [true, false] {
            let mut seen = BTreeSet::from([root]);
            let mut pending = vec![root];
            while let Some(node) = pending.pop() {
                if used(node) {
                    return true;
                }
                let related = if upward {
                    self.objects(node, SUBCLASS)
                } else {
                    subjects(node, SUBCLASS)
                };
                for next in related
                    .into_iter()
                    .chain(self.objects(node, EQUIVALENT_CLASS))
                    .chain(subjects(node, EQUIVALENT_CLASS))
                {
                    if seen.insert(next) {
                        pending.push(next);
                    }
                }
            }
        }
        false
    }

    /// The data properties of the source: the two built-in data properties and those
    /// typed `owl:DatatypeProperty` or qualified by a data range, closed under
    /// `rdfs:subPropertyOf` and `owl:equivalentProperty` in both directions, since a
    /// property related to a data property is a data property.
    fn data_properties(&self) -> BTreeSet<TermId> {
        let mut related = BTreeMap::<TermId, BTreeSet<TermId>>::new();
        for predicate in [SUBPROPERTY, EQUIVALENT_PROPERTY] {
            let mut rows = self.rel.select_semantic(predicate, Bound::Any);
            while let Some((subject, object, _, _)) = rows.next() {
                related.entry(subject).or_default().insert(object);
                related.entry(object).or_default().insert(subject);
            }
        }
        let mut closed = self.properties.clone();
        closed.extend(
            [TOP_DATA_PROPERTY, BOTTOM_DATA_PROPERTY]
                .into_iter()
                .filter_map(|iri| self.rel.term_id(&TermValue::iri(iri))),
        );
        let mut pending: Vec<_> = closed.iter().copied().collect();
        while let Some(property) = pending.pop() {
            for next in related.get(&property).into_iter().flatten() {
                if closed.insert(*next) {
                    pending.push(*next);
                }
            }
        }
        closed
    }

    fn prepare(&mut self, root: TermId) -> gmeow_errors::Result<Arc<DatatypePlan>> {
        let term = self.rel.interner().resolve(root);
        let plan = self
            .datatypes
            .prepare(self.rel, term, self.lists, self.values)?;
        if !plan.model_values_admitted() {
            return Err(gmeow_errors::Diag::of_kind(crate::error::Reason {
                detail: "a datatype model contains an uninterpreted enumeration value".to_owned(),
            }));
        }
        Ok(plan)
    }

    fn inherited_restrictions(&self, seed: TermId) -> Arc<[(TermId, TermId)]> {
        let mut found = BTreeSet::new();
        let mut pending = vec![seed];
        let mut seen = BTreeSet::new();
        while let Some(class) = pending.pop() {
            if !seen.insert(class) {
                continue;
            }
            if self.restrictions.contains(&class) {
                for property in self.objects(class, PROPERTY).intersection(&self.properties) {
                    found.insert((class, *property));
                }
            }
            pending.extend(self.objects(class, SUBCLASS));
        }
        found.into_iter().collect()
    }

    fn obligations(&self) -> Vec<Obligation> {
        let mut keys = BTreeMap::<(TermId, TermId), BTreeSet<TermId>>::new();
        // Share the compact inherited restriction inventory across individuals.
        // At most 64 classes / 256 KiB of pairs survive; misses still compute the
        // same traversal. Paths are recovered only when a clash needs evidence.
        let mut inherited = BTreeMap::<TermId, Arc<[(TermId, TermId)]>>::new();
        let mut bytes = 0usize;
        for (individual, classes) in &self.types {
            for class in classes {
                let restrictions = if let Some(found) = inherited.get(class) {
                    Arc::clone(found)
                } else {
                    let found = self.inherited_restrictions(*class);
                    let payload = std::mem::size_of_val(found.as_ref());
                    if inherited.len() < 64 && payload <= 256 * 1024 - bytes {
                        bytes += payload;
                        inherited.insert(*class, Arc::clone(&found));
                    }
                    found
                };
                for (class, property) in restrictions.iter() {
                    keys.entry((*individual, *property))
                        .or_default()
                        .insert(*class);
                }
            }
        }
        for property in &self.properties {
            // Every asserted datatype-property value is an obligation, including
            // bare named ranges and the property's literal-only contract itself.
            let name = self.name(*property);
            let mut rows = self.rel.select_semantic(&name, Bound::Any);
            while let Some((subject, _, _, _)) = rows.next() {
                keys.entry((subject, *property)).or_default();
            }
        }
        keys.into_iter()
            .map(|((individual, property), restrictions)| Obligation {
                individual,
                property,
                restrictions,
            })
            .collect()
    }

    fn path(&self, individual: TermId, target: TermId) -> Vec<Fact> {
        let mut paths = BTreeMap::new();
        let mut queue = VecDeque::from([(individual, TYPE, None)]);
        while let Some((subject, predicate, parent)) = queue.pop_front() {
            let mut rows = self.rel.select_semantic(predicate, Bound::Subject(subject));
            while let Some((subject, object, _, predicate)) = rows.next() {
                if let std::collections::btree_map::Entry::Vacant(entry) = paths.entry(object) {
                    entry.insert((parent, subject, predicate));
                    if object == target {
                        let mut result = Vec::new();
                        let mut current = Some(object);
                        while let Some(object) = current {
                            let (parent, subject, predicate) = paths[&object];
                            result.push(Fact {
                                subject: self.term(subject).clone(),
                                predicate: predicate.to_owned(),
                                object: self.term(object).clone(),
                            });
                            current = parent;
                        }
                        return result;
                    }
                    queue.push_back((object, SUBCLASS, Some(object)));
                }
            }
        }
        Vec::new()
    }
}

struct Obligation {
    individual: TermId,
    property: TermId,
    restrictions: BTreeSet<TermId>,
}

/// The bounds and evidence one obligation decides its maxima from.
struct Maxima<'a> {
    /// Each admitted maximum with its qualifier.
    maxima: &'a [(u128, Option<TermId>)],
    /// Each admitted exact bound with its qualifier.
    exact: &'a [(u128, Option<TermId>)],
    /// Each lower bound or exact bound with its qualifier and kind.
    requests: &'a [(u128, Option<TermId>, BoundKind)],
    /// The property's range roots.
    universal: &'a BTreeSet<TermId>,
    /// The prepared range plans.
    plans: &'a [Arc<DatatypePlan>],
    /// The asserted fillers.
    values: &'a [Fact],
}

impl Obligation {
    fn scope(&self, model: &Model<'_>) -> NativeObligationScope {
        NativeObligationScope::Property {
            individual: model.term(self.individual).clone(),
            property: model.term(self.property).clone(),
            restrictions: self
                .restrictions
                .iter()
                .map(|id| model.term(*id).clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
        }
    }

    /// Publication observes every possible range/restriction selector, including
    /// absent fields. These boundaries never gate inventory or clash computation.
    fn reads(&self, model: &Model<'_>) -> Vec<NativeRead> {
        let completed = NativeReadKind::Completed;
        let property = model.term(self.property);
        let mut reads = vec![
            NativeRead::predicate(model.name(self.property), completed),
            NativeRead::statement(
                Some(property.clone()),
                Some(RANGE.to_owned()),
                None,
                completed,
            ),
            NativeRead::statement(
                None,
                Some(PROPERTY.to_owned()),
                Some(property.clone()),
                completed,
            ),
        ];
        let mut declaration = NativeRead::declaration(TYPE, DATATYPE_PROPERTY);
        if let super::native::NativeReadPattern::Declaration { subject, .. } =
            &mut declaration.pattern
        {
            *subject = Some(property.clone());
        }
        reads.push(declaration);
        for class in model
            .restrictions
            .iter()
            .filter(|class| model.objects(**class, PROPERTY).contains(&self.property))
        {
            let owner = model.term(*class);
            reads.push(NativeRead::statement(
                None,
                Some(TYPE.to_owned()),
                Some(owner.clone()),
                completed,
            ));
            reads.push(NativeRead::predicate(SUBCLASS, completed));
            reads.extend(RESTRICTION_FIELDS.iter().map(|field| {
                NativeRead::statement(
                    Some(owner.clone()),
                    Some((*field).to_owned()),
                    None,
                    completed,
                )
            }));
        }
        let bounded_above = self.restrictions.iter().any(|node| {
            [MAX, QUALIFIED_MAX, EXACT, QUALIFIED_EXACT]
                .iter()
                .any(|field| !model.objects(*node, field).is_empty())
        });
        if bounded_above {
            // An inert maximum or exact bound also depends on the absence of hidden fillers.
            let individual = model.term(self.individual).clone();
            reads.extend([
                NativeRead::statement(
                    None,
                    Some(SUBPROPERTY.to_owned()),
                    Some(property.clone()),
                    completed,
                ),
                NativeRead::statement(
                    Some(property.clone()),
                    Some(EQUIVALENT_PROPERTY.to_owned()),
                    None,
                    completed,
                ),
                NativeRead::statement(
                    None,
                    Some(EQUIVALENT_PROPERTY.to_owned()),
                    Some(property.clone()),
                    completed,
                ),
                NativeRead::statement(
                    Some(individual.clone()),
                    Some(SAME_AS.to_owned()),
                    None,
                    completed,
                ),
                NativeRead::statement(None, Some(SAME_AS.to_owned()), Some(individual), completed),
            ]);
        }
        reads
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    fn premises(
        &self,
        model: &Model<'_>,
        plans: &[Arc<DatatypePlan>],
        value: Option<&Fact>,
    ) -> Vec<Fact> {
        let mut facts = model.facts(self.property, RANGE);
        facts.extend(model.facts(self.property, TYPE));
        for node in &self.restrictions {
            facts.extend(model.path(self.individual, *node));
            for field in RESTRICTION_FIELDS {
                facts.extend(model.facts(*node, field));
            }
        }
        for plan in plans {
            facts.extend(plan.premises.iter().cloned());
        }
        facts.extend(value.cloned());
        facts.sort_by_key(Fact::key);
        facts.dedup();
        facts
    }

    fn clash(
        &self,
        model: &Model<'_>,
        plans: &[Arc<DatatypePlan>],
        value: Option<&Fact>,
        output: &mut NativeFamilyOutcome,
        ledger: &mut NativeFamilyLedger,
    ) -> gmeow_errors::Result<()> {
        output.conclusions.push(NativeSupportedClash {
            committed: None,
            subject: model.term(self.individual).clone(),
            rule: RULE_NAME.to_owned(),
            support: model
                .input
                .support(&self.premises(model, plans, value), ledger)?,
        });
        Ok(())
    }

    /// Decides this individual's maxima, counting each exact bound as one.
    ///
    /// When every request draws from one space, a request larger than a maximum that
    /// counts every filler of that space is a clash. Such a maximum is unqualified, or is
    /// qualified by that space or by a property range. A filler that can arrive through a
    /// sub-property, an equivalent property or an identified individual only adds values,
    /// so the clash stays sound, but consistency is then left open.
    ///
    /// Otherwise a witness holds the asserted fillers plus fresh fillers for the requests,
    /// and the case is consistent when the witness fits under the smallest maximum. With
    /// one requested space that holds every asserted filler, the witness needs the larger
    /// of the asserted count and the largest request; otherwise it needs their sum over
    /// every request, and a sum above `u128::MAX` fits under no maximum. Lexically distinct
    /// literals count as distinct, which over-approximates the witness and so only ever
    /// withholds. A case decided neither way is obstructed.
    fn decide_maxima(
        &self,
        model: &mut Model<'_>,
        bounds: &Maxima<'_>,
        output: &mut NativeFamilyOutcome,
        ledger: &mut NativeFamilyLedger,
    ) -> gmeow_errors::Result<()> {
        let Some(smallest) = bounds
            .maxima
            .iter()
            .chain(bounds.exact)
            .map(|(limit, _)| *limit)
            .min()
        else {
            return Ok(());
        };
        if !ledger.charge(1) {
            return Ok(());
        }
        let spaces = bounds
            .requests
            .iter()
            .map(|(_, qualifier, _)| *qualifier)
            .collect::<BTreeSet<_>>();
        let largest = bounds
            .requests
            .iter()
            .map(|(count, _, _)| *count)
            .max()
            .unwrap_or(0);
        let one_space = match spaces.len() {
            0 => Some(None),
            1 => spaces.first().copied(),
            _ => None,
        };
        if let Some(space) = one_space {
            let counts_space = |limited: &Option<TermId>| {
                limited.is_none()
                    || *limited == space
                    || limited.is_some_and(|root| bounds.universal.contains(&root))
            };
            if bounds
                .maxima
                .iter()
                .any(|(limit, limited)| largest > *limit && counts_space(limited))
            {
                return self.clash(model, bounds.plans, None, output, ledger);
            }
        }
        let property = model.name(self.property);
        let asserted =
            u128::try_from(model.objects(self.individual, &property).len()).unwrap_or(u128::MAX);
        let witness = match one_space {
            Some(space) if self.holds_every_value(model, space, bounds)? => {
                Some(asserted.max(largest))
            }
            _ => bounds
                .requests
                .iter()
                .try_fold(asserted, |sum, (count, _, _)| sum.checked_add(*count)),
        };
        if witness.is_none_or(|witness| witness > smallest)
            || model.fillers_may_be_hidden(self.individual, self.property)
        {
            output.obstruct(
                NativeObstructionKind::UnsupportedCombination,
                "datatype maximum consistency requires a joint value-space model of the asserted, requested and hidden fillers",
                model
                    .input
                    .support(&self.premises(model, bounds.plans, None), ledger)?,
            );
        }
        Ok(())
    }

    /// True when every asserted filler lies in `space`: the property range when `space` is
    /// `None` or a range root, whose membership the value checks already decide, or else a
    /// qualifier whose prepared plan contains every asserted value.
    fn holds_every_value(
        &self,
        model: &mut Model<'_>,
        space: Option<TermId>,
        bounds: &Maxima<'_>,
    ) -> gmeow_errors::Result<bool> {
        let Some(root) = space.filter(|root| !bounds.universal.contains(root)) else {
            return Ok(true);
        };
        let Ok(plan) = model.prepare(root) else {
            return Ok(false);
        };
        Ok(bounds.values.iter().all(|fact| {
            matches!(fact.object, TermValue::Literal { .. })
                && plan.contains_value(&model.values.literal(&fact.object)) == Some(true)
        }))
    }

    fn evaluate(
        &self,
        model: &mut Model<'_>,
        ledger: &mut NativeFamilyLedger,
        definitions_ready: bool,
    ) -> gmeow_errors::Result<NativeFamilyOutcome> {
        let mut output =
            NativeFamilyOutcome::new(NativeRefutationFamily::Datatype, self.scope(model));
        let mut universal = BTreeSet::new();
        for field in model.facts(self.property, RANGE) {
            if model.input.admit_selector(&field, &mut output, ledger)? {
                universal.insert(model.rel.term_id(&field.object).expect("native range term"));
            }
        }
        let mut requests = Vec::<(u128, Option<TermId>, BoundKind)>::new();
        // Every admitted maximum over this individual's fillers, with its qualifier.
        let mut maxima = Vec::<(u128, Option<TermId>)>::new();
        let mut exact_limits = Vec::new();
        for node in &self.restrictions {
            let fields: Vec<_> = RESTRICTION_FIELDS
                .iter()
                .flat_map(|field| model.facts(*node, field))
                .collect();
            if model.objects(*node, PROPERTY).len() != 1 {
                output.obstruct(
                    NativeObstructionKind::SourceShape,
                    "a datatype restriction requires one explicit property",
                    model.input.support(&fields, ledger)?,
                );
            }
            let mut admitted = true;
            for field in &fields {
                admitted &= model.input.admit_selector(field, &mut output, ledger)?;
            }
            if !admitted {
                continue;
            }
            universal.extend(model.objects(*node, ALL));
            for space in model.objects(*node, SOME) {
                requests.push((1, Some(space), BoundKind::Min));
            }
            let qualifiers = model.objects(*node, QUALIFIER);
            for (predicate, qualified, kind) in [
                (EXACT, false, BoundKind::Exact),
                (MIN, false, BoundKind::Min),
                (MAX, false, BoundKind::Max),
                (QUALIFIED_EXACT, true, BoundKind::Exact),
                (QUALIFIED_MIN, true, BoundKind::Min),
                (QUALIFIED_MAX, true, BoundKind::Max),
            ] {
                for fact in model.facts(*node, predicate) {
                    let count = model.values.cardinality(&fact.object);
                    let qualifier = if qualified && qualifiers.len() == 1 {
                        qualifiers.first().copied()
                    } else {
                        None
                    };
                    let support = model.input.support(std::slice::from_ref(&fact), ledger)?;
                    output.bounds.push(NativeBoundEvidence {
                        owner: fact.subject.clone(),
                        predicate: fact.predicate.clone(),
                        value: fact.object.clone(),
                        kind,
                        interpreted: count,
                        qualifier: qualifier.map(|id| model.term(id).clone()),
                        capacity: None,
                        support: support.clone(),
                    });
                    let Some(count) = count else {
                        output.obstruct(
                            NativeObstructionKind::UnsupportedValue,
                            "a datatype bound requires an admitted non-negative integer",
                            support,
                        );
                        continue;
                    };
                    if qualified && qualifiers.len() != 1 {
                        output.obstruct(
                            NativeObstructionKind::SourceShape,
                            "a qualified datatype bound requires one explicit onDataRange",
                            model.input.support(&fields, ledger)?,
                        );
                        continue;
                    }
                    if kind == BoundKind::Max {
                        maxima.push((count, qualifier));
                        continue;
                    }
                    if kind == BoundKind::Exact {
                        exact_limits.push((count, qualifier));
                    }
                    requests.push((count, qualifier, kind));
                }
            }
        }
        if !definitions_ready {
            output.await_computation(model.input, preparation_reads());
            output.finish(model.input, self.reads(model), ledger);
            return Ok(output);
        }
        let mut plans = Vec::new();
        for root in &universal {
            let fields = DEFINITION_FIELDS
                .iter()
                .flat_map(|field| model.facts(*root, field))
                .collect::<Vec<_>>();
            let mut admitted = true;
            for field in &fields {
                admitted &= model.input.admit_selector(field, &mut output, ledger)?;
            }
            if !admitted {
                continue;
            }
            if !ledger.charge(1) {
                break;
            }
            match model.prepare(*root) {
                Ok(plan) => plans.push(plan),
                Err(error) => output.obstruct(
                    NativeObstructionKind::IncompleteDefinition,
                    error.message(),
                    model.input.support(
                        &DEFINITION_FIELDS
                            .iter()
                            .flat_map(|field| model.facts(*root, field))
                            .collect::<Vec<_>>(),
                        ledger,
                    )?,
                ),
            }
        }
        let property = model.name(self.property);
        let values = model.facts(self.individual, &property);
        for fact in &values {
            if !ledger.charge(1) {
                break;
            }
            if !matches!(fact.object, TermValue::Literal { .. }) {
                self.clash(model, &plans, Some(fact), &mut output, ledger)?;
                continue;
            }
            let interpreted = model.values.literal(&fact.object);
            if matches!(interpreted.meaning, LiteralMeaning::Opaque(_)) {
                output.obstruct(
                    NativeObstructionKind::UnsupportedValue,
                    opaque_value_detail(&fact.object),
                    model.input.support(std::slice::from_ref(fact), ledger)?,
                );
            }
            for plan in &plans {
                if !ledger.charge(1) {
                    break;
                }
                match plan.contains_value(&interpreted) {
                    Some(true) => {}
                    Some(false) => self.clash(
                        model,
                        std::slice::from_ref(plan),
                        Some(fact),
                        &mut output,
                        ledger,
                    )?,
                    None => output.obstruct(
                        NativeObstructionKind::UnsupportedValue,
                        "literal membership in the selected value space is undecidable",
                        model.input.support(&plan.premises, ledger)?,
                    ),
                }
            }
        }
        for (count, qualifier, _) in &requests {
            for (limit, limited) in &exact_limits {
                if !ledger.charge(1) {
                    break;
                }
                if count > limit
                    && (limited.is_none()
                        || limited == qualifier
                        || limited.is_some_and(|root| universal.contains(&root)))
                {
                    self.clash(model, &plans, None, &mut output, ledger)?;
                }
            }
        }
        if !exact_limits.is_empty()
            && requests
                .iter()
                .map(|(_, qualifier, _)| *qualifier)
                .collect::<BTreeSet<_>>()
                .len()
                > 1
        {
            output.obstruct(NativeObstructionKind::UnsupportedCombination, "interacting qualified existence and exact bounds require a joint value-space model",
                model.input.support(&self.premises(model, &plans, None), ledger)?);
        }
        for &(count, qualifier, _) in &requests {
            if !ledger.charge(1) {
                break;
            }
            if count == 0 {
                continue;
            }
            let mut selected = plans.clone();
            if let Some(root) = qualifier
                && !universal.contains(&root)
            {
                let fields = DEFINITION_FIELDS
                    .iter()
                    .flat_map(|field| model.facts(root, field))
                    .collect::<Vec<_>>();
                let mut admitted = true;
                for field in &fields {
                    admitted &= model.input.admit_selector(field, &mut output, ledger)?;
                }
                if !admitted {
                    continue;
                }
                match model.prepare(root) {
                    Ok(plan) => selected.push(plan),
                    Err(error) => {
                        output.obstruct(
                            NativeObstructionKind::IncompleteDefinition,
                            error.message(),
                            model
                                .input
                                .support(&self.premises(model, &plans, None), ledger)?,
                        );
                        continue;
                    }
                }
            }
            // One plan is decided alone. Several selected plans are decided on their exact
            // conjunction: each may admit the count while their intersection does not.
            let capacity = match selected.as_slice() {
                [] => Some(true),
                [plan] => plan.admits_count(count),
                plans
                    if plans
                        .iter()
                        .any(|plan| plan.admits_count(count) == Some(false)) =>
                {
                    Some(false)
                }
                plans => DatatypePlan::admits_conjunction(plans.iter().map(Arc::as_ref), count),
            };
            match capacity {
                Some(false) => self.clash(model, &selected, None, &mut output, ledger)?,
                Some(true) => {}
                None => output.obstruct(
                    NativeObstructionKind::UnsupportedCombination,
                    "capacity of the selected datatype intersection is undecidable",
                    model
                        .input
                        .support(&self.premises(model, &selected, None), ledger)?,
                ),
            }
        }
        self.decide_maxima(
            model,
            &Maxima {
                maxima: &maxima,
                exact: &exact_limits,
                requests: &requests,
                universal: &universal,
                plans: &plans,
                values: &values,
            },
            &mut output,
            ledger,
        )?;
        output.finish(model.input, self.reads(model), ledger);
        Ok(output)
    }
}

/// Cached datatype meanings require completed constructor/facet/list writers.
/// Final model admission additionally waits for every possible property writer;
/// current source presence cannot trim that dynamic dependency.
pub(crate) fn preparation_reads() -> Vec<NativeRead> {
    SchemaValues::datatype_reads()
        .map(|predicate| NativeRead::predicate(predicate.to_owned(), NativeReadKind::Completed))
        .collect()
}

pub(crate) fn analyze(
    input: &NativeFamilyInput<'_>,
    values: &mut SchemaValues,
    lists: &mut LogicalListCache,
    ledger: &mut NativeFamilyLedger,
) -> gmeow_errors::Result<()> {
    let definition_reads = preparation_reads();
    let ready = definition_reads.iter().all(|read| input.completed(read));
    let mut model = Model::new(input, values, lists);
    let obligations = model.obligations();
    let mut world = NativeFamilyOutcome::new(
        NativeRefutationFamily::Datatype,
        NativeObligationScope::World,
    );
    if obligations.is_empty() && model.definitions.is_empty() && model.enumerations.is_empty() {
        world.completion = NativeFamilyCompletion::NotEngaged;
    }
    world.finish(input, world_completion_reads(), ledger);
    ledger.outcomes.push(world);
    for root in model.definitions.clone() {
        let mut outcome = NativeFamilyOutcome::new(
            NativeRefutationFamily::Datatype,
            NativeObligationScope::Definition {
                owner: model.term(root).clone(),
            },
        );
        let fields = DEFINITION_FIELDS
            .iter()
            .flat_map(|field| model.facts(root, field))
            .collect::<Vec<_>>();
        let mut admitted = true;
        for field in &fields {
            admitted &= input.admit_selector(field, &mut outcome, ledger)?;
        }
        if ready
            && admitted
            && ledger.charge(1)
            && !model.class_expression(root)
            && let Err(error) = model.prepare(root)
        {
            let fields = DEFINITION_FIELDS
                .iter()
                .flat_map(|field| model.facts(root, field))
                .collect::<Vec<_>>();
            outcome.obstruct(
                NativeObstructionKind::IncompleteDefinition,
                error.message(),
                input.support(&fields, ledger)?,
            );
        }
        outcome.await_computation(input, definition_reads.clone());
        outcome.finish(input, definition_reads.clone(), ledger);
        ledger.outcomes.push(outcome);
    }
    for obligation in obligations {
        let outcome = obligation.evaluate(&mut model, ledger, ready)?;
        ledger.outcomes.push(outcome);
    }
    Ok(())
}

/// Lexical forms longer than this many characters are reported by length and prefix.
const OPAQUE_LEXICAL_PREVIEW: usize = 96;

/// The obstruction detail for an asserted value with no admitted interpretation.
///
/// The detail names the datatype IRI, which is shown in full, and the lexical form, so a
/// report identifies the literal it could not interpret. Only the lexical form is bounded:
/// a form longer than `OPAQUE_LEXICAL_PREVIEW` characters is shown by its character count
/// and its leading characters.
fn opaque_value_detail(value: &TermValue) -> String {
    const PREFIX: &str = "an asserted datatype value has no admitted interpretation";
    match value {
        TermValue::Literal {
            lexical_form,
            datatype,
            ..
        } => {
            let characters = lexical_form.chars().count();
            let shown = if characters > OPAQUE_LEXICAL_PREVIEW {
                let prefix: String = lexical_form.chars().take(OPAQUE_LEXICAL_PREVIEW).collect();
                format!("{prefix:?}… ({characters} characters)")
            } else {
                format!("{lexical_form:?}")
            };
            format!("{PREFIX}: datatype <{datatype}>, lexical form {shown}")
        }
        other => format!("{PREFIX}: {other:?}"),
    }
}

#[cfg(test)]
#[path = "datatype/tests.rs"]
mod tests;
