// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Check the authored pair diagram with the same lens used for cell execution.

use std::sync::Arc;

use gmeow_errors::Result;
use gmeow_logic::correspondence_exec::atomic_lens::{AtomicInitialState, AtomicPropertyLens};
use gmeow_logic_compile::ir::DischargeVerdict;
use purrdf::{DatasetView, GraphMatch, RdfDataset, RdfDatasetBuilder, TermId, TermRef, ViewLimits};

const PAIR: &str = "https://blackcatinformatics.ca/gmeow/examples/math/pair/";
const LOGIC: &str = "https://blackcatinformatics.ca/logic/";
const MATH: &str = "https://blackcatinformatics.ca/math/";
const SEE: &str = "http://www.w3.org/2000/01/rdf-schema#seeAlso";

struct Example<'a>(&'a RdfDataset);

impl Example<'_> {
    fn id(&self, iri: &str) -> Result<TermId> {
        self.0
            .term_id_by_iri(iri)
            .ok_or_else(|| super::invalid_example("pair projection", format!("missing <{iri}>")))
    }

    fn single(&self, subject: &str, predicate: &str) -> Result<TermId> {
        let mut rows = self.0.quads_for_pattern(
            Some(self.id(&format!("{PAIR}{subject}"))?),
            Some(self.id(predicate)?),
            None,
            GraphMatch::Any,
        );
        let missing = || {
            super::invalid_example(
                "pair projection",
                format!("expected one {subject} <{predicate}>"),
            )
        };
        let value = rows.next().ok_or_else(missing)?.o;
        if rows.next().is_some() {
            return Err(missing());
        }
        Ok(value)
    }

    fn edge(&self, subject: &str, predicate: &str, object: &str) -> Result<()> {
        let id = self.id(object)?;
        let present = if predicate == SEE {
            self.0
                .quads_for_pattern(
                    Some(self.id(&format!("{PAIR}{subject}"))?),
                    Some(self.id(predicate)?),
                    Some(id),
                    GraphMatch::Any,
                )
                .next()
                .is_some()
        } else {
            self.single(subject, predicate)? == id
        };
        if !present {
            return Err(super::invalid_example(
                "pair projection",
                format!("{subject} requires <{predicate}> <{object}>"),
            ));
        }
        Ok(())
    }

    // Both samples occupy the same pair position in different source states.
    fn state(&self, sample: &str, properties: &[&str]) -> Result<Arc<RdfDataset>> {
        let mut builder = RdfDatasetBuilder::new();
        let s = builder.intern_iri(&format!("{PAIR}point"))?;
        for property in properties {
            let iri = format!("{PAIR}{property}");
            let id = self.single(sample, &iri)?;
            let TermRef::Literal { datatype, .. } = self.0.resolve(id) else {
                return Err(super::invalid_example(
                    "pair projection",
                    "coordinates must be integers",
                ));
            };
            if datatype != self.id("http://www.w3.org/2001/XMLSchema#integer")? {
                return Err(super::invalid_example(
                    "pair projection",
                    "coordinates must be integers",
                ));
            }
            let p = builder.intern_iri(&iri)?;
            let o = builder.intern_owned_term(&self.0.to_owned_term(id))?;
            builder.push_quad(s, p, o, None)?;
        }
        Ok(builder.freeze()?)
    }
}

pub(super) fn check(dataset: &RdfDataset) -> Result<()> {
    let example = Example(dataset);
    for (arrow, from, to) in [
        ("augment", "pairs", "augmentedViews"),
        ("recover", "augmentedViews", "pairs"),
        ("project", "pairs", "views"),
    ] {
        example.edge(
            arrow,
            &format!("{MATH}sourceObject"),
            &format!("{PAIR}{from}"),
        )?;
        example.edge(
            arrow,
            &format!("{MATH}targetObject"),
            &format!("{PAIR}{to}"),
        )?;
    }
    example.edge(
        "augment",
        &format!("{MATH}composesWith"),
        &format!("{PAIR}recover"),
    )?;
    example.edge(
        "recover",
        &format!("{MATH}composesWith"),
        &format!("{PAIR}project"),
    )?;
    example.edge(
        "pairs",
        SEE,
        "https://blackcatinformatics.ca/gmeow/gmnCandidateMathCartesianProduct",
    )?;
    let lens = AtomicPropertyLens::new(
        &format!("{PAIR}first"),
        &format!("{PAIR}value"),
        false,
        ViewLimits::default(),
    )?;
    let left = lens.acquire(example.state("left", &["first", "second"])?)?;
    let right = lens.acquire(example.state("right", &["first", "second"])?)?;
    let first = example.state("editOne", &["value"])?;
    let second = example.state("editTwo", &["value"])?;
    let digest = |ds: &RdfDataset| super::canonical_digest(ds, "pair projection");
    if digest(left.get().dataset())? != digest(right.get().dataset())?
        || digest(&*left.get().residual()?)? == digest(&*right.get().residual()?)?
        || digest(&first)? == digest(&second)?
        || digest(left.get().dataset())? == digest(&first)?
    {
        return Err(super::invalid_example(
            "pair projection",
            "require a shared view, distinct complements and independent edits",
        ));
    }
    for state in [&left, &right] {
        for (arrow, claim, law, outcome) in [
            ("project", "getPut", "GetPut", state.check_get_put(PAIR)?),
            (
                "project",
                "putGet",
                "PutGet",
                state.check_put_get(PAIR, &Arc::clone(&first))?,
            ),
            (
                "project",
                "putPut",
                "PutPut",
                state.check_put_put(PAIR, Arc::clone(&first), Arc::clone(&second))?,
            ),
            (
                "recover",
                "section",
                "SectionLaw",
                state.check_section(PAIR, AtomicInitialState::EmptyWithComplement)?,
            ),
        ] {
            if outcome.verdict != DischargeVerdict::ObligationDischarged {
                return Err(super::invalid_example(
                    "pair projection",
                    format!("{law} failed: {outcome:?}"),
                ));
            }
            example.edge(arrow, SEE, &format!("{PAIR}{claim}"))?;
            for (field, value) in [
                ("lawClaimed", law),
                ("lawDischargeCondition", "DischargeBoundedCorpus"),
                ("lawDischargeVerdict", outcome.verdict.as_str()),
            ] {
                example.edge(
                    claim,
                    &format!("{LOGIC}{field}"),
                    &format!("{LOGIC}{value}"),
                )?;
            }
        }
    }
    Ok(())
}
