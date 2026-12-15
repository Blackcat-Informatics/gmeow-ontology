// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Memory preferences over the dependency-ready, resource-eligible frontier.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::bundle::PipelineHandle;
use crate::graph::StageGraph;
use crate::memory_record::ProductFootprint;
use crate::node::{Stage, StageProduct};

use super::PayloadReaders;

/// The admission estimate covers work in progress. The separately authored
/// product budget is advisory and remains a publication check.
pub(super) fn working_set(stage: &dyn Stage) -> gmeow_action_cache::capacity::WorkingSet {
    use gmeow_action_cache::capacity::WorkingSet;

    if stage
        .resources()
        .iter()
        .any(|iri| iri == crate::node::SERIALIZATION_BUFFER_RESOURCE)
    {
        WorkingSet::Materialization
    } else if !stage.carrier_consumes().is_empty()
        || stage
            .capabilities()
            .iter()
            .any(|iri| iri == crate::node::SOURCE_ORIGIN)
        || stage.id() == crate::stages::parse_sources::STAGE_ID
    {
        WorkingSet::Dataset
    } else {
        WorkingSet::Small
    }
}

#[derive(Default)]
pub(crate) enum ReadyOrder {
    StageId,
    Calibrate,
    #[default]
    Memory,
}

impl ReadyOrder {
    /// Select the order named by `GMEOW_PIPELINE_READY_ORDER`: `memory` (the default),
    /// `stage-id` or `calibrate`.
    pub(crate) fn from_environment() -> gmeow_errors::Result<Self> {
        match std::env::var_os("GMEOW_PIPELINE_READY_ORDER").as_deref() {
            None => Ok(Self::default()),
            Some(mode) if mode == "memory" => Ok(Self::Memory),
            Some(mode) if mode == "stage-id" => Ok(Self::StageId),
            Some(mode) if mode == "calibrate" => Ok(Self::Calibrate),
            Some(mode) => Err(invalid_order(format!("unknown ready order {mode:?}"))),
        }
    }

    /// Calibration isolates one stage without reducing its Rayon pool.
    pub(crate) const fn stage_limit(&self, jobs: usize) -> usize {
        match self {
            Self::Calibrate => 1,
            Self::StageId | Self::Memory => jobs,
        }
    }
}

fn invalid_order(message: impl Into<String>) -> gmeow_errors::Diag {
    gmeow_errors::Diag::of_kind(crate::error::InvalidDag {
        message: message.into(),
    })
}

pub(super) fn critical_depth(
    graph: &StageGraph,
    dependents: &BTreeMap<String, BTreeSet<String>>,
) -> BTreeMap<String, usize> {
    let mut depths = BTreeMap::new();
    for level in graph.levels.iter().rev() {
        for id in level {
            let height = dependents
                .get(id)
                .into_iter()
                .flatten()
                .map(|consumer| depths[consumer])
                .max()
                .unwrap_or(0);
            depths.insert(id.clone(), height + 1);
        }
    }
    depths
}

pub(super) struct LiveReads<'a> {
    pub(super) products: &'a BTreeMap<String, StageProduct>,
    pub(super) dataset_bytes: &'a BTreeMap<String, u64>,
    pub(super) carrier_readers: &'a BTreeMap<String, usize>,
    pub(super) payload_readers: Option<&'a BTreeMap<String, PayloadReaders>>,
    pub(super) artifact_views: &'a BTreeMap<String, usize>,
    pub(super) retained: &'a BTreeSet<String>,
}

impl LiveReads<'_> {
    fn released_payload_bytes(&self, stage: &dyn Stage) -> u64 {
        let dead = |id: &str| {
            stage
                .carrier_consumes()
                .iter()
                .any(|producer| producer == id)
                && self.carrier_readers.get(id) == Some(&1)
                && self.artifact_views.get(id).copied().unwrap_or(0) == 0
                && !self.retained.contains(id)
        };
        let completing_reads = self.payload_readers.map(|_| stage.reads());
        let mut credited = BTreeSet::new();
        let mut bytes = 0_u64;
        for id in stage.carrier_consumes() {
            let Some(product) = self.products.get(id) else {
                continue;
            };
            if self.retained.contains(id) {
                continue;
            }
            let carrier_dead = dead(id);
            let bundle = product.raw_bundle();
            if Arc::strong_count(bundle) == 1 && (carrier_dead || Arc::weak_count(bundle) == 0) {
                let readers = self.payload_readers.and_then(|readers| readers.get(id));
                let completed = completing_reads.as_ref().and_then(|reads| reads.get(id));
                for (key, entry) in bundle.handles() {
                    if !carrier_dead && readers.is_none_or(|r| r.keeps_handle_after(key, completed))
                    {
                        continue;
                    }
                    if let PipelineHandle::SourceCatalog(catalog) = &entry.payload {
                        let aggregate = catalog.materialized();
                        if Arc::strong_count(catalog) == 1 && Arc::strong_count(aggregate) == 1 {
                            // The receipt graph omits the independently owned source aggregate.
                            bytes = bytes.saturating_add(
                                u64::try_from(aggregate.rdf_payload_bytes()).unwrap_or(u64::MAX),
                            );
                        }
                    }
                }
            }
            if !carrier_dead {
                continue;
            }
            let dataset = bundle.dataset();
            if !credited.insert(std::ptr::from_ref(dataset)) {
                continue;
            }
            let still_live = self.products.iter().any(|(other, product)| {
                !product.carrier_released
                    && std::ptr::eq(dataset, product.raw_bundle().dataset())
                    && !dead(other)
            });
            if !still_live {
                bytes = bytes.saturating_add(self.dataset_bytes.get(id).copied().unwrap_or(0));
            }
        }
        bytes
    }

    pub(super) fn priority(
        &self,
        stage: &dyn Stage,
        terminal_only: bool,
        depth: usize,
    ) -> (i128, bool, Reverse<usize>) {
        // Inputs coexist with the stage work and its publication. Credit a
        // release only when comparing the frontier after completion.
        (
            -i128::from(self.released_payload_bytes(stage)),
            terminal_only,
            Reverse(depth),
        )
    }
}

/// Report a completed stage whose product holds more than its authored bound.
///
/// The observed figure is the stage's retained product ([`ProductFootprint::retained_bytes`]),
/// the only memory figure attributable to one stage while others run: process RSS and the
/// allocator totals cover every concurrent stage. A stage without an authored bound reports
/// nothing. The margin is the bytes above the bound. The diagnostic is advisory and does
/// not stop the run.
#[must_use]
pub(super) fn memory_overrun(
    stage: &str,
    budget: Option<u64>,
    footprint: &ProductFootprint,
) -> Option<gmeow_errors::Diag> {
    let declared_bytes = budget?;
    let observed_bytes = footprint.retained_bytes();
    let margin_bytes = observed_bytes
        .checked_sub(declared_bytes)
        .filter(|m| *m > 0)?;
    Some(gmeow_errors::Diag::of_kind(
        crate::error::StageMemoryOverrun {
            stage: stage.to_owned(),
            observed_bytes,
            declared_bytes,
            margin_bytes,
        },
    ))
}
