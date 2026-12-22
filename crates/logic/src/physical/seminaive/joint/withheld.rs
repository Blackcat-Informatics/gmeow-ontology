// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Per-world withholding of completed reads in one joint native run.
//!
//! A world is withheld when its own stratum concludes with a blocking obstruction or a
//! blocked property admission, or when it reads a withheld world through a cross-world
//! producer effect, transitively. A withheld world stops advancing: it completes no further
//! stratum and its final observations see a blocked terminal. A world with no reader path to
//! a withheld world is decided independently of it. Reader chains arise: a contextual effect
//! owned by the reasoning graph reads a graph that holds a modal frame, and that frame reads
//! every source world, so a source world's obstruction reaches the reasoning graph through
//! two edges.

use std::collections::{BTreeMap, BTreeSet};

use crate::physical::effects::WorldProducerEffect;
use crate::reason::refute::native::{NativeClosureStatus, NativeRead};

/// The withheld worlds of one joint run, each with the reads that withhold it.
pub(super) struct Withheld {
    /// Reversed reader edges: a read world to every other world whose effects read it.
    readers: BTreeMap<String, BTreeSet<String>>,
    /// Each withheld world with every read that withholds it.
    worlds: BTreeMap<String, BTreeSet<NativeRead>>,
}

impl Withheld {
    /// Derives the reader relation from the admitted producer effects: an effect owned by
    /// `W` with a read world `R != W` means `W` reads `R`.
    #[must_use]
    pub(super) fn new(effects: &[WorldProducerEffect]) -> Self {
        let mut readers = BTreeMap::<String, BTreeSet<String>>::new();
        for effect in effects {
            for read in effect
                .read_worlds
                .iter()
                .filter(|read| **read != effect.owner)
            {
                readers
                    .entry(read.clone())
                    .or_default()
                    .insert(effect.owner.clone());
            }
        }
        Self {
            readers,
            worlds: BTreeMap::new(),
        }
    }

    #[must_use]
    pub(super) fn contains(&self, world: &str) -> bool {
        self.worlds.contains_key(world)
    }

    #[must_use]
    pub(super) fn is_empty(&self) -> bool {
        self.worlds.is_empty()
    }

    /// Withholds every world whose concluded stratum retained blocked reads, then every
    /// world with a reader path to one. A reader is withheld by the reads of each world it
    /// waits on.
    pub(super) fn withhold(&mut self, blocked: BTreeMap<String, Vec<NativeRead>>) {
        let mut pending = Vec::new();
        for (world, reads) in blocked {
            if reads.is_empty() {
                continue;
            }
            self.worlds.entry(world.clone()).or_default().extend(reads);
            pending.push(world);
        }
        while let Some(world) = pending.pop() {
            let reads = self.worlds.get(&world).cloned().unwrap_or_default();
            for reader in self.readers.get(&world).into_iter().flatten() {
                let withheld = self.worlds.entry(reader.clone()).or_default();
                let before = withheld.len();
                withheld.extend(reads.iter().cloned());
                if withheld.len() != before {
                    pending.push(reader.clone());
                }
            }
        }
    }

    /// The terminal `world` observes: blocked by its withholding reads when withheld, and
    /// otherwise the run's own terminal.
    #[must_use]
    pub(super) fn terminal(&self, world: &str, run: &NativeClosureStatus) -> NativeClosureStatus {
        match self.worlds.get(world) {
            Some(reads) => NativeClosureStatus::Blocked {
                reads: reads.iter().cloned().collect(),
            },
            None => run.clone(),
        }
    }

    /// Every read that withholds some world of the run.
    #[must_use]
    pub(super) fn reads(&self) -> Vec<NativeRead> {
        self.worlds
            .values()
            .flatten()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}
