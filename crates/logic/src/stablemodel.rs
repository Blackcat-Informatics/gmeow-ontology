// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Native stable-model / answer-set evaluator.
//!
//! Stable models are enumerated directly on top of the reduct least model in
//! [`crate::rule_ir`]. Per
//! world:
//!
//! 1. **Candidate universe.**  `H = lmr(reference = ∅).store` — the least model of
//!    the program with every NAF literal treated as *absent* (so every rule fires
//!    maximally positively).  `H` upper-bounds every stable model's atom set.  The
//!    candidate atoms are `H \ EDB` (the EDB is forced into every model).
//! 2. **Enumeration.**  For each subset `S ⊆ (H \ EDB)` in canonical bitmask order
//!    over atoms sorted by key, form `M = EDB ∪ S` and keep it iff
//!    `lmr(reference = M).store` has the same key set as `M` — the
//!    Gelfond-Lifschitz stability condition.
//! 3. **Canonical order.**  Each model's atoms are sorted by key; the model list is
//!    sorted by its sorted key vector.
//!
//! [`IncrementalStableModelSession`] emits the asserted EDB plus the *cautious* (skeptical)
//! consequences — the intersection of all stable models minus the EDB.  For the
//! Phase-A corpus case (`inSet`/`outSet` even-loop choice) the two stable models
//! `{candidate, inSet}` and `{candidate, outSet}` intersect to EMPTY (modulo EDB),
//! so only the asserted `candidate(x,x)` quad is emitted.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::physical::IncrementalGroundProgram;
use crate::rule_ir::{
    DerivedRow, EvalRule, Fact, FactKey, FactStore, echo_asserted, least_model_of_reduct,
};

/// Wrap a reasoning-driver condition message as a typed diagnostic on the shared
/// substrate, preserving the authored text verbatim.
fn reason_err(detail: String) -> gmeow_errors::Diag {
    gmeow_errors::Diag::of_kind(crate::error::Reason { detail })
}

/// One stable model: its atoms in canonical (key-sorted) order.
#[derive(Debug, Clone)]
pub(crate) struct StableModel {
    /// The model's atoms, sorted by key.
    pub(crate) atoms: Vec<Fact>,
}

/// Cautious stable-model facade over a ground program.  Solving is the from-scratch
/// enumeration.
#[derive(Debug, Clone)]
pub(crate) struct IncrementalStableModelSession {
    ground: IncrementalGroundProgram,
    rows: Arc<[DerivedRow]>,
}

impl IncrementalStableModelSession {
    /// Build the initial ground program and solve it once from scratch.
    pub(crate) fn new(
        contract_hash: impl Into<String>,
        world: impl Into<String>,
        edb: impl IntoIterator<Item = Fact>,
        rules: &[EvalRule],
    ) -> gmeow_errors::Result<Self> {
        let world = world.into();
        let ground = IncrementalGroundProgram::new(contract_hash, edb, rules)?;
        let snapshot = ground.snapshot();
        let rows = Arc::from(cautious_ground_slice(
            &world,
            &snapshot.edb,
            &snapshot.rules,
        )?);
        Ok(Self { ground, rows })
    }

    /// Current cached cautious rows.
    pub(crate) fn rows(&self) -> &[DerivedRow] {
        &self.rows
    }

    /// Active fully-ground rules in the current solver slice.
    pub(crate) fn active_ground_rule_count(&self) -> usize {
        self.ground.active_ground_rule_count()
    }
}

/// Deliberately from-scratch stable-model enumeration over one complete solver
/// slice. `rules` may be the source program or its maintained fully-ground form.
fn stable_models_for_slice(
    edb_facts: &[Fact],
    rules: &[EvalRule],
) -> gmeow_errors::Result<Vec<StableModel>> {
    let mut edb = FactStore::new();
    for f in edb_facts {
        edb.insert(f.clone());
    }
    let edb_keys: BTreeSet<_> = edb.key_set().into_iter().collect();

    // Candidate universe H = least model treating every NAF atom as absent.
    let empty = FactStore::new();
    let h = least_model_of_reduct(&edb, rules, &empty)?.store;

    // Candidate atoms = H \ EDB, sorted by key for canonical bitmask order.
    let mut candidates: Vec<Fact> = h
        .facts()
        .iter()
        .filter(|f| !edb_keys.contains(&f.key()))
        .cloned()
        .collect();
    candidates.sort_by_key(Fact::key);

    // Exhaustive guess-and-check is O(2^n) reduct evaluations — each subset of the
    // candidate universe is tested for Gelfond-Lifschitz stability. The hard ceiling
    // bounds that blow-up: 2^20 ≈ 1M reducts is the practical limit for gmeow-logic
    // v1 (the conformance corpus has 2 candidate atoms). Above it we hard-fail rather
    // than hang — a smarter grounder/ASP solver is the path to lifting this bound.
    const MAX_CANDIDATE_ATOMS: usize = 20;
    let n = candidates.len();
    if n > MAX_CANDIDATE_ATOMS {
        return Err(reason_err(format!(
            "stablemodel: candidate universe too large ({n} atoms > {MAX_CANDIDATE_ATOMS}) \
             for exhaustive enumeration in gmeow-logic v1 (2^{n} reduct evaluations)"
        )));
    }

    let mut models: Vec<StableModel> = Vec::new();
    for mask in 0u64..(1u64 << n) {
        // Build candidate model M = EDB ∪ subset(mask).
        let mut m = FactStore::new();
        for f in edb_facts {
            m.insert(f.clone());
        }
        for (i, cand) in candidates.iter().enumerate() {
            if mask & (1u64 << i) != 0 {
                m.insert(cand.clone());
            }
        }
        let m_keys = m.key_set();

        // Stability: the reduct's least model w.r.t. M must equal M.
        let reduct = least_model_of_reduct(&edb, rules, &m)?.store;
        if reduct.key_set() == m_keys {
            let mut atoms: Vec<Fact> = m.facts().to_vec();
            atoms.sort_by_key(Fact::key);
            models.push(StableModel { atoms });
        }
    }

    // Canonical model order: by the sorted vector of atom keys.
    models.sort_by_key(model_key_vec);
    Ok(models)
}

/// The canonical sort key of a model: the sorted vector of its atom keys.
fn model_key_vec(m: &StableModel) -> Vec<FactKey> {
    m.atoms.iter().map(Fact::key).collect()
}

/// Cautious materialization over one complete solver slice.
fn cautious_ground_slice(
    world: &str,
    edb_facts: &[Fact],
    rules: &[EvalRule],
) -> gmeow_errors::Result<Vec<DerivedRow>> {
    let mut out = echo_asserted(world, edb_facts)?;
    let mut edb = FactStore::new();
    for f in edb_facts {
        edb.insert(f.clone());
    }
    let edb_keys: BTreeSet<_> = edb.key_set().into_iter().collect();
    let models = stable_models_for_slice(edb_facts, rules)?;

    // Cautious set = intersection of all models' atom keys, minus the EDB.
    // No models (inconsistent program) → empty cautious set (only asserted).
    let cautious_keys: BTreeSet<FactKey> = match models.first() {
        None => BTreeSet::new(),
        Some(first) => {
            let mut acc: BTreeSet<_> = first.atoms.iter().map(Fact::key).collect();
            for model in &models[1..] {
                let keys: BTreeSet<_> = model.atoms.iter().map(Fact::key).collect();
                acc = acc.intersection(&keys).cloned().collect();
            }
            acc.into_iter()
                .filter(|key| !edb_keys.contains(key))
                .collect()
        }
    };

    if cautious_keys.is_empty() {
        return Ok(out);
    }

    let first = models.first().expect("non-empty checked above");
    let mut first_model = FactStore::new();
    for fact in &first.atoms {
        first_model.insert(fact.clone());
    }

    let mut allowed_reifiers: BTreeSet<String> = BTreeSet::new();
    for fact in edb_facts {
        allowed_reifiers.insert(fact.reifier()?);
    }
    for fact in &first.atoms {
        if cautious_keys.contains(&fact.key()) {
            allowed_reifiers.insert(fact.reifier()?);
        }
    }

    let derivations = least_model_of_reduct(&edb, rules, &first_model)?.derivations;

    for row in derivations {
        let key = (
            row.subject.clone(),
            row.predicate.as_str().to_owned(),
            row.object.clone(),
        );
        if !cautious_keys.contains(&key) {
            continue;
        }
        for source in &row.source_quad_ids {
            if !allowed_reifiers.contains(source) {
                return Err(reason_err(format!(
                    "stablemodel: cautious atom <{}> <{}> {} cites non-cautious \
                     antecedent {source} — unsound provenance (gmeow-logic v1 does not \
                     materialize cautious consequences with non-cautious support)",
                    crate::provenance::term_display(&row.subject),
                    row.predicate.as_str(),
                    crate::provenance::term_display(&row.object)
                )));
            }
        }
        out.push(DerivedRow {
            graph: world.to_owned(),
            ..row
        });
    }
    crate::rule_ir::sort_rows(&mut out);
    Ok(out)
}

#[path = "stablemodel.tests.rs"]
#[cfg(test)]
mod tests;
