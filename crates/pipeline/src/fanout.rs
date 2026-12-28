// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Fanout: project the flat consumer tree back out of `gmeow.gts`.
//!
//! Fanout is a separate phase that runs AFTER the pipeline ends (PIPELINE_SPINE §6).
//! It is pure projection — it reads the shipped `generated/dist/gmeow.gts` and writes
//! every other committed file under `generated/`, performing NO computation, reasoning,
//! or assembly. After an update run it also writes the Python package files whose stage
//! bytes the run released, from the bundle's package archive.
//!
//! Each committed output under `generated/` is reconstructed by
//! [`crate::stages::superset::project_bundle`] — the single reconstruction authority the
//! superset gate uses to byte-compare — so fanout WRITES exactly what the gate proves
//! is reconstructible. An output that cannot be produced by projection alone is a §5
//! violation upstream, not a need for computation here.
//!
//! §6 mandates that fanout be "embarrassingly parallel". It is: each `(path, bytes)`
//! entry is written independently. Safety under concurrency comes from the projection's
//! keys being UNIQUE repo-relative paths (`project_bundle` builds a `BTreeMap` and
//! hard-fails on any key collision), and [`write_artifact`] deriving its temp-file name
//! from the target's own parent directory + basename before an atomic rename — so
//! distinct final paths yield distinct temp paths (it is NOT the wall-clock nonce that
//! prevents collisions; that can repeat on a coarse clock). `create_dir_all` swallows
//! `EEXIST` on Linux, so concurrent creation of a shared parent directory is safe here.
//! The write set is a pure function of the bundle, so the produced tree and the
//! `FanoutReport` counters are identical regardless of `jobs`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use bytes::Bytes;
use gmeow_action_cache::{bytes_digest, executable::sha256_file};
use rayon::prelude::*;

use crate::run::{GTS_PATH, write_artifact};
use crate::stages::pydantic::PACKAGE_DISK_PREFIX;
use crate::stages::superset::{
    BundleProjection, SupersetReport, decode_projection_source, project_bundle,
    project_decoded_bundle, project_python_package, sweep_against_materialized,
};

/// The outcome of one fanout run: how many committed files the bundle projected and
/// how many the write reconciler actually rewrote (vs. left unchanged).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FanoutReport {
    /// Committed files reconstructed from the bundle: the `generated/` tree, and in an
    /// update run the released Python package files.
    pub produced: usize,
    /// Files whose on-disk bytes changed and were rewritten.
    pub written: usize,
    /// Files already byte-identical on disk (no rewrite needed).
    pub skipped: usize,
    /// Stale files removed from the generator-owned `generated/` tree.
    pub removed: usize,
}

/// Reconstruct every committed `generated/` file from `<root>/generated/dist/gmeow.gts`
/// and write it to its path under `root`. Pure projection: the ONLY input is the
/// shipped bundle (read from disk), so this reproduces `generated/` from `gmeow.gts`
/// alone. The bundle itself (`GTS_PATH`) is never rewritten — it is the source, not a
/// projection of itself. A missing bundle HARD-fails (no degraded pass).
///
/// `jobs` is the parallelism budget: the independent per-file writes run on a local
/// rayon pool of that many threads (clamped to `>= 1`), honouring the budget without
/// touching the global pool (mirroring [`crate::scheduler`]).
pub fn fanout(root: &Path, jobs: usize) -> Result<FanoutReport, gmeow_errors::Diag> {
    let projection = project_bundle(&read_shipped_bundle(root)?)?;
    write_projection(root, jobs, &projection, &BTreeMap::new())
}

/// The reconstructed outputs and exact input identity from update-mode fanout.
pub(crate) struct FanoutProjection {
    input_sha256: String,
    projection: BundleProjection,
}

impl FanoutProjection {
    /// Sweep the tree against the bundle currently on disk.
    pub(crate) fn sweep_materialized_tree(
        self,
        root: &Path,
    ) -> gmeow_errors::Result<SupersetReport> {
        // GENERATED-READ-OK: the sweep verifies that fanout and the gate read
        // the same shipped artifact.
        let path = root.join(GTS_PATH);
        let current_sha256 = sha256_file(&path).map_err(|source| {
            gmeow_errors::Diag::of_kind(crate::error::StageFailed::caused_by(
                "fanout".to_owned(),
                format!(
                    "hash {} for the post-update sweep: {source}",
                    path.display()
                ),
                source,
            ))
        })?;
        let projection = if current_sha256 == self.input_sha256 {
            self.projection
        } else {
            drop(self.projection);
            project_bundle(&read_shipped_bundle(root)?)?
        };
        sweep_against_materialized(&projection, root)
    }
}

/// Write the bundle's projection after an update run that released `released_paths`.
///
/// Every released path must have a representative in the bundle: a `generated/` file in
/// the projection, or a Python package file in the package archive. An absent one is an
/// error raised before any file is written or removed.
pub(crate) fn fanout_for_update(
    root: &Path,
    jobs: usize,
    released_paths: &[String],
) -> gmeow_errors::Result<(FanoutReport, FanoutProjection)> {
    let gts = read_shipped_bundle(root)?;
    let input_sha256 = bytes_digest(&gts);
    let source = decode_projection_source(&gts)?;
    drop(gts);
    let projection = project_decoded_bundle(&source)?;
    let released_package: BTreeSet<&str> = released_paths
        .iter()
        .map(String::as_str)
        .filter(|path| path.starts_with(PACKAGE_DISK_PREFIX))
        .collect();
    let mut package = if released_package.is_empty() {
        BTreeMap::new()
    } else {
        project_python_package(&source)?
    };
    drop(source);
    package.retain(|path, _| released_package.contains(path.as_str()));
    if let Some(path) = released_paths
        .iter()
        .filter(|path| {
            !projection.files.contains_key(path.as_str()) && !package.contains_key(path.as_str())
        })
        .min()
    {
        return Err(gmeow_errors::Diag::of_kind(crate::error::StageFailed {
            cause: None,
            stage: "fanout".to_owned(),
            message: format!("gmeow.gts has no reconstruction for released output {path}"),
        }));
    }
    let report = write_projection(root, jobs, &projection, &package)?;
    drop(package);
    Ok((
        report,
        FanoutProjection {
            input_sha256,
            projection,
        },
    ))
}

fn read_shipped_bundle(root: &Path) -> gmeow_errors::Result<Vec<u8>> {
    // GENERATED-READ-OK: fanout is the post-pipeline projection phase (PIPELINE_SPINE §6); it reads
    // the freshly-emitted terminal bundle gmeow.gts (the source of truth, never a fanout projection)
    // to write the rest of generated/ outward — the read result never folds into gmeow.gts, so it
    // cannot trigger the stale-disk-fold bug class.
    let gts_path = root.join(GTS_PATH);
    std::fs::read(&gts_path).map_err(|source| {
        gmeow_errors::Diag::of_kind(crate::error::StageFailed::caused_by(
            "fanout".to_owned(),
            format!("read {}: {source}", gts_path.display()),
            source,
        ))
    })
}

fn write_projection(
    root: &Path,
    jobs: usize,
    projection: &BundleProjection,
    package: &BTreeMap<String, Bytes>,
) -> gmeow_errors::Result<FanoutReport> {
    // Collect to a Vec of borrows so the parallel iterator is over a slice (no reliance
    // on `BTreeMap`'s parallel-iterator support). Order is irrelevant: writes are
    // independent and the counters are order-insensitive.
    let items: Vec<_> = projection
        .files
        .iter()
        .chain(package)
        .map(|(path, bytes)| (path, bytes.as_ref()))
        .collect();

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(jobs.max(1))
        .build()
        .map_err(|e| {
            gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                cause: None,
                stage: "fanout".to_string(),
                message: format!("failed to build rayon pool: {e}"),
            })
        })?;

    // Each entry -> `true` when the write reconciler rewrote changed bytes, `false` when
    // the on-disk file was already byte-identical. A write error aborts the whole fanout.
    let rewritten: Vec<bool> = pool.install(|| {
        items
            .par_iter()
            .map(|(path, bytes)| write_artifact(root, path, bytes))
            .collect::<Result<Vec<bool>, _>>()
    })?;

    let written = rewritten.iter().filter(|&&b| b).count();
    let mut expected = projection.files.keys().cloned().collect::<BTreeSet<_>>();
    // The terminal bundle is fanout's own source rather than one of its projections,
    // so it must never be pruned as stale — it is the single EXCLUDED path.
    expected.extend(crate::stages::superset::EXCLUDED.map(str::to_string));
    let removed = remove_stale_generated(root, &expected)?;
    Ok(FanoutReport {
        produced: items.len(),
        written,
        skipped: items.len() - written,
        removed,
    })
}

/// Remove files no longer represented by the carrier, then prune empty
/// directories. Hidden runtime directories are not part of the committed tree and
/// are never traversed. Byte-identical live files remain untouched.
fn remove_stale_generated(
    root: &Path,
    expected: &BTreeSet<String>,
) -> Result<usize, gmeow_errors::Diag> {
    // GENERATED-READ-OK: post-pipeline fanout enumerates the projection-owned tree only to
    // remove stale leaves; these disk bytes never feed the carrier or any produced artifact.
    let base = root.join("generated");
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    collect_generated_members(&base, root, &mut files, &mut dirs)?;
    let mut removed = 0;
    for (rel, path) in files {
        if !expected.contains(&rel) {
            std::fs::remove_file(&path).map_err(|e| {
                gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                    cause: None,
                    stage: "fanout".to_string(),
                    message: format!("remove stale generated artifact {}: {e}", path.display()),
                })
            })?;
            removed += 1;
        }
    }
    dirs.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
    for path in dirs {
        match std::fs::remove_dir(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::DirectoryNotEmpty => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                    cause: None,
                    stage: "fanout".to_string(),
                    message: format!("prune empty generated directory {}: {e}", path.display()),
                }));
            }
        }
    }
    Ok(removed)
}

fn collect_generated_members(
    dir: &Path,
    root: &Path,
    files: &mut Vec<(String, PathBuf)>,
    dirs: &mut Vec<PathBuf>,
) -> Result<(), gmeow_errors::Diag> {
    let entries = std::fs::read_dir(dir).map_err(|e| {
        gmeow_errors::Diag::of_kind(crate::error::StageFailed {
            cause: None,
            stage: "fanout".to_string(),
            message: format!("read generated directory {}: {e}", dir.display()),
        })
    })?;
    for entry in entries {
        let entry = entry.map_err(|e| {
            gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                cause: None,
                stage: "fanout".to_string(),
                message: format!("read generated directory entry: {e}"),
            })
        })?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        let kind = entry.file_type().map_err(|e| {
            gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                cause: None,
                stage: "fanout".to_string(),
                message: format!("read file type for {}: {e}", path.display()),
            })
        })?;
        if kind.is_dir() {
            collect_generated_members(&path, root, files, dirs)?;
            dirs.push(path);
        } else {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            files.push((rel, path));
        }
    }
    Ok(())
}

#[path = "fanout.tests.rs"]
#[cfg(test)]
mod tests;
