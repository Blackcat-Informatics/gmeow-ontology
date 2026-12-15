// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `docs-print-pdf` — compile the print documentation Typst source to its PDF.
//!
//! Usage: `docs-print-pdf [--check] <gmeow.typ> <references.bib> <gmeow.pdf>`.
//!
//! Reads the Typst source the documentation sync wrote and the bibliography
//! database it was rendered against, compiles them through
//! [`docs_print::compile_pdf`], and writes the byte-reproducible PDF to the
//! output path. With `--check` nothing is written: the existing PDF must be
//! byte-identical to the compiled one, and a missing or different file fails.
//! Any unreadable input, compile diagnostic or failed write exits non-zero with
//! the diagnostic on standard error; no output is written then.

use std::path::PathBuf;
use std::process::ExitCode;

use gmeow_errors::Diag;

/// The three positional paths of one invocation.
struct Paths {
    check: bool,
    typ: PathBuf,
    bib: PathBuf,
    out: PathBuf,
}

fn parse_args(args: impl Iterator<Item = String>) -> Option<Paths> {
    let mut args = args.peekable();
    let check = args.next_if(|arg| arg == "--check").is_some();
    let paths = Paths {
        check,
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
    if paths.check {
        return verify(&paths.out, &pdf);
    }
    std::fs::write(&paths.out, pdf)?;
    Ok(())
}

/// Fail unless `out` holds exactly `pdf`.
fn verify(out: &std::path::Path, pdf: &[u8]) -> Result<(), Diag> {
    if std::fs::read(out)? == pdf {
        return Ok(());
    }
    Err(std::io::Error::other(format!(
        "{} is stale against the compiled Typst source",
        out.display()
    ))
    .into())
}

fn main() -> ExitCode {
    let Some(paths) = parse_args(std::env::args().skip(1)) else {
        eprintln!("usage: docs-print-pdf [--check] <gmeow.typ> <references.bib> <gmeow.pdf>");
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
