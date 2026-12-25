// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only
//! Repository-relative roots and the path rule for external competency queries.
//!
//! Pure string logic with no filesystem access, so it compiles for every target. The
//! native-only coverage registry re-exports these items, and the documentation model
//! compiles for `wasm32` against them directly.

/// Repository-relative roots for external competency queries. The documentation
/// fixture hashes these roots so a change to a declared query invalidates it.
pub const COMPETENCY_QUERY_ROOTS: &[&str] = &["queries/", "slices/"];

/// Whether a competency query names a repository-relative path under a
/// documentation input root, with no parent-directory component.
#[must_use]
pub fn is_competency_query_path(path: &str) -> bool {
    !path.starts_with(['/', '\\'])
        && !path.split(['/', '\\']).any(|component| component == "..")
        && COMPETENCY_QUERY_ROOTS
            .iter()
            .any(|root| path.starts_with(root))
}
