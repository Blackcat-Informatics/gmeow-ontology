// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Goal DAG admission, lowering and product-specific verdict axes.

mod admit;
mod emit;
pub(super) use emit::deontic;
#[cfg(test)]
mod tests;

use super::*;
use crate::modal::contextual::{ContextualAssessment, PathQuery, PathSelection, PreparedPath};
use crate::physical::StepGovernor;
use crate::result::{EvaluationStatus as Execution, InformationState as Info};
use crate::runtime::IncompleteCause;
use gmeow_errors::Result;
use gmeow_logic_compile::frontend::FINITE_AT_OR_AFTER;
use gmeow_logic_compile::ir::{CONTEXTUAL_APPLICATION_IRI, Formula, Term};
use purrdf::RdfDataset;
use purrdf::sparql::{StopCause, StopSignal};

type Instant = chrono::DateTime<chrono::FixedOffset>;

fn invalid(message: impl Into<String>) -> gmeow_errors::Diag {
    teleology_err(message.into())
}

/// An observation in a different world must resolve there even if the request
/// graph contains an identical statement. Use the same occurrence key as modal proofs.
fn observation_id(world: &str, subject: &TermValue, predicate: &str, object: &TermValue) -> String {
    let subject = subject
        .as_iri()
        .map_or_else(|| crate::provenance::term_display(subject), str::to_owned);
    crate::modal::occurrence_id(
        world,
        &subject,
        predicate,
        &crate::provenance::term_display(object),
    )
}

struct Request {
    source_digest: String,
    request: String,
    source_graph: Option<String>,
    goal: String,
    evaluator: String,
    criterion: String,
    feasibility: String,
    lifecycle: String,
    selection: PathSelection,
    start: usize,
    nodes: Vec<Node>,
    timeline: Option<Timeline>,
    premises: BTreeSet<String>,
}

struct Node {
    identity: String,
    kind: GoalKind,
    payload: Op,
}

enum Op {
    Situation(String),
    Junction(Vec<usize>),
    Conditional { guard: String, operand: usize },
    Window { operand: usize, bounds: Bounds },
    Objective(Box<Objective>),
}

struct Timeline {
    times: Vec<Instant>,
    through: Instant,
    frame: String,
}

struct Bounds {
    start: Instant,
    end: Instant,
    start_inclusive: bool,
    end_inclusive: bool,
    frame: String,
}

struct Quantity {
    identifier: String,
    value: gmeow_math::ExactRational,
    literal: TermValue,
    unit: String,
    dimension: String,
    frame: String,
}

struct Objective {
    quantity: Quantity,
    threshold: Option<Quantity>,
    direction: String,
}

impl Objective {
    fn attainment(&self) -> Info {
        let Some(limit) = &self.threshold else {
            return Info::NotEvaluated;
        };
        let value = &self.quantity;
        if value.unit != limit.unit
            || value.dimension != limit.dimension
            || value.frame != limit.frame
        {
            return Info::Undetermined;
        }
        let reached = if self.direction == logic("Maximize") {
            value.value >= limit.value
        } else {
            value.value <= limit.value
        };
        Info::classify(reached, !reached, true, true)
    }
}

/// Native assessments and the factored outcome for one graph-local request.
/// The decision is independent of how far the observed path has progressed.
#[derive(Debug, serde::Serialize)]
pub struct GoalAssessment {
    /// Authored request IRI.
    pub request: String,
    /// Canonical evaluation IRI binding the compiled source, observation and allowance.
    pub identity: String,
    /// Graph owning the declaration, or the default graph.
    pub source_graph: Option<String>,
    /// Selected evidence world.
    pub world: String,
    /// Explicit standpoint selecting the admissible attributed evidence.
    pub standpoint: String,
    /// Goal named by the request.
    pub goal: String,
    /// Independent proof and counterproof state of the target.
    pub information: Info,
    /// Evidence state of the guard, with unconditional goals applicable.
    pub applicability: Info,
    /// Execution outcome, independent of the goal's conclusiveness.
    pub execution: Execution,
    /// Operational interruption cause IRI when execution stops early.
    pub interrupted: Option<&'static str>,
    /// Whether the observation has an open temporal frontier.
    pub pending: bool,
    /// Whether this applicable target has a determinate satisfaction judgment.
    pub conclusive: bool,
    /// Shared inference steps consumed by this request.
    pub consumed: u64,
    /// Native proof DAGs, counterproofs, anchors and complete observation receipts.
    #[serde(serialize_with = "serialize_evidence")]
    pub evidence: Vec<ContextualAssessment>,
    /// Materialized RDF records carrying their source witnesses.
    pub quads: Vec<TeleologyQuad>,
    /// Native terms for the reasoning carrier before N3 rendering.
    #[serde(skip)]
    pub statements: Vec<crate::physical::WitnessStatement>,
}

fn serialize_evidence<S: serde::Serializer>(
    values: &[ContextualAssessment],
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    use serde::ser::SerializeSeq;
    let mut seq = serializer.serialize_seq(Some(values.len()))?;
    for entry in values {
        seq.serialize_element(&serde_json::json!({
            "request": entry.request, "formula": entry.formula, "result": entry.result,
            "interrupted": entry.interrupted.map(IncompleteCause::iri),
            "inferences": entry.inferences, "anchors": entry.anchors,
            "temporal_prefixes": entry.temporal_prefixes, "native_evidence": entry.native_evidence,
        }))?;
    }
    seq.end()
}

#[derive(Clone, Copy)]
struct Verdict {
    info: Info,
    applicability: Info,
    pending: bool,
    decisive: bool,
    violation: bool,
}

fn supports(info: Info) -> bool {
    matches!(info, Info::Supported | Info::Both)
}
fn opposes(info: Info) -> bool {
    matches!(info, Info::Opposed | Info::Both)
}

fn combine(inputs: impl Iterator<Item = Info> + Clone, conjunction: bool) -> Info {
    let proof = if conjunction {
        inputs.clone().all(supports)
    } else {
        inputs.clone().any(supports)
    };
    let counterproof = if conjunction {
        inputs.clone().any(opposes)
    } else {
        inputs.clone().all(opposes)
    };
    let complete = inputs
        .clone()
        .all(|info| !matches!(info, Info::Undetermined | Info::NotEvaluated));
    Info::classify(proof, counterproof, complete, true)
}

impl Verdict {
    fn new(info: Info) -> Self {
        Self {
            info,
            applicability: Info::Supported,
            pending: false,
            decisive: matches!(info, Info::Supported | Info::Opposed),
            violation: false,
        }
    }

    fn junction(inputs: &[usize], prior: &[Self], conjunction: bool) -> Self {
        let children = inputs.iter().map(|index| prior[*index]);
        let mut outcome = Self::new(combine(
            children.clone().map(|child| child.info),
            conjunction,
        ));
        outcome.applicability = combine(children.clone().map(|child| child.applicability), true);
        outcome.pending = children.clone().any(|child| child.pending);
        outcome.decisive &= if conjunction == (outcome.info == Info::Supported) {
            children.clone().all(|child| child.decisive)
        } else {
            children
                .clone()
                .any(|child| child.decisive && child.info == outcome.info)
        };
        outcome.violation =
            outcome.info == Info::Opposed && children.clone().any(|child| child.violation);
        outcome
    }
}

fn situation(kind: GoalKind, target: &str, anchor: &str) -> Formula {
    let position = if kind == GoalKind::Atomic {
        Term::Iri(anchor.into())
    } else {
        Term::Var("position".into())
    };
    let atom = Formula::Atom {
        relation: Term::Iri(CONTEXTUAL_APPLICATION_IRI.into()),
        args: vec![
            position.clone(),
            Term::Iri(logic(SITUATION_OBTAINS)),
            position.clone(),
            Term::Iri(target.into()),
        ],
    };
    if kind == GoalKind::Atomic {
        return atom;
    }
    let guard = Formula::Atom {
        relation: Term::Iri(FINITE_AT_OR_AFTER.into()),
        args: vec![Term::Iri(anchor.into()), position],
    };
    if kind == GoalKind::Achievement {
        Formula::Exists {
            vars: vec!["position".into()],
            body: Box::new(Formula::And(vec![guard, atom])),
        }
    } else {
        let target = if kind == GoalKind::Avoidance {
            Formula::Not(Box::new(atom))
        } else {
            atom
        };
        Formula::Forall {
            vars: vec!["position".into()],
            body: Box::new(Formula::Implies(Box::new(guard), Box::new(target))),
        }
    }
}

struct Evaluation<'r, 'p, 'a> {
    request: &'r Request,
    path: &'p PreparedPath<'a>,
    governor: &'r mut StepGovernor,
    stop: Option<&'r dyn StopSignal>,
    interrupted: Option<IncompleteCause>,
    evidence: Vec<ContextualAssessment>,
}

impl Evaluation<'_, '_, '_> {
    fn assess(
        &mut self,
        node: &Node,
        kind: GoalKind,
        target: &str,
        interval: Option<(usize, usize, bool)>,
    ) -> Result<Verdict> {
        let request = self.request;
        let selection = &request.selection;
        let anchor = &selection.states[interval.map_or(request.start, |(first, _, _)| first)];
        let formula = situation(kind, target, anchor);
        let identity = format!(
            "urn:gmeow:goal-expression:{}",
            digest(&(&request.source_digest, &node.identity))
        );
        let query = self.path.prepare_interval(
            PathQuery {
                request: &request.request,
                formula_identity: &identity,
                anchor,
                formula: &formula,
            },
            interval.map(|(_, end, closed)| (selection.states[end].as_str(), closed)),
        )?;
        let result = query.evaluate(self.governor.remaining(), self.stop)?;
        self.governor.consumed += result.result.provenance.consumed_budget.consumed;
        self.interrupted = result.interrupted;
        let mut verdict = Verdict::new(result.result.information);
        self.evidence.push(result);
        let closed = interval.map_or(selection.finalized, |(_, _, closed)| closed);
        verdict.pending = kind != GoalKind::Atomic && !closed;
        if matches!(kind, GoalKind::Maintenance | GoalKind::Avoidance) {
            verdict.violation = verdict.info == Info::Opposed;
            if verdict.info == Info::Supported
                && (kind == GoalKind::Maintenance && interval.is_none() || !closed)
            {
                verdict.decisive = false;
            }
        }
        Ok(verdict)
    }

    fn window(&mut self, node: &Node, operand: usize, bounds: &Bounds) -> Result<Verdict> {
        let request = self.request;
        let timeline = request
            .timeline
            .as_ref()
            .ok_or_else(|| invalid("missing window observation timeline"))?;
        if bounds.frame != timeline.frame {
            return Err(invalid(
                "deadline and selected path have incomparable frames",
            ));
        }
        let child = &request.nodes[operand];
        let Op::Situation(target) = &child.payload else {
            return Err(invalid("deadline target must bind a situation"));
        };
        let closed = timeline.through >= bounds.end;
        let first = timeline
            .times
            .partition_point(|time| {
                *time < bounds.start || (*time == bounds.start && !bounds.start_inclusive)
            })
            .max(request.start);
        let after = timeline.times.partition_point(|time| {
            *time < bounds.end || (*time == bounds.end && bounds.end_inclusive)
        });
        if first >= after {
            let mut result = Verdict::new(if !closed {
                Info::Undetermined
            } else if child.kind == GoalKind::Achievement {
                Info::Opposed
            } else {
                Info::Supported
            });
            result.pending = !closed;
            return Ok(result);
        }
        self.assess(node, child.kind, target, Some((first, after - 1, closed)))
    }

    fn run(&mut self) -> Result<Verdict> {
        let request = self.request;
        let mut needed = BTreeSet::from([request.nodes.len() - 1]);
        for node in &request.nodes {
            match &node.payload {
                Op::Junction(children) => needed.extend(children),
                Op::Conditional { operand, .. } => {
                    needed.insert(*operand);
                }
                _ => {}
            }
        }
        let mut results = Vec::with_capacity(request.nodes.len());
        for (index, node) in request.nodes.iter().enumerate() {
            if !needed.contains(&index) {
                results.push(Verdict::new(Info::NotEvaluated));
                continue;
            }
            self.interrupted = self
                .interrupted
                .or_else(|| {
                    self.stop
                        .and_then(StopSignal::poll)
                        .map(|cause| match cause {
                            StopCause::Cancelled => IncompleteCause::Cancelled,
                            StopCause::Deadline => IncompleteCause::Deadline,
                        })
                })
                .or_else(|| self.governor.spent().then_some(IncompleteCause::StepBudget));
            if self.interrupted.is_some() {
                return Ok(Verdict::new(Info::Undetermined));
            }
            self.governor.charge();
            let verdict = match &node.payload {
                Op::Situation(target) => self.assess(node, node.kind, target, None)?,
                Op::Junction(children) => {
                    Verdict::junction(children, &results, node.kind == GoalKind::Conjunctive)
                }
                Op::Conditional { guard, operand } => {
                    let applicable = self.assess(node, GoalKind::Atomic, guard, None)?.info;
                    let mut result = results[*operand];
                    result.applicability =
                        combine([applicable, result.applicability].into_iter(), true);
                    result
                }
                Op::Window { operand, bounds } => self.window(node, *operand, bounds)?,
                Op::Objective(objective) => Verdict::new(objective.attainment()),
            };
            results.push(verdict);
        }
        results
            .pop()
            .ok_or_else(|| invalid("empty goal expression"))
    }
}

fn digest(value: &impl serde::Serialize) -> String {
    let bytes = serde_json::to_vec(value).expect("typed goal identity serializes");
    purrdf_hash::hex::encode(purrdf_hash::blake3::hash(&bytes).as_bytes())
}

/// Evaluate every explicit goal request once in deterministic IRI order. A
/// single inference allowance and cancellation signal govern the entire batch.
/// Graph-local declarations and the selected evidence graph retain separate
/// identities. A bare goal condition never selects a path or standpoint.
///
/// # Errors
/// Refuses malformed or ambiguous requests, invalid path or time evidence,
/// unsupported goal structure, cyclic operands and oversized source inventories.
pub fn evaluate_goal_requests(
    dataset: &RdfDataset,
    max_steps: Option<u64>,
    stop: Option<&dyn StopSignal>,
) -> Result<Vec<GoalAssessment>> {
    let requests = admit::compile(dataset)?;
    let mut paths = BTreeMap::new();
    let blanks = emit::BlankClaims::new();
    let mut governor = StepGovernor::new(max_steps);
    let mut output = Vec::new();
    for request in &requests {
        let key = digest(&request.selection);
        if paths.len() >= 128 && !paths.contains_key(&key) {
            paths.pop_first();
        }
        let path = match paths.entry(key) {
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(PreparedPath::admit(dataset, &request.selection)?)
            }
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
        };
        let before = governor.consumed;
        let allowance = governor.remaining();
        let mut evaluation = Evaluation {
            request,
            path,
            governor: &mut governor,
            stop,
            interrupted: None,
            evidence: Vec::new(),
        };
        let verdict = evaluation.run()?;
        let interrupted = evaluation.interrupted.map(IncompleteCause::iri);
        let consumed = evaluation.governor.consumed - before;
        let identity = format!(
            "{LOGIC_NS}eval/{}",
            digest(&(
                "gmeow-goal-assessment-v1",
                crate::runtime::EngineContract::current().descriptor_hash,
                &request.source_digest,
                path.observation_identity(),
                allowance,
                consumed,
                interrupted,
            ))
        );
        let mut assessment = GoalAssessment {
            request: request.request.clone(),
            identity,
            source_graph: request.source_graph.clone(),
            goal: request.goal.clone(),
            world: request.selection.world.clone(),
            standpoint: request.selection.standpoint.clone(),
            information: verdict.info,
            applicability: verdict.applicability,
            execution: if interrupted.is_some() {
                Execution::BudgetExhausted
            } else {
                Execution::Completed
            },
            interrupted,
            pending: verdict.pending,
            conclusive: interrupted.is_none()
                && verdict.decisive
                && verdict.applicability == Info::Supported,
            consumed,
            evidence: evaluation.evidence,
            quads: Vec::new(),
            statements: Vec::new(),
        };
        (assessment.statements, assessment.quads) =
            emit::rows(dataset, &blanks, request, &assessment, verdict.violation)?;
        output.push(assessment);
    }
    Ok(output)
}
