// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `gmeow-substrate-check [ROOT]` — verify that the fuzz and production workspaces select
//! the same PurRDF packages. Reads the committed lockfiles only and never updates them.
//! Exits 0 when they agree, and 1 with the refusal on standard error otherwise.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let root = std::env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    match gmeow_substrate::verify_fuzz_substrate(&root) {
        Ok(()) => {
            println!("fuzz and production PurRDF resolutions agree");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
