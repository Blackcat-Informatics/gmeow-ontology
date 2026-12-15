// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `docs-print-pdf` — compile the print documentation Typst source to its PDF.
//!
//! Usage: `docs-print-pdf <gmeow.typ> <references.bib> <gmeow.pdf>`.
//!
//! Reads the Typst source the documentation sync wrote and the bibliography
//! database it was rendered against, compiles them through
//! [`docs_print::compile_pdf`], and writes the byte-reproducible PDF to the
//! output path. Any unreadable input, compile diagnostic or failed write exits
//! non-zero with the diagnostic on standard error; no output is written then.

use std::path::PathBuf;
use std::process::ExitCode;

use gmeow_errors::Diag;

/// The three positional paths of one invocation.
struct Paths {
    typ: PathBuf,
    bib: PathBuf,
    out: PathBuf,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Option<Paths> {
    let paths = Paths {
        typ: args.next()?.into(),
        bib: args.next()?.into(),
        out: args.next()?.into(),
    };
    args.next().is_none().then_some(paths)
}

fn run(paths: &Paths) -> Result<(), Diag> {
    let typ = std::fs::read_to_string(&paths.typ)?;
    let bib = std::fs::read(&paths.bib)?;
    let pdf = docs_print::compile_pdf(&typ, &bib)?;
    std::fs::write(&paths.out, pdf)?;
    Ok(())
}

fn main() -> ExitCode {
    let Some(paths) = parse_args(std::env::args().skip(1)) else {
        eprintln!("usage: docs-print-pdf <gmeow.typ> <references.bib> <gmeow.pdf>");
        return ExitCode::from(2);
    };
    match run(&paths) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("docs-print-pdf: {error}");
            ExitCode::FAILURE
        }
    }
}
