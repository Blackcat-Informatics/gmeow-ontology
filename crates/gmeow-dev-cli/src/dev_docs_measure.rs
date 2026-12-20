// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `gmeow-dev docs-measure` — print the measured, deterministic per-format
//! documentation byte sizes and the three external-distribution design
//! totals (`gmeow_pipeline::docs_measure::measure_docs_designs`).

use std::path::Path;

use gmeow_dev_support::dev_common::{fail, project_root};
use gmeow_dev_support::error;
use gmeow_pipeline::docs_measure::CompiledPrint;

use crate::dev_sync::TaskLock;

/// Hold the host gate lock for a measurement. The print source is rendered from the bytes
/// on disk after its inputs are checked, so a concurrent sync must not rewrite `generated/`
/// between the check and the render.
fn measurement_lock(root: &Path, purpose: &str) -> Result<TaskLock, gmeow_errors::Diag> {
    TaskLock::acquire(root, purpose)
}

/// The compiled PDF the measurement takes as its print input, relative to the project
/// root. The measurement refuses it unless its recorded input key equals the key of
/// the Typst source and bibliography rendered from the measured run.
const PRINT_PDF_REL: &str = "dist/gmeow-docs/pdf/gmeow.pdf";

/// The Typst source the PDF is compiled from, relative to the project root.
const PRINT_TYP_REL: &str = "dist/gmeow-docs/pdf/gmeow.typ";

/// Run the PDF compiler's own `--check` (the entry `make docs-finish SYNC_MODE=check`
/// runs): the compile record must name the current inputs and the current compiler
/// identity, and the PDF must be byte-identical to the compiled source. The compiler
/// identity is the digest of the `docs-print-pdf` executable, so only that program can
/// establish it.
fn verify_compiled_print(root: &Path) -> Result<(), gmeow_errors::Diag> {
    let status = std::process::Command::new("cargo")
        .args(["run", "--release", "--locked", "-p", "docs-print"])
        .args(["--bin", "docs-print-pdf", "--", "--check"])
        .args([
            PRINT_TYP_REL,
            gmeow_pipeline::stages::references::BIB_PATH,
            PRINT_PDF_REL,
        ])
        .current_dir(root)
        .status()
        .map_err(|e| error::sync_caused("cannot run the docs-print-pdf check", e))?;
    if status.success() {
        Ok(())
    } else {
        Err(error::sync(format!(
            "{PRINT_PDF_REL} failed the docs-print-pdf check ({status}); recompile with \
             `make docs-finish SYNC_MODE=update`"
        )))
    }
}

fn read_compiled_print(root: &Path) -> Result<CompiledPrint, gmeow_errors::Diag> {
    verify_compiled_print(root)?;
    let read = |rel: &str| {
        let path = root.join(rel);
        std::fs::read(&path).map_err(|e| {
            error::sync_caused(
                format!(
                    "cannot read {}; run `make check-sync SYNC_MODE=update SYNC_OUTPUTS=docs`",
                    path.display()
                ),
                e,
            )
        })
    };
    let record =
        String::from_utf8(read(docs_print_source::PDF_COMPILE_RECORD_REL)?).map_err(|e| {
            error::sync_caused(
                format!("{} is not UTF-8", docs_print_source::PDF_COMPILE_RECORD_REL),
                e,
            )
        })?;
    let input_key = docs_print_source::record_field(&record, "inputs").ok_or_else(|| {
        error::sync(format!(
            "{} records no inputs key; recompile with `make docs-finish SYNC_MODE=update`",
            docs_print_source::PDF_COMPILE_RECORD_REL
        ))
    })?;
    let pdf = read(PRINT_PDF_REL)?;
    let recorded_pdf = docs_print_source::record_field(&record, "pdf").ok_or_else(|| {
        error::sync(format!(
            "{} records no pdf digest; recompile with `make docs-finish SYNC_MODE=update`",
            docs_print_source::PDF_COMPILE_RECORD_REL
        ))
    })?;
    if recorded_pdf != docs_print_source::pdf_digest(&pdf).as_str() {
        return Err(error::sync(format!(
            "{PRINT_PDF_REL} does not match the digest its compile record names; recompile \
             with `make docs-finish SYNC_MODE=update`"
        )));
    }
    Ok(CompiledPrint {
        pdf,
        input_key: input_key.to_string(),
    })
}

/// `gmeow-dev docs-measure`.
pub(crate) fn docs_measure() -> i32 {
    let root = project_root();
    let _lock = match measurement_lock(&root, "docs-measure") {
        Ok(lock) => lock,
        Err(e) => return fail(format!("docs-measure failed: {e}")),
    };
    let print = match read_compiled_print(&root) {
        Ok(print) => print,
        Err(e) => return fail(format!("docs-measure failed: {e}")),
    };
    let measurements = match gmeow_pipeline::docs_measure::measure_docs_designs(&root, &print) {
        Ok(measurements) => measurements,
        Err(e) => return fail(format!("docs-measure failed: {e}")),
    };

    println!(
        "{:<12} {:<14} {:>16} {:>16}",
        "format", "family", "uncompressed", "l12-framed"
    );
    for format in &measurements.formats {
        println!(
            "{:<12} {:<14} {:>16} {:>16}",
            format.format_name, format.family, format.uncompressed_bytes, format.l12_bytes
        );
    }
    println!();
    println!(
        "design-a (external + manifest): {} bytes",
        measurements.design_a_bytes
    );
    println!(
        "design-b (sidecar .gts):        {} bytes",
        measurements.design_b_bytes
    );
    println!(
        "design-c (embedded profile, analytical proxy): {} bytes",
        measurements.design_c_bytes
    );
    for (index, receipt) in measurements.ingestion_receipts.iter().enumerate() {
        println!("ingestion-receipt[{index}] (CBOR hex): {receipt:02x?}");
    }
    0
}

/// Verify two independent documentation measurements on the admitted producer.
pub(crate) fn docs_measure_verify() -> i32 {
    let root = project_root();
    let _lock = match measurement_lock(&root, "docs-measure-verify") {
        Ok(lock) => lock,
        Err(e) => return fail(format!("documentation measurement determinism failed: {e}")),
    };
    let print = match read_compiled_print(&root) {
        Ok(print) => print,
        Err(e) => return fail(format!("documentation measurement determinism failed: {e}")),
    };
    match gmeow_pipeline::docs_measure::verify_docs_measurement_determinism(&root, &print) {
        Ok(()) => {
            println!("independent documentation measurements agree");
            0
        }
        Err(error) => fail(format!(
            "documentation measurement determinism failed: {error}"
        )),
    }
}
