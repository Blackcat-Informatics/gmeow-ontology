// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Unified repository synchronization: one pipeline execution, optional external
//! docs fanout, strict checking, a whole-run clean manifest, and a worktree-local
//! cross-process lock.

use purrdf_lex::json::record::ToJson as _;
use std::collections::BTreeSet;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Read, Seek, SeekFrom, Write};

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use std::time::UNIX_EPOCH;

use gmeow_action_cache::{ActionCacheError, executable::sha256_file};
use gmeow_cli_core::{ConsoleMode, Reporter};
use gmeow_pipeline::cache::{BUILD_FINGERPRINT, BuildIdentity};
use gmeow_pipeline::run::{RunMode, RunOutputScope, RunReport, run_full_scoped_with_progress};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{SyncMode, SyncOutput, SyncProfile, SyncVerdict};
use gmeow_dev_support::dev_common::{
    fail, project_root, reporter_for, resolve_console, resolve_jobs, write_timings_json,
};

const MANIFEST_VERSION: u32 = 6;
const TELEMETRY_SCHEMA_VERSION: u32 = 2;
const LOCK_ROOT_ENV: &str = "GMEOW_TASK_LOCK_ROOT";
const LOCK_TOKEN_ENV: &str = "GMEOW_TASK_LOCK_TOKEN";
/// The HOST-GLOBAL gate-lock path — one GMEOW gate (`make check`, or the single
/// producer target `make check-sync` on its own) runs on
/// the entire host at a time, regardless of worktree, so sibling-worktree gates cannot
/// interfere. Byte-identical to `crates/xtask/src/main.rs::host_lock_path` so both the
/// `xtask` check runner and this `gmeow-dev sync` writer contend on the SAME file.
///
/// There is deliberately NO override — see the `xtask` copy for why. On a shared
/// machine this lock is the queue, and a hatch out of it is a way for one worktree to
/// starve every other.
///
/// `/var/tmp`, not `/tmp`: both are world-writable + sticky (so the lock stays ONE file
/// for every user and every worktree), but `/tmp` is a tmpfs here, and a tmpfs clear
/// deletes the lock file out from under a LIVE holder — after which a second gate
/// creates a fresh inode and both run. `/var/tmp` is disk-backed and preserved, and
/// sits outside every worktree so no checkout reset can remove it.
fn host_lock_path() -> std::path::PathBuf {
    std::path::PathBuf::from("/var/tmp/gmeow-task/host-runner.lock")
}

/// Whether `pid` names a live process on this host.
fn pid_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

/// The `pid=` field of a lock owner record, when present and parseable.
fn record_pid(record: &str) -> Option<u32> {
    record
        .split_whitespace()
        .find_map(|field| field.strip_prefix("pid="))
        .and_then(|pid| pid.parse().ok())
}

fn open_lock_rw(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

/// Open the host gate-lock file read-write, reaping a PROVABLY stale one.
///
/// The lock directory is sticky + world-writable so a gate started by any user contends
/// on the same file. The failure mode that needs reaping is a leftover file whose
/// permissions deny `open(O_RDWR)` to everyone but its long-dead creator: nobody can
/// take that lock and nobody can release it, so the gate is bricked host-wide. When the
/// open fails AND the owner record is readable AND its pid is not alive, the record is
/// provably stale — unlink and recreate.
///
/// A live recorded owner is never reaped, and an unreadable record is never reaped
/// either: unlinking a file a live process holds an `flock` on would let two gates run
/// at once. Kept in lockstep with the `xtask` copy.
fn open_host_lock_file(path: &Path) -> gmeow_errors::Result<File> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| {
            gmeow_dev_support::error::sync(format!(
                "create host gate-lock directory {}: {e}",
                dir.display()
            ))
        })?;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o1777));
    }
    let open_error = match open_lock_rw(path) {
        Ok(file) => {
            let _ = file.set_permissions(std::fs::Permissions::from_mode(0o0666));
            return Ok(file);
        }
        Err(e) => e,
    };
    let record = std::fs::read_to_string(path).map_err(|_| {
        gmeow_dev_support::error::sync(format!(
            "open host gate lock {}: {open_error}; its owner record is also unreadable, so \
             staleness cannot be proven — remove the file by hand once no GMEOW gate is running",
            path.display()
        ))
    })?;
    match record_pid(&record) {
        Some(pid) if pid_alive(pid) => {
            return Err(gmeow_dev_support::error::sync(format!(
                "open host gate lock {}: {open_error}; it is held by live pid {pid} ({})",
                path.display(),
                record.trim()
            )));
        }
        Some(pid) => {
            std::fs::remove_file(path).map_err(|e| {
                gmeow_dev_support::error::sync(format!(
                    "host gate lock {} names dead owner pid {pid} but cannot be reaped: {e}",
                    path.display()
                ))
            })?;
        }
        None => {
            return Err(gmeow_dev_support::error::sync(format!(
                "open host gate lock {}: {open_error}; its owner record names no pid, so \
                 staleness cannot be proven — remove the file by hand once no GMEOW gate is \
                 running",
                path.display()
            )));
        }
    }
    let file = open_lock_rw(path).map_err(|e| {
        gmeow_dev_support::error::sync(format!(
            "open host gate lock {} after reap: {e}",
            path.display()
        ))
    })?;
    let _ = file.set_permissions(std::fs::Permissions::from_mode(0o0666));
    Ok(file)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FileWitness {
    path: String,
    len: u64,
    modified_ns: u128,
    sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SyncManifest {
    version: u32,
    build_fingerprint: String,
    build_identity: BuildIdentity,
    input_digest: String,
    output: String,
    /// The build profile the manifest witnesses. A release must never be satisfied by
    /// an ordinary run's manifest: the two produce different shipped realizations.
    profile: String,
    language: String,
    strict_checked: bool,
    /// Whether the selected outputs were reconciled to disk, rather than only
    /// rendered and checked in memory.
    materialized: bool,
    docs_rendered: bool,
    managed_roots: Vec<String>,
    files: Vec<FileWitness>,
    /// Deterministic fold over `(path, length, sha256)` for every managed output.
    managed_output_root: String,
    /// Deterministic topological fold of the producing pipeline's immutable receipts.
    stage_receipt_root: String,
}

/// Whether the environment carries the re-entrancy handshake of a `cargo xtask check` for
/// the worktree at `canonical_root`: the runner names that root and a token in the
/// environment of every task it starts. It decides lock re-entrancy only.
fn runs_under_gate(canonical_root: &Path) -> bool {
    std::env::var(LOCK_ROOT_ENV).ok().as_deref() == Some(canonical_root.to_string_lossy().as_ref())
        && std::env::var(LOCK_TOKEN_ENV).is_ok_and(|token| !token.is_empty())
}

/// The pid of the gate runner a host-lock owner record names for the worktree at
/// `canonical_root`: the record's purpose is `check` and its root resolves to that worktree.
fn gate_runner_of(record: &str, canonical_root: &Path) -> Option<u32> {
    let field = |name: &str| {
        record
            .split_whitespace()
            .find_map(|field| field.strip_prefix(name))
    };
    (field("purpose=") == Some("check")
        && field("root=")
            .and_then(|root| Path::new(root).canonicalize().ok())
            .is_some_and(|root| root == canonical_root))
    .then(|| record_pid(record))
    .flatten()
}

/// Whether `ancestor` is this process or one of its ancestors, read from `/proc`.
fn descends_from(ancestor: u32) -> bool {
    let mut pid = std::process::id();
    loop {
        if pid == ancestor {
            return true;
        }
        let Some(parent) = std::fs::read_to_string(format!("/proc/{pid}/status"))
            .ok()
            .and_then(|status| {
                status
                    .lines()
                    .find_map(|line| line.strip_prefix("PPid:"))
                    .and_then(|parent| parent.trim().parse::<u32>().ok())
            })
        else {
            return false;
        };
        if parent == 0 || parent == pid {
            return false;
        }
        pid = parent;
    }
}

/// Whether a running `cargo xtask check` for the worktree at `canonical_root` started this
/// process: the host gate lock's owner record names a gate runner of that worktree, and
/// that runner is an ancestor of this process. An unreadable or unwritten owner record is
/// a refusal.
fn started_by_gate(canonical_root: &Path) -> bool {
    std::fs::read_to_string(host_lock_path())
        .ok()
        .and_then(|record| gate_runner_of(&record, canonical_root))
        .is_some_and(descends_from)
}

/// A process-owned advisory lock. A top-level `cargo xtask check` passes its
/// root/token to descendants, making nested `gmeow-dev sync` calls re-entrant
/// while unrelated processes still fail fast with the recorded owner.
pub(crate) struct TaskLock {
    file: Option<File>,
}

impl TaskLock {
    pub(crate) fn acquire(root: &Path, purpose: &str) -> gmeow_errors::Result<Self> {
        let canonical = root
            .canonicalize()
            .map_err(|e| gmeow_dev_support::error::sync(format!("resolve worktree root: {e}")))?;
        if runs_under_gate(&canonical) {
            return Ok(Self { file: None });
        }

        // HOST-GLOBAL lock: at most one GMEOW gate runs on the whole host at a time, so a
        // standalone `make check-sync` here cannot interfere with a `make check` in
        // ANY sibling worktree. (Re-entrant descendants of a running check skip this via
        // the token check above.)
        use std::os::unix::fs::MetadataExt;
        let path = host_lock_path();
        // Bounded retry: each attempt either wins the flock on the file CURRENTLY at
        // `path` — proven by comparing the held descriptor's (dev, ino) against a fresh
        // stat — or observes that the file was swapped underneath it (a reap by a
        // sibling gate) and starts over. Without the identity check a swap would let the
        // swapper and the previous holder both believe they own the host.
        for _ in 0..3 {
            let mut file = open_host_lock_file(&path)?;
            match file.try_lock() {
                Ok(()) => {
                    let identical = match (file.metadata(), std::fs::metadata(&path)) {
                        (Ok(held), Ok(current)) => {
                            held.dev() == current.dev() && held.ino() == current.ino()
                        }
                        _ => false,
                    };
                    if !identical {
                        let _ = file.unlock();
                        continue;
                    }
                    let owner = format!(
                        "pid={} purpose={purpose} root={}\n",
                        std::process::id(),
                        root.display()
                    );
                    // The flock is what makes the lock host-atomic, so a failed owner
                    // write (a cross-user pre-existing file may deny it) must NOT fail the
                    // acquire. The deferred verdict does not depend on this record:
                    // `started_by_gate` accepts only one whose purpose is `check`.
                    let _ = file
                        .set_len(0)
                        .and_then(|()| file.seek(SeekFrom::Start(0)).map(|_| ()))
                        .and_then(|()| file.write_all(owner.as_bytes()))
                        .and_then(|()| file.flush());
                    return Ok(Self { file: Some(file) });
                }
                Err(TryLockError::WouldBlock) => {
                    let mut owner = String::new();
                    let _ = file.seek(SeekFrom::Start(0));
                    let _ = file.read_to_string(&mut owner);
                    // A dead recorded pid here is a stale RECORD, not a stale lock: the
                    // kernel releases a dead process's flock, so a live process holds it
                    // and simply could not rewrite the owner line. Reclaiming would run
                    // two gates at once, so we refuse and say why.
                    let stale_record = record_pid(&owner).is_some_and(|pid| !pid_alive(pid));
                    return Err(gmeow_dev_support::error::sync(format!(
                        "another GMEOW gate is already running on this host{}{}",
                        if owner.trim().is_empty() {
                            String::new()
                        } else {
                            format!(": {}", owner.trim())
                        },
                        if stale_record {
                            " (the recorded owner pid is no longer alive; the lock is held by a \
                             live process that could not update the record)"
                        } else {
                            ""
                        }
                    )));
                }
                Err(TryLockError::Error(e)) => {
                    return Err(gmeow_dev_support::error::sync(format!(
                        "acquire host gate lock: {e}"
                    )));
                }
            }
        }
        Err(gmeow_dev_support::error::sync(format!(
            "host gate lock {} was replaced repeatedly while acquiring it; refusing to run rather \
             than risk two concurrent gates",
            path.display()
        )))
    }
}

impl Drop for TaskLock {
    fn drop(&mut self) {
        if let Some(file) = &self.file {
            let _ = file.unlock();
        }
    }
}

/// Close one `sync:` stage: always emit the structured `sync_stage` event, and mirror it to
/// the console reporter when verbose output is selected.
fn sync_stage_end(
    reporter: &dyn Reporter,
    verbose: bool,
    stage: &str,
    elapsed: std::time::Duration,
) {
    tracing::info!(
        target: "sync_stage",
        stage,
        event = "end",
        elapsed_ms = elapsed.as_millis(),
        rss_kib = resident_kib(),
        "producer sync stage"
    );
    if verbose {
        reporter.stage_end(stage, elapsed);
    }
}

fn stream_report(reporter: &dyn Reporter, report: &RunReport, include_timings: bool) {
    use std::time::Duration;
    if include_timings {
        for timing in &report.timings {
            reporter.stage_end(
                &timing.phase,
                Duration::from_millis(u64::try_from(timing.elapsed_ms).unwrap_or(u64::MAX)),
            );
        }
    }
    let mut diagnostics = gmeow_errors::Report::new("pipeline");
    for finding in report.findings() {
        diagnostics.add_finding(finding);
    }
    reporter.report(&diagnostics.normalized());
}

/// What a finished pipeline run permits its caller to do with the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunStanding {
    /// The run is clean: its outputs may be witnessed, exported and signed.
    Accepted,
    /// No output drifted (update mode has written every one), and the diagnostic ledger
    /// refuses the run. The tree may be read by a gate task; it is never witnessed,
    /// exported or signed.
    Materialized,
}

/// Report all collected diagnostics and enforce the native producer verdict.
/// Every CLI producer uses this before accepting, exporting or signing output.
pub(crate) fn accept_pipeline_report(
    reporter: &dyn Reporter,
    report: &RunReport,
    include_timings: bool,
) -> Result<(), i32> {
    grade_pipeline_report(reporter, report, include_timings, SyncVerdict::Enforce).map(|_| ())
}

/// Report all collected diagnostics and state what the run permits.
///
/// A clean run is [`RunStanding::Accepted`]. Under [`SyncVerdict::Defer`], a run without
/// drift whose ledger refuses it is [`RunStanding::Materialized`]. Drift is refused under
/// both selections, and under [`SyncVerdict::Enforce`] so is a refusing ledger.
///
/// # Errors
/// The process exit code of a refused run, after its drift is reported.
pub(crate) fn grade_pipeline_report(
    reporter: &dyn Reporter,
    report: &RunReport,
    include_timings: bool,
    verdict: SyncVerdict,
) -> Result<RunStanding, i32> {
    stream_report(reporter, report, include_timings);
    if report.is_clean() {
        return Ok(RunStanding::Accepted);
    }
    if verdict == SyncVerdict::Defer && report.drifted.is_empty() {
        gmeow_cli_core::note(
            reporter,
            "gmeow-dev",
            "gmeow-dev.sync.verdict-deferred",
            "no output drifted and the diagnostics above refuse the run: no clean \
             manifest is written, and `gmeow-dev sync-verdict` fails until a clean run",
        );
        return Ok(RunStanding::Materialized);
    }
    for path in &report.drifted {
        gmeow_cli_core::note(
            reporter,
            "gmeow-dev",
            "gmeow-dev.sync.drift",
            format!("drift {path}"),
        );
    }
    Err(fail(format!(
        "pipeline failed its diagnostic/drift gate ({} drifted artifacts)",
        report.drifted.len()
    )))
}

/// `gmeow-dev sync`: update locally, check in CI, and produce all projections by default.
#[expect(clippy::too_many_arguments)]
pub(crate) fn sync(
    requested_mode: Option<SyncMode>,
    output: SyncOutput,
    profile: SyncProfile,
    verdict: SyncVerdict,
    jobs: Option<usize>,
    lang: Option<&str>,
    timings_json: Option<&Path>,
    metadata: bool,
    list_paths: bool,
    verbose: bool,
    console: Option<ConsoleMode>,
) -> i32 {
    let root = project_root();
    if list_paths {
        println!("{}", gmeow_pipeline::retained_product_paths().join(" "));
        return 0;
    }
    if metadata {
        let records = match gmeow_pipeline::generator_metadata(&root) {
            Ok(records) => records,
            Err(e) => return fail(format!("generator metadata failed: {e}")),
        };
        for record in records {
            match generator_metadata_json(&record) {
                Ok(line) => println!("{line}"),
                Err(e) => return fail(format!("serialize generator metadata: {e}")),
            }
        }
        return 0;
    }

    // A deferred verdict is the gate's selection: the runner that asks for it also runs
    // `sync-verdict` and fails on it. Any other caller would accept a refused tree, and a
    // wider scope would go on to seal the documentation over it.
    if verdict == SyncVerdict::Defer {
        if output != SyncOutput::Generated {
            return fail(
                "sync: `--verdict defer` is honoured for `--outputs generated` only: the \
                 wider scopes finish by sealing the tree",
            );
        }
        if !root
            .canonicalize()
            .is_ok_and(|canonical| started_by_gate(&canonical))
        {
            return fail(
                "sync: `--verdict defer` is honoured only for the producer a running \
                 `make check` of this worktree starts, which grades the verdict in its own \
                 task: the host gate lock's owner record names no gate runner of this \
                 worktree among this process's ancestors",
            );
        }
    }
    let mode = requested_mode.unwrap_or_else(default_mode);
    let jobs = match resolve_jobs(jobs) {
        Ok(jobs) => jobs,
        Err(code) => return code,
    };
    let _lock = match TaskLock::acquire(&root, "sync") {
        Ok(lock) => lock,
        Err(e) => return fail(e),
    };
    let reporter: Arc<dyn Reporter> = Arc::from(reporter_for(resolve_console(console)));
    let path_check_started = Instant::now();
    if verbose {
        reporter.stage_start("sync:source-paths");
    }
    let path_report = match gmeow_slicetest::repository::check_authored_source_paths(&root) {
        Ok(report) => report,
        Err(error) => return fail(format!("inspect authored source paths: {error:#}")),
    };
    if !path_report.ok() {
        reporter.report(&path_report.normalized());
        return 1;
    }
    sync_stage_end(
        &*reporter,
        verbose,
        "sync:source-paths",
        path_check_started.elapsed(),
    );
    // The committed dictionary winner table is checked against the source tree before
    // anything builds: a table measured under another PurRDF resolution would otherwise
    // fail only when `stage-medium-dictionaries` runs, after every stage before it.
    let table_check_started = Instant::now();
    if verbose {
        reporter.stage_start("sync:committed-winner-table");
    }
    if let Err(e) = gmeow_pipeline::medium::sweep::check_committed_table(&root) {
        return fail(format!("committed dictionary winner table: {e}"));
    }
    sync_stage_end(
        &*reporter,
        verbose,
        "sync:committed-winner-table",
        table_check_started.elapsed(),
    );
    let language = lang
        .map(str::to_owned)
        .or_else(|| std::env::var("GMEOW_LANG").ok())
        .unwrap_or_else(|| "default".to_string());
    let input_started = Instant::now();
    if verbose {
        reporter.stage_start("sync:hash-inputs");
    }
    let input_digest = match sync_input_digest(&root, output) {
        Ok(digest) => digest,
        Err(e) => return fail(format!("hash sync inputs: {e}")),
    };
    sync_stage_end(
        &*reporter,
        verbose,
        "sync:hash-inputs",
        input_started.elapsed(),
    );
    let manifest_path = manifest_path(&root, output, profile, &language);
    let manifest_started = Instant::now();
    if verbose {
        reporter.stage_start("sync:validate-manifest");
    }
    let current_manifest = std::fs::read(&manifest_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<SyncManifest>(&bytes).ok())
        .filter(|manifest| {
            manifest_is_current(
                &root,
                manifest,
                mode,
                output,
                profile,
                &language,
                &input_digest,
            )
        });
    sync_stage_end(
        &*reporter,
        verbose,
        "sync:validate-manifest",
        manifest_started.elapsed(),
    );
    let output_scope = match output {
        SyncOutput::All => RunOutputScope::All,
        SyncOutput::Generated | SyncOutput::Docs => RunOutputScope::Committed,
    };
    if let Some(manifest) = current_manifest {
        println!(
            "sync: clean manifest hit (mode={}, output={}); pipeline and docs skipped",
            mode.as_str(),
            output.as_str()
        );
        if let Some(path) = timings_json {
            let output_bytes = manifest.files.iter().map(|file| file.len).sum::<u64>();
            let payload = purrdf_lex::json::Value::from(
                purrdf_lex::json::Object::new()
                    .with("schema_version", TELEMETRY_SCHEMA_VERSION)
                    .with("command", "sync")
                    .with("mode", mode.as_str())
                    .with("output", output.as_str())
                    .with("language", language)
                    .with("cache_hit", true)
                    .with("pipeline_runs", 0)
                    .with("build_identity", manifest.build_identity.to_json())
                    .with("input_digest", manifest.input_digest.as_str())
                    .with("stage_receipt_root", manifest.stage_receipt_root.as_str())
                    .with("managed_output_root", manifest.managed_output_root.as_str())
                    .with("managed_output_count", manifest.files.len())
                    .with("managed_output_bytes", output_bytes)
                    .with("critical_path_ms", 0)
                    .with("stages", purrdf_lex::json::Value::Array(vec![]))
                    .with("stage_phases", purrdf_lex::json::Value::Array(vec![]))
                    .with("stage_receipts", purrdf_lex::json::Value::Array(vec![]))
                    .with("levels", purrdf_lex::json::Value::Array(vec![]))
                    .with(
                        "deterministic_work",
                        purrdf_lex::json::Value::from(
                            purrdf_lex::json::Object::new()
                                .with("input_digest", manifest.input_digest.as_str())
                                .with("stage_receipt_root", manifest.stage_receipt_root.as_str())
                                .with("managed_output_root", manifest.managed_output_root.as_str())
                                .with("managed_output_count", manifest.files.len())
                                .with("managed_output_bytes", output_bytes)
                                .with("stage_receipts", purrdf_lex::json::Value::Array(vec![])),
                        ),
                    )
                    .with(
                        "observations",
                        purrdf_lex::json::Value::from(
                            purrdf_lex::json::Object::new()
                                .with("manifest_hit", true)
                                .with("pipeline_runs", 0)
                                .with("critical_path_ms", 0)
                                .with("stages", purrdf_lex::json::Value::Array(vec![]))
                                .with("stage_phases", purrdf_lex::json::Value::Array(vec![]))
                                .with("levels", purrdf_lex::json::Value::Array(vec![])),
                        ),
                    ),
            );
            let code = write_timings_json(path, &payload);
            if code != 0 {
                return code;
            }
        }
        return 0;
    }

    // The manifest of this selection is not current, so it is withdrawn before the
    // pipeline starts: a run that is refused, fails or is killed leaves no manifest of an
    // earlier run for `sync_verdict` to read.
    match std::fs::remove_file(&manifest_path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return fail(format!(
                "withdraw the stale manifest {}: {e}",
                manifest_path.display()
            ));
        }
    }
    let run_mode = match mode {
        SyncMode::Update => RunMode::Update,
        SyncMode::Check => RunMode::Check,
    };
    let progress = verbose.then(|| Arc::clone(&reporter));
    let report = match run_full_scoped_with_progress(
        &root,
        jobs,
        run_mode,
        output_scope,
        profile.build_profile(),
        progress.as_ref(),
    ) {
        Ok(report) => report,
        Err(e) => return fail(format!("sync pipeline failed: {e}")),
    };
    let standing = match grade_pipeline_report(reporter.as_ref(), &report, !verbose, verdict) {
        Ok(standing) => standing,
        Err(code) => return code,
    };

    if let Err(e) = reconcile_owned_tree(
        &root,
        "packages/python/gmeow_models",
        &report.output_paths,
        mode == SyncMode::Update,
    ) {
        return fail(e);
    }
    // A materialized run stops here: the manifest below witnesses a clean run only, so a
    // later invocation runs the pipeline again and `sync_verdict` refuses the tree.
    if standing == RunStanding::Materialized {
        if let Some(path) = timings_json {
            gmeow_cli_core::note(
                reporter.as_ref(),
                "gmeow-dev",
                "gmeow-dev.sync.verdict-deferred",
                format!(
                    "{} is not written: timings are recorded for an accepted run",
                    path.display()
                ),
            );
        }
        return 0;
    }

    let docs_rendered = matches!(output, SyncOutput::All | SyncOutput::Docs);
    let docs_report = if docs_rendered {
        let docs_started = Instant::now();
        if verbose {
            reporter.stage_start("sync:docs");
        }
        let result = crate::dev_project::sync_docs(mode == SyncMode::Update, lang);
        if result.is_ok() {
            sync_stage_end(&*reporter, verbose, "sync:docs", docs_started.elapsed());
        }
        match result {
            Ok(report) => report,
            Err(code) => return code,
        }
    } else {
        crate::dev_project::DocsSyncReport::default()
    };

    let mut logical_outputs = report
        .output_paths
        .iter()
        .filter(|path| pipeline_output_selected(output, path))
        .cloned()
        .collect::<Vec<_>>();
    if mode == SyncMode::Update {
        logical_outputs.extend(docs_report.output_paths.iter().cloned());
    }
    let managed_roots = managed_roots(output, mode);
    let files = match capture_outputs(&root, &logical_outputs, &managed_roots) {
        Ok(files) => files,
        Err(e) => return fail(format!("capture sync outputs: {e}")),
    };
    let final_hash_started = Instant::now();
    if verbose {
        reporter.stage_start("sync:rehash-inputs");
    }
    let final_input_digest = match sync_input_digest(&root, output) {
        Ok(digest) => digest,
        Err(e) => return fail(format!("rehash synchronized inputs: {e}")),
    };
    sync_stage_end(
        &*reporter,
        verbose,
        "sync:rehash-inputs",
        final_hash_started.elapsed(),
    );
    let managed_output_root = managed_output_root(&files);
    let manifest = SyncManifest {
        version: MANIFEST_VERSION,
        build_fingerprint: BUILD_FINGERPRINT.to_string(),
        build_identity: BuildIdentity::current(),
        input_digest: final_input_digest,
        output: output.as_str().to_string(),
        profile: profile.as_str().to_string(),
        language,
        strict_checked: true,
        materialized: mode == SyncMode::Update,
        docs_rendered,
        managed_roots,
        files,
        managed_output_root,
        stage_receipt_root: report.stage_receipt_root.clone(),
    };
    let write_manifest_started = Instant::now();
    if verbose {
        reporter.stage_start("sync:write-manifest");
    }
    if let Err(e) = write_manifest(&manifest_path, &manifest) {
        return fail(format!("write sync manifest: {e}"));
    }
    sync_stage_end(
        &*reporter,
        verbose,
        "sync:write-manifest",
        write_manifest_started.elapsed(),
    );

    let total_produced = report.produced + docs_report.reconciliation.produced;
    let total_written = report.written + docs_report.reconciliation.written;
    let total_unchanged = report.skipped_writes + docs_report.reconciliation.unchanged;
    let total_removed = report.removed + docs_report.reconciliation.removed;
    if let Some(path) = timings_json {
        let timings = report
            .timings
            .iter()
            .map(|timing| {
                purrdf_lex::json::Value::from(
                    purrdf_lex::json::Object::new()
                        .with("phase", timing.phase.as_str())
                        .with("elapsed_ms", timing.elapsed_ms)
                        .with("metadata", timing.metadata.as_deref()),
                )
            })
            .collect::<Vec<_>>();
        let stages = report
            .stage_timings
            .iter()
            .map(|stage| {
                purrdf_lex::json::Value::from(
                    purrdf_lex::json::Object::new()
                        .with("level", stage.level)
                        .with("stage", stage.stage_id.as_str())
                        .with("elapsed_ms", stage.elapsed_ms)
                        .with("cached", stage.cached)
                        .with("cache_outcome", stage.cache_outcome.as_str())
                        .with("cache_read_bytes", stage.cache_read_bytes)
                        .with("cache_write_bytes", stage.cache_write_bytes)
                        .with(
                            "cache_hydration_rss_delta_kib",
                            stage.cache_hydration_rss_delta_kib,
                        ),
                )
            })
            .collect::<Vec<_>>();
        let levels = report
            .level_timings
            .iter()
            .map(|level| {
                purrdf_lex::json::Value::from(
                    purrdf_lex::json::Object::new()
                        .with("level", level.level)
                        .with("elapsed_ms", level.elapsed_ms)
                        .with("critical_stage", level.critical_stage.as_str()),
                )
            })
            .collect::<Vec<_>>();
        let stage_phases = report
            .stage_phase_timings
            .iter()
            .map(|phase| {
                purrdf_lex::json::Value::from(
                    purrdf_lex::json::Object::new()
                        .with("stage", phase.stage_id.as_str())
                        .with("phase", phase.phase.as_str())
                        .with("elapsed_ms", phase.elapsed_ms)
                        .with("work_metadata", phase.metadata.as_deref()),
                )
            })
            .collect::<Vec<_>>();
        let stage_work = report
            .stage_phase_timings
            .iter()
            .filter_map(|phase| {
                phase.metadata.as_ref().map(|metadata| {
                    purrdf_lex::json::Value::from(
                        purrdf_lex::json::Object::new()
                            .with("stage", phase.stage_id.as_str())
                            .with("phase", phase.phase.as_str())
                            .with("work_metadata", metadata),
                    )
                })
            })
            .collect::<Vec<_>>();
        let stage_phase_observations = report
            .stage_phase_timings
            .iter()
            .map(|phase| {
                purrdf_lex::json::Value::from(
                    purrdf_lex::json::Object::new()
                        .with("stage", phase.stage_id.as_str())
                        .with("phase", phase.phase.as_str())
                        .with("elapsed_ms", phase.elapsed_ms),
                )
            })
            .collect::<Vec<_>>();
        // Resident memory and product sizes are observations of this execution. They
        // are written under `observations` only, never under `deterministic_work`.
        let stage_memory = report
            .stage_memory
            .iter()
            .map(stage_memory_observation)
            .collect::<Vec<_>>();
        let critical_path_ms = report
            .level_timings
            .iter()
            .map(|level| level.elapsed_ms)
            .sum::<u128>();
        let executed_stage_count = report
            .stage_timings
            .iter()
            .filter(|stage| !stage.cached)
            .count();
        let hydrated_stage_count = report
            .stage_timings
            .iter()
            .filter(|stage| stage.cached)
            .count();
        let cache_read_bytes = report
            .stage_timings
            .iter()
            .map(|stage| stage.cache_read_bytes)
            .sum::<u64>();
        let cache_write_bytes = report
            .stage_timings
            .iter()
            .map(|stage| stage.cache_write_bytes)
            .sum::<u64>();
        let managed_output_bytes = manifest.files.iter().map(|file| file.len).sum::<u64>();
        let payload = purrdf_lex::json::Value::from(
            purrdf_lex::json::Object::new()
                .with("schema_version", TELEMETRY_SCHEMA_VERSION)
                .with("command", "sync")
                .with("mode", mode.as_str())
                .with("output", output.as_str())
                .with("language", manifest.language.as_str())
                .with("cache_hit", false)
                .with("pipeline_runs", 1)
                .with("build_identity", manifest.build_identity.to_json())
                .with("input_digest", manifest.input_digest.as_str())
                .with("stage_receipt_root", manifest.stage_receipt_root.as_str())
                .with("managed_output_root", manifest.managed_output_root.as_str())
                .with("managed_output_count", manifest.files.len())
                .with("managed_output_bytes", managed_output_bytes)
                .with("executed_stage_count", executed_stage_count)
                .with("hydrated_stage_count", hydrated_stage_count)
                .with("cache_read_bytes", cache_read_bytes)
                .with("cache_write_bytes", cache_write_bytes)
                .with("critical_path_ms", critical_path_ms)
                .with("produced", total_produced)
                .with("written", total_written)
                .with("unchanged", total_unchanged)
                .with("removed", total_removed)
                .with("stages", stages.to_json())
                .with("stage_phases", stage_phases.to_json())
                .with("stage_receipts", report.stage_receipts.to_json())
                .with("levels", levels.to_json())
                .with("timings", timings.to_json())
                .with(
                    "deterministic_work",
                    purrdf_lex::json::Value::from(
                        purrdf_lex::json::Object::new()
                            .with("input_digest", manifest.input_digest.as_str())
                            .with("stage_receipt_root", manifest.stage_receipt_root.as_str())
                            .with("managed_output_root", manifest.managed_output_root.as_str())
                            .with("managed_output_count", manifest.files.len())
                            .with("managed_output_bytes", managed_output_bytes)
                            .with("stage_receipts", report.stage_receipts.to_json())
                            .with("stage_work", stage_work.to_json()),
                    ),
                )
                .with(
                    "observations",
                    purrdf_lex::json::Value::from(
                        purrdf_lex::json::Object::new()
                            .with("manifest_hit", false)
                            .with("pipeline_runs", 1)
                            .with("executed_stage_count", executed_stage_count)
                            .with("hydrated_stage_count", hydrated_stage_count)
                            .with("cache_read_bytes", cache_read_bytes)
                            .with("cache_write_bytes", cache_write_bytes)
                            .with("critical_path_ms", critical_path_ms)
                            .with("stages", stages.to_json())
                            .with("stage_phases", stage_phase_observations.to_json())
                            .with("stage_memory", stage_memory.to_json())
                            .with("levels", levels.to_json())
                            .with("timings", timings.to_json()),
                    ),
                ),
        );
        let code = write_timings_json(path, &payload);
        if code != 0 {
            return code;
        }
    }
    println!(
        "sync: mode={}, output={}, pipeline-runs=1, produced={}, written={}, unchanged={}, removed={}",
        mode.as_str(),
        output.as_str(),
        total_produced,
        total_written,
        total_unchanged,
        total_removed
    );
    0
}

/// One memory record as it is written to `observations.stage_memory` of the timings
/// JSON. A figure the host could not supply is `null`: the resident sizes without Linux
/// procfs, and the allocator totals without the producer allocator.
fn stage_memory_observation(
    made: &gmeow_pipeline::memory_record::MemoryRecord,
) -> purrdf_lex::json::Value {
    let product = made.product.map(|footprint| {
        purrdf_lex::json::Value::from(
            purrdf_lex::json::Object::new()
                .with("quads", footprint.quads)
                .with("terms", footprint.terms)
                .with("dataset_payload_bytes", footprint.dataset_payload_bytes)
                .with("committed_lane_bytes", footprint.committed_lane_bytes)
                .with("internal_lane_bytes", footprint.internal_lane_bytes)
                .with("carrier_released", footprint.carrier_released),
        )
    });
    let released = made.released.map(|freed| {
        purrdf_lex::json::Value::from(
            purrdf_lex::json::Object::new()
                .with("quads", freed.quads)
                .with("terms", freed.terms)
                .with("committed_lane_bytes", freed.committed_lane_bytes)
                .with("internal_lane_bytes", freed.internal_lane_bytes)
                .with("representation_records", freed.representation_records)
                .with(
                    "representation_payload_bytes",
                    freed.representation_payload_bytes,
                ),
        )
    });
    let reclaim = made.reclaim.map(|returned| {
        purrdf_lex::json::Value::from(
            purrdf_lex::json::Object::new()
                .with("rss_before_kib", returned.rss_before_kib)
                .with("elapsed_us", returned.elapsed_us),
        )
    });
    purrdf_lex::json::Value::from(
        purrdf_lex::json::Object::new()
            .with("pid", made.pid)
            .with("seq", made.seq)
            .with("stage", made.stage_id.as_str())
            .with("event", made.event.as_str())
            .with("phase", made.phase.as_deref())
            .with("rss_kib", made.process.rss_kib)
            .with("peak_rss_kib", made.process.peak_rss_kib)
            .with(
                "allocator_live_bytes",
                made.allocator.map(|totals| totals.live_bytes),
            )
            .with(
                "allocator_free_bytes",
                made.allocator.map(|totals| totals.free_bytes),
            )
            .with("product", product)
            .with("released", released)
            .with("reclaim", reclaim),
    )
}

fn default_mode() -> SyncMode {
    // One reading of `CI` in the workspace: the same predicate the branch-versus-base
    // gates consult to decide whether an absent comparand is a skip or a hard failure.
    if gmeow_pipeline::branch_base::ci_declared() {
        SyncMode::Check
    } else {
        SyncMode::Update
    }
}

fn manifest_path(root: &Path, output: SyncOutput, profile: SyncProfile, language: &str) -> PathBuf {
    let safe_language = language
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>();
    root.join(".cache/gmeow-sync/manifests").join(format!(
        "{}-{}-{safe_language}.json",
        output.as_str(),
        profile.as_str()
    ))
}

/// The receipt root of the run the synchronization manifest of this selection witnesses,
/// proven current: the manifest must be of this build, and its input digest must equal the
/// digest of the authored inputs on disk now. Reads the manifest and the authored inputs;
/// it never runs the pipeline.
///
/// # Errors
/// An absent, unreadable, unstamped or stale manifest.
pub(crate) fn witnessed_receipt_root(
    root: &Path,
    output: SyncOutput,
    profile: SyncProfile,
    language: &str,
) -> gmeow_errors::Result<String> {
    let path = manifest_path(root, output, profile, language);
    let fail = |detail: String| {
        gmeow_dev_support::error::sync(format!(
            "synchronization manifest {}: {detail}; run `make check-sync SYNC_MODE=update` first",
            path.display()
        ))
    };
    let bytes = std::fs::read(&path).map_err(|e| fail(format!("cannot be read ({e})")))?;
    let manifest: SyncManifest =
        serde_json::from_slice(&bytes).map_err(|e| fail(format!("does not parse ({e})")))?;
    if manifest.version != MANIFEST_VERSION
        || manifest.build_fingerprint != BUILD_FINGERPRINT
        || manifest.build_identity != BuildIdentity::current()
    {
        return Err(fail("was written by another build".to_owned()));
    }
    let input_digest = sync_input_digest(root, output)
        .map_err(|e| fail(format!("authored inputs cannot be hashed ({e})")))?;
    if manifest.input_digest != input_digest {
        return Err(fail(
            "is stale: the authored inputs changed since it was written".to_owned(),
        ));
    }
    if !gmeow_build_inputs::is_hex_digest(&manifest.stage_receipt_root) {
        return Err(fail("carries no stage receipt root".to_owned()));
    }
    Ok(manifest.stage_receipt_root)
}

/// `gmeow-dev sync-verdict`: whether a clean synchronization of this selection stands.
/// Every synchronization that runs the pipeline withdraws the manifest of its own selection
/// first, so a standing manifest is of the last run of that selection.
///
/// Returns 0 when the manifest of the selected output and profile is current, which only a
/// clean run writes, and 1 otherwise. Reads the manifest and the authored inputs; it never
/// runs the pipeline.
pub(crate) fn sync_verdict(output: SyncOutput, profile: SyncProfile) -> i32 {
    let root = project_root();
    let language = std::env::var("GMEOW_LANG").unwrap_or_else(|_| "default".to_owned());
    match witnessed_receipt_root(&root, output, profile, &language) {
        Ok(receipt_root) => {
            println!("sync-verdict: a clean synchronization stands (receipt root {receipt_root})");
            0
        }
        Err(error) => fail(format!(
            "sync-verdict: no clean synchronization stands: {error:#}. A run whose \
             diagnostics refuse it writes no manifest; its findings are in the \
             synchronization's own report"
        )),
    }
}

fn pipeline_output_selected(output: SyncOutput, path: &str) -> bool {
    output == SyncOutput::All || !path.starts_with("dist/")
}

fn managed_roots(output: SyncOutput, mode: SyncMode) -> Vec<String> {
    let mut roots = vec![
        "generated".to_string(),
        "packages/python/gmeow_models".to_string(),
    ];
    if mode == SyncMode::Update && matches!(output, SyncOutput::All | SyncOutput::Docs) {
        roots.push("ontology-docs".to_string());
        roots.push("dist/gmeow-docs".to_string());
    }
    roots
}

fn reconcile_owned_tree(
    root: &Path,
    owned_root: &str,
    logical_outputs: &[String],
    update: bool,
) -> gmeow_errors::Result<()> {
    let prefix = format!("{owned_root}/");
    let expected = logical_outputs
        .iter()
        .filter(|path| path.starts_with(&prefix))
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut current = Vec::new();
    collect_files(&root.join(owned_root), root, &mut current);
    let stale = current
        .iter()
        .filter(|path| !expected.contains(path.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    if stale.is_empty() {
        return Ok(());
    }
    if !update {
        return Err(gmeow_dev_support::error::sync(format!(
            "sync found {} stale artifact(s) under {owned_root}: {}",
            stale.len(),
            stale.join(", ")
        )));
    }
    for rel in stale {
        std::fs::remove_file(root.join(&rel)).map_err(|e| {
            gmeow_dev_support::error::sync(format!("remove stale synchronized artifact {rel}: {e}"))
        })?;
    }
    prune_empty_dirs(&root.join(owned_root)).map_err(|e| {
        gmeow_dev_support::error::sync(format!(
            "prune empty synchronized directories under {owned_root}: {e}"
        ))
    })?;
    Ok(())
}

fn prune_empty_dirs(dir: &Path) -> std::io::Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let mut children = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    children.sort();
    for child in children {
        prune_empty_dirs(&child)?;
        match std::fs::remove_dir(&child) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::DirectoryNotEmpty => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn manifest_is_current(
    root: &Path,
    manifest: &SyncManifest,
    mode: SyncMode,
    output: SyncOutput,
    profile: SyncProfile,
    language: &str,
    input_digest: &str,
) -> bool {
    if manifest.version != MANIFEST_VERSION
        || manifest.build_fingerprint != BUILD_FINGERPRINT
        || manifest.build_identity != BuildIdentity::current()
        || manifest.input_digest != input_digest
        || manifest.output != output.as_str()
        || manifest.profile != profile.as_str()
        || manifest.language != language
        || (mode == SyncMode::Check && !manifest.strict_checked)
        || (mode == SyncMode::Update && !manifest.materialized)
        || (matches!(output, SyncOutput::All | SyncOutput::Docs) && !manifest.docs_rendered)
        || manifest.managed_output_root != managed_output_root(&manifest.files)
        || !gmeow_build_inputs::is_hex_digest(&manifest.stage_receipt_root)
    {
        return false;
    }

    let expected = manifest
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect::<BTreeSet<_>>();
    for managed in &manifest.managed_roots {
        let mut current = Vec::new();
        collect_files(&root.join(managed), root, &mut current);
        current.retain(|path| !is_docs_finish_output(path));
        if current.iter().map(String::as_str).collect::<BTreeSet<_>>()
            != expected
                .iter()
                .copied()
                .filter(|path| *path == managed || path.starts_with(&format!("{managed}/")))
                .collect::<BTreeSet<_>>()
        {
            return false;
        }
    }

    manifest.files.iter().all(|witness| {
        let path = root.join(&witness.path);
        let Ok(metadata) = std::fs::metadata(&path) else {
            return false;
        };
        if metadata.len() == witness.len && modified_ns(&metadata) == witness.modified_ns {
            return true;
        }
        sha256_file(&path).is_ok_and(|digest| digest == witness.sha256)
    })
}

fn managed_output_root(files: &[FileWitness]) -> String {
    let mut rows = files
        .iter()
        .map(|file| (file.path.as_str(), file.len, file.sha256.as_str()))
        .collect::<Vec<_>>();
    rows.sort_unstable();
    let mut hasher = Sha256::new();
    hasher.update(b"gmeow:sync-managed-output-root:v1\x1f");
    for (path, len, digest) in rows {
        hasher.update(path.as_bytes());
        hasher.update(b"\x1f");
        hasher.update(len.to_le_bytes());
        hasher.update(b"\x1f");
        hasher.update(digest.as_bytes());
        hasher.update(b"\x1e");
    }
    purrdf_hash::hex::encode(&hasher.finalize())
}

/// The two documentation files `docs-finish` writes after a docs sync: the compiled PDF
/// and the sealed manifest. They are written after sync's witnesses exist, so sync neither
/// captures nor compares them; `docs-finish` verifies both in the same mode.
const DOCS_FINISH_OUTPUTS: [&str; 2] = [
    "dist/gmeow-docs/pdf/gmeow.pdf",
    "dist/gmeow-docs/manifest/docs-manifest.ttl",
];

fn is_docs_finish_output(path: &str) -> bool {
    DOCS_FINISH_OUTPUTS.contains(&path)
}

fn capture_outputs(
    root: &Path,
    logical_outputs: &[String],
    managed_roots: &[String],
) -> Result<Vec<FileWitness>, ActionCacheError> {
    let mut paths = logical_outputs
        .iter()
        .filter(|path| root.join(path).is_file())
        .cloned()
        .collect::<Vec<_>>();
    for managed in managed_roots {
        collect_files(&root.join(managed), root, &mut paths);
    }
    paths.retain(|path| !is_docs_finish_output(path));
    paths.sort();
    paths.dedup();
    paths
        .into_iter()
        .map(|path| {
            let absolute = root.join(&path);
            let metadata = std::fs::metadata(&absolute)?;
            Ok(FileWitness {
                path,
                len: metadata.len(),
                modified_ns: modified_ns(&metadata),
                sha256: sha256_file(&absolute)?,
            })
        })
        .collect()
}

fn modified_ns(metadata: &std::fs::Metadata) -> u128 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos())
}

fn sync_input_digest(root: &Path, output: SyncOutput) -> std::io::Result<String> {
    let paths = declared_sync_input_files(root, output)?;
    let mut hasher = Sha256::new();
    hasher.update(b"gmeow:sync-input-closure:v5\x1f");
    hasher.update(BUILD_FINGERPRINT.as_bytes());
    hasher.update(b"\x1f");
    hasher.update(output.as_str().as_bytes());
    hasher.update(b"\x1e");
    for path in paths {
        let rel = path.strip_prefix(root).map_err(|_| {
            std::io::Error::other(format!(
                "declared sync input {} escapes repository root {}",
                path.display(),
                root.display()
            ))
        })?;
        let rel = rel.to_string_lossy().replace('\\', "/");
        let bytes = std::fs::read(&path)?;
        hasher.update(rel.as_bytes());
        hasher.update(b"\x1f");
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
        hasher.update(b"\x1e");
    }
    Ok(purrdf_hash::hex::encode(&hasher.finalize()))
}

/// Resolve the exact source closure selected by synchronization.
///
/// The generated profile is the normal pre-commit / `make check` boundary. Its
/// inputs are the union of every bound production stage's own `input_files()`
/// declaration; executable semantics, Cargo/toolchain state, and transitive local
/// library dependencies are already sealed by [`BUILD_FINGERPRINT`]. This avoids the
/// old blanket `crates/` + `tests/` census, under which editing an unrelated Rust test
/// harness invalidated a byte-identical ontology corpus and imposed a full pipeline
/// run before tests could start.
///
/// External documentation additionally reads two build-produced serialization files
/// after the pipeline. They are explicit inputs to that selected branch. Every other
/// docs source is already in a bound stage declaration because the same docs model and
/// assets are embedded into the shipped carrier.
fn declared_sync_input_files(root: &Path, output: SyncOutput) -> std::io::Result<Vec<PathBuf>> {
    let spec = gmeow_pipeline::run::full_spec();
    let graph = spec
        .validate()
        .map_err(|error| std::io::Error::other(format!("validate bound pipeline: {error}")))?;
    let registry = gmeow_pipeline::registry::default_registry();
    let bound = gmeow_pipeline::loader::bind(&spec, &graph, &registry)
        .map_err(|error| std::io::Error::other(format!("bind pipeline inputs: {error}")))?;

    let mut paths = Vec::new();
    for stage in bound {
        paths.extend(stage.input_files(root).map_err(|error| {
            std::io::Error::other(format!(
                "enumerate declared inputs for {}: {error}",
                stage.id()
            ))
        })?);
    }
    if matches!(output, SyncOutput::All | SyncOutput::Docs) {
        for relative in [
            gmeow_pipeline::stages::yaml_ld::JSON_LD_PATH,
            gmeow_pipeline::stages::yaml_ld::YAML_LD_PATH,
            // `sync_docs` is the post-pipeline renderer. Its local orchestration is
            // intentionally outside the pipeline library's build fingerprint, so bind
            // the few source modules that can change this selected branch's bytes.
            "crates/gmeow-dev-cli/src/dev_common.rs",
            "crates/gmeow-dev-cli/src/dev_project.rs",
            "crates/gmeow-dev-cli/src/dev_sync.rs",
        ] {
            let path = root.join(relative);
            if path.is_file() {
                paths.push(path);
            }
        }
    }
    paths.sort();
    paths.dedup();
    Ok(paths)
}

fn collect_files(dir: &Path, root: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            if path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with('.'))
            {
                continue;
            }
            collect_files(&path, root, out);
        } else if path.is_file() {
            out.push(
                path.strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
}

/// Encode one complete metadata record; stdout supplies its terminal newline.
fn generator_metadata_json(record: &gmeow_pipeline::GeneratorMetadata) -> std::io::Result<String> {
    let mut resident = purrdf_lex::allocation::Resident;
    let mut memory = purrdf_lex::allocation::Memory::new(&mut resident);
    purrdf_lex::json::write_with_memory(
        &record.to_json(),
        purrdf_lex::json::Format::COMPACT,
        &mut memory,
    )
    .map_err(std::io::Error::other)
}

fn write_manifest(path: &Path, manifest: &SyncManifest) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(manifest)?;
    if std::fs::read(path).is_ok_and(|existing| existing == bytes) {
        return Ok(());
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".sync-manifest-{}.tmp", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, path)
}

#[path = "dev_sync.tests.rs"]
#[cfg(test)]
mod tests;

/// Resident set size of this process in KiB, read from `/proc/self/status`; 0 when unreadable.
fn resident_kib() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("VmRSS:"))
                .and_then(|v| v.split_whitespace().next()?.parse().ok())
        })
        .unwrap_or(0)
}
