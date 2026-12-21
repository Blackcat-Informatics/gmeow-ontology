// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The single Rust-side authority for each exit stage's COMMITTED outputs: the
//! `generated/` paths the stage writes as the one producer of that path.
//!
//! [`Stage::produces_committed_outputs`](crate::node::Stage::produces_committed_outputs)
//! reads this table by stage id, as [`crate::stages::attach`] does for the attach
//! declarations. The slice `module.ttl` mirrors each entry with
//! `gmeow:producesCommittedOutput` triples, and [`crate::bind`] refuses a stage whose
//! implementation and description disagree (Rust/RDF agreement, HARD-fail on mismatch).
//!
//! Each path has exactly one owning stage across the pipeline; the loader checks that
//! on the RDF side before binding. Entries list the stage's full set of committed paths,
//! sorted and deduplicated, and a stage absent from the table produces no committed
//! output.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use crate::stages::json_schema::{
    CARD_SCHEMA_PATH, FINDING_SCHEMA_PATH, JSON_SCHEMA_PATH, OPENAPI_PATH,
};

/// The committed output paths table, keyed by stage id.
static COMMITTED_TABLE: LazyLock<BTreeMap<&'static str, Vec<String>>> = LazyLock::new(build_table);

/// The committed `generated/` paths `stage_id` produces, sorted (empty for a stage
/// that produces no committed output).
pub(crate) fn outputs(stage_id: &str) -> &'static [String] {
    COMMITTED_TABLE
        .get(stage_id)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn entry(t: &mut BTreeMap<&'static str, Vec<String>>, id: &'static str, paths: &[&str]) {
    let mut p: Vec<String> = paths.iter().map(|s| (*s).to_string()).collect();
    p.sort();
    p.dedup();
    t.insert(id, p);
}

fn build_table() -> BTreeMap<&'static str, Vec<String>> {
    let mut t = BTreeMap::new();

    entry(
        &mut t,
        "stage-export-json-schema",
        &[
            JSON_SCHEMA_PATH,
            OPENAPI_PATH,
            CARD_SCHEMA_PATH,
            FINDING_SCHEMA_PATH,
        ],
    );

    t
}
