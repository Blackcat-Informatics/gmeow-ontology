// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The on-gate driver for the moded-builtin family.
//!
//! The `math` slice ships frozen cases under [`CASES_DIR`]: exact-rational arithmetic,
//! the SI-dimension seven-vector operations and `bilinearSqDist`, each a query program,
//! its input facts and the answer a hand derivation fixed. [`run`] drives every case
//! through the public procedural dispatch surface under `ProceduralPrologProfile` and
//! fails on any drift from the frozen answer, so `reason-verify` exercises the family on
//! a production surface.

use std::path::Path;

use gmeow_conformance::numeric_gold::{GoldCase, check_case};
use gmeow_conformance::observations::numeric_oracle;

/// The slice-owned case directory, relative to the repository root.
pub(crate) const CASES_DIR: &str = "slices/grounding/math/tests/moded-builtins";

/// Run every shipped case and return how many were checked.
///
/// # Errors
///
/// Returns every drift, one line each, when a case fails to load, is malformed, is refused
/// where an answer was expected, or answers differently from its frozen gold; and when no
/// case is shipped, so an absent corpus can never pass.
pub(crate) fn run(root: &Path) -> gmeow_errors::Result<usize> {
    let refuse = |message: String| gmeow_dev_support::error::reasoning(message);
    let dir = root.join(CASES_DIR);
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .map_err(|error| refuse(format!("cannot read {}: {error}", dir.display())))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()
        .map_err(|error| refuse(format!("cannot list {}: {error}", dir.display())))?;
    files.retain(|path| path.extension().is_some_and(|ext| ext == "json"));
    files.sort();
    if files.is_empty() {
        return Err(refuse(format!(
            "no moded-builtin cases under {}; the on-gate driver has nothing to check",
            dir.display()
        )));
    }
    let mut failures = Vec::new();
    for path in &files {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("<unnamed>");
        let bytes = std::fs::read(path)
            .map_err(|error| refuse(format!("cannot read {}: {error}", path.display())))?;
        let case = match GoldCase::parse(&bytes) {
            Ok(case) => case,
            Err(error) => {
                failures.push(format!("{name}: malformed case: {error}"));
                continue;
            }
        };
        match numeric_oracle(&bytes) {
            Ok(outcome) => failures.extend(check_case(name, &case, &outcome)),
            Err(error) => failures.push(format!("{name}: case input refused: {error}")),
        }
    }
    if failures.is_empty() {
        Ok(files.len())
    } else {
        Err(refuse(failures.join("\n  ")))
    }
}

#[cfg(test)]
#[path = "dev_moded_builtins.tests.rs"]
mod tests;
