// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The diagnostics-artifact seam shared by the `gmeow-dev` commands that project a
//! report onto the console and write its `{json,sarif,html}` artifacts.

use std::collections::HashMap;

use gmeow_cli_core::DiagnosticsConfig;
use gmeow_errors::{Report, render};

use crate::dev_common::{fail, note};

/// Read the `GMEOW_DIAGNOSTICS_*` environment variables into a map for
/// [`DiagnosticsConfig::resolve`]. Only variables the config cares about are
/// captured; everything else is ignored.
pub fn diagnostics_env() -> HashMap<String, String> {
    let mut env = HashMap::new();
    for key in [
        "GMEOW_DIAGNOSTICS_CONSOLE",
        "GMEOW_DIAGNOSTICS_ARTIFACTS",
        "GMEOW_DIAGNOSTICS_CATEGORY",
        "GMEOW_DIAGNOSTICS_STEM",
        "GMEOW_DIAGNOSTICS_DIR",
    ] {
        if let Ok(value) = std::env::var(key) {
            env.insert(key.to_owned(), value);
        }
    }
    env
}

/// Write the selected `{json,sarif,html}` artifacts for a report under the
/// resolved directory. Product artifacts → filesystem; the "wrote" lines → stdout.
pub fn write_artifacts(report: &Report, config: &DiagnosticsConfig) -> Result<(), i32> {
    if config.artifacts.is_empty() {
        return Ok(());
    }
    if let Err(e) = std::fs::create_dir_all(&config.directory) {
        return Err(fail(format!(
            "cannot create {}: {e}",
            config.directory.display()
        )));
    }
    let normalized = report.normalized();
    for kind in DiagnosticsConfig::ARTIFACT_KINDS {
        if !config.artifacts.contains(*kind) {
            continue;
        }
        let (ext, body) = match *kind {
            "json" => (
                "json",
                render::to_json(&normalized).map_err(|e| fail(format!("json render: {e}")))?,
            ),
            "sarif" => (
                "sarif",
                render::to_sarif(&normalized).map_err(|e| fail(format!("sarif render: {e}")))?,
            ),
            "html" => ("html", render::to_html(&normalized)),
            other => return Err(fail(format!("unknown artifact kind {other:?}"))),
        };
        let path = config.directory.join(format!("{}.{ext}", config.stem));
        if let Err(e) = std::fs::write(&path, body) {
            return Err(fail(format!("cannot write {}: {e}", path.display())));
        }
        // Progress notice on STDERR, never stdout: stdout carries the command's data
        // render (e.g. `slice-quality --all --format json`), so a "wrote …" line must
        // not contaminate an otherwise single, parseable JSON/SARIF document.
        note(
            "gmeow-dev.feedback.wrote",
            format!("wrote {}", path.display()),
        );
    }
    Ok(())
}
