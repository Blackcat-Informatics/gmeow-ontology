// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! A native DAG runner for the full host gate. It owns the
//! HOST-GLOBAL gate lock (`make check` and a standalone `make check-sync` mutually
//! exclude across every worktree on the machine — see [`host_lock_path`]), and
//! schedules the gate's tasks
//! concurrently under their ACCURATE dependencies, without imposing a thread cap on
//! any child tool.
//!
//! # Dependency doctrine
//!
//! A task depends on `sync` if and only if it READS a `generated/` artifact. Every
//! edge in [`CHECK_DAG`] is justified in a comment naming the exact read. Tasks that
//! only read authored sources (`slices/`, `crates/`, `docs/`, `i18n/`, `shapes/`)
//! are [`ROOT`] and start immediately, concurrently with the synchronization pass
//! itself.
//!
//! `sync` answers whether the tree is materialized; `sync-verdict` answers whether the
//! pass's diagnostics accept it, and depends on `sync` for the manifest that pass writes.
//! A task depends on `sync-verdict` if and only if it requires a record that only a clean
//! pass writes, so under the `generated` output scope a refused tree is still graded by
//! every task that reads it. Under a wider scope the producer enforces its verdict and a
//! refused pass fails `sync`. The final report waits for every task.

mod cli;
mod evidence;
mod producer;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, Metadata, OpenOptions, TryLockError};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const LOCK_ROOT_ENV: &str = "GMEOW_TASK_LOCK_ROOT";
const LOCK_TOKEN_ENV: &str = "GMEOW_TASK_LOCK_TOKEN";

/// The HOST-GLOBAL gate-lock path. `make check` and the single producer target
/// (`make check-sync`, which runs `gmeow-dev sync`) take THIS lock, so at most ONE
/// GMEOW gate runs on the entire host at a time — regardless of worktree —
/// and concurrent gates in sibling worktrees can never interfere (shared build/target
/// contention, disk pressure, or a mid-flight bundle regeneration another worktree
/// reads).
///
/// There is deliberately NO override. A gate takes every CPU on the box by design, so
/// two concurrent gates are slower in aggregate than two serialized ones, and a gate
/// starved of CPU goes red on timing rather than on content — which teaches everyone to
/// re-run reds instead of reading them. On a shared machine this lock is the QUEUE, and
/// an escape hatch from it is a way for one worktree to take the host from everybody
/// else. CI needs no hatch either: a runner is single-tenant, so it acquires this lock
/// uncontended. Kept byte-identical to the `gmeow-dev` copy so both agree.
///
/// # Why `/var/tmp`, not `/tmp`
///
/// The lock must be (a) one file for the whole host — every user, every worktree — and
/// (b) durable for the whole life of a gate run. `/tmp` satisfies (a) but not (b): on
/// this platform it is a tmpfs, and a tmpfs clear (or a `systemd-tmpfiles` age-out
/// under a multi-hour run) deletes the lock file out from under a LIVE holder, after
/// which a second gate creates a fresh inode and both run — exactly the interference
/// this lock exists to prevent. `/var/tmp` is the POSIX durable sibling: world-writable
/// and sticky on every supported host (so (a) is unchanged), disk-backed and preserved
/// across reboots (so (b) holds), and outside every worktree — so neither the
/// checkout-reset daemon nor `git clean` can remove it. The inode-identity check in
/// [`HostGateLock::acquire`] closes the residual window even if the file IS swapped.
fn host_lock_path() -> PathBuf {
    PathBuf::from("/var/tmp/gmeow-task/host-runner.lock")
}

const TOOLCHAIN_RECEIPT_FILES: &[&str] = &[
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    ".cargo/config.toml",
    "Makefile",
    "crates/xtask/src/main.rs",
    "crates/xtask/src/evidence.rs",
    "crates/xtask/src/producer.rs",
    ".github/workflows/ci.yml",
];

#[derive(Clone, Copy)]
struct Task {
    name: &'static str,
    target: &'static str,
    dependencies: &'static [&'static str],
}

/// The tasks that each hold a decoded copy of the whole corpus or bundle in memory.
///
/// The runner starts at most one of them at a time, so their peaks do not add up on
/// the host. This is an order of execution and no dependency: a failure of one leaves
/// the others to run. When several are ready, the first in [`CHECK_DAG`] order starts.
const WHOLE_CORPUS: &[&str] = &["test-fixtures", "nextest", "medium-gate", "reason-verify"];

/// No dependency: the task reads only authored sources, so it starts in the first
/// scheduling wave — concurrently with `sync` itself.
const ROOT: &[&str] = &[];

/// The task reads a `generated/` artifact and therefore cannot start until the
/// synchronization pass has materialized it. It does not wait for the pass's diagnostic
/// verdict: under the `generated` output scope `sync` passes when the tree is written
/// without drift, and `sync-verdict` carries the verdict.
const AFTER_SYNC: &[&str] = &["sync"];

/// The task reads a record that only a clean synchronization writes.
const AFTER_SYNC_VERDICT: &[&str] = &["sync-verdict"];

/// The `make` argument that has the `sync` task's `make check-sync` report
/// materialization alone. Only that task receives it, and only under the `generated`
/// output scope; the producer honours it only when the holder of the host gate lock for
/// this worktree is its ancestor. Every other caller enforces the verdict in the producer.
const DEFERRED_VERDICT: &str = "SYNC_VERDICT=defer";

/// Whether this gate runs the producer under the `generated` output scope, the only scope
/// whose `check-sync` recipe ends with the producer. `make` exports a selected
/// `SYNC_OUTPUTS` to this process; unset is the Makefile's default, `generated`.
fn generated_scope() -> bool {
    std::env::var("SYNC_OUTPUTS").map_or(true, |scope| scope == "generated")
}

/// The task needs compiled workspace test binaries. `rust-build` itself depends on
/// `sync` through `test-fixtures` (the consumer crates' `build.rs` embeds
/// `generated/dist/gmeow.gts`), so this edge transitively carries the generated-tree
/// dependency as well.
const AFTER_RUST_BUILD: &[&str] = &["rust-build"];

/// The task reads the selector manifest that `test-fixtures` publishes.
const AFTER_FIXTURE_MANIFEST: &[&str] = &["test-fixtures"];

/// Test runners need the compiled binaries and the produced corpus fixtures. They wait
/// for both and never invoke corpus production themselves.
const AFTER_TEST_FIXTURES: &[&str] = &["rust-build", "test-fixtures"];

const FINAL_DEPS: &[&str] = &[
    "sync-verdict",
    "check-lint",
    "crate-check",
    "helpers-hygiene",
    "i18n-lint",
    "rust-build",
    "test-fixtures",
    "clippy",
    "nextest",
    "doctests",
    "validate",
    "medium-gate",
    "constitution-check",
    "audit",
    "wikidata",
    "coverage",
    "reason-verify",
    "console-test",
    "console",
    "lint-alignment",
    "pipeline-run-grade",
    "doc-lint",
    "slice-quality-gate",
];

/// The local `make check` gate.
///
/// Every `AFTER_SYNC` edge below names the exact `generated/` read that forces it;
/// every `ROOT` task was verified to read authored sources only. The breadth-dominated
/// lanes (`acceptance`, `wasm-parity`, `console-smoke`, `bench-soak`) live in `make heavy`,
/// not here.
const CHECK_DAG: &[Task] = &[
    // The producer. Materializes `generated/` (bundle + fanout) from authored sources.
    // It fails when a stage cannot produce its output or an artifact drifts; under the
    // `generated` output scope a refusing diagnostic ledger is left to `sync-verdict`.
    Task {
        name: "sync",
        target: "check-sync",
        dependencies: ROOT,
    },
    // The producer's diagnostic verdict. Reads
    // `.cache/gmeow-sync/manifests/generated-ordinary-default.json`, which
    // `dev_sync::sync` writes only for a clean run, and the authored inputs that
    // manifest is stamped with (`dev_sync::witnessed_receipt_root`).
    Task {
        name: "sync-verdict",
        target: "sync-verdict",
        dependencies: AFTER_SYNC,
    },
    // pre-commit hygiene over the git-tracked tree. `/generated/` is gitignored in
    // full (zero tracked files), so no hook can see a generated artifact.
    Task {
        name: "check-lint",
        target: "check-lint",
        dependencies: ROOT,
    },
    // Crate layering + repo-static source scans over `crates/`, `slices/`, `dsl/`,
    // the in-memory docs-loss lattice, and the vendored-asset attestations under
    // `crates/docs/assets/`. No `generated/` read.
    Task {
        name: "crate-check",
        target: "crate-check",
        dependencies: ROOT,
    },
    // The helpers census and its companions: one home per job (PurRDF's where one
    // exists), the down-only duplication debt, and the replaced-dependency ban. They
    // read authored Rust, `helpers-ledger.toml`, `helpers-census-debt.json`, Cargo
    // manifests and committed lockfiles only. No `generated/` read.
    Task {
        name: "helpers-hygiene",
        target: "helpers-hygiene",
        dependencies: ROOT,
    },
    // `i18n_compile::lint_po_files` walks `slices/**/*.po` plus authored TTL only.
    Task {
        name: "i18n-lint",
        target: "i18n-lint",
        dependencies: ROOT,
    },
    // `crates/gmeow-cli/build.rs` and `crates/lsp/build.rs` resolve
    // `generated/dist/gmeow.gts` and hard-fail when it is absent, so compiling the
    // workspace requires the materialized bundle. The target first runs
    // `verify-wasm-codebook`, which reads
    // `.cache/gmeow-sync/test-fixture-manifest-v2.json`; only `test-fixtures` publishes
    // that manifest, so the edge is to that task.
    Task {
        name: "rust-build",
        target: "rust-build",
        dependencies: AFTER_FIXTURE_MANIFEST,
    },
    // The sole pre-test fixture producer. Its separately compiled executables publish
    // exact test-profile action receipts and the generated-bundle import product, read
    // from `generated/dist/gmeow.gts`. Every test-facing loader is read-only and fails if
    // this node did not complete. It also reads
    // `.cache/gmeow-sync/stage-fixture-candidate-v2.json`, which only a clean update pass
    // writes, as a cache: an absent or unauthenticated candidate is a miss and the
    // fixtures are produced from the sources, so the edge is to `sync`.
    Task {
        name: "test-fixtures",
        target: "produce-test-fixtures",
        dependencies: AFTER_SYNC,
    },
    Task {
        name: "clippy",
        target: "clippy",
        dependencies: AFTER_RUST_BUILD,
    },
    Task {
        name: "nextest",
        target: "nextest",
        dependencies: AFTER_TEST_FIXTURES,
    },
    Task {
        name: "doctests",
        target: "doctests",
        dependencies: AFTER_RUST_BUILD,
    },
    // Two post-sync reads. (1) The shape union
    // (`purrdf::shapes::shape_union::load_shapes` via `ValidateOptions::shape_union_root`)
    // includes `generated/shapes/*.ttl` and fails closed when that directory is empty.
    // (2) The whole-corpus merged-SHACL verdict is CONSUMED from `stage-validate`'s
    // `generated/diagnostics/shacl.json` rather than recomputed; `gmeow-dev validate`
    // hard-fails unless that record's `shaclInputDigest` matches the authored sources
    // plus the committed shape union as they stand on disk.
    Task {
        name: "validate",
        target: "validate",
        dependencies: AFTER_SYNC,
    },
    // The MEDIUM axis's gate over the MATERIALIZED bundle. It is its own task rather
    // than a clause of `validate` because it audits the artifact's WIRE — the codec
    // catalog, the in-band dictionary table, every frame's decode, every envelope's
    // digests — which the ontology validation lane never reads.
    Task {
        name: "medium-gate",
        target: "medium-gate",
        dependencies: AFTER_SYNC,
    },
    // `governance/constitution.ttl` cites `generated/` artifacts (shapes, shacl-af,
    // metadata, the crosscheck report, the cost ledger); `constitution::check_references`
    // raises `stale-artifact` for every cited path that does not exist on disk.
    Task {
        name: "constitution-check",
        target: "constitution-check",
        dependencies: AFTER_SYNC,
    },
    // `scoreboards::claim_audit` -> `shapes_turtle`, which unions `generated/shapes`
    // (fail-closed when empty) and requires the generated core-prefix set.
    Task {
        name: "audit",
        target: "audit",
        dependencies: AFTER_SYNC,
    },
    // `mapping_eval::wikidata_mapping_syntax(root/"generated/mappings")`.
    Task {
        name: "wikidata",
        target: "wikidata",
        dependencies: AFTER_SYNC,
    },
    // `coverage::run_coverage(.., root/"generated/mappings", ..)`.
    Task {
        name: "coverage",
        target: "coverage",
        dependencies: AFTER_SYNC,
    },
    // Reads the `generated/dist/gmeow.gts` snapshot and re-derives its
    // `graph/reasoning` projection.
    Task {
        name: "reason-verify",
        target: "reason-verify",
        dependencies: AFTER_SYNC,
    },
    // The standalone console's DOM-free acceptance lane. It drives the SHIPPED wasm
    // engine over the SHIPPED bundle, so it depends on the synchronized tree; its
    // assertions (the derived pane set, the recorded round-trip failure, the hard error
    // on a missing asset, the quoted-triple annotations, the conjecture selector, the
    // wasm export subset) are gate blockers, not a smoke test. It stays on `make check`
    // — unlike `wasm-parity`, it builds nothing: it executes the already-vendored
    // `crates/docs/assets/mcp-core/` bytes, so its cost tracks the change under test.
    Task {
        name: "console-test",
        target: "console-test",
        dependencies: AFTER_SYNC,
    },
    // Assemble the standalone console deterministically on the local gate. The focused
    // DOM-free `console-test` above exercises the shipped wasm bytes against the synchronized
    // bundle. The 41-case browser/package sweep (`console-smoke`) is breadth-dominated — it
    // drives the whole read surface, offline and perturbed trees, and a real installed npm
    // tarball — so it runs on every PR as its own `make heavy` matrix branch instead of
    // extending every local edit's critical path.
    Task {
        name: "console",
        target: "console",
        dependencies: AFTER_SYNC,
    },
    // `correspondence_soundness` audits `generated/mappings/*.sssom.tsv`,
    // `generated/projections/*.edoal.ttl`, and the generated FnO catalog.
    Task {
        name: "lint-alignment",
        target: "lint-alignment",
        dependencies: AFTER_SYNC,
    },
    // Reads `.cache/gmeow-sync/pipeline-run-record-committed-v1.ttl`, the record the
    // `sync` node's pipeline run publishes from its stage receipts, and the manifest
    // `.cache/gmeow-sync/manifests/generated-ordinary-default.json` that run writes; it
    // refuses a record whose receipt root that manifest does not witness. Only a clean
    // run writes either file, so the edge is to `sync-verdict`. It runs no pipeline pass
    // of its own.
    Task {
        name: "pipeline-run-grade",
        target: "pipeline-run-grade",
        dependencies: AFTER_SYNC_VERDICT,
    },
    // The documentation model and the rendered English site come from the
    // bounded content-addressed `.cache/gmeow-sync/actions/` store (the model half in
    // `gmeow_docs_model::fixture`, the rendered half in `gmeow_docs::fixture`), whose key
    // folds `generated/catalog/constraint-catalog.nq` and
    // `generated/catalog/term-content-manifest.nq` — the same two files
    // `DocsModel::discover` reads, and which it HARD-fails without.
    Task {
        name: "doc-lint",
        target: "doc-lint",
        dependencies: AFTER_SYNC,
    },
    // The gate's committed floors/ceilings are projected from the ontology-resident
    // rubric (`gmeow_slice_quality::load_repo_rubric` over the slices' authored
    // `module.ttl`), NOT from a `generated/` file —
    // `generated/governance/slice-quality-axis-floors.tsv` is only echoed as a human
    // pointer inside a per-axis floor violation message and is never read. The forcing
    // read is now the RECORDED grade vector: the gate loads
    // `generated/quality/gmeow.quality-assessment.nt` (`stage-source-load`'s scoring
    // sweep, projected) instead of re-scoring all 84 slices, and hard-fails unless that
    // record's `gmeow:versionFingerprint` matches the authored sources on disk.
    Task {
        name: "slice-quality-gate",
        target: "slice-quality-gate",
        dependencies: AFTER_SYNC,
    },
    Task {
        name: "compliance-report",
        target: "compliance-report",
        dependencies: FINAL_DEPS,
    },
];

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

fn same_file(a: &Metadata, b: &Metadata) -> bool {
    a.dev() == b.dev() && a.ino() == b.ino()
}

fn open_rw(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

/// Open the host gate-lock file read-write, reaping a provably stale one.
///
/// The lock directory is sticky + world-writable so a gate started by ANY user on the
/// host contends on the SAME file. The failure mode that needs reaping is a leftover
/// file whose permissions deny `open(O_RDWR)` to everyone but its (long-dead) creator:
/// nobody can take that lock and nobody can release it, so the gate is bricked for the
/// whole host. When the open fails AND the file's recorded owner pid is readable AND
/// that pid is not alive, the record is provably stale — unlink and recreate.
///
/// The reap is deliberately narrow. A live recorded owner is never reaped, and an
/// UNREADABLE record is never reaped either: without a readable owner we cannot prove
/// staleness, and unlinking a file a live process holds an `flock` on would let two
/// gates run at once. That case is reported with explicit remediation instead.
fn open_lock_file(path: &Path) -> Option<File> {
    if let Some(dir) = path.parent() {
        if let Err(error) = std::fs::create_dir_all(dir) {
            eprintln!("xtask: create {}: {error}", dir.display());
            return None;
        }
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o1777));
    }
    let open_error = match open_rw(path) {
        Ok(file) => {
            // World-writable so a cross-user holder can still record its owner line;
            // the flock below is the actual host-wide mutual-exclusion guarantee.
            let _ = file.set_permissions(std::fs::Permissions::from_mode(0o0666));
            return Some(file);
        }
        Err(error) => error,
    };
    let Ok(record) = std::fs::read_to_string(path) else {
        eprintln!(
            "xtask: cannot open host gate lock {}: {open_error}; its owner record is also \
             unreadable, so staleness cannot be proven. Remove the file by hand once no GMEOW \
             gate is running on this host.",
            path.display()
        );
        return None;
    };
    match record_pid(&record) {
        Some(pid) if pid_alive(pid) => {
            eprintln!(
                "xtask: cannot open host gate lock {}: {open_error}; it is held by live pid {pid} \
                 ({})",
                path.display(),
                record.trim()
            );
            return None;
        }
        Some(pid) => {
            if let Err(error) = std::fs::remove_file(path) {
                eprintln!(
                    "xtask: host gate lock {} names dead owner pid {pid} but cannot be reaped: \
                     {error}",
                    path.display()
                );
                return None;
            }
            eprintln!(
                "xtask: reaped a stale host gate lock at {} (recorded owner pid {pid} is not \
                 alive)",
                path.display()
            );
        }
        None => {
            eprintln!(
                "xtask: cannot open host gate lock {}: {open_error}; its owner record names no \
                 pid ({:?}), so staleness cannot be proven. Remove the file by hand once no \
                 GMEOW gate is running on this host.",
                path.display(),
                record.trim()
            );
            return None;
        }
    }
    match open_rw(path) {
        Ok(file) => {
            let _ = file.set_permissions(std::fs::Permissions::from_mode(0o0666));
            Some(file)
        }
        Err(error) => {
            eprintln!(
                "xtask: open host gate lock {} after reap: {error}",
                path.display()
            );
            None
        }
    }
}

struct HostGateLock {
    file: File,
}

impl HostGateLock {
    fn acquire(root: &Path) -> Option<Self> {
        let path = host_lock_path();
        // Bounded retry. Each attempt either wins the `flock` on the file that is
        // CURRENTLY at `path` — proven by comparing the held descriptor's (dev, ino)
        // against a fresh stat of the path — or discovers the file was swapped
        // underneath it (a reap by a sibling gate, or an out-of-band `rm`) and starts
        // over. Without this identity check a swap would let the swapper and the
        // previous holder both believe they own the host.
        for _ in 0..3 {
            let mut file = open_lock_file(&path)?;
            match file.try_lock() {
                Ok(()) => {
                    let held = file.metadata().ok();
                    let current = std::fs::metadata(&path).ok();
                    let identical = match (&held, &current) {
                        (Some(held), Some(current)) => same_file(held, current),
                        _ => false,
                    };
                    if !identical {
                        let _ = file.unlock();
                        continue;
                    }
                    let owner = format!(
                        "pid={} purpose=check root={}\n",
                        std::process::id(),
                        root.display()
                    );
                    // The flock is what makes the gate host-atomic, so a failed owner
                    // write (a cross-user pre-existing file may deny it) must NOT drop the
                    // lock. The record is also what the producer reads to honour this
                    // gate's deferred verdict; without it the `sync` task fails on its
                    // refusal, so the failed write is reported here.
                    if let Err(error) = file
                        .set_len(0)
                        .and_then(|()| file.seek(SeekFrom::Start(0)).map(|_| ()))
                        .and_then(|()| file.write_all(owner.as_bytes()))
                        .and_then(|()| file.flush())
                    {
                        eprintln!(
                            "xtask: the host gate lock is held, but its owner record could \
                             not be written ({error}); the producer will refuse this gate's \
                             deferred verdict and `sync` will fail"
                        );
                    }
                    return Some(Self { file });
                }
                Err(TryLockError::WouldBlock) => {
                    let mut owner = String::new();
                    let _ = file.seek(SeekFrom::Start(0));
                    let _ = file.read_to_string(&mut owner);
                    eprintln!(
                        "xtask: another GMEOW gate is already running on this host: {}",
                        owner.trim()
                    );
                    if record_pid(&owner).is_some_and(|pid| !pid_alive(pid)) {
                        eprintln!(
                            "xtask: the recorded owner pid is no longer alive, but the lock IS \
                             held: the kernel releases a dead process's flock, so this is a stale \
                             RECORD written by a holder that could not update it — not a stale \
                             lock. Waiting is correct; reclaiming would run two gates at once."
                        );
                    }
                    return None;
                }
                Err(TryLockError::Error(error)) => {
                    eprintln!("xtask: acquire host gate lock: {error}");
                    return None;
                }
            }
        }
        eprintln!(
            "xtask: host gate lock {} was replaced repeatedly while acquiring it; refusing to run \
             rather than risk two concurrent gates",
            path.display()
        );
        None
    }
}

impl Drop for HostGateLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

/// Dispatch gate, receipt, and producer operations with explicit argument validation.
///
/// Plan inspection prints without acquiring the host gate lock or starting tasks;
/// executing a check delegates lock ownership and scheduling to the gate runner.
fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "help".to_string());
    match command.as_str() {
        "producer" => producer::command(&args.collect::<Vec<_>>()),
        // Builds, stages and verifies the consumer `gmeow`; its producer step runs
        // through the same producer runner, which takes the host gate lock itself.
        "cli" => cli::command(&args.collect::<Vec<_>>()),
        "check" => {
            let mut jobs = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
            let mut explain = false;
            let mut timings_json = None;
            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "-j" | "--jobs" => {
                        let Some(value) = args.next() else {
                            eprintln!("xtask check: {arg} requires a positive integer");
                            return ExitCode::from(2);
                        };
                        jobs = match value.parse::<usize>() {
                            Ok(value) if value > 0 => value,
                            _ => {
                                eprintln!("xtask check: invalid jobs value {value:?}");
                                return ExitCode::from(2);
                            }
                        };
                    }
                    "--explain" => explain = true,
                    "--timings-json" => {
                        let Some(value) = args.next() else {
                            eprintln!("xtask check: --timings-json requires a path");
                            return ExitCode::from(2);
                        };
                        timings_json = Some(PathBuf::from(value));
                    }
                    _ => {
                        eprintln!("xtask check: unknown argument {arg:?}");
                        return ExitCode::from(2);
                    }
                }
            }
            // `--explain` is a DRY RUN: it prints the schedule and exits without
            // spawning a single child. It therefore does NOT take the host gate lock —
            // taking the machine's one gate slot to print a plan is pure queue theft.
            if explain {
                explain_plan(jobs);
                return ExitCode::SUCCESS;
            }
            run_check(jobs, timings_json.as_deref())
        }
        // Read-only: hashes the task registry and toolchain files and writes a receipt.
        // It runs no gate task, so it takes no host gate lock.
        "receipt" => {
            if args.next().as_deref() != Some("create") {
                eprintln!("usage: cargo xtask receipt create --out PATH");
                return ExitCode::from(2);
            }
            let mut out = None;
            while let Some(arg) = args.next() {
                if arg != "--out" {
                    eprintln!("xtask receipt create: unknown argument {arg:?}");
                    return ExitCode::from(2);
                }
                let Some(value) = args.next() else {
                    eprintln!("xtask receipt create: --out requires a path");
                    return ExitCode::from(2);
                };
                out = Some(PathBuf::from(value));
            }
            let Some(out) = out else {
                eprintln!("xtask receipt create: --out is required");
                return ExitCode::from(2);
            };
            let root = workspace_root();
            let out = if out.is_absolute() {
                out
            } else {
                root.join(out)
            };
            let (registry, toolchain) = match evidence_digests(&root) {
                Ok(digests) => digests,
                Err(error) => {
                    eprintln!("xtask receipt create: {error}");
                    return ExitCode::FAILURE;
                }
            };
            let tasks = CHECK_DAG.iter().map(|task| task.name).collect::<Vec<_>>();
            match evidence::create_receipt(&root, &out, &registry, &toolchain, &tasks) {
                Ok(()) => {
                    println!("wrote check receipt {}", out.display());
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("xtask receipt create: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        // Read-only: prints the DAG. Takes no host gate lock.
        "list" => {
            for task in CHECK_DAG {
                println!("{} <- {}", task.name, task.dependencies.join(", "));
            }
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!(
                "usage: cargo xtask check [--explain] [--timings-json PATH] [-j N]\n       cargo xtask receipt create --out PATH\n       cargo xtask list\n       cargo xtask producer build|verify|recipe\n       cargo xtask producer run -- COMMAND\n       cargo xtask cli build [--skip-producer] [--native]\n       cargo xtask cli run -- ARGS\n       cargo xtask cli install [--bin-dir DIR] [--skip-producer] [--allow-dirty] [--allow-native]"
            );
            ExitCode::from(2)
        }
    }
}

/// The scheduling waves of [`CHECK_DAG`]: wave 0 is every task with no unmet
/// dependency, wave N+1 is every task whose dependencies all land in waves 0..=N.
/// This is the shape the runner actually executes, so it is also the shape the
/// critical path is read off.
fn plan_waves() -> Vec<Vec<&'static str>> {
    let mut placed: BTreeSet<&'static str> = BTreeSet::new();
    let mut waves = Vec::new();
    while placed.len() < CHECK_DAG.len() {
        let wave = CHECK_DAG
            .iter()
            .filter(|task| !placed.contains(task.name))
            .filter(|task| {
                task.dependencies
                    .iter()
                    .all(|dependency| placed.contains(dependency))
            })
            .map(|task| task.name)
            .collect::<Vec<_>>();
        assert!(!wave.is_empty(), "CHECK_DAG has a dependency cycle");
        placed.extend(wave.iter().copied());
        waves.push(wave);
    }
    waves
}

/// The pending tasks that may start now, in [`CHECK_DAG`] order, at most `slots` of them.
///
/// A task is ready when every dependency passed. Of the [`WHOLE_CORPUS`] tasks at most
/// one is running or selected.
fn ready_tasks(
    pending: &BTreeSet<&'static str>,
    passed: &BTreeSet<&'static str>,
    running: &BTreeSet<&'static str>,
    slots: usize,
) -> Vec<&'static str> {
    let mut corpus_free = !running.iter().any(|name| WHOLE_CORPUS.contains(name));
    CHECK_DAG
        .iter()
        .filter(|task| pending.contains(task.name))
        .filter(|task| {
            task.dependencies
                .iter()
                .all(|dependency| passed.contains(dependency))
        })
        .filter(|task| {
            !WHOLE_CORPUS.contains(&task.name) || std::mem::replace(&mut corpus_free, false)
        })
        .map(|task| task.name)
        .take(slots)
        .collect()
}

fn explain_plan(jobs: usize) {
    println!(
        "xtask check plan ({} tasks, up to {jobs} concurrent)",
        CHECK_DAG.len()
    );
    for (index, wave) in plan_waves().into_iter().enumerate() {
        println!("  wave {index}: {}", wave.join(", "));
    }
    println!("  one at a time: {}", WHOLE_CORPUS.join(", "));
    println!("(dry run: no host gate lock taken, no task executed)");
}

/// Execute the complete dependency graph under the host gate lock with at most `jobs` children.
///
/// After sync succeeds, downstream tasks use the staged producer directly. Failed
/// dependencies prevent their descendants from running, and any task or requested
/// timing-output failure makes the aggregate result unsuccessful. Under the `generated`
/// output scope, a synchronization that materializes the tree and refuses it on
/// diagnostics passes `sync` and fails `sync-verdict`, so every task that reads the tree
/// still runs and the gate still fails.
fn run_check(jobs: usize, timings_json: Option<&Path>) -> ExitCode {
    let root = workspace_root();
    let Some(_lock) = HostGateLock::acquire(&root) else {
        return ExitCode::FAILURE;
    };
    let canonical = root.canonicalize().unwrap_or_else(|_| root.clone());
    let token = format!("{}-{}", std::process::id(), monotonic_token());
    let mut pending = CHECK_DAG
        .iter()
        .map(|task| task.name)
        .collect::<BTreeSet<_>>();
    let mut running: BTreeMap<&'static str, (Child, Instant)> = BTreeMap::new();
    let mut passed = BTreeSet::new();
    let mut failed = BTreeSet::new();
    let mut timings: BTreeMap<&str, (&str, u128)> = BTreeMap::new();

    while !pending.is_empty() || !running.is_empty() {
        let blocked = pending
            .iter()
            .copied()
            .filter(|name| {
                let task = task(name);
                task.dependencies
                    .iter()
                    .any(|dependency| failed.contains(dependency))
            })
            .collect::<Vec<_>>();
        for name in blocked {
            pending.remove(name);
            failed.insert(name);
            timings.insert(name, ("skipped", 0));
            eprintln!("xtask: SKIP {name} (dependency failed)");
        }

        let ready = ready_tasks(
            &pending,
            &passed,
            &running.keys().copied().collect(),
            jobs.saturating_sub(running.len()),
        );
        for name in ready {
            pending.remove(name);
            let spec = task(name);
            eprintln!("xtask: START {name}");
            // Sync has already admitted the producer. Downstream tasks invoke
            // those bytes directly so Cargo's test-build lock cannot serialize
            // fixture production behind the independent test compilation.
            let producer = passed.contains("sync").then(|| {
                (
                    "GMEOW_DEV",
                    std::env::var("GMEOW_DEV")
                        .unwrap_or_else(|_| "./dist/bin/gmeow-dev".to_owned()),
                )
            });
            let child = Command::new("make")
                .arg(spec.target)
                .args((name == "sync" && generated_scope()).then_some(DEFERRED_VERDICT))
                .current_dir(&root)
                .env(LOCK_ROOT_ENV, &canonical)
                .env(LOCK_TOKEN_ENV, &token)
                .envs(producer)
                .stdin(Stdio::inherit())
                .stdout(Stdio::inherit())
                .stderr(Stdio::inherit())
                .spawn();
            match child {
                Ok(child) => {
                    running.insert(name, (child, Instant::now()));
                }
                Err(e) => {
                    eprintln!("xtask: FAIL {name}: cannot spawn make: {e}");
                    failed.insert(name);
                    timings.insert(name, ("failed", 0));
                }
            }
        }

        let mut finished = Vec::new();
        for (&name, (child, started)) in &mut running {
            match child.try_wait() {
                Ok(Some(status)) => {
                    finished.push((name, status.success(), started.elapsed().as_millis()));
                }
                Ok(None) => {}
                Err(e) => {
                    eprintln!("xtask: FAIL {name}: wait error: {e}");
                    finished.push((name, false, started.elapsed().as_millis()));
                }
            }
        }
        for (name, success, elapsed_ms) in finished {
            running.remove(name);
            if success {
                passed.insert(name);
                timings.insert(name, ("passed", elapsed_ms));
                eprintln!("xtask: PASS {name} in {elapsed_ms} ms");
            } else {
                failed.insert(name);
                timings.insert(name, ("failed", elapsed_ms));
                eprintln!("xtask: FAIL {name} after {elapsed_ms} ms");
            }
        }
        if !running.is_empty() {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    let succeeded = failed.is_empty();
    if let Some(path) = timings_json
        && let Err(error) = write_timings(&root, path, &timings, succeeded)
    {
        eprintln!("xtask: write timings: {error}");
        return ExitCode::FAILURE;
    }
    if succeeded {
        println!("all checks passed (Docker-free, Java-free)");
        ExitCode::SUCCESS
    } else {
        eprintln!(
            "xtask: failed tasks: {}",
            failed.into_iter().collect::<Vec<_>>().join(", ")
        );
        ExitCode::FAILURE
    }
}

fn write_timings(
    root: &Path,
    path: &Path,
    timings: &BTreeMap<&str, (&str, u128)>,
    succeeded: bool,
) -> gmeow_errors::Result<()> {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| evidence::failure(format!("create {}: {error}", parent.display())))?;
    }
    let mut body = format!(
        "{{\n  \"schema\": \"gmeow-check-timings-v1\",\n  \"succeeded\": {succeeded},\n  \"tasks\": [\n"
    );
    for (index, (name, (status, elapsed_ms))) in timings.iter().enumerate() {
        if index > 0 {
            body.push_str(",\n");
        }
        body.push_str(&format!(
            "    {{\"name\": \"{name}\", \"status\": \"{status}\", \"elapsed_ms\": {elapsed_ms}}}"
        ));
    }
    body.push_str("\n  ]\n}\n");
    std::fs::write(&path, body)
        .map_err(|error| evidence::failure(format!("write {}: {error}", path.display())))
}

fn evidence_digests(root: &Path) -> gmeow_errors::Result<(String, String)> {
    let mut registry = String::new();
    for task in CHECK_DAG {
        registry.push_str(task.name);
        registry.push('\0');
        registry.push_str(task.target);
        registry.push('\0');
        registry.push_str(&task.dependencies.join(","));
        registry.push('\n');
    }
    Ok((
        evidence::hash_registry(root, &registry)?,
        evidence::digest_files(root, TOOLCHAIN_RECEIPT_FILES)?,
    ))
}

fn task(name: &str) -> &'static Task {
    CHECK_DAG
        .iter()
        .find(|task| task.name == name)
        .expect("DAG task exists")
}

fn workspace_root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .expect("xtask is compiled under <workspace>/crates/xtask")
}

fn monotonic_token() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos())
}

#[path = "main.tests.rs"]
#[cfg(test)]
mod tests;
