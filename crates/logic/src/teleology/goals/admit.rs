// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Compile exactly the graph owning a request. Only temporal order, timestamps
//! and attributed claims are read from the selected evidence world.

use super::*;
use gmeow_logic_compile::frontend::selected_source_statements;
use purrdf::{GraphMatch, TermId};

const MATH: &str = "https://blackcatinformatics.ca/math/";
const XSD: &str = "http://www.w3.org/2001/XMLSchema#";
const MAX_REQUESTS: usize = 4096;
const MAX_NODES: usize = 4096;
const MAX_EDGES: usize = 16_384;

fn iri(dataset: &RdfDataset, id: TermId) -> Result<String> {
    dataset
        .term_value(id)
        .as_iri()
        .map(str::to_owned)
        .ok_or_else(|| invalid("expected an IRI in a goal request"))
}

fn resource(dataset: &RdfDataset, id: TermId) -> Result<String> {
    match dataset.term_value(id) {
        TermValue::Iri(value) => Ok(value),
        TermValue::Blank { label, scope } => Ok(format!("_:{}", scope.qualify_label(&label))),
        _ => Err(invalid("goal operands must be IRIs or scoped blank nodes")),
    }
}

struct Source<'a> {
    dataset: &'a RdfDataset,
    owner: Option<TermId>,
    graph: GraphMatch<TermId>,
    premises: BTreeSet<String>,
    terms: BTreeSet<String>,
}

impl Source<'_> {
    fn values(&mut self, subject: TermId, property: &str) -> Result<Vec<TermId>> {
        let Some(predicate) = self.dataset.term_id_by_value(&TermValue::iri(property)) else {
            return Ok(Vec::new());
        };
        let mut values = BTreeSet::new();
        for row in selected_source_statements(
            self.dataset,
            Some(subject),
            Some(predicate),
            None,
            self.graph,
        ) {
            let object = self.dataset.term_value(row.o);
            let term = self.dataset.term_value(subject);
            self.terms.insert(digest(&(
                term.to_canonical_bytes(),
                property,
                object.to_canonical_bytes(),
                row.g
                    .map(|graph| self.dataset.term_value(graph).to_canonical_bytes()),
            )));
            let source = match row.g {
                Some(graph) if self.owner != Some(graph) => {
                    observation_id(&iri(self.dataset, graph)?, &term, property, &object)
                }
                _ => mint_reifier(&term, property, &object)?,
            };
            self.premises.insert(source);
            values.insert(row.o);
            if values.len() > 65_536 || self.premises.len() > 262_144 {
                return Err(invalid("goal source exceeds the bounded request inventory"));
            }
        }
        Ok(values.into_iter().collect())
    }

    fn one(&mut self, subject: TermId, property: &str) -> Result<TermId> {
        let values = self.values(subject, property)?;
        let [value] = values.as_slice() else {
            return Err(invalid(format!(
                "{} requires exactly one <{property}>, found {}",
                resource(self.dataset, subject)?,
                values.len()
            )));
        };
        Ok(*value)
    }

    fn named(&mut self, subject: TermId, property: &str) -> Result<String> {
        let id = self.one(subject, property)?;
        iri(self.dataset, id)
    }

    fn vocabulary(&mut self, subject: TermId, property: &str, choices: &[&str]) -> Result<String> {
        let value = self.named(subject, &logic(property))?;
        if !choices.iter().any(|choice| value == logic(choice)) {
            return Err(invalid(format!("invalid logic:{property} value {value}")));
        }
        Ok(value)
    }

    fn literal(&mut self, subject: TermId, property: &str, datatype: &str) -> Result<String> {
        let object = self.one(subject, &logic(property))?;
        match self.dataset.term_value(object) {
            TermValue::Literal {
                lexical_form,
                datatype: dt,
                language: None,
                direction: None,
            } if dt == format!("{XSD}{datatype}") => Ok(lexical_form),
            _ => Err(invalid(format!(
                "logic:{property} must be an xsd:{datatype} literal"
            ))),
        }
    }

    fn boolean(&mut self, subject: TermId, property: &str) -> Result<bool> {
        match self.literal(subject, property, "boolean")?.as_str() {
            "true" | "1" => Ok(true),
            "false" | "0" => Ok(false),
            _ => Err(invalid(format!("invalid boolean on logic:{property}"))),
        }
    }

    fn instant(&mut self, subject: TermId, property: &str) -> Result<Instant> {
        let text = self.literal(subject, property, "dateTimeStamp")?;
        if !text.contains('T')
            || text.split_once('.').is_some_and(|(_, fraction)| {
                fraction.bytes().take_while(u8::is_ascii_digit).count() > 9
            })
        {
            return Err(invalid(format!(
                "logic:{property} requires a time zone and at most nanosecond precision"
            )));
        }
        chrono::DateTime::parse_from_rfc3339(&text)
            .map_err(|error| invalid(format!("invalid logic:{property} time {text}: {error}")))
    }

    fn quantity(&mut self, subject: TermId) -> Result<Quantity> {
        let identifier = iri(self.dataset, subject)?;
        let types = self.values(subject, RDF_TYPE)?;
        if !types.iter().any(|id| {
            self.dataset.term_value(*id).as_iri()
                == Some("https://blackcatinformatics.ca/math/Quantity")
        }) {
            return Err(invalid(
                "objective and attainment threshold must be math:Quantity resources",
            ));
        }
        let value = self.one(subject, &format!("{MATH}quantityValue"))?;
        let term = self.dataset.term_value(value);
        let TermValue::Literal {
            lexical_form,
            datatype,
            language: None,
            direction: None,
        } = &term
        else {
            return Err(invalid(
                "math:quantityValue must be a finite native numeric literal",
            ));
        };
        Ok(Quantity {
            identifier,
            value: gmeow_math::ExactRational::from_literal(lexical_form, datatype)?,
            literal: term,
            unit: self.named(subject, &gmeow("unit"))?,
            dimension: self.named(subject, &format!("{MATH}hasDimension"))?,
            frame: self.named(subject, &gmeow("hasReferenceFrame"))?,
        })
    }

    fn goal(&mut self, root: TermId, criterion: TermId) -> Result<Vec<Node>> {
        let mut pending = vec![(root, false)];
        let mut active = BTreeSet::new();
        let mut inputs = BTreeMap::new();
        let mut positions = BTreeMap::<TermId, usize>::new();
        let mut nodes = Vec::<Node>::new();
        let mut edges = 0;
        while let Some((id, expanded)) = pending.pop() {
            if positions.contains_key(&id) {
                continue;
            }
            let identity = resource(self.dataset, id)?;
            if !expanded {
                if !active.insert(id) {
                    return Err(invalid(format!("cyclic goal operand at {identity}")));
                }
                if active.len() + positions.len() > MAX_NODES {
                    return Err(invalid("goal expression node limit exceeded"));
                }
                let mut children = self
                    .values(id, &logic("operand"))?
                    .into_iter()
                    .map(|child| Ok((resource(self.dataset, child)?, child)))
                    .collect::<Result<Vec<_>>>()?;
                edges += children.len();
                if edges > MAX_EDGES {
                    return Err(invalid("goal operand edge limit exceeded"));
                }
                children.sort();
                let operands: Vec<_> = children.into_iter().map(|(_, child)| child).collect();
                pending.push((id, true));
                pending.extend(operands.iter().rev().map(|child| (*child, false)));
                inputs.insert(id, operands);
                continue;
            }
            active.remove(&id);
            let args: Vec<_> = inputs[&id].iter().map(|child| positions[child]).collect();
            let kind = GoalKind::from_iri(&self.named(id, &logic("goalExpressionKind"))?)?;
            let payload = match (kind, args.as_slice()) {
                (
                    GoalKind::Atomic
                    | GoalKind::Achievement
                    | GoalKind::Maintenance
                    | GoalKind::Avoidance,
                    [],
                ) => Op::Situation(self.named(id, &logic("boundSituationType"))?),
                (GoalKind::Conjunctive | GoalKind::Disjunctive, [_, _, ..]) => Op::Junction(args),
                (GoalKind::Conditional, [operand]) => Op::Conditional {
                    guard: self.named(id, &logic("guardSituation"))?,
                    operand: *operand,
                },
                (GoalKind::DeadlineWindow, [operand]) => {
                    let target = &nodes[*operand];
                    if !matches!(
                        target.kind,
                        GoalKind::Achievement | GoalKind::Maintenance | GoalKind::Avoidance
                    ) {
                        return Err(invalid("a deadline requires one temporal target"));
                    }
                    let window = self.one(id, &logic("deadlineWindow"))?;
                    let start = self.instant(window, "windowStart")?;
                    let end = self.instant(window, "windowEnd")?;
                    if start > end {
                        return Err(invalid("deadline window starts after its end"));
                    }
                    Op::Window {
                        operand: *operand,
                        bounds: Bounds {
                            start,
                            end,
                            start_inclusive: self.boolean(window, "startInclusive")?,
                            end_inclusive: self.boolean(window, "endInclusive")?,
                            frame: self.named(window, &gmeow("hasReferenceFrame"))?,
                        },
                    }
                }
                (GoalKind::Optimization, []) => {
                    let quantity = self.one(id, &logic("objectiveQuantity"))?;
                    let threshold = match self
                        .values(criterion, &logic("attainmentThreshold"))?
                        .as_slice()
                    {
                        [] => None,
                        [value] => Some(self.quantity(*value)?),
                        _ => return Err(invalid("ambiguous attainment threshold")),
                    };
                    if threshold.is_none() && id != root {
                        return Err(invalid(
                            "a Boolean objective operand requires a typed attainment threshold",
                        ));
                    }
                    Op::Objective(Box::new(Objective {
                        quantity: self.quantity(quantity)?,
                        direction: self.vocabulary(
                            id,
                            "objectiveDirection",
                            &["Maximize", "Minimize"],
                        )?,
                        threshold,
                    }))
                }
                _ => {
                    return Err(invalid(format!(
                        "invalid operand count for {identity}: {}",
                        args.len()
                    )));
                }
            };
            for (property, allowed) in [
                ("boundSituationType", matches!(payload, Op::Situation(_))),
                ("guardSituation", matches!(payload, Op::Conditional { .. })),
                ("deadlineWindow", matches!(payload, Op::Window { .. })),
                ("objectiveQuantity", matches!(payload, Op::Objective(_))),
                ("objectiveDirection", matches!(payload, Op::Objective(_))),
            ] {
                if !allowed && !self.values(id, &logic(property))?.is_empty() {
                    return Err(invalid(format!(
                        "unexpected logic:{property} on {identity}"
                    )));
                }
            }
            positions.insert(id, nodes.len());
            nodes.push(Node {
                identity,
                kind,
                payload,
            });
        }
        Ok(nodes)
    }

    fn selection(
        &mut self,
        path: TermId,
        world: TermId,
        standpoint: String,
    ) -> Result<(PathSelection, Vec<TermId>)> {
        let members: BTreeSet<_> = self
            .values(path, &logic("pathMember"))?
            .into_iter()
            .collect();
        if members.is_empty() {
            return Err(invalid("path requires explicit logic:pathMember values"));
        }
        let finalized = self.boolean(path, "pathFinalized")?;
        let evidence_closed = self.boolean(path, "evidenceClosed")?;
        let source_graph = self.graph;
        self.graph = GraphMatch::Named(world);
        let mut starts = members.clone();
        let mut successors = BTreeMap::new();
        for &later in &members {
            for earlier in self.values(later, &logic("temporallySucceeds"))? {
                if members.contains(&earlier)
                    && (!starts.remove(&later) || successors.insert(earlier, later).is_some())
                {
                    return Err(invalid("path membership has a non-linear temporal order"));
                }
            }
        }
        self.graph = source_graph;
        if starts.len() != 1 {
            return Err(invalid("a finite path requires exactly one initial state"));
        }
        let mut ordered = Vec::new();
        let mut next = starts.pop_first();
        while let Some(state) = next {
            ordered.push(state);
            next = successors.remove(&state);
        }
        if ordered.len() != members.len() || !successors.is_empty() {
            return Err(invalid("cyclic or disconnected path order"));
        }
        let states = ordered
            .iter()
            .map(|id| iri(self.dataset, *id))
            .collect::<Result<_>>()?;
        Ok((
            PathSelection {
                path: iri(self.dataset, path)?,
                world: iri(self.dataset, world)?,
                standpoint,
                states,
                finalized,
                evidence_closed,
            },
            ordered,
        ))
    }

    fn timeline(&mut self, path: TermId, world: TermId, states: &[TermId]) -> Result<Timeline> {
        let frame = self.named(path, &gmeow("hasReferenceFrame"))?;
        let through = self.instant(path, "observationThrough")?;
        self.graph = GraphMatch::Named(world);
        let mut times = Vec::new();
        for &state in states {
            let time = self.instant(state, "stateTime")?;
            if self.named(state, &gmeow("hasReferenceFrame"))? != frame
                || times.last().is_some_and(|last| *last > time)
                || time > through
            {
                return Err(invalid(
                    "state times require a common frame, monotonicity and declared observation coverage",
                ));
            }
            times.push(time);
        }
        Ok(Timeline {
            times,
            through,
            frame,
        })
    }
}

pub(super) fn compile(dataset: &RdfDataset) -> Result<Vec<Request>> {
    let (Some(predicate), Some(class)) = (
        dataset.term_id_by_value(&TermValue::iri(RDF_TYPE)),
        dataset.term_id_by_value(&TermValue::iri(logic("GoalEvaluationRequest"))),
    ) else {
        return Ok(Vec::new());
    };
    let mut requests = BTreeMap::new();
    for row in
        selected_source_statements(dataset, None, Some(predicate), Some(class), GraphMatch::Any)
    {
        let request = iri(dataset, row.s)?;
        if requests.insert(request.clone(), (row.s, row.g)).is_some() {
            return Err(invalid(format!("ambiguous source graph for {request}")));
        }
        if requests.len() > MAX_REQUESTS {
            return Err(invalid("goal request limit exceeded"));
        }
    }
    let mut compiled = Vec::new();
    let mut inventory = 0;
    for (request, (id, graph)) in requests {
        let source_graph = graph.map(|id| iri(dataset, id)).transpose()?;
        let mut source = Source {
            dataset,
            owner: graph,
            graph: graph.map_or(GraphMatch::Default, GraphMatch::Named),
            premises: BTreeSet::new(),
            terms: BTreeSet::new(),
        };
        source.premises.insert(mint_reifier(
            &dataset.term_value(id),
            RDF_TYPE,
            &dataset.term_value(class),
        )?);
        let goal = source.one(id, &logic("evaluatesGoal"))?;
        let root = source.one(goal, &logic("hasGoalCondition"))?;
        let world = source.one(id, &logic("evaluatedAgainst"))?;
        let path = source.one(id, &logic("evaluationPath"))?;
        let anchor = source.named(id, &logic("evaluationAnchor"))?;
        let standpoint = source.named(id, &gmeow("accordingTo"))?;
        let evaluator = source.named(id, &logic("evaluationEvaluator"))?;
        let criterion = source.one(id, &logic("evaluationCriterion"))?;
        let feasibility = source.vocabulary(
            id,
            "feasibilityStatus",
            &["Feasible", "Blocked", "Infeasible", "FeasibilityUnknown"],
        )?;
        let lifecycle = source.vocabulary(
            id,
            "lifecycleStatus",
            &["LifecycleActive", "LifecycleRetired", "LifecycleSuperseded"],
        )?;
        let nodes = source.goal(root, criterion)?;
        let (selection, states) = source.selection(path, world, standpoint)?;
        let start = selection
            .states
            .iter()
            .position(|state| state == &anchor)
            .ok_or_else(|| invalid("evaluation anchor is outside the selected path"))?;
        let timeline = nodes
            .iter()
            .any(|node| matches!(node.payload, Op::Window { .. }))
            .then(|| source.timeline(path, world, &states))
            .transpose()?;
        inventory += source.premises.len() + nodes.len();
        if inventory > 1_048_576 {
            return Err(invalid(
                "compiled goal batch exceeds its bounded source inventory",
            ));
        }
        compiled.push(Request {
            source_digest: digest(&(&request, &source_graph, &source.terms)),
            request,
            source_graph,
            goal: iri(dataset, goal)?,
            evaluator,
            criterion: iri(dataset, criterion)?,
            feasibility,
            lifecycle,
            selection,
            start,
            nodes,
            timeline,
            premises: source.premises,
        });
    }
    Ok(compiled)
}
