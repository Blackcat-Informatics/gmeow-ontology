// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Test support: a documentation SELECT collected into flat lexical rows.

use std::collections::BTreeMap;

use crate::McpView;

impl McpView {
    /// Every row of a documentation SELECT as flat lexical maps, for assertions that compare a
    /// whole result.
    pub(crate) fn docs_select_rows(
        &self,
        sparql: &str,
    ) -> gmeow_errors::Result<Vec<BTreeMap<String, String>>> {
        let mut rows = Vec::new();
        self.docs_select_each(sparql, |row| {
            rows.push(row.clone());
            Ok(())
        })?;
        Ok(rows)
    }
}
