// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `gmeow-dev docs-seal` — content-address the materialized `dist/gmeow-docs/`
//! distribution trees and write the DCAT release manifest over them.
//!
//! `sync` writes every tree; the `pdf` tree it writes carries only `gmeow.typ`.
//! `docs-print-pdf` then compiles `gmeow.pdf` beside it, and this command seals
//! the manifest over the finished trees as they sit on disk. A missing tree, an
//! empty tree or an absent `gmeow.pdf` is a hard failure: a manifest over a
//! distribution without its PDF would pin a smaller release as if it were whole.

use std::collections::BTreeMap;
use std::path::Path;

use gmeow_cli_core::reconcile_docs_projection_tree;
use gmeow_dev_support::dev_common::{fail, project_root};
use gmeow_dev_support::error;
use gmeow_errors::Diag;

use crate::dev_project::{content_address_distributions, price_sub_assets};

/// The directory (relative to the project root) the manifest is reconciled under.
/// It is its own base, never the shared `dist/gmeow-docs` parent, whose siblings
/// `reconcile_docs_projection_tree` would otherwise prune.
const MANIFEST_DIR_REL: &str = "dist/gmeow-docs/manifest";

/// The manifest file name under [`MANIFEST_DIR_REL`].
const MANIFEST_FILE: &str = "docs-manifest.ttl";

/// The compiled print document the `pdf` distribution must carry.
const PDF_MEMBER: &str = "gmeow.pdf";

/// `gmeow-dev docs-seal`.
pub fn docs_seal() -> i32 {
    match seal_at_root(&project_root()) {
        Ok(path) => {
            println!("{path}");
            0
        }
        Err(e) => fail(format!("cannot seal the docs distribution manifest: {e}")),
    }
}

/// Read one distribution tree back from disk: relative `/`-joined path to bytes.
fn read_tree(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, Diag> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) -> Result<(), Diag> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                walk(base, &path, out)?;
            } else if kind.is_file() {
                let rel = path
                    .strip_prefix(base)
                    .expect("a walked path lies under its base")
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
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

fn seal_at_root(root: &Path) -> Result<String, Diag> {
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
    if !pdf_tree.contains_key(PDF_MEMBER) {
        return Err(error::sync(format!(
            "the pdf distribution carries no {PDF_MEMBER}; compile it from gmeow.typ with \
             `docs-print-pdf` before sealing"
        )));
    }

    let rendered: BTreeMap<&str, &BTreeMap<String, Vec<u8>>> =
        trees.iter().map(|(slug, tree)| (*slug, tree)).collect();
    let entries = content_address_distributions(&rendered)?;
    let sub_asset_entries = price_sub_assets(&rendered)?;
    let gts_path = root.join(gmeow_dev_support::dev_common::GTS_SNAPSHOT_REL);
    let gts_bytes = std::fs::read(&gts_path)?;
    let manifest_nt = gmeow_pipeline::docs_distribution::build_docs_distribution_manifest(
        &entries,
        &sub_asset_entries,
        &gts_bytes,
    )?;
    let manifest = BTreeMap::from([(MANIFEST_FILE.to_string(), manifest_nt.into_bytes())]);
    reconcile_docs_projection_tree(&root.join(MANIFEST_DIR_REL), &manifest)?;
    Ok(format!("{MANIFEST_DIR_REL}/{MANIFEST_FILE}"))
}
