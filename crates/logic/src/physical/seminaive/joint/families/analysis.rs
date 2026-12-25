// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! One current analysis per family and execution world. Publication observes the
//! actual completion frontier separately from the already charged computation.

use super::*;
use crate::reason::dl::{NativeConstructAdmission, SourceCoverageWorld};
use crate::reason::refute::NativeClosureStatus;

#[derive(Default)]
pub(super) struct Observations {
    families: BTreeMap<NativeRefutationFamily, Observation>,
}

struct Observation {
    /// Evaluations, reuses and evaluation time, for the cost trace.
    evaluated: usize,
    reused: usize,
    nanos: u128,
    reads: Vec<StatementPattern>,
    /// Whether the family also reads the values of properties with a lower bound.
    bounded_values: bool,
    preparation: Vec<NativeRead>,
    admitted: Vec<crate::reason::dl::DlConstructFamily>,
    current: Option<Current>,
}

struct Current {
    rows: usize,
    preparation: Vec<bool>,
    admissions: Vec<NativeConstructAdmission>,
    outcomes: Vec<NativeFamilyOutcome>,
}

impl Observation {
    fn new(family: NativeRefutationFamily) -> Self {
        let mut reads = Vec::new();
        let mut preparation = BTreeSet::new();
        for arm in arms()
            .into_iter()
            .filter(|arm| arm.family == Producer::Obligation(family))
        {
            reads.extend(arm.effect.reads.into_iter().map(|(pattern, _)| pattern));
            preparation.extend(arm.preparation);
        }
        // Cardinality runs without its value arms where no member of a lower bound can have
        // a value, so an arbitrary edge is no input of it. `bounded_value` applies the
        // guards of those arms instead.
        let bounded_values = family == NativeRefutationFamily::Cardinality;
        if bounded_values {
            reads.retain(|read| read.predicate().is_some());
        }
        Self {
            evaluated: 0,
            reused: 0,
            nanos: 0,
            reads,
            bounded_values,
            preparation: preparation.into_iter().collect(),
            admitted: admission_families(Producer::Obligation(family)),
            current: None,
        }
    }

    /// Whether a row committed after the first `rows` rows is an input of this family.
    fn reads_since(&self, rows: usize, input: &NativeFamilyInput<'_>) -> bool {
        let suffix = &input.store.facts()[rows..];
        suffix.iter().any(|fact| {
            self.reads
                .iter()
                .any(|read| read.matches_fact(fact, input.rel.semantics))
        }) || (self.bounded_values && bounded_value(suffix, input.rel))
    }
}

/// Whether some fact is `x p y` where `x` is a member of a lower bound on `p`: the joined
/// body of a cardinality value arm. A bound, selector or membership row that arrives after
/// the value is itself a declared read.
fn bounded_value(facts: &[Fact], rel: &crate::physical::RelationStore) -> bool {
    use crate::physical::Bound;
    let on_property = owl("onProperty");
    let mut restrictions = BTreeMap::<&str, BTreeSet<_>>::new();
    if !facts.is_empty() {
        let mut bounded = BTreeSet::new();
        for bound in LOWER_BOUNDS {
            let predicate = owl(bound);
            let mut rows = rel.select_semantic(&predicate, Bound::Any);
            while let Some((restriction, _, _, _)) = rows.next() {
                bounded.insert(restriction);
            }
        }
        let mut rows = rel.select_semantic(&on_property, Bound::Any);
        while let Some((restriction, property, _, _)) = rows.next() {
            if bounded.contains(&restriction)
                && let Some(property) = rel.interner().resolve(property).as_iri()
            {
                restrictions
                    .entry(rel.semantics.predicate(property))
                    .or_default()
                    .insert(restriction);
            }
        }
    }
    facts.iter().any(|fact| {
        let Some(owners) = restrictions.get(rel.semantics.predicate(&fact.predicate)) else {
            return false;
        };
        let Some(subject) = rel.term_id(&fact.subject) else {
            return false;
        };
        let mut classes = rel.select_semantic(TYPE, Bound::Subject(subject));
        while let Some((_, class, _, _)) = classes.next() {
            if owners.contains(&class) {
                return true;
            }
        }
        false
    })
}

impl Drop for Observations {
    fn drop(&mut self) {
        for (family, observation) in &self.families {
            if observation.evaluated + observation.reused > 0 {
                tracing::info!(
                    target: "native_family_cost",
                    family = ?family,
                    evaluated = observation.evaluated,
                    reused = observation.reused,
                    elapsed_ms = observation.nanos / 1_000_000,
                    "native family analysis cost"
                );
            }
        }
    }
}

impl Observations {
    pub(super) fn evaluate(
        &mut self,
        families: &[NativeRefutationFamily],
        input: &NativeFamilyInput<'_>,
        coverage: &SourceCoverageWorld,
        values: &mut crate::physical::SchemaValues,
        lists: &mut crate::physical::LogicalListCache,
        ledger: &mut NativeFamilyLedger,
    ) -> gmeow_errors::Result<()> {
        for family in families {
            let observation = self
                .families
                .entry(*family)
                .or_insert_with(|| Observation::new(*family));
            let preparation = observation
                .preparation
                .iter()
                .map(|read| input.completed(read))
                .collect::<Vec<_>>();
            let admissions = coverage
                .admissions
                .iter()
                .filter(|admission| observation.admitted.contains(&admission.family))
                .collect::<Vec<_>>();
            let reusable = observation.current.as_ref().is_some_and(|current| {
                current.rows <= input.store.row_count()
                    && current.preparation == preparation
                    && current.admissions.iter().eq(admissions.iter().copied())
                    && !observation.reads_since(current.rows, input)
            });
            if reusable {
                observation.reused += 1;
            } else {
                // Finish-read publication never gates the raw computation.
                // Constructor/list/admission reads keep the actual frontier.
                let raw = input.defer_publication_completion();
                let started = crate::timing::Instant::now();
                super::evaluate(&[*family], &raw, values, lists, ledger)?;
                observation.evaluated += 1;
                observation.nanos += started.elapsed().as_nanos();
                if ledger.work.exhausted
                    && let Some(previous) = &observation.current
                {
                    retain_supported_conclusions(previous, &admissions, input, ledger)?;
                }
                observation.current = Some(Current {
                    rows: input.store.row_count(),
                    preparation,
                    admissions: admissions.into_iter().cloned().collect(),
                    outcomes: ledger
                        .outcomes
                        .iter()
                        .filter(|outcome| outcome.family == *family)
                        .cloned()
                        .collect(),
                });
            }
            let current = observation
                .current
                .as_mut()
                .expect("observed native family");
            current.rows = input.store.row_count();
            ledger.outcomes.retain(|outcome| outcome.family != *family);
            for raw in &current.outcomes {
                let mut outcome = raw.clone();
                observe_completion(&mut outcome, input)?;
                ledger.outcomes.push(outcome);
            }
        }
        ledger.validate()
    }

    /// Reobserve only computations that actually ran; publication cannot create
    /// a new obligation, consume analysis work or introduce a positive head.
    pub(super) fn refresh(
        &self,
        input: &NativeFamilyInput<'_>,
        ledger: &mut NativeFamilyLedger,
    ) -> gmeow_errors::Result<()> {
        self.reobserve(input, ledger, None)
    }

    /// A real cut can follow a committed delta without another scheduled gather.
    /// Retain its attained evidence without certifying the unexamined suffix.
    pub(super) fn finish(
        &self,
        input: &NativeFamilyInput<'_>,
        ledger: &mut NativeFamilyLedger,
        terminal: &NativeClosureStatus,
    ) -> gmeow_errors::Result<()> {
        self.reobserve(input, ledger, Some(terminal))
    }

    fn reobserve(
        &self,
        input: &NativeFamilyInput<'_>,
        ledger: &mut NativeFamilyLedger,
        terminal: Option<&NativeClosureStatus>,
    ) -> gmeow_errors::Result<()> {
        for (family, observation) in &self.families {
            let Some(current) = &observation.current else {
                continue;
            };
            if current.rows > input.store.row_count() {
                return Err(super::super::seminaive_err(
                    "family publication moved behind its computed prefix",
                ));
            }
            let dirty = observation.reads_since(current.rows, input);
            if dirty && !matches!(terminal, Some(NativeClosureStatus::Exhausted)) {
                return Err(super::super::seminaive_err(
                    "family publication found an unevaluated committed input",
                ));
            }
            ledger.outcomes.retain(|outcome| outcome.family != *family);
            for raw in &current.outcomes {
                let mut outcome = raw.clone();
                if dirty {
                    if matches!(
                        outcome.completion,
                        NativeFamilyCompletion::Complete
                            | NativeFamilyCompletion::NotEngaged
                            | NativeFamilyCompletion::Awaiting { .. }
                    ) {
                        outcome.completion = NativeFamilyCompletion::Exhausted;
                    }
                } else {
                    observe_completion(&mut outcome, input)?;
                }
                ledger.outcomes.push(outcome);
            }
        }
        ledger.validate()
    }
}

/// A cut can stop before revisiting an older positive clash. Its committed
/// support remains valid in this append-only world; absence and model status do
/// not. Keep only positive conclusions, under the new analysis's actual status.
fn retain_supported_conclusions(
    previous: &Current,
    admissions: &[&NativeConstructAdmission],
    input: &NativeFamilyInput<'_>,
    ledger: &mut NativeFamilyLedger,
) -> gmeow_errors::Result<()> {
    if previous
        .outcomes
        .iter()
        .all(|outcome| outcome.conclusions.is_empty())
    {
        return Ok(());
    }
    if previous.rows > input.store.row_count()
        || ledger.world != input.world()
        || ledger.graph.as_ref() != input.graph()
        || &ledger.input_contract != input.input_contract()
    {
        return Err(super::super::seminaive_err(
            "retained family conclusions changed their native execution scope",
        ));
    }
    // Positive constructor conclusions require already completed definitions.
    // New owners are allowed; changing an admitted owner violates the prepared
    // grammar frontier and cannot lend its old semantic interpretation.
    if previous.admissions.iter().any(|prior| {
        prior.completion == NativeFamilyCompletion::Complete && !admissions.contains(&prior)
    }) {
        return Err(super::super::seminaive_err(
            "retained family conclusion lost its completed source admission",
        ));
    }
    let proofs = ledger
        .proofs
        .iter()
        .map(|proof| (proof.id, &proof.statement))
        .collect::<BTreeMap<_, _>>();
    for prior in &previous.outcomes {
        for conclusion in &prior.conclusions {
            if conclusion.support.is_empty()
                || conclusion
                    .support
                    .iter()
                    .chain(conclusion.committed.iter())
                    .any(|id| {
                        proofs.get(id).is_none_or(|statement| {
                            !input.store.contains_key(&(
                                statement.subject.clone(),
                                statement.predicate.clone(),
                                statement.object.clone(),
                            ))
                        })
                    })
            {
                return Err(super::super::seminaive_err(
                    "retained family conclusion lost its exact committed support",
                ));
            }
            let index = match ledger.outcomes.iter().position(|outcome| {
                outcome.family == prior.family && outcome.obligation == prior.obligation
            }) {
                Some(index) => index,
                None => {
                    let mut outcome =
                        NativeFamilyOutcome::new(prior.family, prior.obligation.clone());
                    outcome.completion = NativeFamilyCompletion::Exhausted;
                    ledger.outcomes.push(outcome);
                    ledger.outcomes.len() - 1
                }
            };
            let current = &mut ledger.outcomes[index].conclusions;
            if let Some(existing) = current.iter_mut().find(|existing| {
                existing.subject == conclusion.subject
                    && existing.rule == conclusion.rule
                    && existing.support == conclusion.support
            }) {
                if existing.committed.is_none() {
                    existing.committed = conclusion.committed;
                }
            } else {
                current.push(conclusion.clone());
            }
        }
    }
    Ok(())
}

fn observe_completion(
    outcome: &mut NativeFamilyOutcome,
    input: &NativeFamilyInput<'_>,
) -> gmeow_errors::Result<()> {
    let mut pending = match &outcome.completion {
        NativeFamilyCompletion::Complete | NativeFamilyCompletion::NotEngaged => Vec::new(),
        NativeFamilyCompletion::Awaiting { reads } => {
            // Such reads affected the computation itself. Their completion must
            // invalidate the observation, never silently certify skipped work.
            if reads.iter().any(|read| input.completed(read)) {
                return Err(super::super::seminaive_err(
                    "cached family preparation changed outside its declared reads",
                ));
            }
            reads.clone()
        }
        _ => return Ok(()),
    };
    pending.extend(
        outcome
            .publication_reads
            .iter()
            .filter(|read| !input.completed(read))
            .cloned(),
    );
    if !pending.is_empty() {
        pending.sort();
        pending.dedup();
        outcome.completion = NativeFamilyCompletion::Awaiting { reads: pending };
    }
    Ok(())
}

#[cfg(test)]
mod tests;
