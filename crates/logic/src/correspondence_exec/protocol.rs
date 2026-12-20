// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Role restriction of finite, acyclic, two-party message schemas.
//! A projection is a plan. Only supplied occurrences change the observed state.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::physical_plan::{CompositionPlanLimits, PreparedCompositionProgram};
use super::{coverage, exec_error, stable_digest::StableDigest};
use crate::reason::enactment::enactment_gate_markers_with_laws;
use crate::relational_core::ViolationLowering;
use crate::verify::{GATE_SOURCES, PreparedReasonedGates, prepared_gates};
use gmeow_logic_compile::frontend::{PreparedLogicSource, SourceSelection};
use gmeow_logic_compile::ir::{
    Correspondence, CorrespondenceComposition, CorrespondenceRelation, LOGIC_NAMESPACE, LegPath,
    MorphismClass, MorphismKind, PreservationKind, TransactionProgramIr,
};
use gmeow_logic_compile::projections::correspondence::CorrespondenceProgram;
use gmeow_logic_compile::projections::correspondence_gates::composition_evidence;
use gmeow_logic_compile::source_inventory::SourceInventory;
use purrdf::{RdfDataset, TermRef};
use purrdf_lex::json::{Object, Value, record::ToJson};

#[cfg(test)]
mod tests;

const TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const GMEOW: &str = "https://blackcatinformatics.ca/gmeow/";
const STANDPOINT: &str = "https://blackcatinformatics.ca/gmeow/accordingTo";
const FRAGMENT: &str = "gmeow-finite-protocol-projection-v1";

fn logic(local: &str) -> String {
    format!("{LOGIC_NAMESPACE}{local}")
}

/// A failed projection retains its exact boundary and never returns a partial plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Unsupported,
    MissingParticipant,
    CyclicDependency,
    HiddenPrerequisite,
    UnauthorizedMove,
    InvalidTransition,
    MissingObservation,
}

impl Refusal {
    fn token(self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::MissingParticipant => "missing-participant",
            Self::CyclicDependency => "cyclic-dependency",
            Self::HiddenPrerequisite => "hidden-prerequisite",
            Self::UnauthorizedMove => "unauthorized-move",
            Self::InvalidTransition => "invalid-transition",
            Self::MissingObservation => "missing-observation",
        }
    }
}

/// A finite endpoint orchestration or a refusal with its evidence.
#[derive(Debug)]
pub struct Projection {
    refusal: Option<Refusal>,
    report: Value,
    correspondence: Option<Correspondence>,
}

impl Projection {
    /// Return the closed projection decision for the selected role.
    #[must_use]
    pub fn is_projectable(&self) -> bool {
        self.refusal.is_none()
    }

    /// Return a typed boundary when the selected role cannot be projected.
    #[must_use]
    pub fn refusal(&self) -> Option<Refusal> {
        self.refusal
    }

    /// An admitted projection's exact endpoint judgment for the meta-level graph.
    #[must_use]
    pub fn correspondence(&self) -> Option<&Correspondence> {
        self.correspondence.as_ref()
    }

    /// Borrow the role report for projection into the correspondence graph.
    #[must_use]
    pub fn observation(&self) -> &Value {
        &self.report
    }

    /// Render the complete deterministic projection or refusal as JSON.
    #[must_use]
    pub fn report(&self) -> Vec<u8> {
        purrdf_lex::json::write_pretty(&self.report).into_bytes()
    }
}

#[derive(Debug)]
struct Message {
    sender: String,
    receiver: String,
    precondition: String,
    capability: String,
    prerequisites: BTreeSet<String>,
    transition: Option<Transition>,
}

#[derive(Debug)]
struct Transition {
    identity: String,
    commitment: String,
    authority: String,
    from: String,
    to: String,
}

::purrdf_lex::json_record!(impl ToJson for Transition {
    "move" => identity,
    "commitment" => commitment,
    "authority" => authority,
    "from" => from,
    "to" => to,
});

type Fields = BTreeMap<(String, String), BTreeSet<String>>;

fn single(fields: &mut Fields, subject: &str, predicate: &str) -> gmeow_errors::Result<String> {
    let mut values = fields
        .remove(&(subject.into(), predicate.into()))
        .unwrap_or_default();
    if values.len() != 1 {
        return Err(exec_error(format!(
            "protocol <{subject}> requires one <{predicate}>"
        )));
    }
    Ok(values.pop_first().expect("checked a single value"))
}

fn typed(fields: &mut Fields, subject: &str, class: &str) -> gmeow_errors::Result<()> {
    if single(fields, subject, TYPE)? != logic(class) {
        return Err(exec_error(format!(
            "protocol <{subject}> requires logic:{class}"
        )));
    }
    Ok(())
}

fn relation_program(
    base: &str,
    standpoint: Option<&str>,
) -> gmeow_errors::Result<CorrespondenceProgram> {
    let membership = LegPath::Step(logic("protocolMessage"));
    let participant = LegPath::Seq(vec![
        LegPath::Alt(vec![
            LegPath::Step(logic("messageSender")),
            LegPath::Step(logic("messageReceiver")),
        ]),
        LegPath::Step(logic("protocolRole")),
    ]);
    let chain = LegPath::Seq(vec![membership.clone(), participant.clone()]);
    let mut cells = Vec::new();
    let mut legs = Vec::new();
    for (local, from, to, body) in [
        ("membership", "Plan", "ProtocolMessage", membership),
        ("participant", "ProtocolMessage", "Role", participant),
        ("observable", "Plan", "Role", chain),
    ] {
        let iri = format!("{base}/{local}");
        let get = format!("{iri}/get");
        cells.push(
            Correspondence::new(
                iri,
                CorrespondenceRelation::RelatedMatch,
                MorphismClass::AffineCorrespondence,
                MorphismKind::InstitutionMorphism,
                false,
                None,
                Some(get.clone()),
                None,
                Vec::new(),
                None,
                None,
                None,
                None,
                standpoint.map(str::to_owned),
                Some(PreservationKind::SoundUnder),
            )?
            .with_endpoints(logic(from), logic(to))?,
        );
        legs.push(TransactionProgramIr { iri: get, body });
    }
    let declaration = CorrespondenceComposition::new(
        format!("{base}/composition"),
        cells[0].iri.clone(),
        cells[1].iri.clone(),
        cells[2].iri.clone(),
    )?;
    Ok(
        CorrespondenceProgram::new(cells, PreservationKind::SoundUnder)
            .with_compositions(vec![declaration])
            .with_leg_programs(legs),
    )
}

/// Restrict one protocol to a role. The closed fragment admits a default graph
/// of named records. Scope records select roles, and the sender's authority is
/// checked separately for each move. Only an observed causal prefix changes
/// the reported commitment positions.
///
/// # Errors
/// Returns an error for malformed inputs or failed native admission. Unsupported
/// constructs and unprojectable protocols return typed refusal reports.
pub fn project(
    dataset: &Arc<RdfDataset>,
    protocol: &str,
    role: &str,
) -> gmeow_errors::Result<Projection> {
    project_with_gates(dataset, protocol, role, prepared_gates::shared())
}

/// Project a protocol with the producer's authenticated enactment laws.
///
/// # Errors
/// Refuses stale laws, missing approval rules, malformed records and failed
/// native execution. Unsupported fragments return a typed refusal.
pub fn project_with_gates(
    dataset: &Arc<RdfDataset>,
    protocol: &str,
    role: &str,
    gates: &PreparedReasonedGates,
) -> gmeow_errors::Result<Projection> {
    gates.validate_source_identity()?;
    project_with_laws(
        dataset,
        protocol,
        role,
        &gates.enactment,
        &gates.source_digests()[GATE_SOURCES[1].0],
    )
}

fn project_with_laws(
    dataset: &Arc<RdfDataset>,
    protocol: &str,
    role: &str,
    laws: &ViolationLowering,
    law_source: &str,
) -> gmeow_errors::Result<Projection> {
    let approval = logic("ApprovalStateTransitionConstraint");
    if !laws.failure_classes.contains_key(&approval)
        || !laws
            .rules
            .iter()
            .any(|rule| rule.constraint_tag.as_ref() == Some(&approval))
    {
        return Err(exec_error(format!(
            "missing native approval rules for <{approval}>"
        )));
    }
    let source = PreparedLogicSource::new(dataset)?.into_compiled(None)?;
    let inventory = SourceInventory::new(&source, SourceSelection::all_classical_roots(&source));
    let coverage = coverage::inspect(&inventory)?;
    let mut identity = StableDigest::new(FRAGMENT);
    identity.text("source", inventory.source_digest());
    identity.text("program", inventory.program_digest());
    identity.text("trace", inventory.compiler_trace_digest());
    identity.text("selection", inventory.selection_digest());
    identity.text("protocol", protocol);
    identity.text("role", role);
    identity.text("approval_source", law_source);
    let base = format!("urn:gmeow:protocol:{}", identity.finish());
    let report = || {
        Object::new()
            .with("fragment", FRAGMENT)
            .with("protocol", protocol)
            .with("role", role)
            .with("projection", base.as_str())
            .with("approval_constraint", approval.as_str())
            .with("logic_source_sha256", law_source)
            .with("source_coverage", coverage.clone())
    };
    let refuse = |reason: Refusal, focus: &str| -> gmeow_errors::Result<Projection> {
        Ok(Projection {
            refusal: Some(reason),
            correspondence: None,
            report: report()
                .with("status", reason.token())
                .with("preservation", "Unsupported")
                .with("loss", focus)
                .into(),
        })
    };
    if dataset.named_graphs().next().is_some()
        || dataset.annotation_quads().next().is_some()
        || dataset.reifier_quads().next().is_some()
    {
        return refuse(
            Refusal::Unsupported,
            "the selected protocol requires one unquoted default graph",
        );
    }
    let mut fields = Fields::new();
    for quad in dataset.quads() {
        let (TermRef::Iri(s), TermRef::Iri(p), TermRef::Iri(o)) = (
            dataset.resolve(quad.s),
            dataset.resolve(quad.p),
            dataset.resolve(quad.o),
        ) else {
            return refuse(
                Refusal::Unsupported,
                "the selected protocol requires named records",
            );
        };
        fields
            .entry((s.into(), p.into()))
            .or_default()
            .insert(o.into());
    }
    typed(&mut fields, protocol, "Plan")?;
    let plan_goal = single(&mut fields, protocol, &logic("planGoal"))?;
    if single(&mut fields, &plan_goal, TYPE)? != format!("{GMEOW}Goal") {
        return refuse(Refusal::Unsupported, &plan_goal);
    }
    let success_mode = single(&mut fields, protocol, &logic("planSuccessMode"))?;
    if !matches!(
        success_mode.strip_prefix(LOGIC_NAMESPACE),
        Some("StrongPlanSuccess" | "WeakPlanSuccess")
    ) {
        return refuse(Refusal::Unsupported, &success_mode);
    }
    let standpoint = fields
        .contains_key(&(protocol.into(), STANDPOINT.into()))
        .then(|| single(&mut fields, protocol, STANDPOINT))
        .transpose()?;
    let names = fields
        .remove(&(protocol.into(), logic("protocolMessage")))
        .unwrap_or_default();
    if names.is_empty() {
        return refuse(Refusal::MissingParticipant, protocol);
    }
    let mut messages = BTreeMap::new();
    let mut roles = BTreeMap::new();
    let mut agents = BTreeMap::new();
    let mut participants = BTreeSet::new();
    for name in &names {
        typed(&mut fields, name, "ProtocolMessage")?;
        let sender = single(&mut fields, name, &logic("messageSender"))?;
        let receiver = single(&mut fields, name, &logic("messageReceiver"))?;
        for endpoint in [&sender, &receiver] {
            if !roles.contains_key(endpoint) {
                typed(&mut fields, endpoint, "ProtocolScope")?;
                if single(&mut fields, endpoint, &logic("protocolIdentity"))? != protocol {
                    return refuse(Refusal::MissingParticipant, endpoint);
                }
                let participant = single(&mut fields, endpoint, &logic("protocolRole"))?;
                if !participants.insert(participant.clone()) {
                    return refuse(Refusal::Unsupported, endpoint);
                }
                let agent = single(&mut fields, endpoint, &logic("protocolAgent"))?;
                agents.insert(endpoint.clone(), agent);
                roles.insert(endpoint.clone(), participant);
            }
        }
        if roles[&sender] == roles[&receiver] {
            return refuse(Refusal::MissingParticipant, name);
        }
        let prerequisites = fields
            .remove(&(name.clone(), logic("messagePrerequisite")))
            .unwrap_or_default();
        if !prerequisites.is_subset(&names) {
            return refuse(Refusal::HiddenPrerequisite, name);
        }
        let transition = if fields.contains_key(&(name.clone(), logic("messageMove"))) {
            let identity = single(&mut fields, name, &logic("messageMove"))?;
            typed(&mut fields, &identity, "AxisMove")?;
            let authority = single(&mut fields, &identity, &logic("moveAuthority"))?;
            if authority != sender {
                return refuse(Refusal::UnauthorizedMove, name);
            }
            Some(Transition {
                commitment: single(&mut fields, &identity, &logic("moveCommitment"))?,
                from: single(&mut fields, &identity, &logic("moveFromPosition"))?,
                to: single(&mut fields, &identity, &logic("moveToPosition"))?,
                identity,
                authority,
            })
        } else {
            None
        };
        messages.insert(
            name.clone(),
            Message {
                sender,
                receiver,
                precondition: single(&mut fields, name, &logic("precondition"))?,
                capability: single(&mut fields, name, &logic("capability"))?,
                prerequisites,
                transition,
            },
        );
    }
    let mut commitments = BTreeMap::new();
    for transition in messages
        .values()
        .filter_map(|message| message.transition.as_ref())
    {
        let commitment = &transition.commitment;
        if commitments.contains_key(commitment) {
            continue;
        }
        if single(&mut fields, commitment, TYPE)? != format!("{GMEOW}Commitment") {
            return refuse(Refusal::Unsupported, commitment);
        }
        let debtor = single(&mut fields, commitment, &format!("{GMEOW}committedAgent"))?;
        let creditor = single(
            &mut fields,
            commitment,
            &format!("{GMEOW}commitmentBeneficiary"),
        )?;
        let goal = single(&mut fields, commitment, &format!("{GMEOW}intentionGoal"))?;
        if debtor == creditor {
            return refuse(Refusal::InvalidTransition, commitment);
        }
        commitments.insert(commitment.clone(), (debtor, creditor, goal));
    }
    let mut observations = BTreeMap::new();
    let occurrences: Vec<_> = fields
        .keys()
        .filter(|(_, p)| *p == logic("instantiatesPlan"))
        .map(|(s, _)| s.clone())
        .collect();
    for event in occurrences {
        let plan = single(&mut fields, &event, &logic("instantiatesPlan"))?;
        let message = single(&mut fields, &event, &logic("instantiatesSchema"))?;
        if plan != protocol
            || !names.contains(&message)
            || observations
                .insert(message.clone(), event.clone())
                .is_some()
        {
            return refuse(Refusal::MissingObservation, &event);
        }
        let actor = single(&mut fields, &event, &format!("{GMEOW}wasAssociatedWith"))?;
        if actor != agents[&messages[&message].sender] {
            return refuse(Refusal::UnauthorizedMove, &event);
        }
    }
    if let Some(((subject, predicate), _)) = fields.first_key_value() {
        return refuse(
            Refusal::Unsupported,
            &format!("unconsumed <{subject}> <{predicate}>"),
        );
    }
    let program = relation_program(&base, standpoint.as_deref())?;
    let bounds = composition_evidence(&program).map_err(|error| exec_error(error.to_string()))?;
    let physical = PreparedCompositionProgram::prepare(&program, CompositionPlanLimits::default())?;
    let executed = physical.execute(&program.compositions[0].iri, dataset)?;
    let visible: BTreeSet<_> = executed
        .rows
        .iter()
        .filter(|row| row.source == protocol && row.target == role)
        .map(|row| row.middle.as_str())
        .collect();
    if visible.is_empty() {
        return refuse(Refusal::MissingParticipant, role);
    }
    let mut waiting = BTreeMap::new();
    let mut successors = BTreeMap::<&str, Vec<&str>>::new();
    let mut ready = BTreeSet::new();
    for (name, message) in &messages {
        let selected = roles[&message.sender] == role || roles[&message.receiver] == role;
        if selected != visible.contains(name.as_str()) {
            return Err(exec_error(
                "role membership disagrees with the checked witness join",
            ));
        }
        if message.prerequisites.is_empty() {
            ready.insert(name.as_str());
        }
        for prior in &message.prerequisites {
            if selected && !visible.contains(prior.as_str()) {
                return refuse(Refusal::HiddenPrerequisite, prior);
            }
            successors.entry(prior).or_default().push(name);
        }
        waiting.insert(name.as_str(), message.prerequisites.len());
    }
    let mut steps = Vec::new();
    let mut positions = BTreeMap::<&str, (&str, &str)>::new();
    let mut observed = BTreeMap::new();
    let mut hidden = Vec::new();
    let mut visited = 0;
    while let Some(name) = ready.pop_first() {
        visited += 1;
        let message = &messages[name];
        if let Some(change) = &message.transition {
            let (debtor, creditor, _) = &commitments[&change.commitment];
            let actor = &agents[&change.authority];
            let other = &agents[&message.receiver];
            if !((actor == debtor && other == creditor) || (actor == creditor && other == debtor))
                || match change.to.strip_prefix(LOGIC_NAMESPACE) {
                    Some("ApprovalCreated" | "ApprovalCancelled" | "ApprovalDischarged") => {
                        actor != debtor
                    }
                    Some("ApprovalReleased") => actor != creditor,
                    _ => false,
                }
            {
                return refuse(Refusal::UnauthorizedMove, &change.identity);
            }
            let ordered = match positions.get(change.commitment.as_str()) {
                None => change.from == logic("ApprovalNull"),
                Some((last, position)) => {
                    change.from == *position && message.prerequisites.contains(*last)
                }
            };
            if !ordered {
                return refuse(Refusal::InvalidTransition, &change.identity);
            }
            positions.insert(&change.commitment, (name, &change.to));
            if visible.contains(name) && observations.contains_key(name) {
                observed.insert(change.commitment.clone(), change.to.clone());
            }
        }
        if visible.contains(name) {
            let direction = if roles[&message.sender] == role {
                "send"
            } else {
                "receive"
            };
            steps.push(
                Object::new()
                    .with("message", name)
                    .with("operation", direction)
                    .with("sender", roles[&message.sender].to_json())
                    .with("receiver", roles[&message.receiver].to_json())
                    .with("sender_agent", agents[&message.sender].to_json())
                    .with("receiver_agent", agents[&message.receiver].to_json())
                    .with("precondition", message.precondition.to_json())
                    .with("capability", message.capability.to_json())
                    .with(
                        "requires",
                        message.prerequisites.iter().collect::<Vec<_>>().to_json(),
                    )
                    .with("transition", message.transition.to_json())
                    .with("occurrence", observations.get(name).to_json())
                    .into(),
            );
        } else {
            hidden.push(name);
        }
        for next in successors.get(name).into_iter().flatten() {
            let count = waiting
                .get_mut(next)
                .expect("every edge endpoint was admitted");
            *count -= 1;
            if *count == 0 {
                ready.insert(*next);
            }
        }
    }
    if visited != messages.len() {
        return refuse(Refusal::CyclicDependency, protocol);
    }
    for message in observations.keys() {
        for prerequisite in &messages[message].prerequisites {
            if !observations.contains_key(prerequisite) {
                return refuse(Refusal::MissingObservation, prerequisite);
            }
        }
    }
    if !positions.is_empty()
        && let Some(violation) = enactment_gate_markers_with_laws(dataset, &[], laws)?
            .into_iter()
            .find(|finding| finding.law == approval)
    {
        return refuse(Refusal::InvalidTransition, &violation.subject);
    }
    let correspondence = Correspondence::new(
        base.clone(),
        CorrespondenceRelation::RelatedMatch,
        MorphismClass::AffineCorrespondence,
        MorphismKind::InstitutionMorphism,
        false,
        None,
        None,
        None,
        Vec::new(),
        None,
        None,
        None,
        None,
        standpoint.clone(),
        Some(PreservationKind::SoundUnder),
    )?
    .with_endpoints(protocol, role)?
    .with_loss_evidence(
        hidden
            .iter()
            .map(|name| {
                purrdf::RdfLiteral::simple(format!("message outside role observation <{name}>"))
            })
            .collect(),
    )?;
    let commitments = visible
        .iter()
        .filter_map(|name| messages[*name].transition.as_ref())
        .map(|transition| {
            let (debtor, creditor, goal) = &commitments[&transition.commitment];
            (
                transition.commitment.clone(),
                Object::new()
                    .with("debtor", debtor.to_json())
                    .with("creditor", creditor.to_json())
                    .with("goal", goal.to_json()),
            )
        })
        .collect::<BTreeMap<_, _>>();
    let judgment: Value = report()
        .with("status", "projectable")
        .with("standpoint", standpoint.to_json())
        .with("plan_goal", plan_goal)
        .with("plan_success_mode", success_mode)
        .with("input_digest", executed.receipt.input_digest)
        .with("preservation", "SoundUnderApproximation")
        .with("composition", bounds)
        .with("physical_plan", physical.report().to_json())
        .with("steps", Value::Array(steps))
        .with("hidden_messages", hidden.to_json())
        .with("commitments", commitments.to_json())
        .with("observed_commitments", observed.to_json())
        .into();
    let mut digest = StableDigest::new("gmeow-protocol-projection-judgment-v1");
    digest.bytes("judgment", &purrdf_lex::json::record::to_vec(&judgment));
    Ok(Projection {
        refusal: None,
        correspondence: Some(correspondence),
        report: Object::new()
            .with("judgment", judgment)
            .with("certificate_digest", digest.finish())
            .into(),
    })
}
