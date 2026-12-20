// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Keep the RDF 1.2 statement layer intact while moving the two decimal leaves.

use std::sync::Arc;

use gmeow_errors::Result;
use gmeow_ns::{GMEOW_NS, LANG_NS, LOGIC_NS, MATH_NS};
use purrdf::{QuadValues, RdfDataset, TermValue as Term};
use purrdf_core::{DatasetMut, MutableDataset};

use super::{
    ROLES, Role, cause, invalid,
    rm::{Composition, magnitude},
};
use crate::{
    frontend::FormulaReader,
    graphutil::{RDF_REIFIES as REIFIES, RDF_TYPE as TYPE, Subject},
    ir::{
        CorrespondenceRelation, Determinacy, LegPath, MorphismClass, MorphismKind, PreservationKind,
    },
    projections::correspondence::{
        CorrespondenceProgram, extract_leg_programs, read_source_correspondence,
    },
};

const CELL: &str = "urn:openehr:blutdruck:magnitudeProjection";
const TARGET: &str = "urn:openehr:blutdruck:rmMagnitude";
const RM_PATH: &str = "urn:openehr:blutdruck:rmPath";
const DECIMAL: &str = "http://www.w3.org/2001/XMLSchema#decimal";
const INTEGER: &str = "http://www.w3.org/2001/XMLSchema#integer";
const DATETIME: &str = "http://www.w3.org/2001/XMLSchema#dateTime";
const LABEL: &str = "http://www.w3.org/2000/01/rdf-schema#label";
const UNIT: &str = "http://qudt.org/vocab/unit/MilliM_HG";

fn gm(name: &str) -> Term {
    Term::iri(format!("{GMEOW_NS}{name}"))
}
fn math(name: &str) -> Term {
    Term::iri(format!("{MATH_NS}{name}"))
}
fn logic(name: &str) -> Term {
    Term::iri(format!("{LOGIC_NS}{name}"))
}
fn lang(name: &str) -> Term {
    Term::iri(format!("{LANG_NS}{name}"))
}

fn one<'a>(mut values: impl Iterator<Item = &'a Term>, property: &Term) -> Result<&'a Term> {
    match (values.next(), values.next()) {
        (Some(value), None) => Ok(value),
        _ => Err(invalid(format!("expected one binding for {property:?}"))),
    }
}

fn iri(term: &Term) -> Result<&str> {
    term.as_iri()
        .ok_or_else(|| invalid("a named Blutdruck resource must be an IRI"))
}

/// Search the full RDF 1.2 surface, including reifiers and their annotations.
struct Graph(Vec<QuadValues>);

impl Graph {
    fn object(&self, subject: &Term, predicate: &Term) -> Result<&Term> {
        one(
            self.0
                .iter()
                .filter(|row| &row.s == subject && row.p == *predicate)
                .map(|row| &row.o),
            predicate,
        )
    }

    fn subject(&self, predicate: &Term, object: &Term) -> Result<&Term> {
        one(
            self.0
                .iter()
                .filter(|row| row.p == *predicate && &row.o == object)
                .map(|row| &row.s),
            predicate,
        )
    }

    fn require(&self, subject: &Term, predicate: &Term, object: &Term) -> Result<()> {
        if *self.object(subject, predicate)? != *object {
            return Err(invalid(format!(
                "incorrect value for {predicate:?} on {subject:?}"
            )));
        }
        Ok(())
    }

    fn typed(&self, subject: &Term, class: &Term) -> Result<()> {
        if !self
            .0
            .iter()
            .any(|row| &row.s == subject && row.p.as_iri() == Some(TYPE) && row.o == *class)
        {
            return Err(invalid(format!("missing {class:?} type on {subject:?}")));
        }
        Ok(())
    }

    fn pressure_dimension(&self, dimension: &Term) -> Result<()> {
        self.typed(dimension, &math("DerivedDimension"))?;
        let predicate = math("baseDimensionExponent");
        let mut expected = std::collections::BTreeMap::from([
            (math("massDimension"), "1"),
            (math("lengthDimension"), "-1"),
            (math("timeDimension"), "-2"),
        ]);
        for row in self
            .0
            .iter()
            .filter(|row| &row.s == dimension && row.p == predicate)
        {
            let component = &row.o;
            self.typed(component, &math("DimensionExponent"))?;
            let base = self.object(component, &math("exponentOfDimension"))?;
            let power = expected
                .remove(base)
                .ok_or_else(|| invalid("unexpected or duplicate pressure dimension component"))?;
            self.require(
                component,
                &math("exponentNumerator"),
                &Term::typed_literal(power, INTEGER),
            )?;
            self.require(
                component,
                &math("exponentDenominator"),
                &Term::typed_literal("1", INTEGER),
            )?;
        }
        if !expected.is_empty() {
            return Err(invalid(
                "incomplete pressure dimension, expected M L^-1 T^-2",
            ));
        }
        Ok(())
    }

    fn quantity(&self, role: Role, view: &Composition, standpoint: &Term) -> Result<Term> {
        let observation = self.subject(&Term::iri(RM_PATH), &Term::simple_literal(role.path()))?;
        iri(observation)?;
        self.typed(observation, &gm("Observation"))?;
        self.require(
            observation,
            &Term::iri(RM_PATH),
            &Term::simple_literal(role.path()),
        )?;
        self.require(
            observation,
            &gm("observedAt"),
            &Term::typed_literal(&view.time, DATETIME),
        )?;
        let authority = iri(self.object(observation, &gm("authorityLink"))?)?;
        let attribution = iri(self.object(observation, &gm("wasAttributedTo"))?)?;
        view.require_lineage(authority, attribution)?;

        let quality = self.object(observation, &gm("observationOf"))?;
        iri(quality)?;
        self.typed(quality, &gm("Quality"))?;
        self.require(
            quality,
            &gm("bearer"),
            &Term::iri("urn:openehr:subject:PARTY_SELF"),
        )?;
        self.require(quality, &logic("genericQuality"), &gm("pressure"))?;
        let role_iri = Term::iri(format!("urn:openehr:pressure-role:{}", role.node()));
        self.require(quality, &logic("qualityRole"), &role_iri)?;
        self.typed(&role_iri, &logic("Role"))?;
        let denotation = self.subject(&lang("denotationTarget"), &role_iri)?;
        self.typed(denotation, &lang("Denotation"))?;
        self.require(denotation, &lang("denotationKind"), &lang("denotesEntity"))?;
        self.require(
            denotation,
            &lang("denotationContext"),
            &Term::iri("urn:openehr:template:Blutdruck"),
        )?;
        let form = self.object(denotation, &lang("denotedForm"))?;
        self.typed(form, &lang("Form"))?;
        self.require(
            form,
            &Term::iri(LABEL),
            &Term::lang_literal(role.label(), "de"),
        )?;

        let quantity = self.object(observation, &gm("observationResult"))?;
        iri(quantity)?;
        self.typed(quantity, &math("Quantity"))?;
        // Editing the result of one observation must never edit another standpoint.
        self.subject(&gm("observationResult"), quantity)?;
        self.require(quantity, &gm("unit"), &Term::iri(UNIT))?;
        let frame = self.object(quantity, &gm("hasReferenceFrame"))?;
        iri(frame)?;
        self.typed(frame, &gm("ReferenceFrame"))?;
        let independent = self.object(quantity, &gm("trueQuantity"))?;
        self.typed(independent, &gm("Magnitude"))?;
        self.require(independent, &gm("dimension"), &gm("pressure"))?;
        self.pressure_dimension(self.object(quantity, &math("hasDimension"))?)?;

        let vantage = self.object(observation, &gm("vantage"))?;
        if vantage != standpoint {
            return Err(invalid(
                "observation standpoint differs from correspondence",
            ));
        }
        self.typed(vantage, &gm("Standpoint"))?;
        let result = gm("observationResult");
        let claim = one(
            self.0.iter().filter_map(|row| {
                let Term::Triple { s, p, o } = &row.o else {
                    return None;
                };
                (row.p.as_iri() == Some(REIFIES)
                    && s.as_ref() == observation
                    && p.as_ref() == &result
                    && o.as_ref() == quantity)
                    .then_some(&row.s)
            }),
            &Term::iri(REIFIES),
        )?;
        iri(claim)?;
        self.require(claim, &gm("accordingTo"), &vantage.clone())?;
        Ok(quantity.clone())
    }
}

/// The accepted syntax is Turtle, so canonical default-graph statements
/// are a deterministic subset of the same syntax, including RDF 1.2 terms.
fn canonical(data: &RdfDataset) -> Result<String> {
    let canonical = purrdf::canonical_flat_nquads_with(
        data,
        purrdf::rdfc12::CanonHash::Sha256,
        &mut purrdf::CanonicalizationControl::new(purrdf::rdfc12::RDFC_V2_CORPUS_POLICY, None),
    )
    .map_err(cause)?;
    Ok(canonical.nquads().to_owned())
}

pub(super) struct Source {
    data: Arc<RdfDataset>,
    graph: Graph,
    quantities: [Term; 2],
    get: Term,
    put: Term,
    pub(super) program_sha256: String,
}

impl Source {
    pub(super) fn parse(turtle: &[u8], view: &Composition) -> Result<Self> {
        let data = purrdf::parse_dataset(turtle, "text/turtle", None)?;
        let graph = Graph(QuadValues::surface_of(&data));
        graph.typed(&Term::iri(CELL), &logic("Correspondence"))?;
        let cell = read_source_correspondence(
            &mut FormulaReader::new(data.as_ref()),
            &Subject::Iri(CELL.into()),
        )?
        .value;
        if !cell.mnemomorphic
            || cell.relation != CorrespondenceRelation::Subsumes
            || cell.morphism_class != MorphismClass::SectionRetraction
            || !cell.recovery_cases.is_empty()
            || !cell.law_claims.is_empty()
            || cell.morphism_kind != MorphismKind::InstitutionMorphism
            || cell.preservation != Some(PreservationKind::Exact)
            || cell.determinacy != Some(Determinacy::Crisp)
            || cell.source_endpoint.as_deref() != math("quantityValue").as_iri()
            || cell.target_endpoint.as_deref() != Some(TARGET)
        {
            return Err(invalid(
                "incorrect Blutdruck correspondence contract or endpoints",
            ));
        }
        let standpoint = Term::iri(
            cell.according_to
                .as_deref()
                .ok_or_else(|| invalid("the Blutdruck correspondence requires a standpoint"))?,
        );
        let legs = extract_leg_programs(&data, std::slice::from_ref(&cell))?;
        let program =
            CorrespondenceProgram::new(vec![cell], PreservationKind::Exact).with_leg_programs(legs);
        let cell = &program.correspondences[0];
        let resolve = |leg: Option<&str>| -> Result<LegPath> {
            let iri = leg.ok_or_else(|| invalid("both magnitude legs are mandatory"))?;
            graph.typed(&Term::iri(iri), &logic("TransactionProgram"))?;
            program
                .resolve_leg(iri)
                .map(LegPath::normalize)
                .ok_or_else(|| invalid(format!("missing magnitude leg {iri}")))
        };
        let get = resolve(cell.get_leg.as_deref())?;
        let put = resolve(cell.put_leg.as_deref())?.invert().normalize();
        let (LegPath::Step(get), LegPath::Step(put)) = (get, put) else {
            return Err(invalid(
                "expected a single magnitude predicate and inverse put",
            ));
        };
        if Some(get.as_str()) != cell.source_endpoint.as_deref() || get != put {
            return Err(invalid("magnitude legs do not match the source endpoint"));
        }
        let quantities = [
            graph.quantity(Role::Systolic, view, &standpoint)?,
            graph.quantity(Role::Diastolic, view, &standpoint)?,
        ];
        Ok(Self {
            data,
            graph,
            quantities,
            get: Term::iri(get),
            put: Term::iri(put),
            program_sha256: purrdf_hash::hex::encode(&purrdf_hash::sha2::Sha256::digest(
                program.content_key().as_bytes(),
            )),
        })
    }

    pub(super) fn canonical(&self) -> Result<Vec<u8>> {
        Ok(canonical(&self.data)?.into_bytes())
    }

    pub(super) fn project(self, view: &mut Composition) -> Result<String> {
        let mut complement = MutableDataset::new(self.data);
        for (role, quantity) in ROLES.into_iter().zip(self.quantities) {
            let predicate = self.get.clone();
            let object = self.graph.object(&quantity, &predicate)?;
            let Term::Literal {
                lexical_form,
                datatype,
                ..
            } = object
            else {
                return Err(invalid("expected a decimal quantityValue literal"));
            };
            if datatype != DECIMAL {
                return Err(invalid("quantityValue requires xsd:decimal"));
            }
            view.set(role, magnitude(lexical_form)?)?;
            if !complement.remove(&QuadValues::triple(quantity, predicate, object.clone())) {
                return Err(invalid(
                    "cannot detach a selected magnitude from the source",
                ));
            }
        }
        canonical(complement.freeze()?.as_ref())
    }

    pub(super) fn restore(&self, view: &Composition) -> Result<Vec<u8>> {
        let mut source = MutableDataset::new(Arc::clone(&self.data));
        for (role, quantity) in ROLES.into_iter().zip(&self.quantities) {
            let predicate = self.put.clone();
            if self
                .graph
                .0
                .iter()
                .any(|row| &row.s == quantity && row.p == predicate)
            {
                return Err(invalid("complement duplicates a selected RM magnitude"));
            }
            let value = Term::typed_literal(view.value(role)?, DECIMAL);
            source
                .insert(QuadValues::triple(quantity.clone(), predicate, value))
                .map_err(cause)?;
        }
        Ok(canonical(source.freeze()?.as_ref())?.into_bytes())
    }
}
