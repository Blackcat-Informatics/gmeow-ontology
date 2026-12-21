// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `gmeow-substrate-check [ROOT]` — verify that the fuzz and production workspaces select
//! the same PurRDF packages. Reads the committed lockfiles only and never updates them.
//! Exits 0 when they agree. A refusal is a structured `tracing` error event on stderr and
//! exits 1; the success line is the command's report on standard output.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    if let Err(error) = gmeow_cli_core::init_tracing() {
        eprintln!("gmeow-substrate-check: cannot install the diagnostic subscriber: {error}");
        return ExitCode::FAILURE;
    }
    let root = std::env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    match gmeow_substrate::verify_fuzz_substrate(&root) {
        Ok(()) => {
            println!("fuzz and production PurRDF resolutions agree");
            ExitCode::SUCCESS
        }
        Err(error) => {
            tracing::error!(
                target: "substrate_check",
                root = %root.display(),
                error = %error,
                "fuzz and production PurRDF resolutions disagree"
            );
            ExitCode::FAILURE
        }
    }
}
