// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

impl Cli {
    /// Parse `argv` (program name first) the way the binary does, returning the clap outcome
    /// on failure. Test-only: production code reaches parsing through `Cli::parse_args`.
    fn try_parse_from<'a>(
        argv: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self, gmeow_cli_core::arguments::Outcome> {
        Self::parse_args(argv.into_iter().skip(1).map(Into::into).collect())
    }
}

/// Classify source-bound operations without executing them or constructing a corpus.
#[test]
fn source_bound_commands_require_admission_without_dispatching_them() {
    for arguments in [
        vec!["gmeow-dev", "sync"],
        vec!["gmeow-dev", "project", "--profile", "gmeow"],
        vec!["gmeow-dev", "test-fixtures", "produce"],
        vec![
            "gmeow-dev",
            "test-fixtures",
            "produce",
            "--scope",
            "compiler-owner",
        ],
        vec![
            "gmeow-dev",
            "test-fixtures",
            "verify",
            "--scope",
            "compiler-owner",
        ],
        vec!["gmeow-dev", "feedback"],
        vec!["gmeow-dev", "logic", "compile"],
        vec!["gmeow-dev", "mcp"],
        vec!["gmeow-dev", "medium-sweep"],
        vec!["gmeow-dev", "medium-seed"],
        vec!["gmeow-dev", "docs-measure-verify"],
        vec![
            "gmeow-dev",
            "slice-quality",
            "--all",
            "--format",
            "json",
            "--min-tier",
            "Grounded",
            "--diagnostics-console",
            "human",
            "--diagnostics-artifacts",
            "json,sarif",
            "--diagnostics-dir",
            "selected/diagnostics",
            "--diagnostics-stem",
            "quality",
            "--diagnostics-category",
            "selected-quality",
        ],
        vec!["gmeow-dev", "slice-quality-gate"],
        vec!["gmeow-dev", "slice-quality-seed-floors", "--all-axes"],
        vec![
            "gmeow-dev",
            "slice-quality-relocation-preview",
            "--term",
            "urn:synthetic:term",
            "--from",
            "synthetic-source",
            "--to",
            "synthetic-target",
        ],
        vec!["gmeow-dev", "normalize"],
        vec!["gmeow-dev", "docs-package"],
        vec!["gmeow-dev", "doc-lint"],
        vec!["gmeow-dev", "explain"],
        vec!["gmeow-dev", "acceptance"],
        vec!["gmeow-dev", "slice-quality-seed-ceilings"],
        vec![
            "gmeow-dev",
            "slice-quality-relocation-preview",
            "--term",
            "urn:term",
            "--from",
            "source",
            "--to",
            "target",
        ],
        vec!["gmeow-dev", "term-release-authority"],
        vec!["gmeow-dev", "term-release-authority", "--bootstrap"],
        vec!["gmeow-dev", "crossref"],
        vec!["gmeow-dev", "transform", "input.nq"],
        vec!["gmeow-dev", "up-project", "input.nq"],
        vec![
            "gmeow-dev",
            "import-foundation",
            "input.jsonl",
            "--out",
            "output",
        ],
        vec![
            "gmeow-dev",
            "slice-spec-worker",
            "--kind",
            "structural",
            "--spec",
            "spec.yaml",
        ],
    ] {
        let cli = crate::Cli::try_parse_from(arguments).expect("parse production operation");
        assert!(requires_admission(&cli.command));
    }
    for arguments in [
        vec!["gmeow-dev", "sync", "--metadata"],
        vec!["gmeow-dev", "sync", "--list-paths"],
        vec!["gmeow-dev", "test-fixtures", "verify"],
        vec!["gmeow-dev", "console-assemble"],
    ] {
        let cli =
            crate::Cli::try_parse_from(arguments).expect("parse deferred-admission operation");
        assert!(!requires_admission(&cli.command));
    }
    assert!(
        crate::Cli::try_parse_from(["gmeow-dev", "slice-quality", "selected/slice", "--all",])
            .is_err(),
        "a single slice path conflicts with the whole-repository selection"
    );
    let cli = crate::Cli::try_parse_from([
        "gmeow-dev",
        "logic",
        "query",
        "input.nq",
        "query.logic",
        "--json",
    ])
    .expect("parse query over caller-supplied input");
    assert!(!requires_admission(&cli.command));
}

/// Preserve each medium command's explicit output and reject a missing path during parsing.
#[test]
fn medium_maintenance_selects_its_output_before_producer_admission() {
    for (command, expected_seed) in [("medium-sweep", false), ("medium-seed", true)] {
        let cli =
            crate::Cli::try_parse_from(["gmeow-dev", command, "--out", "selected/medium.json"])
                .expect("parse maintenance selection without running the producer");
        assert!(requires_admission(&cli.command));
        let (out, seed) = match cli.command {
            Commands::MediumSweep(crate::MediumSweepArgs { out, .. }) => (out, false),
            Commands::MediumSeed(crate::MediumSeedArgs { out }) => (out, true),
            _ => panic!("selected a different maintenance operation"),
        };
        assert_eq!(out, std::path::Path::new("selected/medium.json"));
        assert_eq!(seed, expected_seed);
        assert!(
            crate::Cli::try_parse_from(["gmeow-dev", command, "--out"]).is_err(),
            "an explicit output flag requires its path"
        );
    }
}

/// Protect the route's choice: `crate-check` runs from the development build, and a
/// producing command is classified `producer`, so the route sends it to the producer
/// build, where admission refuses an executable that is not an admitted producer.
#[test]
fn route_sends_static_checks_to_the_development_build_and_producers_to_their_build() {
    let argv = |arguments: &[&str]| -> Vec<String> {
        arguments
            .iter()
            .map(|argument| (*argument).to_string())
            .collect()
    };
    assert_eq!(boundary_kind(&argv(&["crate-check"])), "exempt");
    assert_eq!(boundary_kind(&argv(&["validate"])), "producer");
    assert_eq!(boundary_kind(&argv(&["no-such-command"])), "exempt");
    let refusal = admit()
        .expect_err("a test build must not admit as a producer")
        .to_string();
    assert!(
        refusal.contains("test/debug build"),
        "admission must name the test build it refused, got: {refusal}"
    );
}

/// Reject a test binary whose build carries no admitted producer identity.
#[test]
fn test_executable_cannot_admit_itself_as_a_corpus_producer() {
    assert!(gmeow_pipeline::cache::PRODUCER_BUILD_CONTRACT.is_empty());
    assert!(admit().is_err());
}

/// Grouped short flags preserve sync options and its producer classification.
#[test]
fn sync_short_option_clusters_select_jobs_and_keep_verbose() {
    for (args, jobs, metadata) in [
        (vec!["sync", "-vj4"], 4, false),
        (vec!["sync", "-vj", "4"], 4, false),
        (vec!["sync", "-vj2", "--metadata"], 2, true),
    ] {
        let cli = crate::Cli::parse_args(args.into_iter().map(Into::into).collect())
            .expect("parse clustered sync options");
        assert_eq!(requires_admission(&cli.command), !metadata);
        let Commands::Sync(args) = cli.command else {
            panic!("expected sync");
        };
        assert!(args.verbose);
        assert_eq!(args.jobs, Some(jobs));
        assert_eq!(args.metadata, metadata);
    }
}

/// An attached native path stays an option before the external command begins.
#[cfg(unix)]
#[test]
fn external_tool_keeps_an_attached_native_diagnostics_path() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt as _;
    use std::path::PathBuf;

    let path = PathBuf::from(OsString::from_vec(b"log-\xff".to_vec()));
    let mut option = OsString::from("--diagnostics-dir=");
    option.push(path.as_os_str());
    let cli = crate::Cli::parse_args(vec![
        "external-tool".into(),
        "--name=probe".into(),
        option,
        "true".into(),
    ])
    .expect("the external tool accepts native diagnostic paths");
    let Commands::ExternalTool(args) = cli.command else {
        panic!("expected the external tool command");
    };
    assert_eq!(args.diagnostics_dir.as_ref(), Some(&path));
    assert_eq!(args.command, ["true"]);

    let mut short = OsString::from("-o");
    short.push(path.as_os_str());
    let cli = crate::Cli::parse_args(vec!["transform".into(), "source.nq".into(), short])
        .expect("transform accepts a native path attached to -o");
    let Commands::Transform(args) = cli.command else {
        panic!("expected transform");
    };
    assert_eq!(args.out, Some(path));
}
