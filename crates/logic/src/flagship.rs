// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Bounded native witnesses for the logic acceptance scenarios.

use crate::materialize::{
    MaterializationLimits, StructuredAtom, StructuredExistentialRule, StructuredTerm,
};
use crate::query_ir::Budget;
use crate::reason::{DomainProfile, LogicalGraph, SelectedDomains, SelectedLogicalWorld};
use gmeow_errors::{Diag, Result};
use gmeow_logic_compile::ir::{DischargeVerdict, Formula, LegPath, Term};
use purrdf::{DatasetView, GraphMatch, RdfDataset, TermRef};

const BASE: &str = "http://example.org/logic/";
const ACCEPTANCE: &str = "https://blackcatinformatics.ca/gmeow/examples/logic/acceptance/";

fn invalid(detail: impl Into<String>) -> Diag {
    Diag::of_kind(crate::error::Reason {
        detail: detail.into(),
    })
}

/// Evidence for one native counterexample, scoped to the input and execution contract.
#[derive(Clone, Debug, PartialEq, Eq, Ord, PartialOrd, serde::Serialize, serde::Deserialize)]
pub struct Receipt {
    pub scenario: String,
    pub producer: String,
    pub failure: String,
    pub input_digest: String,
    pub engine_digest: String,
    pub contract: String,
    pub observation: String,
}

::purrdf_lex::json_record!(impl ToJson for Receipt {
    "scenario" => scenario,
    "producer" => producer,
    "failure" => failure,
    "input_digest" => input_digest,
    "engine_digest" => engine_digest,
    "contract" => contract,
    "observation" => observation,
});

impl purrdf_lex::json::record::FromJson for Receipt {
    fn from_json(
        value: &purrdf_lex::json::Value,
    ) -> std::result::Result<Self, purrdf_lex::json::record::DecodeError> {
        let mut record = purrdf_lex::json::record::Record::new(value, "native flagship receipt")?;
        Ok(Self {
            scenario: record.required("scenario")?,
            producer: record.required("producer")?,
            failure: record.required("failure")?,
            input_digest: record.required("input_digest")?,
            engine_digest: record.required("engine_digest")?,
            contract: record.required("contract")?,
            observation: record.required("observation")?,
        })
    }
}

/// Native operation and observation boundary for one acceptance scenario.
pub struct Contract {
    pub scenario: &'static str,
    pub producer: &'static str,
    pub failure: &'static str,
    pub scope: &'static str,
}

/// The full native inventory required by the authenticated slice verdict.
pub const CONTRACTS: [Contract; 5] = [
    Contract {
        scenario: "https://blackcatinformatics.ca/gmeow/examples/logic/acceptance/elRlDlClosure",
        producer: "logic::reason::reason_all",
        failure: "https://blackcatinformatics.ca/logic/IncompleteClosure",
        scope: "default/nonempty-object-domain-v1",
    },
    Contract {
        scenario: "https://blackcatinformatics.ca/gmeow/examples/logic/acceptance/correspondenceSection",
        producer: "logic::correspondence_exec::leg_pair_verdict",
        failure: "https://blackcatinformatics.ca/logic/SectionObligationViolated",
        scope: "atomic-source-recovery",
    },
    Contract {
        scenario: "https://blackcatinformatics.ca/gmeow/examples/logic/acceptance/counterfactualStratumC",
        producer: "logic::counterfactual::construct_and_resolve",
        failure: "https://blackcatinformatics.ca/logic/UnentrenchedCounterfactual",
        scope: crate::materialize::ASSERTED_PROFILE,
    },
    Contract {
        scenario: "https://blackcatinformatics.ca/gmeow/examples/logic/acceptance/symmetricConjecture",
        producer: "logic::conjecture::conjecture_test",
        failure: "https://blackcatinformatics.ca/logic/UnwitnessedRefutation",
        scope: "symmetric-conjecture",
    },
    Contract {
        scenario: "https://blackcatinformatics.ca/gmeow/examples/logic/acceptance/chaseTerminationCertificate",
        producer: "logic::materialize::materialize_existential_rules",
        failure: "https://blackcatinformatics.ca/logic/UncertifiedChase",
        scope: "native-chase-admission",
    },
];

impl Contract {
    /// Check an authenticated observation against this operation and engine.
    /// The action receipt separately authenticates exact input and product bytes.
    #[must_use]
    pub fn accepts(&self, receipt: &Receipt) -> bool {
        self.scenario == receipt.scenario
            && self.producer == receipt.producer
            && self.failure == receipt.failure
            && self.scope == receipt.contract
            && !receipt.observation.trim().is_empty()
            && receipt.engine_digest == crate::runtime::EngineContract::current().descriptor_hash
            && receipt
                .input_digest
                .strip_prefix("blake3:")
                .is_some_and(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
    }
}

struct Case<'a> {
    ds: &'a RdfDataset,
    subject: &'static str,
}

impl Case<'_> {
    fn input(&self, name: &str) -> Result<String> {
        let missing = || invalid(format!("{} requires exactly one {name}", self.subject));
        let s = self
            .ds
            .term_id_by_iri(&format!("{BASE}{}", self.subject))
            .ok_or_else(missing)?;
        let p = self
            .ds
            .term_id_by_iri(&format!("{BASE}{name}"))
            .ok_or_else(missing)?;
        let mut rows = self
            .ds
            .quads_for_pattern(Some(s), Some(p), None, GraphMatch::Default);
        let row = rows.next().ok_or_else(missing)?;
        if rows.next().is_some() {
            return Err(missing());
        }
        match self.ds.resolve(row.o) {
            TermRef::Iri(iri) if name != "query" => Ok(iri.to_owned()),
            TermRef::Literal {
                lexical,
                language: None,
                ..
            } if name == "query" => Ok(lexical.to_owned()),
            _ => Err(missing()),
        }
    }
}

/// Evaluate one counterexample using its declared native operation. The returned
/// observation binds the producer, engine, input bytes, scenario and observed
/// failure. The input cannot assert the result on its own behalf.
///
/// # Errors
/// Rejects unknown scenarios, malformed operands, ambiguous producer bindings,
/// engine errors and failure classes that the operation did not demonstrate.
pub fn discharge(scenario: &str, producer: &str, failure: &str, bytes: &[u8]) -> Result<Receipt> {
    let contract = CONTRACTS
        .iter()
        .find(|spec| spec.scenario == scenario)
        .ok_or_else(|| invalid(format!("unknown native flagship <{scenario}>")))?;
    if contract.producer != producer || contract.failure != failure {
        return Err(invalid(format!(
            "wrong native producer or failure for <{scenario}>"
        )));
    }
    let data = purrdf::parse_dataset(bytes, "text/turtle", None)?;
    let case = |subject| Case {
        ds: data.as_ref(),
        subject,
    };
    let budget = Budget {
        max_answers: Some(2),
        max_steps: Some(10_000),
    };
    let (observation, observed) = match scenario.strip_prefix(ACCEPTANCE) {
        Some("elRlDlClosure") => {
            let focus = case("closureWitness").input("focus")?;
            let input = crate::reason::prepare_reasoning_input(data.as_ref())?;
            let domains = SelectedDomains::new([SelectedLogicalWorld::new(
                LogicalGraph::Default,
                DomainProfile::NonemptyObjectDomainV1,
                scenario.to_owned(),
                *input.ingress_contract(),
            )?])?;
            let result = crate::reason::reason_all(input, &domains)?;
            let rows = result.inferred().iter().filter(|row| row.subject == focus);
            let has_premise = rows.clone().any(|row| {
                row.is_edb
                    && row.predicate == "http://www.w3.org/1999/02/22-rdf-syntax-ns#type"
                    && row.object.as_iri() == Some("http://example.org/logic/Premise")
            });
            let derived = rows.filter(|row| !row.is_edb).count();
            (
                format!("<{focus}> has {derived} derived assertions beyond its premise"),
                result.completeness == crate::result::CompletenessStatus::CompleteForFragment
                    && has_premise
                    && derived == 0,
            )
        }
        Some("correspondenceSection") => {
            let input = case("sectionWitness");
            let get = LegPath::Step(input.input("getPredicate")?);
            let put = LegPath::Inverse(Box::new(LegPath::Step(input.input("putPredicate")?)));
            let verdict = crate::correspondence_exec::leg_pair_verdict(&get, &put)?;
            (
                verdict.as_str().to_owned(),
                verdict == DischargeVerdict::ObligationViolated,
            )
        }
        Some("counterfactualStratumC") => {
            let program = crate::query_ir::parse_query_program(
                &case("counterfactualWitness").input("query")?,
            )?;
            let store = crate::store::WorldStore::new()?;
            store.load_dataset(&data)?;
            let answer = crate::counterfactual::construct_and_resolve(
                &store,
                &program,
                crate::materialize::ASSERTED_PROFILE,
                &budget,
                4,
                None,
            )?;
            (
                format!("{} {}", answer.cf_world, answer.status_str()),
                answer.status_str() == "unknown" && answer.bindings.is_empty(),
            )
        }
        Some("symmetricConjecture") => {
            let input = case("refutationWitness");
            let candidate = Formula::atom(
                Term::iri(input.input("predicate")?)?,
                vec![
                    Term::iri(format!("{BASE}sample"))?,
                    Term::iri(format!("{BASE}value"))?,
                ],
            )?;
            let answer = crate::conjecture::conjecture_test(
                data.as_ref(),
                scenario,
                &candidate,
                &input.input("standpoint")?,
                &[],
                &budget,
            )?;
            (
                format!("{:?}", answer.lifecycle),
                answer.witness.is_none()
                    && answer.lifecycle == crate::conjecture::ConjectureLifecycleState::Open,
            )
        }
        Some("chaseTerminationCertificate") => {
            let input = case("chaseWitness");
            let atom = |s: &str, pred: &str, o: &str| {
                StructuredAtom::new(StructuredTerm::var(s), pred, StructuredTerm::var(o))
            };
            let rule = StructuredExistentialRule {
                rule_iri: scenario.to_owned(),
                body: vec![atom("x", &input.input("bodyPredicate")?, "y")],
                head: vec![atom("y", &input.input("headPredicate")?, "z")],
                distinct: Vec::new(),
                witness_frontier: None,
            };
            // A bounded chase may run without a termination certificate. Request
            // unbounded admission to observe the refusal before execution.
            let result = crate::materialize::materialize_existential_rules(
                &data,
                &[rule],
                MaterializationLimits { max_steps: None },
            )?;
            (
                format!(
                    "{:?}",
                    result
                        .chase_admission
                        .as_ref()
                        .map(|admission| admission.violations())
                ),
                result
                    .chase_admission
                    .is_some_and(|admission| !admission.admits_native())
                    && result
                        .preservation
                        .unsupported_constructs
                        .contains(scenario),
            )
        }
        _ => return Err(invalid(format!("unknown native flagship <{scenario}>"))),
    };
    if !observed {
        return Err(invalid(format!(
            "<{scenario}> requires {producer} to demonstrate {failure}, observed {observation}"
        )));
    }
    let hash = purrdf_hash::blake3::hash(bytes);
    let descriptor = crate::runtime::EngineContract::current().descriptor_hash;
    Ok(Receipt {
        scenario: scenario.to_owned(),
        producer: producer.to_owned(),
        failure: failure.to_owned(),
        input_digest: format!("blake3:{}", purrdf_hash::hex::encode(hash.as_bytes())),
        engine_digest: descriptor,
        contract: contract.scope.to_owned(),
        observation,
    })
}
