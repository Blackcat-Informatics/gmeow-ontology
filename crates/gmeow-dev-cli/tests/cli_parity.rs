// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! End-to-end parity tests for the `gmeow-dev` binary.
//!
//! These mirror the Python `tests/test_*` suites, one Rust test per behaviour:
//!
//! | Rust test                         | mirrors Python                          |
//! |-----------------------------------|-----------------------------------------|
//! | `version_prints_package_version`  | `test_cli_dev` version surface          |
//! | `logic_query_user_rule_emits_json_bindings`  | `test_logic_cli::test_logic_query_*`    |
//! | `logic_compile_unknown_mode_fails`| `test_logic_cli::…_unknown_mode_fails`  |
//! | `external_tool_mirrors_child_exit`| `test_external_tool`                    |
//! | `external_tool_success_is_clean`  | `test_external_tool`                    |
//!
//! Whole-pipeline and whole-gate commands are intentionally absent: a test must
//! never reach a repository corpus producer. Focused CLI behavior stays here.

use std::path::PathBuf;
use std::process::Command;

use assert_cmd::prelude::*;
use predicates::prelude::*;

/// The repository root (this crate's manifest is `<root>/crates/gmeow-dev-cli`).
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .expect("canonicalize repo root")
}

/// A `gmeow-dev` command anchored at the repo root via `GMEOW_ROOT`.
fn dev_cmd() -> Command {
    let mut cmd = Command::cargo_bin("gmeow-dev").expect("gmeow-dev binary");
    cmd.env("GMEOW_ROOT", repo_root());
    cmd
}

#[test]
fn version_prints_package_version() {
    dev_cmd()
        .arg("version")
        .assert()
        .success()
        .stdout(predicate::str::starts_with(env!("CARGO_PKG_VERSION")));
}

/// Protects the contract that `gmeow-dev i18n lint` reports each inconsistent catalog as its
/// own finding and exits 1. A catalog directory needs an owning slice manifest (discovery
/// refuses a catalog with no declared owner), so the fixture root authors a minimal one;
/// without it the run stops at the missing manifest before it reads any catalog.
#[test]
fn i18n_lint_cli_preserves_distinct_source_findings_and_failure_exit() {
    let root = tempfile::tempdir().unwrap();
    let catalogs = root.path().join("slices/core/example/i18n");
    std::fs::create_dir_all(&catalogs).unwrap();
    std::fs::write(
        root.path().join("slices/core/example/manifest.ttl"),
        "<https://blackcatinformatics.ca/gmeow/slices/example> \
         a <https://blackcatinformatics.ca/gmeow/Slice> .\n",
    )
    .unwrap();
    for name in ["first.po", "second.po"] {
        std::fs::write(catalogs.join(name), "msgid \"\"\nmsgstr \"\"\n").unwrap();
    }
    let output = Command::cargo_bin("gmeow-dev")
        .unwrap()
        .env("GMEOW_ROOT", root.path())
        .env("GMEOW_CONSOLE", "jsonl")
        .args(["i18n", "lint"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8(output.stdout).unwrap();
    let events: Vec<serde_json::Value> = stdout
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|event: &serde_json::Value| event["tool"] == "i18n-lint")
        .collect();
    assert_eq!(events.len(), 2, "{stdout}");
    let paths: std::collections::BTreeSet<_> = events
        .iter()
        .map(|event| {
            let finding = &event["finding"];
            assert_eq!(finding["code"], "docs.i18n.catalog-inconsistent");
            assert!(finding["finding_iri"].is_string());
            finding["locations"][0]["path"].as_str().unwrap()
        })
        .collect();
    assert_eq!(paths.len(), 2);
    assert!(paths.iter().any(|path| path.ends_with("first.po")));
    assert!(paths.iter().any(|path| path.ends_with("second.po")));
}

/// Scrape the subcommand names from the `Commands:` block of a `--help`
/// screen, asserting the help itself renders and exits 0. Returns an empty vec
/// for a leaf command (no `Commands:` block). `help` is elided.
fn subcommand_names(path: &[&str]) -> Vec<String> {
    let mut cmd = dev_cmd();
    cmd.args(path).arg("--help");
    let out = cmd.output().expect("run --help");
    assert!(
        out.status.success(),
        "`gmeow-dev {} --help` must exit 0",
        path.join(" ")
    );
    let text = String::from_utf8_lossy(&out.stdout);
    let mut names = Vec::new();
    let mut in_commands = false;
    for line in text.lines() {
        if line.trim_end() == "Commands:" {
            in_commands = true;
            continue;
        }
        if in_commands {
            // The block ends at the first blank line or the next `Section:` header.
            if line.trim().is_empty() || !line.starts_with(' ') {
                break;
            }
            if let Some(name) = line.split_whitespace().next()
                && name != "help"
            {
                names.push(name.to_string());
            }
        }
    }
    names
}

/// Every command and nested sub-app command answers `--help` with exit 0. A
/// cheap on-gate wiring smoke test over the whole surface: it proves each command
/// is reachable and its argument declaration is well-formed, without running any gate.
#[test]
fn every_subcommand_responds_to_help() {
    let top = subcommand_names(&[]);
    assert!(!top.iter().any(|name| name == "producer-boundary"));
    assert!(
        top.len() >= 40,
        "expected the full gmeow-dev command surface, got {}: {top:?}",
        top.len()
    );
    for name in &top {
        // `subcommand_names` asserts `<name> --help` exits 0 and returns any
        // nested sub-app commands; assert `--help` on each of those too.
        for sub in subcommand_names(&[name.as_str()]) {
            dev_cmd()
                .args([name.as_str(), sub.as_str(), "--help"])
                .assert()
                .success();
        }
    }
}

/// An unknown subcommand is a usage error (exit code 2), never a silent 0.
#[test]
fn unknown_subcommand_is_a_usage_error() {
    dev_cmd()
        .arg("definitely-not-a-real-command")
        .assert()
        .code(2);
}

/// Help and usage errors return through observer shutdown, including statistics
/// capture, without reaching any corpus producer.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn selected_allocator_observer_finishes_for_help_and_usage_error() {
    for (argument, status) in [("--help", 0), ("definitely-not-a-real-command", 2)] {
        let output = dev_cmd()
            .env("GMEOW_ALLOCATOR_OBSERVATIONS", "jemalloc")
            .arg(argument)
            .output()
            .expect("run observed CLI metadata command");
        assert_eq!(output.status.code(), Some(status));
        let stderr =
            String::from_utf8(output.stderr).expect("allocator statistics and CLI diagnostics");
        if status == 0 {
            let stdout = String::from_utf8(output.stdout).expect("CLI help");
            assert!(stdout.contains("Usage:"));
        } else {
            assert!(stderr.contains("definitely-not-a-real-command"));
        }
        for phase in ["baseline", "final"] {
            let frame = stderr
                .split("allocator-observation start ")
                .skip(1)
                .find(|frame| {
                    frame
                        .lines()
                        .next()
                        .is_some_and(|header| header.contains(&format!("phase={phase} ")))
                })
                .expect("baseline and final allocator frames");
            let (_, body) = frame.split_once('\n').expect("allocator frame header");
            let (report, end) = body
                .split_once("\nallocator-observation end ")
                .expect("allocator frame completion");
            let statistics: serde_json::Value =
                serde_json::from_str(report.trim()).expect("jemalloc JSON statistics");
            assert!(statistics["jemalloc"]["stats"]["allocated"].as_u64() > Some(0));
            assert!(
                end.lines()
                    .next()
                    .expect("frame end")
                    .ends_with(&format!("phase={phase}"))
            );
        }
    }
}

/// The query command maps a tiny user rule and data file to JSON bindings.
/// Recursive corpus verdicts belong to authenticated producer observations.
#[test]
fn logic_query_user_rule_emits_json_bindings() {
    let inputs = tempfile::tempdir().expect("temporary user inputs");
    let data = inputs.path().join("facts.nq");
    let query = inputs.path().join("query.logic");
    std::fs::write(
        &data,
        "<https://example.org/cli/parcel> <https://example.org/cli/destination> <https://example.org/cli/depot> <https://example.org/cli/world> .\n",
    ).unwrap();
    std::fs::write(
        &query,
        ":- prefix(ex, 'https://example.org/cli/').\n\
         ex:deliverTo(X,Y) :- ex:destination(X,Y).\n\
         ?- ex:deliverTo(ex:parcel, Y).\n",
    )
    .unwrap();
    let assert = dev_cmd()
        .args(["logic", "query"])
        .arg(&data)
        .arg(&query)
        .arg("--json")
        .assert()
        .success();
    let payload: serde_json::Value =
        serde_json::from_slice(&assert.get_output().stdout).expect("query emits JSON on stdout");
    assert_eq!(payload["status"], "ok");
    assert_eq!(
        payload["bindings"],
        serde_json::json!([
            {"Y": "<https://example.org/cli/depot>"}
        ])
    );
}

/// Reject an unknown projection mode as a CLI usage error before producer admission.
#[test]
fn logic_compile_unknown_mode_fails() {
    dev_cmd()
        .arg("logic")
        .arg("compile")
        .arg("--mode")
        .arg("bogus")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("unknown --mode"));
}

#[test]
fn external_tool_success_is_clean() {
    // The trailing command starts at the executable and succeeds without a separator.
    dev_cmd()
        .arg("external-tool")
        .arg("--name")
        .arg("truth")
        .arg("--diagnostics-artifacts")
        .arg("none")
        .arg("true")
        .assert()
        .success();
}

#[test]
fn external_tool_mirrors_child_exit() {
    // `false` exits 1; the wrapper MIRRORS that exact non-zero code.
    dev_cmd()
        .arg("external-tool")
        .arg("--name")
        .arg("falsehood")
        .arg("--diagnostics-artifacts")
        .arg("none")
        .arg("--")
        .arg("false")
        .assert()
        .failure()
        .code(1);
}

#[test]
fn external_tool_writes_artifacts() {
    let (_tmp, dir) = tempdir();
    dev_cmd()
        .arg("external-tool")
        .arg("--name")
        .arg("falsehood")
        .arg("--diagnostics-dir")
        .arg(&dir)
        .arg("--diagnostics-artifacts")
        .arg("json,sarif")
        .arg("--diagnostics-stem")
        .arg("ext")
        .arg("--")
        .arg("false")
        .assert()
        .failure();
    assert!(dir.join("ext.json").is_file(), "wrote the JSON artifact");
    assert!(dir.join("ext.sarif").is_file(), "wrote the SARIF artifact");
}

#[test]
fn extract_reference_only_target_is_refused() {
    // The license guard refuses a reference-only (CC-BY-SA) target (exit 1) …
    dev_cmd()
        .arg("extract")
        .arg("--target")
        .arg("ontouml")
        .assert()
        .failure()
        .stderr(predicate::str::contains("reference-only"));
    // … and permits an import-ok (MIT) target.
    dev_cmd()
        .arg("extract")
        .arg("--target")
        .arg("gufo")
        .assert()
        .success()
        .stdout(predicate::str::contains("import-ok"));
}

// The live Wikidata existence lookup used to sit here as an `#[ignore]`d test guarding
// itself a second time with `if env::var("GMEOW_RUN_NETWORK") != Ok("1") { return; }`.
// It could not fail: `#[ignore]` kept it out of every lane, and on the one path that
// could have run it the env guard returned Ok before asserting anything — a gate that
// ran and found nothing is indistinguishable from one that could not find anything (P8).
// Its body was also the same `gmeow-dev wikidata --existence` invocation that
// `make maint-wikidata-live` already runs for real, so the honest surface is that target
// and this shell was the inferior duplicate.

/// A fresh, empty temp directory owned by the returned [`tempfile::TempDir`].
///
/// The guard must be bound to a live local (`let (_tmp, dir) = tempdir();`) for the
/// duration of the test: dropping it removes the directory and its contents, on
/// success, on early return, and on panic alike.
fn tempdir() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::Builder::new()
        .prefix("gmeow-dev-cli-test-")
        .tempdir()
        .expect("create temp dir");
    let path = tmp.path().to_path_buf();
    (tmp, path)
}

// ── shape-equivalence: the per-increment migration verifier ──────────────────

/// Write a hermetic mini-repo (a projected `validation-shapes.ttl` plus a slice `shapes.ttl`)
/// under `root`, so the `shape-equivalence` gate can be exercised without the live tree.
fn write_shape_fixture(root: &std::path::Path, legacy_property: &str) {
    let shapes_dir = root.join("generated").join("shapes");
    std::fs::create_dir_all(&shapes_dir).expect("mk generated/shapes");
    // The projected surface: Foo with exactly-one bar.
    std::fs::write(
        shapes_dir.join("validation-shapes.ttl"),
        "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
         <https://blackcatinformatics.ca/gmeow/Foo-shape> a sh:NodeShape ;\n\
             sh:targetClass <https://blackcatinformatics.ca/gmeow/Foo> ;\n\
             sh:property [ sh:path <https://blackcatinformatics.ca/gmeow/bar> ; sh:minCount 1 ; sh:maxCount 1 ] .\n",
    )
    .expect("write projected shapes");
    // The production union always has all three generated members. Keep the hermetic fixture
    // structurally faithful even when this case exercises only the declarative projection.
    for member in ["constraint-shapes.ttl", "procedural-constraints.ttl"] {
        std::fs::write(
            shapes_dir.join(member),
            "@prefix sh: <http://www.w3.org/ns/shacl#> .\n",
        )
        .expect("write empty projected shape-union member");
    }
    let slice_dir = root.join("slices").join("demo");
    std::fs::create_dir_all(&slice_dir).expect("mk slices/demo");
    std::fs::write(
        slice_dir.join("shapes.ttl"),
        format!(
            "@prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .\n\
             @prefix sh: <http://www.w3.org/ns/shacl#> .\n\
             gmeow:FooShape a sh:NodeShape ;\n\
                 sh:targetClass gmeow:Foo ;\n\
                 sh:property [ sh:path gmeow:bar ; {legacy_property} ] .\n"
        ),
    )
    .expect("write legacy shapes");
}

/// A legacy block the projector reproduces exactly is `EQUIV` and clears the gate (exit 0).
#[test]
fn shape_equivalence_reports_equiv_and_exits_zero_when_reproduced() {
    let (_tmp, root) = tempdir();
    write_shape_fixture(&root, "sh:minCount 1 ; sh:maxCount 1");
    Command::cargo_bin("gmeow-dev")
        .expect("gmeow-dev binary")
        .env("GMEOW_ROOT", &root)
        .args(["shape-equivalence", "--path", "slices/demo"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("[EQUIV]").and(predicate::str::contains("gmeow:FooShape")),
        );
}

/// A legacy block the projector does NOT reproduce (a tighter cardinality) is `NOT-EQUIV`
/// and reds the gate (exit non-zero) — the equivalence-before-deletion guard.
#[test]
fn shape_equivalence_reports_not_equiv_and_exits_nonzero_when_divergent() {
    let (_tmp, root) = tempdir();
    write_shape_fixture(&root, "sh:minCount 1 ; sh:maxCount 2");
    Command::cargo_bin("gmeow-dev")
        .expect("gmeow-dev binary")
        .env("GMEOW_ROOT", &root)
        .args(["shape-equivalence", "--path", "slices/demo"])
        .assert()
        .failure()
        .stdout(predicate::str::contains("[NOT-EQUIV"));
}

/// Write a mini-repo whose projected surface carries a `Foo` class shape (with the given
/// `projected_bar` facets on `bar`) AND a SEPARATE property-scoped functional shape
/// (`sh:targetSubjectsOf bar` with `sh:maxCount 1`). The legacy `Foo` shape caps `bar` at exactly
/// one. The functional shape must never rescue a class shape that DROPPED the cap: the projected
/// CLASS surface itself must carry the cap for the block to clear.
fn write_functional_credit_fixture(root: &std::path::Path, projected_bar: &str) {
    let shapes_dir = root.join("generated").join("shapes");
    std::fs::create_dir_all(&shapes_dir).expect("mk generated/shapes");
    std::fs::write(
        shapes_dir.join("validation-shapes.ttl"),
        format!(
            "@prefix sh: <http://www.w3.org/ns/shacl#> .\n\
             <https://blackcatinformatics.ca/gmeow/Foo-shape> a sh:NodeShape ;\n\
                 sh:targetClass <https://blackcatinformatics.ca/gmeow/Foo> ;\n\
                 sh:property [ sh:path <https://blackcatinformatics.ca/gmeow/bar> ; {projected_bar} ] .\n\
             <https://blackcatinformatics.ca/gmeow/bar-functional> a sh:NodeShape ;\n\
                 sh:targetSubjectsOf <https://blackcatinformatics.ca/gmeow/bar> ;\n\
                 sh:property [ sh:path <https://blackcatinformatics.ca/gmeow/bar> ; sh:maxCount 1 ] .\n"
        ),
    )
    .expect("write projected shapes");
    for member in ["constraint-shapes.ttl", "procedural-constraints.ttl"] {
        std::fs::write(
            shapes_dir.join(member),
            "@prefix sh: <http://www.w3.org/ns/shacl#> .\n",
        )
        .expect("write empty projected shape-union member");
    }
    let slice_dir = root.join("slices").join("demo");
    std::fs::create_dir_all(&slice_dir).expect("mk slices/demo");
    std::fs::write(
        slice_dir.join("shapes.ttl"),
        "@prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .\n\
         @prefix sh: <http://www.w3.org/ns/shacl#> .\n\
         gmeow:FooShape a sh:NodeShape ;\n\
             sh:targetClass gmeow:Foo ;\n\
             sh:property [ sh:path gmeow:bar ; sh:minCount 1 ; sh:maxCount 1 ] .\n",
    )
    .expect("write legacy shapes");
}

/// FAITHFUL: the projected CLASS shape carries `sh:maxCount 1` on `bar` itself. The block clears
/// `EQUIV` (exit 0) — legitimate functional-cap equivalence is preserved.
#[test]
fn shape_equivalence_equiv_when_class_shape_carries_the_functional_cap() {
    let (_tmp, root) = tempdir();
    write_functional_credit_fixture(&root, "sh:minCount 1 ; sh:maxCount 1");
    Command::cargo_bin("gmeow-dev")
        .expect("gmeow-dev binary")
        .env("GMEOW_ROOT", &root)
        .args(["shape-equivalence", "--path", "slices/demo"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("[EQUIV]").and(predicate::str::contains("gmeow:FooShape")),
        );
}

/// LOSS (the R3 regression): the projected CLASS shape DROPPED the `sh:maxCount` on `bar` even
/// though the property-scoped functional shape still carries `sh:maxCount 1`. The functional
/// credit must NOT rescue it — the block is `NOT-EQUIV` and reds the gate (exit non-zero).
#[test]
fn shape_equivalence_not_equiv_when_class_shape_drops_the_functional_cap() {
    let (_tmp, root) = tempdir();
    write_functional_credit_fixture(&root, "sh:minCount 1");
    Command::cargo_bin("gmeow-dev")
        .expect("gmeow-dev binary")
        .env("GMEOW_ROOT", &root)
        .args(["shape-equivalence", "--path", "slices/demo"])
        .assert()
        .failure()
        .stdout(predicate::str::contains("[NOT-EQUIV"));
}

/// `shape-migrate`'s namespace guard must accept every authoring namespace
/// (`gmeow_logic_compile::frontend::AUTHORING_NAMESPACES`), not just `gmeow:`: a legacy shape
/// targeting a `math:` class is eligible for injection and must NOT be skipped as
/// non-dogfooded. Regression for the injector consuming the single exported authority instead
/// of a stale local mirror of it.
#[test]
fn shape_migrate_does_not_skip_a_math_namespace_target_class() {
    let (_tmp, root) = tempdir();
    // The shared projected surface (irrelevant `gmeow:Foo` shape) — `OracleCtx::load` requires
    // all three generated shape-union members to exist.
    write_shape_fixture(&root, "sh:minCount 1 ; sh:maxCount 1");
    let slice_dir = root.join("slices").join("demo-math");
    std::fs::create_dir_all(&slice_dir).expect("mk slices/demo-math");
    std::fs::write(
        slice_dir.join("shapes.ttl"),
        "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
         @prefix sh: <http://www.w3.org/ns/shacl#> .\n\
         math:PointShape a sh:NodeShape ;\n\
             sh:targetClass math:Point ;\n\
             sh:property [ sh:path math:coordinate ; sh:minCount 1 ] .\n",
    )
    .expect("write legacy math shape");
    Command::cargo_bin("gmeow-dev")
        .expect("gmeow-dev binary")
        .env("GMEOW_ROOT", &root)
        .args(["shape-migrate", "--path", "slices/demo-math"])
        .assert()
        .stdout(
            predicate::str::contains("[SKIP non-dogfooded-namespace]")
                .not()
                .and(predicate::str::contains(
                    "https://blackcatinformatics.ca/math/PointShape",
                )),
        );
}

/// Fail bundle discovery outside a checkout instead of reading the executable's build tree.
#[test]
fn info_outside_a_checkout_cannot_borrow_the_executables_build_tree() {
    let directory = tempfile::tempdir().expect("unrelated working directory");
    let mut command = assert_cmd::Command::cargo_bin("gmeow-dev").expect("test executable");
    command
        .env_remove("GMEOW_ROOT")
        .current_dir(directory.path())
        .arg("info")
        .assert()
        .code(1)
        .stderr(predicates::str::contains("cannot read"));
}
