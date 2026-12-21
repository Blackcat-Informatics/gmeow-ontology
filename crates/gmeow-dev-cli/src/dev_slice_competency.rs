// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `gmeow-dev slice-competency` — run one slice's competency questions, read-only.
//!
//! The repository producer runs every slice spec at once and gives no way to ask for
//! one. This command runs the questions of a single `tests/competency.ttl`, so a slice's
//! competency verdict is available without the whole-repository run. It writes nothing.

use std::path::Path;

use gmeow_dev_support::dev_common::{fail, project_root};

/// Run every competency question in `path`, a spec inside the selected checkout, and
/// print how many passed. Exits non-zero, naming every failing question, when any of
/// them fails or the spec does not load.
pub fn slice_competency(path: &Path) -> i32 {
    match gmeow_slicetest::exec::check_competency_file(&project_root(), path) {
        Ok(count) => {
            println!("{}: {count} competency questions passed", path.display());
            0
        }
        Err(error) => fail(format!(
            "competency questions failed for {}: {error:#}",
            path.display()
        )),
    }
}
