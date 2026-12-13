// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Select slice-owned examples and check the forecast on the graph that ships.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gmeow_errors::{Diag, Result};
use gmeow_logic::{
    probabilistic::{ProbAnswer, evaluate},
    profile_gate::PROBABILISTIC_PROFILE,
    query_ir::{QProbFact, QProbModel, QProgram, parse_query_program},
    result::{CompletenessStatus, EvaluationStatus, PreservationClaim},
    store::WorldStore,
};
use gmeow_math::{ExactRational, Probability};
use gmeow_ns::{LOGIC_NS, MATH_NS};
use purrdf::{RdfDataset, RdfDatasetBuilder, RdfTerm, iri::vocab::rdf};

/// Follow the local individuals of a worked example from its public entry points.
/// A reified fact belongs to the selection even when its triple is unasserted.
pub(super) fn select(
    examples: &RdfDataset,
    namespace: &str,
    roots: &[&str],
    destination: &str,
) -> Result<Arc<RdfDataset>> {
    let mut edges: HashMap<String, Vec<_>> = HashMap::new();
    for quad in examples.owned_quads() {
        if let RdfTerm::Iri(subject) = &quad.subject
            && subject.starts_with(namespace)
        {
            edges.entry(subject.clone()).or_default().push(quad);
        }
    }
    let graph = RdfTerm::iri(destination);
    let mut builder = RdfDatasetBuilder::new();
    let mut pending = Vec::new();
    for root in roots {
        let iri = format!("{namespace}{root}");
        if !edges.contains_key(&iri) {
            return Err(Diag::of_kind(crate::error::StageFailed {
                cause: None,
                stage: "stage-math-producers".to_owned(),
                message: format!("missing example root <{iri}> for <{destination}>"),
            }));
        }
        pending.push(iri);
    }
    let mut seen = HashSet::new();
    while let Some(iri) = pending.pop() {
        if !seen.insert(iri.clone()) {
            continue;
        }
        for mut quad in edges.remove(&iri).into_iter().flatten() {
            if let RdfTerm::Iri(object) = &quad.object
                && object.starts_with(namespace)
            {
                pending.push(object.clone());
            }
            quad.graph_name = Some(graph.clone());
            builder.push_owned_quad(&quad)?;
        }
    }
    for mut reifier in examples.owned_reifiers() {
        if matches!(&reifier.reifier, RdfTerm::Iri(iri) if seen.contains(iri)) {
            reifier.graph = Some(graph.clone());
            builder.push_owned_reifier(&reifier)?;
        }
    }
    for mut annotation in examples.owned_annotations() {
        if matches!(&annotation.reifier, RdfTerm::Iri(iri) if seen.contains(iri)) {
            annotation.graph = Some(graph.clone());
            builder.push_owned_annotation(&annotation)?;
        }
    }
    Ok(builder.freeze()?)
}

const MATH_EXAMPLE: &str = "https://blackcatinformatics.ca/gmeow/examples/math/";
const FORECAST: &str = "forecastWorld";

fn marginal(
    answer: &ProbAnswer,
    name: &str,
    numerator: &str,
    denominator: &str,
) -> Result<Probability> {
    let iri = format!("<{MATH_EXAMPLE}{name}>");
    let binding = answer
        .bindings
        .iter()
        .find(|binding| binding.vars.len() == 1 && binding.vars.get("Event") == Some(&iri))
        .ok_or_else(|| {
            super::invalid_example("forecastWorld", format!("missing marginal for {iri}"))
        })?;
    let expected = ExactRational::from_ratio(numerator, denominator)?;
    if binding.probability.value() != &expected {
        return Err(super::invalid_example(
            "forecastWorld",
            format!(
                "expected P({name}) = {expected}, got {}",
                binding.probability
            ),
        ));
    }
    Ok(binding.probability.clone())
}

fn individual_marginals(answer: &ProbAnswer) -> Result<[Probability; 2]> {
    Ok([
        marginal(answer, "rain", "1", "2")?,
        marginal(answer, "sprinkler", "7", "10")?,
    ])
}

fn infer(store: &WorldStore, graph: &str, program: &QProgram) -> Result<ProbAnswer> {
    let answer = evaluate(store, graph, program, PROBABILISTIC_PROFILE, None)?;
    let result = &answer.result;
    result.validate()?;
    if result.evaluation != EvaluationStatus::Completed
        || result.completeness != CompletenessStatus::CompleteForFragment
        || result.preservation != PreservationClaim::exact()
        || result.provenance.context.world != graph
        || answer.bindings.len() != 3
    {
        return Err(super::invalid_example(
            "forecastWorld",
            format!(
                "expected three exact marginals in <{graph}>, got {} with {} evaluation and {} completeness in <{}>",
                answer.bindings.len(),
                result.evaluation,
                result.completeness,
                result.provenance.context.world
            ),
        ));
    }
    Ok(answer)
}

/// Require the forecast resource and the query to select the same named table.
/// Compare the joint law with an explicit product model over its two marginals.
pub(super) fn forecast(examples: &RdfDataset, graph: &str) -> Result<Arc<RdfDataset>> {
    let selected = select(examples, MATH_EXAMPLE, &[FORECAST], graph)?;
    let store = WorldStore::from_dataset(&selected)?;
    let world = format!("{MATH_EXAMPLE}{FORECAST}");
    if store
        .quads_for_pattern_in_world(
            graph,
            Some(&world),
            Some(rdf::TYPE),
            Some(&format!("{LOGIC_NS}World")),
        )
        .is_empty()
    {
        return Err(super::invalid_example(
            "forecastWorld",
            "expected a logic:World declaration",
        ));
    }
    let links = store.quads_for_pattern_in_world(
        graph,
        Some(&world),
        Some(&format!("{LOGIC_NS}probabilityModel")),
        None,
    );
    let [link] = links.as_slice() else {
        return Err(super::invalid_example(
            "forecastWorld",
            "expected exactly one logic:probabilityModel",
        ));
    };
    let mut program = parse_query_program(&format!(
        ":- prefix(ex, '{MATH_EXAMPLE}').
         :- probability_model_artifact(ex:rainSprinklerJoint, ex:rainState(ex:forecastDay, ex:raining), ex:sprinklerState(ex:forecastDay, ex:running)).
         ex:forecastEvent(D, ex:rain) :- ex:rainState(D, ex:raining).
         ex:forecastEvent(D, ex:sprinkler) :- ex:sprinklerState(D, ex:running).
         ex:forecastEvent(D, ex:both) :- ex:rainState(D, ex:raining), ex:sprinklerState(D, ex:running).
         ?- ex:forecastEvent(ex:forecastDay, Event)."
    ))?;
    let Some(QProbModel::Artifact(selection)) = &program.prob_model else {
        return Err(super::invalid_example(
            "forecastWorld",
            "expected a query selecting a joint table",
        ));
    };
    if link.o.as_iri() != Some(selection.artifact.as_str()) {
        return Err(super::invalid_example(
            "forecastWorld",
            format!(
                "expected logic:probabilityModel <{}>, got {:?}",
                selection.artifact, link.o
            ),
        ));
    }

    let joint = infer(&store, graph, &program)
        .map_err(|error| error.with_context("evaluate the selected forecast joint table"))?;
    let Some(model) = &joint.selected_model else {
        return Err(super::invalid_example(
            "forecastWorld",
            "missing selected model identity",
        ));
    };
    if model.artifact != selection.artifact
        || model.kind != format!("{MATH_NS}JointProbabilityTable")
        || model.digest.is_empty()
    {
        return Err(super::invalid_example(
            "forecastWorld",
            format!("unexpected selected model {model:?}"),
        ));
    }
    let [rain, sprinkler] = selection.variables.as_slice() else {
        return Err(super::invalid_example(
            "forecastWorld",
            "expected both forecast facts",
        ));
    };
    let [rain_mass, sprinkler_mass] = individual_marginals(&joint)?;
    marginal(&joint, "both", "3", "10")?;
    program.prob_facts = vec![
        QProbFact {
            atom: rain.clone(),
            prob: rain_mass,
        },
        QProbFact {
            atom: sprinkler.clone(),
            prob: sprinkler_mass,
        },
    ];
    program.prob_model = Some(QProbModel::FullIndependence);
    let independent = infer(&store, graph, &program)
        .map_err(|error| error.with_context("evaluate the independent forecast comparison"))?;
    if independent.selected_model.is_some() {
        return Err(super::invalid_example(
            "forecastWorld",
            "independence unexpectedly selected a model artifact",
        ));
    }
    individual_marginals(&independent)?;
    marginal(&independent, "both", "7", "20")?;
    Ok(selected)
}
