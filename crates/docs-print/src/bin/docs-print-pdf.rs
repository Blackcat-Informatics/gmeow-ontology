// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `docs-print-pdf` — compile the print documentation Typst source to its PDF.
//!
//! Usage: `docs-print-pdf [--check] <gmeow.typ> <references.bib> <gmeow.pdf>`.
//!
//! Reads the Typst source the documentation sync wrote and the bibliography
//! database it was rendered against, compiles them through
//! [`docs_print::compile_pdf`], and writes the byte-reproducible PDF. The record at
//! `docs_print_source::PDF_COMPILE_RECORD_REL` (relative to the working directory)
//! holds the key over the input files the compile reads (source, bibliography,
//! embedded fonts), the digest of this executable, which carries the resolved
//! Typst closure and the export options, and the digest of the PDF itself. The program
//! takes no other run-time option: no environment variable or argument beyond the three
//! paths changes the output. When the record equals the current input key and compiler
//! digest and the PDF on disk has the digest the record names, nothing is compiled.
//! Otherwise the PDF is replaced atomically and the record follows it.
//!
//! With `--check` nothing is written: the record must equal both current values, its
//! PDF digest must name the compiled output and the existing PDF must be byte-identical
//! to it. Any unreadable input, compile diagnostic, stale or missing artifact or failed
//! write exits non-zero with the diagnostic on standard error.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};

use docs_print_source::{
    PDF_COMPILE_RECORD_REL, input_key, pdf_digest, record_field, render_record,
};
use gmeow_errors::Diag;

/// The positional paths and mode of one invocation.
struct Invocation {
    check: bool,
    typ: PathBuf,
    bib: PathBuf,
    pdf: PathBuf,
}

/// Parse `[--check] <typ> <bib> <pdf>`. Paths are taken as OS strings, so a path that is
/// not valid UTF-8 reaches the file system instead of panicking the argument reader.
fn parse_args(args: impl Iterator<Item = OsString>) -> Option<Invocation> {
    let mut args = args.peekable();
    let check = args.next_if(|arg| arg.as_os_str() == "--check").is_some();
    let invocation = Invocation {
        check,
        typ: args.next()?.into(),
        bib: args.next()?.into(),
        pdf: args.next()?.into(),
    };
    args.next().is_none().then_some(invocation)
}

/// An I/O failure that names the file it concerns and keeps the original error as its
/// cause, with the native error kind.
fn io_error(path: &Path, action: &str, error: std::io::Error) -> Diag {
    let kind = error.kind();
    Diag::from(std::io::Error::new(
        kind,
        format!("cannot {action} {}", path.display()),
    ))
    .with_source(error)
}

fn read(path: &Path) -> Result<Vec<u8>, Diag> {
    std::fs::read(path).map_err(|e| io_error(path, "read", e))
}

/// Distinguishes the staging files one process creates.
static STAGING_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Replace `path` with `bytes` through a sibling temporary file, so an interrupted
/// write never leaves a partial file at `path`. The staging name carries the process
/// id and a sequence number and is created exclusively, so concurrent invocations
/// never share or truncate one another's staging file.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), Diag> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent).map_err(|e| io_error(parent, "create", e))?;
    }
    let mut staging = path.as_os_str().to_owned();
    staging.push(format!(
        ".{}.{}.partial",
        std::process::id(),
        STAGING_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    let staging = PathBuf::from(staging);
    let published = write_staging(&staging, bytes)
        .and_then(|()| std::fs::rename(&staging, path).map_err(|e| io_error(path, "replace", e)));
    if published.is_err() {
        // Remove the partial staging file so the sealed tree never holds it. The failure
        // being returned is the write or rename error; a removal that also fails leaves
        // the file behind and is not reported separately.
        let _ = std::fs::remove_file(&staging);
    }
    published
}

fn write_staging(staging: &Path, bytes: &[u8]) -> Result<(), Diag> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(staging)
        .map_err(|e| io_error(staging, "create", e))?;
    file.write_all(bytes)
        .map_err(|e| io_error(staging, "write", e))
}

fn stale(path: &Path, why: &str) -> Diag {
    std::io::Error::other(format!("{} is stale: {why}", path.display())).into()
}

fn compile(typ: &[u8], bib: &[u8], typ_path: &Path) -> Result<Vec<u8>, Diag> {
    let typ = std::str::from_utf8(typ).map_err(|e| {
        Diag::from(std::io::Error::other(format!(
            "{} is not UTF-8 Typst source",
            typ_path.display()
        )))
        .with_source(e)
    })?;
    docs_print::compile_pdf(typ, bib)
}

/// The `blake3:<hex>` digest of this executable: the compiler identity, covering the
/// Typst closure as resolved at build time and the export options compiled into it.
fn compiler_digest() -> Result<String, Diag> {
    let exe = std::env::current_exe()
        .map_err(|e| io_error(Path::new("current executable"), "locate", e))?;
    let mut hasher = purrdf_hash::blake3::Hasher::new();
    hasher.update(&read(&exe)?);
    Ok(format!(
        "blake3:{}",
        purrdf_hash::hex::encode(hasher.finalize().as_bytes())
    ))
}

/// Whether the PDF on disk is the one `recorded` names: its digest equals the record's
/// `pdf` field. An absent PDF is not current; any other read failure is an error.
fn recorded_pdf_matches(pdf: &Path, recorded: &str) -> Result<bool, Diag> {
    let bytes = match std::fs::read(pdf) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(io_error(pdf, "read", e)),
    };
    Ok(record_field(recorded, "pdf") == Some(pdf_digest(&bytes).as_str()))
}

fn run(invocation: &Invocation) -> Result<(), Diag> {
    let typ = read(&invocation.typ)?;
    let bib = read(&invocation.bib)?;
    let key = input_key(&typ, &bib);
    let compiler = compiler_digest()?;
    let record = Path::new(PDF_COMPILE_RECORD_REL);
    // An absent record means "nothing compiled yet"; any other read failure is an error.
    let recorded = match std::fs::read_to_string(record) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(io_error(record, "read", e)),
    };
    let record_current = record_field(&recorded, "inputs") == Some(key.as_str())
        && record_field(&recorded, "compiler") == Some(compiler.as_str());

    if invocation.check {
        if !record_current {
            return Err(stale(
                record,
                "it does not record the current compile inputs and compiler; delete it and \
                 rerun without --check to recompile",
            ));
        }
        let pdf = compile(&typ, &bib, &invocation.typ)?;
        if record_field(&recorded, "pdf") != Some(pdf_digest(&pdf).as_str()) {
            return Err(stale(
                record,
                "it does not record the digest of the compiled gmeow.pdf; delete it and \
                 rerun without --check to recompile",
            ));
        }
        if read(&invocation.pdf)? != pdf {
            return Err(stale(
                &invocation.pdf,
                "it differs from the compiled Typst source",
            ));
        }
        return Ok(());
    }

    if record_current && recorded_pdf_matches(&invocation.pdf, &recorded)? {
        return Ok(());
    }
    let pdf = compile(&typ, &bib, &invocation.typ)?;
    write_atomic(&invocation.pdf, &pdf)?;
    write_atomic(
        record,
        render_record(&key, &compiler, &pdf_digest(&pdf)).as_bytes(),
    )
}

fn main() -> ExitCode {
    let Some(invocation) = parse_args(std::env::args_os().skip(1)) else {
        eprintln!("usage: docs-print-pdf [--check] <gmeow.typ> <references.bib> <gmeow.pdf>");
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
