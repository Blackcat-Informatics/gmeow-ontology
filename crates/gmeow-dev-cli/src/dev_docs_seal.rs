// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `gmeow-dev docs-seal` — content-address the materialized `dist/gmeow-docs/`
//! distribution trees and write the DCAT release manifest over them.
//!
//! `sync` writes every tree; the `pdf` tree it writes carries only `gmeow.typ`.
//! `docs-print-pdf` then compiles `gmeow.pdf` beside it, and this command seals
//! the manifest over the finished trees as they sit on disk. A missing tree, an
//! empty tree, an absent `gmeow.pdf`, or a `gmeow.pdf` recorded against inputs other
//! than the current `gmeow.typ` and bibliography is a hard failure: a manifest over a
//! distribution without its PDF, or over a PDF older than its inputs, would pin a stale
//! release. The seal checks the input key and the digest of the PDF bytes; the compiler
//! identity recorded beside them is verified by `docs-print-pdf`, which `make docs-finish`
//! runs first.

use std::collections::BTreeMap;
use std::path::Path;

use gmeow_cli_core::reconcile_docs_projection_tree;
use gmeow_dev_support::dev_common::{fail, project_root};
use gmeow_dev_support::error;
use gmeow_errors::Diag;

use crate::dev_project::{content_address_distributions, price_sub_assets};
use crate::dev_sync::TaskLock;

/// The directory (relative to the project root) the manifest is reconciled under.
/// It is its own base, never the shared `dist/gmeow-docs` parent, whose siblings
/// `reconcile_docs_projection_tree` would otherwise prune.
const MANIFEST_DIR_REL: &str = "dist/gmeow-docs/manifest";

/// The manifest file name under [`MANIFEST_DIR_REL`].
const MANIFEST_FILE: &str = "docs-manifest.ttl";

/// The compiled print document the `pdf` distribution must carry.
const PDF_MEMBER: &str = "gmeow.pdf";

/// The Typst source the PDF is compiled from.
const TYPST_MEMBER: &str = "gmeow.typ";

/// `gmeow-dev docs-seal [--check]`. With `check`, nothing is written: the manifest on
/// disk must equal the one the finished trees produce.
pub(crate) fn docs_seal(check: bool) -> i32 {
    let root = project_root();
    // The seal reads every distribution tree, so the entry point holds the host gate lock
    // as sync does: a second sync must not rewrite a tree between two reads.
    let sealed = TaskLock::acquire(&root, "docs-seal").and_then(|_lock| seal_at_root(&root, check));
    match sealed {
        Ok(path) => {
            println!("{path}");
            0
        }
        Err(e) => fail(format!("cannot seal the docs distribution manifest: {e}")),
    }
}

/// Read one distribution tree back from disk: relative `/`-joined path to bytes.
pub(crate) fn read_tree(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, Diag> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) -> Result<(), Diag> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                walk(base, &path, out)?;
            } else if kind.is_file() {
                // A name that is not UTF-8 cannot be written exactly: two such names can
                // collapse to one key, so the walk refuses them instead of lossily renaming.
                let rel = path
                    .strip_prefix(base)
                    .expect("a walked path lies under its base")
                    .components()
                    .map(|part| {
                        part.as_os_str().to_str().map(str::to_owned).ok_or_else(|| {
                            error::sync(format!(
                                "{} has a path component that is not UTF-8; the manifest \
                                 cannot name it exactly",
                                path.display()
                            ))
                        })
                    })
                    .collect::<Result<Vec<_>, Diag>>()?
                    .join("/");
                out.insert(rel, std::fs::read(&path)?);
            } else {
                return Err(error::sync(format!(
                    "{} is neither a file nor a directory",
                    path.display()
                )));
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out)?;
    Ok(out)
}

fn seal_at_root(root: &Path, check: bool) -> Result<String, Diag> {
    use gmeow_pipeline::stages::distribution_catalog::DISTRIBUTIONS;

    let mut trees: BTreeMap<&str, BTreeMap<String, Vec<u8>>> = BTreeMap::new();
    for row in DISTRIBUTIONS {
        let dir = root.join(row.rel_path);
        let tree = read_tree(&dir).map_err(|e| {
            error::sync(format!(
                "cannot read the {} distribution at {} ({e}); materialize it with \
                 `make check-sync SYNC_MODE=update SYNC_OUTPUTS=docs`",
                row.slug,
                dir.display()
            ))
        })?;
        trees.insert(row.slug, tree);
    }
    let pdf_tree = trees
        .get("pdf")
        .expect("the distribution catalog declares the pdf distribution");
    let pdf_bytes = pdf_tree.get(PDF_MEMBER).ok_or_else(|| {
        error::sync(format!(
            "the pdf distribution carries no {PDF_MEMBER}; compile it from gmeow.typ with \
             `docs-print-pdf` before sealing"
        ))
    })?;

    let typ = pdf_tree.get(TYPST_MEMBER).ok_or_else(|| {
        error::sync(format!(
            "the pdf distribution carries no {TYPST_MEMBER}; materialize it with `make check-sync \
             SYNC_MODE=update SYNC_OUTPUTS=docs`"
        ))
    })?;
    let bib_path = root.join(gmeow_pipeline::stages::references::BIB_PATH);
    let bib = std::fs::read(&bib_path).map_err(|e| {
        error::sync_caused(
            format!(
                "cannot read the bibliography {}; materialize it with `make check-sync \
                 SYNC_MODE=update SYNC_OUTPUTS=docs`",
                bib_path.display()
            ),
            e,
        )
    })?;
    let expected = docs_print_source::input_key(typ, &bib);
    let record_path = root.join(docs_print_source::PDF_COMPILE_RECORD_REL);
    let recorded = std::fs::read_to_string(&record_path).map_err(|e| {
        error::sync_caused(
            format!(
                "cannot read {}; compile the PDF with `docs-print-pdf`",
                record_path.display()
            ),
            e,
        )
    })?;
    let recorded_key = docs_print_source::record_field(&recorded, "inputs").unwrap_or_default();
    if recorded_key != expected {
        return Err(error::sync(format!(
            "{PDF_MEMBER} was not compiled from the current inputs (recorded key \
             {recorded_key:?}, current {expected}); recompile it with `docs-print-pdf`"
        )));
    }
    let recorded_pdf = docs_print_source::record_field(&recorded, "pdf").unwrap_or_default();
    let current_pdf = docs_print_source::pdf_digest(pdf_bytes);
    if recorded_pdf != current_pdf {
        return Err(error::sync(format!(
            "{PDF_MEMBER} does not match the digest its compile record names (recorded \
             {recorded_pdf:?}, current {current_pdf}); recompile it with `docs-print-pdf`"
        )));
    }

    let rendered: BTreeMap<&str, &BTreeMap<String, Vec<u8>>> =
        trees.iter().map(|(slug, tree)| (*slug, tree)).collect();
    let entries = content_address_distributions(&rendered)?;
    let sub_asset_entries = price_sub_assets(&rendered)?;
    let gts_path = root.join(gmeow_dev_support::dev_common::GTS_SNAPSHOT_REL);
    let gts_bytes = std::fs::read(&gts_path).map_err(|e| {
        error::sync(format!(
            "cannot read the bundle {} ({e})",
            gts_path.display()
        ))
    })?;
    let manifest_nt = gmeow_pipeline::docs_distribution::build_docs_distribution_manifest(
        &entries,
        &sub_asset_entries,
        &gts_bytes,
    )?;
    let manifest = BTreeMap::from([(MANIFEST_FILE.to_string(), manifest_nt.into_bytes())]);
    let manifest_dir = root.join(MANIFEST_DIR_REL);
    if check {
        let on_disk = std::fs::read(manifest_dir.join(MANIFEST_FILE)).map_err(|e| {
            error::sync(format!(
                "cannot read {MANIFEST_DIR_REL}/{MANIFEST_FILE} ({e}); seal it with `make docs-finish SYNC_MODE=update`"
            ))
        })?;
        if manifest.get(MANIFEST_FILE) != Some(&on_disk) {
            return Err(error::sync(format!(
                "{MANIFEST_DIR_REL}/{MANIFEST_FILE} is stale against the finished trees; \
                 reseal it with `make docs-finish SYNC_MODE=update`"
            )));
        }
    } else {
        reconcile_docs_projection_tree(&manifest_dir, &manifest)?;
    }
    Ok(format!("{MANIFEST_DIR_REL}/{MANIFEST_FILE}"))
}

#[cfg(test)]
#[path = "dev_docs_seal.tests.rs"]
mod tests;
