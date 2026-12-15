// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `docs-print-pdf` — compile the print documentation Typst source to its PDF.
//!
//! Usage: `docs-print-pdf [--check] <gmeow.typ> <references.bib> <gmeow.pdf> <record>`.
//!
//! Reads the Typst source the documentation sync wrote and the bibliography
//! database it was rendered against, compiles them through
//! [`docs_print::compile_pdf`], and writes the byte-reproducible PDF. `<record>`
//! holds the digest of the source the PDF was compiled from: when the PDF exists
//! and the record already equals the digest of the current source, nothing is
//! compiled. Otherwise the PDF is replaced atomically and the record follows it.
//!
//! With `--check` nothing is written: the record must equal the digest of the
//! current source and the existing PDF must be byte-identical to the compiled
//! one. Any unreadable input, compile diagnostic, stale or missing artifact or
//! failed write exits non-zero with the diagnostic on standard error.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use docs_print_source::source_digest;
use gmeow_errors::Diag;

/// The positional paths and mode of one invocation.
struct Invocation {
    check: bool,
    typ: PathBuf,
    bib: PathBuf,
    pdf: PathBuf,
    record: PathBuf,
}

fn parse_args(args: impl Iterator<Item = String>) -> Option<Invocation> {
    let mut args = args.peekable();
    let check = args.next_if(|arg| arg == "--check").is_some();
    let invocation = Invocation {
        check,
        typ: args.next()?.into(),
        bib: args.next()?.into(),
        pdf: args.next()?.into(),
        record: args.next()?.into(),
    };
    args.next().is_none().then_some(invocation)
}

/// An I/O failure that names the file it concerns.
fn io_error(path: &Path, action: &str, error: &std::io::Error) -> Diag {
    std::io::Error::other(format!("cannot {action} {}: {error}", path.display())).into()
}

fn read(path: &Path) -> Result<Vec<u8>, Diag> {
    std::fs::read(path).map_err(|e| io_error(path, "read", &e))
}

/// Replace `path` with `bytes` through a sibling temporary file, so an interrupted
/// write never leaves a partial file at `path`.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), Diag> {
    let mut staging = path.as_os_str().to_owned();
    staging.push(".partial");
    let staging = PathBuf::from(staging);
    std::fs::write(&staging, bytes).map_err(|e| io_error(&staging, "write", &e))?;
    std::fs::rename(&staging, path).map_err(|e| io_error(path, "replace", &e))
}

fn stale(path: &Path, why: &str) -> Diag {
    std::io::Error::other(format!("{} is stale: {why}", path.display())).into()
}

fn compile(invocation: &Invocation, typ: &[u8]) -> Result<Vec<u8>, Diag> {
    let typ = std::str::from_utf8(typ).map_err(|e| {
        std::io::Error::other(format!(
            "{} is not UTF-8 Typst source: {e}",
            invocation.typ.display()
        ))
    })?;
    let bib = read(&invocation.bib)?;
    docs_print::compile_pdf(typ, &bib)
}

fn run(invocation: &Invocation) -> Result<(), Diag> {
    let typ = read(&invocation.typ)?;
    let digest = source_digest(&typ);
    let recorded = std::fs::read_to_string(&invocation.record).ok();
    let record_current = recorded.as_deref().map(str::trim) == Some(digest.as_str());

    if invocation.check {
        if !record_current {
            return Err(stale(
                &invocation.record,
                "it does not record the digest of the current Typst source",
            ));
        }
        let pdf = compile(invocation, &typ)?;
        if read(&invocation.pdf)? != pdf {
            return Err(stale(
                &invocation.pdf,
                "it differs from the compiled Typst source",
            ));
        }
        return Ok(());
    }

    if record_current && invocation.pdf.is_file() {
        return Ok(());
    }
    let pdf = compile(invocation, &typ)?;
    write_atomic(&invocation.pdf, &pdf)?;
    write_atomic(&invocation.record, format!("{digest}\n").as_bytes())
}

fn main() -> ExitCode {
    let Some(invocation) = parse_args(std::env::args().skip(1)) else {
        eprintln!(
            "usage: docs-print-pdf [--check] <gmeow.typ> <references.bib> <gmeow.pdf> <record>"
        );
        return ExitCode::from(2);
    };
    match run(&invocation) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("docs-print-pdf: {error}");
            ExitCode::FAILURE
        }
    }
}
