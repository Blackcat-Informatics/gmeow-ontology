// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Materialize native records first. The conformance adapter alone renders terms.

use super::*;
use crate::physical::WitnessStatement;
use gmeow_logic_compile::frontend::selected_source_statements;
use purrdf::{GraphMatch, TermId};

const REIFIES: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies";

/// Resolve only anonymous claim addresses reached by a proof. Build the reverse
/// index once per batch, retaining native terms and their graph boundaries.
pub(super) type BlankClaims = std::cell::OnceCell<BTreeMap<(TermId, String), TermId>>;

fn claim_sources(
    dataset: &RdfDataset,
    blanks: &BlankClaims,
    assessment: &GoalAssessment,
    premises: &mut BTreeSet<String>,
) -> Result<BTreeSet<TermValue>> {
    let mut claims = BTreeSet::new();
    let (Some(graph), Some(reifies)) = (
        dataset.term_id_by_value(&TermValue::iri(&assessment.world)),
        dataset.term_id_by_value(&TermValue::iri(REIFIES)),
    ) else {
        return Ok(claims);
    };
    let antecedents = assessment
        .evidence
        .iter()
        .flat_map(|entry| &entry.inferences)
        .flat_map(|proof| &proof.antecedents)
        .collect::<BTreeSet<_>>();
    for identity in antecedents {
        let named = dataset
            .term_id_by_value(&TermValue::iri(identity))
            .filter(|id| {
                selected_source_statements(
                    dataset,
                    Some(*id),
                    Some(reifies),
                    None,
                    GraphMatch::Named(graph),
                )
                .next()
                .is_some()
            });
        let blank = if identity.starts_with(crate::facts::SKOLEM_PREFIX) {
            blanks
                .get_or_init(|| {
                    selected_source_statements(dataset, None, Some(reifies), None, GraphMatch::Any)
                        .filter_map(|row| {
                            let TermValue::Blank { label, scope } = dataset.term_value(row.s)
                            else {
                                return None;
                            };
                            let address = crate::facts::skolem_iri(&scope.qualify_label(&label));
                            Some(((row.g?, address), row.s))
                        })
                        .collect()
                })
                .get(&(graph, identity.clone()))
                .copied()
        } else {
            None
        };
        let id = match (named, blank) {
            (Some(_), Some(_)) => {
                return Err(invalid(format!("ambiguous goal evidence {identity}")));
            }
            (Some(id), None) | (None, Some(id)) => id,
            (None, None) => continue,
        };
        let subject = dataset.term_value(id);
        for predicate in [
            REIFIES.to_owned(),
            gmeow("accordingTo"),
            gmeow("standpointSupportStatus"),
        ] {
            let Some(property) = dataset.term_id_by_value(&TermValue::iri(&predicate)) else {
                continue;
            };
            for row in selected_source_statements(
                dataset,
                Some(id),
                Some(property),
                None,
                GraphMatch::Named(graph),
            ) {
                let object = dataset.term_value(row.o);
                if predicate != gmeow("accordingTo")
                    || object.as_iri() == Some(assessment.standpoint.as_str())
                {
                    let premise = if assessment.source_graph.as_deref() == Some(&assessment.world) {
                        mint_reifier(&subject, &predicate, &object)?
                    } else {
                        observation_id(&assessment.world, &subject, &predicate, &object)
                    };
                    premises.insert(premise);
                }
            }
        }
        claims.insert(subject);
    }
    Ok(claims)
}

/// Deontic necessity requires evidence in every selected, accessible world.
/// Opposition is quantified independently, so simultaneous obligation and
/// prohibition survive without either one being projected as a scalar.
pub(in crate::teleology) fn deontic(
    facts: &WorldFacts,
    world: &str,
    context: &str,
    worlds: &BTreeMap<String, WorldFacts>,
    assessments: &[GoalAssessment],
) -> Result<Vec<TeleologyQuad>> {
    let mut premises = BTreeSet::new();
    let mut required = |predicate: &str| -> Result<String> {
        let values = facts.objects_n3(context, predicate);
        let [value] = values.as_slice() else {
            return Err(invalid(format!("{context} needs one {predicate}")));
        };
        let iri =
            strip_angle_opt(value).ok_or_else(|| invalid(format!("{predicate} must be an IRI")))?;
        premises.insert(triple_reifier(context, predicate, iri)?);
        Ok(iri.to_owned())
    };
    let goal = required(&logic(PRESCRIBES_GOAL))?;
    let evaluator = required(&logic(EVALUATION_EVALUATOR))?;
    let criterion = required(&logic("evaluationCriterion"))?;
    let standpoint = required(&gmeow(ACCORDING_TO))?;
    let feasibility = required(&logic("feasibilityStatus"))?;
    let lifecycle = required(&logic("lifecycleStatus"))?;
    let mut ideals = BTreeSet::new();
    for ideal in facts.objects(context, &logic(DEONTICALLY_IDEAL)) {
        premises.insert(triple_reifier(context, &logic(DEONTICALLY_IDEAL), ideal)?);
        if worlds.contains_key(ideal) {
            ideals.insert(ideal);
        }
    }
    let mut selected = Vec::new();
    for identity in facts.objects(context, &logic("goalRequest")) {
        let assessment = assessments
            .iter()
            .find(|entry| entry.request == identity)
            .ok_or_else(|| invalid(format!("missing ideal-world request {identity}")))?;
        let matches = |property: &str, value: &str| {
            assessment
                .quads
                .iter()
                .any(|quad| quad.predicate == logic(property) && quad.object == n3(value))
        };
        if assessment.source_graph.as_deref() != Some(world)
            || !ideals.remove(assessment.world.as_str())
            || assessment.standpoint != standpoint
            || assessment.goal != goal
            || !matches(EVALUATION_EVALUATOR, &evaluator)
            || !matches("evaluationCriterion", &criterion)
        {
            return Err(invalid(format!(
                "incompatible or repeated ideal-world request {identity}"
            )));
        }
        premises.insert(triple_reifier(context, &logic("goalRequest"), identity)?);
        premises.insert(triple_reifier(
            &assessment.identity,
            &logic("goalInformation"),
            &assessment.information.iri(),
        )?);
        selected.push(assessment);
    }
    if !ideals.is_empty() {
        return Err(invalid(
            "each accessible ideal world requires one explicit goal request",
        ));
    }
    let info = Info::classify(
        !selected.is_empty() && selected.iter().all(|entry| supports(entry.information)),
        !selected.is_empty() && selected.iter().all(|entry| opposes(entry.information)),
        !selected.is_empty() && selected.iter().all(|entry| entry.conclusive),
        true,
    );
    let applicable = combine(selected.iter().map(|entry| entry.applicability), true);
    let conclusive = matches!(info, Info::Supported | Info::Opposed)
        && selected.iter().all(|entry| entry.conclusive);
    let status = if conclusive {
        EvaluationStatus::Completed
    } else {
        EvaluationStatus::Undetermined
    };
    let subject = format!("{LOGIC_NS}eval/{}", digest(&(world, context, &premises)));
    let sources = premises.into_iter().collect::<Vec<_>>();
    let derivation = mint_derivation_id(
        TELEOLOGY_RULE_IRI,
        &sources.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let mut rows = Vec::new();
    let mut push = |predicate: String, object: &str| {
        rows.push(TeleologyQuad {
            graph: world.into(),
            subject: subject.clone(),
            predicate,
            object: n3(object),
            rule_iri: TELEOLOGY_RULE_IRI.into(),
            source_quad_ids: sources.clone(),
            derivation_id: derivation.clone(),
        })
    };
    push(RDF_TYPE.into(), &logic("GoalEvaluation"));
    push(logic(EVALUATES_GOAL), &goal);
    push(logic(EVALUATED_AGAINST), world);
    push(logic(EVALUATION_EVALUATOR), &evaluator);
    push(logic("evaluationCriterion"), &criterion);
    push(gmeow(ACCORDING_TO), &standpoint);
    push(logic("feasibilityStatus"), &feasibility);
    push(logic("lifecycleStatus"), &lifecycle);
    push(logic("goalInformation"), &info.iri());
    push(logic("goalApplicability"), &applicable.iri());
    push(logic(GOAL_EVALUATION_STATUS), &logic(status.local()));
    push(logic("goalRequest"), context);
    let execution = selected
        .iter()
        .map(|entry| entry.execution)
        .max()
        .unwrap_or(Execution::Completed);
    push(logic("goalExecutionStatus"), &execution.iri());
    if conclusive {
        push(
            logic(SATISFACTION_STATUS),
            &logic(if info == Info::Supported {
                "Satisfied"
            } else {
                "Violated"
            }),
        );
    }
    rows.push(TeleologyQuad {
        graph: world.into(),
        subject,
        predicate: logic("goalTemporalPending"),
        object: crate::provenance::term_n3(&TermValue::typed_literal(
            selected.iter().any(|entry| entry.pending).to_string(),
            "http://www.w3.org/2001/XMLSchema#boolean",
        ))?,
        rule_iri: TELEOLOGY_RULE_IRI.into(),
        source_quad_ids: sources,
        derivation_id: derivation,
    });
    Ok(rows)
}

pub(super) fn rows(
    dataset: &RdfDataset,
    blanks: &BlankClaims,
    request: &Request,
    assessment: &GoalAssessment,
    violation: bool,
) -> Result<(Vec<WitnessStatement>, Vec<TeleologyQuad>)> {
    let mut premises = request.premises.clone();
    let claims = claim_sources(dataset, blanks, assessment, &mut premises)?;
    let mut statements = Vec::new();
    let mut push = |predicate: String, object: TermValue| {
        statements.push(WitnessStatement {
            subject: TermValue::iri(&assessment.identity),
            predicate,
            object,
        });
    };
    let selection = &request.selection;
    let status = if assessment.conclusive {
        EvaluationStatus::Completed
    } else {
        EvaluationStatus::Undetermined
    };
    push(RDF_TYPE.into(), TermValue::iri(logic("GoalEvaluation")));
    push(gmeow(ACCORDING_TO), TermValue::iri(&selection.standpoint));
    for (property, value) in [
        ("goalRequest", &request.request),
        (EVALUATES_GOAL, &request.goal),
        (EVALUATED_AGAINST, &selection.world),
        (EVALUATION_EVALUATOR, &request.evaluator),
        ("evaluationCriterion", &request.criterion),
        ("evaluationPath", &selection.path),
        ("evaluationAnchor", &selection.states[request.start]),
        ("feasibilityStatus", &request.feasibility),
        ("lifecycleStatus", &request.lifecycle),
    ] {
        push(logic(property), TermValue::iri(value));
    }
    for (property, local) in [
        ("goalInformation", assessment.information.local_name()),
        ("goalApplicability", assessment.applicability.local_name()),
        ("goalExecutionStatus", assessment.execution.local_name()),
        (GOAL_EVALUATION_STATUS, status.local()),
    ] {
        push(logic(property), TermValue::iri(logic(local)));
    }
    push(
        logic("goalTemporalPending"),
        TermValue::typed_literal(
            assessment.pending.to_string(),
            "http://www.w3.org/2001/XMLSchema#boolean",
        ),
    );
    if assessment.conclusive {
        let sat = if assessment.information == Info::Supported {
            Satisfaction::Satisfied
        } else if violation {
            Satisfaction::Violated
        } else {
            Satisfaction::Unsatisfied
        };
        push(
            logic(SATISFACTION_STATUS),
            TermValue::iri(logic(sat.local().expect("determinate satisfaction"))),
        );
    }
    if let Some(Node {
        payload: Op::Objective(objective),
        ..
    }) = request.nodes.last()
    {
        push(
            logic("objectiveQuantity"),
            TermValue::iri(&objective.quantity.identifier),
        );
        push(logic("objectiveValue"), objective.quantity.literal.clone());
        push(
            logic("objectiveDirection"),
            TermValue::iri(&objective.direction),
        );
    }
    for claim in claims {
        push(logic("goalEvidence"), claim);
    }
    let source_quad_ids: Vec<_> = premises.into_iter().collect();
    let derivation_id = mint_derivation_id(
        TELEOLOGY_RULE_IRI,
        &source_quad_ids
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    );
    let mut quads = Vec::new();
    for statement in &statements {
        let (sources, derivation) = if statement.predicate == logic("goalEvidence") {
            let reference = triple_reifier(
                &assessment.identity,
                &logic("goalInformation"),
                &assessment.information.iri(),
            )?;
            let derivation = mint_derivation_id(TELEOLOGY_RULE_IRI, &[&reference]);
            (vec![reference], derivation)
        } else {
            (source_quad_ids.clone(), derivation_id.clone())
        };
        quads.push(TeleologyQuad {
            graph: request
                .source_graph
                .clone()
                .unwrap_or_else(|| assessment.world.clone()),
            subject: assessment.identity.clone(),
            predicate: statement.predicate.clone(),
            object: crate::provenance::term_n3(&statement.object)?,
            rule_iri: TELEOLOGY_RULE_IRI.into(),
            source_quad_ids: sources,
            derivation_id: derivation,
        });
    }
    canonical_sort(&mut quads);
    Ok((statements, quads))
}
