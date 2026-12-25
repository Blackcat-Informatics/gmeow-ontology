// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Required source statistics over the same admission that drives target emission.

use std::collections::{BTreeMap, BTreeSet};

use gmeow_logic_compile::ingest::DslView;
use gmeow_logic_compile::projections::correspondence::CorrespondenceProgram;
use gmeow_logic_compile::projections::correspondence_frontend::CorrespondenceAnalysis;
use purrdf_lex::json::{self, record::ToJson};

use crate::catalog_families::{CatalogFamily, family_for_target, native_kernel::OriginalMapping};

#[derive(Default)]
pub(super) struct GroundingInventory {
    declarations_by_file: BTreeMap<String, usize>,
    correspondences: usize,
    distinct_targets: usize,
    by_family: BTreeMap<String, BTreeMap<String, usize>>,
    forward_bindings: usize,
}

::purrdf_lex::json_record!(impl ToJson for GroundingInventory {
    "declarations_by_file" => declarations_by_file,
    "correspondences" => correspondences,
    "distinct_targets" => distinct_targets,
    "by_family" => by_family,
    "forward_bindings" => forward_bindings,
});

impl GroundingInventory {
    pub(super) fn collect(
        originals: &[OriginalMapping],
        program: &CorrespondenceProgram,
        families: &[CatalogFamily],
    ) -> gmeow_errors::Result<Self> {
        let mut inventory = Self::default();
        for original in originals {
            let (path, count) = original.grounding_declarations();
            if count > 0 {
                *inventory
                    .declarations_by_file
                    .entry(path.to_owned())
                    .or_default() += count;
            }
        }
        let mut targets = BTreeSet::new();
        let bindings: BTreeSet<_> = program
            .projection_bindings
            .iter()
            .filter(|binding| binding.lowering_residue.is_empty())
            .map(|binding| &binding.correspondence)
            .collect();
        // Resolve every grounding target before counting, so an unregistered catalog fails
        // with the complete list rather than at its first occurrence.
        let grounding_targets: Vec<(&str, &str)> = program
            .correspondences
            .iter()
            .filter(|cell| cell.grounding)
            .filter_map(|cell| {
                cell.target_endpoint
                    .as_deref()
                    .map(|target| (cell.iri.as_str(), target))
            })
            .collect();
        crate::catalog_families::check_target_catalogs(
            families,
            grounding_targets,
            "grounding inventory",
        )?;
        for cell in program.correspondences.iter().filter(|cell| cell.grounding) {
            let (Some(target), Some(preservation)) = (&cell.target_endpoint, cell.preservation)
            else {
                return Err(crate::error::parse_diag(format!(
                    "grounding inventory requires a target and preservation for <{}>",
                    cell.iri
                )));
            };
            let family = family_for_target(families, &cell.iri, target, "grounding inventory")?;
            *inventory
                .by_family
                .entry(family.name.clone())
                .or_default()
                .entry(preservation.as_str().to_owned())
                .or_default() += 1;
            inventory.correspondences += 1;
            inventory.forward_bindings += usize::from(bindings.contains(&cell.iri));
            targets.insert(target);
        }
        inventory.distinct_targets = targets.len();
        Ok(inventory)
    }
}

struct Statistics {
    cells_by_set: BTreeMap<String, usize>,
    equivalences: usize,
    functions: usize,
    grounding: GroundingInventory,
    mapping_sets: usize,
    projections: usize,
}

::purrdf_lex::json_record!(impl ToJson for Statistics {
    "cells_by_set" => cells_by_set,
    "equivalences" => equivalences,
    "functions" => functions,
    "grounding" => grounding,
    "mapping_sets" => mapping_sets,
    "projections" => projections,
});

/// Render complete statistics with stable order, one-space indentation and a final newline.
///
/// # Errors
/// Refuses a mapping set without its required `sssomFile` literal.
pub(super) fn emit(
    view: &DslView,
    analysis: &CorrespondenceAnalysis,
    vocab: &purrdf::slice::SliceVocab,
    grounding: GroundingInventory,
) -> gmeow_errors::Result<String> {
    let error = |message: String| {
        gmeow_errors::Diag::of_kind(crate::error::StageFailed {
            cause: None,
            stage: "stage-mappings".to_owned(),
            message: format!("DSL statistics: {message}"),
        })
    };
    let mut cells_by_set = BTreeMap::new();
    for cell in analysis.alignment_cells() {
        *cells_by_set.entry(cell.sssom_file.clone()).or_insert(0) += 1;
    }
    let mut files = BTreeSet::new();
    for set in view.subjects_of_type(&vocab.mapping_set()) {
        let file = view
            .object_literal(&set, &vocab.sssom_file())
            .ok_or_else(|| error(format!("mapping set <{set}> has no sssomFile")))?;
        files.insert(file);
    }
    let statistics = Statistics {
        grounding,
        cells_by_set,
        equivalences: analysis.alignment_cells().len(),
        functions: view.subjects_of_type(&vocab.projection_function()).len(),
        mapping_sets: files.len(),
        projections: analysis.projection_cells().len(),
    };
    let mut output = json::write(
        &statistics.to_json(),
        json::Format {
            indent: Some(" "),
            ..json::Format::COMPACT
        },
    );
    output.push('\n');
    Ok(output)
}

#[path = "statistics.tests.rs"]
#[cfg(test)]
mod tests;
