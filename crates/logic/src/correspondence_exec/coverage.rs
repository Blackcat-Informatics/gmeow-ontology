// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Bind selected meta-level programs to the compiler's actual source inventory.
//! A selected operation never implies completion of the object-level theory.

use super::{exec_error, stable_digest::StableDigest};
use crate::reason::{NativeSourceAdmission, NativeSourceDisposition};
use gmeow_logic_compile::frontend::{OwnerDisposition, OwnerFamily, Severity};
use gmeow_logic_compile::source_inventory::{SourceInventory, SourceObligationOrigin};
use purrdf_lex::json::{Object, Value, record::ToJson};
use std::collections::BTreeMap;

/// Return the source accounts for the exact compilation selected by a meta-level
/// operation. Keep unsupported object-level routes visible by reason and identity.
///
/// # Errors
/// Refuses compiler errors, invalid source selection, missing owner records
/// and excluded correspondence or transaction definitions.
pub fn inspect(inventory: &SourceInventory<'_>) -> gmeow_errors::Result<Value> {
    let theory = inventory.theory();
    if let Some(error) = theory
        .diagnostics()
        .iter()
        .find(|d| d.severity == Severity::Error)
    {
        return Err(exec_error(format!(
            "source compilation {}: {}",
            error.code, error.message
        )));
    }
    if let Some(issue) = inventory.selection_issues().first() {
        return Err(exec_error(format!(
            "source selection {}: {}",
            issue.code, issue.reason
        )));
    }
    let native = NativeSourceAdmission::inspect(inventory)?;
    let mut selected = BTreeMap::new();
    let mut excluded = BTreeMap::<&str, (usize, StableDigest)>::new();
    for (unit, disposition) in native.source_dispositions() {
        if let SourceObligationOrigin::Owner(ordinal) = unit.origin() {
            let owner = &theory.owner_lowerings()[ordinal];
            if matches!(
                owner.family,
                OwnerFamily::Correspondence
                    | OwnerFamily::CorrespondenceComposition
                    | OwnerFamily::TransactionProgram
            ) {
                let OwnerDisposition::Emitted { index } = owner.disposition else {
                    return Err(exec_error(format!(
                        "excluded {:?} at {}",
                        owner.family,
                        unit.anchor()
                    )));
                };
                let program = theory.program();
                let iri = match owner.family {
                    OwnerFamily::Correspondence if !owner.record_support.is_empty() => {
                        program.correspondences.get(index).map(|cell| &cell.iri)
                    }
                    OwnerFamily::CorrespondenceComposition => program
                        .correspondence_compositions
                        .get(index)
                        .map(|chain| &chain.iri),
                    OwnerFamily::TransactionProgram => {
                        program.transaction_programs.get(index).map(|leg| &leg.iri)
                    }
                    _ => None,
                }
                .ok_or_else(|| exec_error(format!("missing lowered owner at {}", unit.anchor())))?;
                selected.insert(unit.identity().as_str().to_owned(), iri.clone());
                continue;
            }
        }
        let reason = match disposition {
            NativeSourceDisposition::Blocked { code, .. }
            | NativeSourceDisposition::Malformed { code, .. } => *code,
            NativeSourceDisposition::OutsideRequestedTheory { .. } => "OUTSIDE_REQUESTED_THEORY",
            NativeSourceDisposition::OutsideSelection { .. } => "OUTSIDE_SELECTION",
            _ => continue,
        };
        let (count, identities) = excluded
            .entry(reason)
            .or_insert_with(|| (0, StableDigest::new("gmeow-nonselected-obligations-v1")));
        *count += 1;
        identities.text("unit", unit.identity().as_str());
    }
    let exclusions: BTreeMap<_, _> = excluded
        .into_iter()
        .map(|(reason, (count, digest))| {
            (
                reason.to_owned(),
                Object::new()
                    .with("count", count.to_json())
                    .with("identities", digest.finish()),
            )
        })
        .collect();
    Ok(Object::new()
        .with("source", inventory.source_digest())
        .with("canonical_program", inventory.program_digest())
        .with("compiler_trace", inventory.compiler_trace_digest())
        .with("selection", inventory.selection_digest())
        .with("units", native.units().to_json())
        .with("selected_owners", selected.to_json())
        .with("other_source_boundaries", exclusions.to_json())
        .into())
}
