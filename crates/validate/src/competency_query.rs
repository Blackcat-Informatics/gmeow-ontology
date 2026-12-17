// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The repository-relative roots a competency query may name, and the path test
//! that holds a declared query file inside them. Pure string logic, compiled on
//! every target: the browser documentation model checks declared query paths too.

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
