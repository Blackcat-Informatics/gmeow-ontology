// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Equality closure of one pure endpoint-set relation per logical stage.
//! The middle witness is observable, so no rule may cross a stage boundary.

use super::{BTreeSet, CompositionPlanLimits, LegPath, RULE_ID, StableDigest, path_nodes};

const NORMAL: &str = "relational-identity-associativity-v1";
const UNION: &str = "set-alternative-idempotence-v1";
const INVERSE: &str = "relational-converse-distribution-v1";
const PROJECT: &str = "project-endpoints-of-predicate-v1";

pub(super) const THEOREMS: &[(&str, &str)] = &[
    (
        NORMAL,
        "For pure relations, converse is involutive, sequence and union are associative, and singleton chains denote their member.",
    ),
    (
        UNION,
        "Duplicate alternatives denote the same set under endpoint projection, including in a positive relational context.",
    ),
    (
        INVERSE,
        "Converse distributes through union and reverses the order of composition without dropping a step.",
    ),
    (
        PROJECT,
        "A single predicate step is the projection of the default-graph triple relation onto the two bound endpoints in its declared orientation.",
    ),
];

/// Exact tree identity before any equations, including singleton wrappers.
pub(super) fn identity(path: &LegPath) -> String {
    let mut digest = StableDigest::new("gmeow-correspondence-path-tree-v1");
    let mut stack = vec![path];
    while let Some(child) = stack.pop() {
        match child {
            LegPath::Step(iri) => digest.text("step", iri),
            LegPath::Inverse(inner) => {
                digest.usize("inverse", 1);
                stack.push(inner);
            }
            LegPath::Seq(parts) | LegPath::Alt(parts) => {
                digest.usize(
                    if matches!(child, LegPath::Seq(_)) {
                        "seq"
                    } else {
                        "alt"
                    },
                    parts.len(),
                );
                stack.extend(parts.iter().rev());
            }
        }
    }
    digest.finish()
}

#[derive(Clone, Copy)]
enum Equation {
    Normalize,
    SetUnion,
    Distribute,
}

const ORDER: [Equation; 3] = [
    Equation::Normalize,
    Equation::SetUnion,
    Equation::Distribute,
];

impl Equation {
    fn name(self) -> &'static str {
        match self {
            Self::Normalize => NORMAL,
            Self::SetUnion => UNION,
            Self::Distribute => INVERSE,
        }
    }

    fn apply(self, path: &LegPath) -> LegPath {
        if matches!(self, Self::Normalize) {
            return path.normalize();
        }
        match path {
            LegPath::Step(_) => path.clone(),
            LegPath::Inverse(inner) => {
                let child = self.apply(inner);
                if matches!(self, Self::Distribute)
                    && matches!(child, LegPath::Seq(_) | LegPath::Alt(_))
                {
                    child.invert()
                } else {
                    LegPath::Inverse(Box::new(child))
                }
            }
            LegPath::Seq(parts) => {
                LegPath::Seq(parts.iter().map(|part| self.apply(part)).collect())
            }
            LegPath::Alt(parts) => {
                let mut branches: Vec<_> = parts.iter().map(|part| self.apply(part)).collect();
                if matches!(self, Self::SetUnion) {
                    let mut seen = BTreeSet::new();
                    branches.retain(|branch| seen.insert(identity(branch)));
                }
                LegPath::Alt(branches)
            }
        }
    }
}

struct Alternative {
    term: LegPath,
    steps: Vec<Equation>,
    nodes: usize,
}

/// Bounds both stored nodes and rule applications. Every visited term consumes
/// at least one node and has exactly three scheduled equations.
struct EndpointClass {
    members: Vec<Alternative>,
    identities: BTreeSet<String>,
}

impl EndpointClass {
    fn extract(initial: &LegPath, remaining: &mut usize) -> Option<Alternative> {
        let nodes = path_nodes(initial);
        *remaining = remaining.checked_sub(nodes)?;
        let mut class = Self {
            members: vec![Alternative {
                term: initial.clone(),
                steps: Vec::new(),
                nodes,
            }],
            identities: BTreeSet::from([identity(initial)]),
        };
        let mut next = 0;
        while next < class.members.len() {
            for equation in ORDER {
                let term = equation.apply(&class.members[next].term);
                if !class.identities.insert(identity(&term)) {
                    continue;
                }
                let nodes = path_nodes(&term);
                *remaining = remaining.checked_sub(nodes)?;
                let mut steps = class.members[next].steps.clone();
                steps.push(equation);
                class.members.push(Alternative { term, steps, nodes });
            }
            next += 1;
        }
        class
            .members
            .into_iter()
            .min_by_key(|candidate| (candidate.nodes, candidate.steps.len()))
    }
}

pub(super) struct Extraction {
    pub first: LegPath,
    pub second: LegPath,
    pub nodes: usize,
    pub trace: Vec<String>,
}

pub(super) fn extract(
    first: &LegPath,
    second: &LegPath,
    limits: CompositionPlanLimits,
) -> Option<Extraction> {
    let mut remaining = limits.max_path_nodes.checked_sub(1)?;
    let left = EndpointClass::extract(first, &mut remaining)?;
    let right = EndpointClass::extract(second, &mut remaining)?;
    let mut trace = Vec::new();
    for (stage, chosen) in [("first", &left), ("second", &right)] {
        trace.extend(
            chosen
                .steps
                .iter()
                .map(|step| format!("{stage}/{}", step.name())),
        );
        if super::super::atomic_path(&chosen.term).is_some() {
            trace.push(format!("{stage}/{PROJECT}"));
        }
    }
    trace.push(RULE_ID.to_owned());
    Some(Extraction {
        first: left.term,
        second: right.term,
        nodes: left.nodes + right.nodes + 1,
        trace,
    })
}

/// Replay only theorem instances named in a transported explanation, without
/// consulting the search frontier. Requiring a strict step rejects phantom rules.
pub(super) fn replay(
    first: &LegPath,
    second: &LegPath,
    trace: &[String],
) -> Option<(LegPath, LegPath)> {
    let mut terms = (first.clone(), second.clone());
    let mut remaining = trace.iter().map(String::as_str).peekable();
    for (stage, term) in [("first", &mut terms.0), ("second", &mut terms.1)] {
        while let Some((owner, rule)) = remaining.peek().and_then(|step| step.split_once('/')) {
            if owner != stage || rule == PROJECT {
                break;
            }
            let step = ORDER.into_iter().find(|step| step.name() == rule)?;
            let output = step.apply(term);
            if output == *term {
                return None;
            }
            *term = output;
            remaining.next();
        }
        if super::super::atomic_path(term).is_some()
            && remaining.next()?.split_once('/') != Some((stage, PROJECT))
        {
            return None;
        }
    }
    (remaining.next()? == RULE_ID && remaining.next().is_none()).then_some(terms)
}
