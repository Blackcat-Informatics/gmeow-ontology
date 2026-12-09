// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Cross-cutting helpers shared by the `gmeow-dev` command modules.
//!
//! The dev CLI is repo-anchored: unlike the consumer `gmeow` binary (which reads
//! an embedded bundle), every command here operates on the working tree. This
//! module owns the tree-relative path resolution, the on-disk snapshot read, the
//! console convention (product → stdout, diagnostics → stderr), the shared
//! `--jobs` validation, and the deterministic `--timings-json` writer.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::time::Instant;

use gmeow_cli_core::{ConsoleMode, Reporter, report_diag};
use gmeow_errors::{Diag, FindingCategory, Grade, Severity, Standpoint};
// The reporter factory is the shared cli-core surface both bins construct from
// (no per-crate re-implementation) — re-exported here so the dev command modules
// keep importing it from `crate::dev_common`.
pub use gmeow_cli_core::reporter_for;

/// gmeow's canonical ontology IRI (no trailing slash) — the `ONTOLOGY_IRI`.
pub const ONTOLOGY_IRI: &str = "https://blackcatinformatics.ca/gmeow";
/// gmeow's canonical namespace (trailing slash) — the `NAMESPACE`.
pub const NAMESPACE: &str = "https://blackcatinformatics.ca/gmeow/";
/// The committed unsigned bundle path, relative to the repo root.
pub const GTS_SNAPSHOT_REL: &str = "generated/dist/gmeow.gts";

/// The dev-CLI diagnostic reporter. Diagnostics default to the HUMAN stderr
/// surface (`resolve_stderr_default`, not the NDJSON-default `resolve_console`):
/// the dev CLI's stdout carries product data (committed paths, projected graphs,
/// serialized artifacts), so a handled failure or status witness must stay on
/// stderr and never interleave NDJSON into a pipe. An agent still opts into the
/// machine surface with `GMEOW_CONSOLE=jsonl`. Reporters are zero-sized, so
/// resolving one per diagnostic site is free.
pub fn dev_reporter() -> Box<dyn Reporter> {
    let env_val = std::env::var("GMEOW_CONSOLE").ok();
    let mode = ConsoleMode::resolve_stderr_default(
        None,
        env_val.as_deref(),
        std::io::stderr().is_terminal(),
    );
    reporter_for(mode)
}

/// An Error-grade dev diagnostic carrying a per-site stable code — the graded
/// pre-carrier witness a handled `gmeow-dev` failure lowers to (never a bare
/// string). The `code` is interned once (idempotently); the message carries the
/// specifics.
fn error_diag(code: &str, message: impl Into<String>) -> Diag {
    Diag::new(
        gmeow_errors::code::register_code(code),
        Grade::new(
            Severity::Error,
            FindingCategory::ModelingDisciplineViolation,
            Standpoint::Binding,
        ),
        message,
    )
}

/// Emit an Error-grade dev diagnostic on the console sink (human text on stderr,
/// an NDJSON `finding` line for agents, dropped by a silent sink) WITHOUT altering
/// the exit code — the substrate replacement for a bare error stderr write at a
/// site that already carries its own return value.
pub fn emit_error(code: &str, message: impl Into<String>) {
    dev_reporter().report(&report_diag(error_diag(code, message), "gmeow-dev"));
}

/// Emit a Transient status/progress witness (never gating) on the console sink —
/// the substrate replacement for a chatter / per-item status stderr line.
pub fn note(code: &str, message: impl Into<String>) {
    gmeow_cli_core::note(dev_reporter().as_ref(), "gmeow-dev", code, message);
}

/// Project a whole diagnostics [`gmeow_errors::Report`] onto the console sink —
/// the substrate replacement for a hand-rendered `render::to_text(&report)` write: a
/// TTY sees the rendered text on stderr, an agent the NDJSON `finding` lines, and
/// a silent sink drops it. An empty report renders nothing.
pub fn emit_report(report: &gmeow_errors::Report) {
    dev_reporter().report(&report.normalized());
}

/// Emit an Error-grade dev diagnostic on the console sink and yield the failure
/// exit code `1` — the substrate replacement for the old stderr `fail`.
pub fn fail(message: impl std::fmt::Display) -> i32 {
    emit_error("gmeow-dev.cli.fail", message.to_string());
    1
}

/// Emit an Error-grade dev diagnostic on the console sink and yield an explicit
/// exit code (e.g. `2` for a tool-unavailable condition, mirroring the Python
/// `_fail(code=2)` paths).
pub fn fail_code(message: impl std::fmt::Display, code: i32) -> i32 {
    emit_error("gmeow-dev.cli.fail", message.to_string());
    code
}

/// Run one repository-anchored command that yields a one-line summary: print the
/// summary and exit `0`, or report the diagnostic and exit `1`.
pub(crate) fn report_summary(execute: impl FnOnce(&Path) -> Result<String, Diag>) -> i32 {
    match execute(&project_root()) {
        Ok(summary) => {
            println!("{summary}");
            0
        }
        Err(diag) => fail(diag),
    }
}

/// The deterministic published JSON form of `value`: pretty-printed with a trailing
/// newline. `what` names the artifact in the serialization diagnostic.
///
/// # Errors
///
/// Returns a diagnostic when `value` cannot be serialized.
pub(crate) fn pretty_json(value: &impl serde::Serialize, what: &str) -> Result<String, Diag> {
    let mut text = serde_json::to_string_pretty(value)
        .map_err(|e| crate::error::source(format!("{what} serialization: {e}")))?;
    text.push('\n');
    Ok(text)
}

/// The repository root the dev CLI operates on.
///
/// An explicit `GMEOW_ROOT` is authoritative. Otherwise use the checkout enclosing
/// the working directory, including commands invoked from one of its subdirectories.
/// An unrelated working directory remains selected so missing inputs fail there;
/// a relocated executable never borrows its compile-time checkout.
pub fn project_root() -> PathBuf {
    if let Some(root) = std::env::var_os("GMEOW_ROOT") {
        return PathBuf::from(root);
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    enclosing_checkout(&cwd)
}

/// Find the nearest Cargo workspace with slices, retaining an unrelated `cwd` as selected.
fn enclosing_checkout(cwd: &Path) -> PathBuf {
    cwd.ancestors()
        .find(|directory| {
            directory.join("Cargo.toml").is_file() && directory.join("slices").is_dir()
        })
        .unwrap_or(cwd)
        .to_path_buf()
}

/// The committed unsigned bundle bytes read from the working tree.
pub fn snapshot_bytes(root: &Path) -> Result<Vec<u8>, i32> {
    let path = root.join(GTS_SNAPSHOT_REL);
    std::fs::read(&path).map_err(|e| {
        fail(format!(
            "cannot read {} ({e}); run `make check` first",
            path.display()
        ))
    })
}

/// Resolve the effective [`ConsoleMode`] from the flag, the `GMEOW_CONSOLE`
/// environment value, and whether stderr is a TTY.
pub fn resolve_console(flag: Option<ConsoleMode>) -> ConsoleMode {
    let env_val = std::env::var("GMEOW_CONSOLE").ok();
    ConsoleMode::resolve(flag, env_val.as_deref(), std::io::stderr().is_terminal())
}

/// Reject a non-positive `--jobs` before it reaches the native `usize` boundary
/// (mirrors the Python `_validate_jobs`). `None` means every available CPU.
pub fn resolve_jobs(jobs: Option<usize>) -> Result<usize, i32> {
    match jobs {
        Some(0) => Err(fail("number of jobs must be at least 1")),
        Some(n) => Ok(n),
        None => Ok(std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)),
    }
}

/// Elapsed milliseconds since `started`.
pub fn elapsed_ms(started: Instant) -> u128 {
    started.elapsed().as_millis()
}

/// Write a deterministic `--timings-json` artifact (sorted keys, trailing
/// newline). This is PRODUCT DATA, not a log line, so it is written verbatim.
pub fn write_timings_json(path: &Path, value: &purrdf_lex::json::Value) -> i32 {
    if let Some(parent) = path.parent()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        return fail(format!("cannot create {}: {e}", parent.display()));
    }
    let bytes = match encode_metadata_json(value) {
        Ok(bytes) => bytes,
        Err(e) => return fail(format!("cannot serialize timings JSON: {e}")),
    };
    if let Err(e) = std::fs::write(path, bytes) {
        return fail(format!("cannot write {}: {e}", path.display()));
    }
    0
}

/// Encode metadata with recursively sorted keys, pretty JSON and one LF.
pub(super) fn encode_metadata_json(value: &purrdf_lex::json::Value) -> std::io::Result<Vec<u8>> {
    let mut value = value.clone();
    purrdf_lex::json::record::sorted_last_wins(&mut value);
    let mut resident = purrdf_lex::allocation::Resident;
    let mut memory = purrdf_lex::allocation::Memory::new(&mut resident);
    let mut bytes =
        purrdf_lex::json::write_with_memory(&value, purrdf_lex::json::Format::PRETTY, &mut memory)
            .map(String::into_bytes)
            .map_err(std::io::Error::other)?;
    bytes.push(b'\n');
    Ok(bytes)
}

#[path = "dev_common.tests.rs"]
#[cfg(test)]
mod tests;
