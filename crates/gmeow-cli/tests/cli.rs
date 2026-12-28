// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Parity acceptance tests for the consumer `gmeow` binary.
//!
//! These mirror the behaviors pinned by the Python `tests/test_cli.py` and
//! `tests/test_validate_rdf.py` against the same embedded/bundled snapshot an
//! installed wheel uses. Each test drives the built binary through `assert_cmd`,
//! so the split (product → stdout, diagnostics → stderr) and the `0`/`1`/`2` exit
//! convention are exercised end to end.
//!
//! (The `gmeow-dev logic … / reason …` surface belongs to the repo-maintenance
//! `gmeow-dev` bin and is covered by that crate's parity tests, so it is not
//! mirrored here.)

use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;

use assert_cmd::Command;
use predicates::prelude::*;

/// The repo-root path of a committed validate fixture.
fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/validate")
        .join(name)
}

/// A fresh, empty scratch directory owned by the returned [`tempfile::TempDir`].
///
/// The guard must be bound to a live local (`let (_tmp, dir) = scratch("tag");`)
/// for the duration of the test: dropping it removes the directory and its
/// contents, on success, on early return, and on panic alike.
fn scratch(tag: &str) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::Builder::new()
        .prefix(&format!("gmeow-cli-test-{tag}-"))
        .tempdir()
        .expect("create scratch dir");
    let dir = tmp.path().to_path_buf();
    (tmp, dir)
}

/// The built `gmeow` binary.
fn gmeow() -> Command {
    Command::cargo_bin("gmeow").expect("gmeow binary builds")
}

// ── version / describe (test_cli.py) ─────────────────────────────────────────

/// Both version entry points print one version line.
#[test]
fn version_prints_the_package_version() {
    gmeow()
        .arg("version")
        .assert()
        .success()
        .stdout(predicate::str::contains(env!("CARGO_PKG_VERSION")));
    gmeow().arg("--version").assert().success().stdout(concat!(
        "gmeow ",
        env!("CARGO_PKG_VERSION"),
        "\n"
    ));
}

#[test]
fn describe_known_term_renders_prose() {
    // Mirrors the describe prose expectations: a known kernel term resolves to a
    // rendered card on stdout with exit 0.
    gmeow()
        .args(["describe", "Entity"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Entity"));
}

#[test]
fn describe_unknown_language_fails_with_available_list() {
    // test_describe_unknown_language_fails: a bad --lang exits non-zero and lists
    // the available languages.
    gmeow()
        .args(["describe", "Person", "--lang", "notatag"])
        .assert()
        .failure()
        .stderr(
            predicate::str::contains("unknown language tag")
                .and(predicate::str::contains("Available languages")),
        );
}

#[test]
fn describe_env_language_rejected_if_unknown() {
    // test_describe_env_language_rejected_if_unknown: GMEOW_LANG feeds the same
    // resolution and a bad value hard-fails.
    gmeow()
        .args(["describe", "Person"])
        .env("GMEOW_LANG", "notatag")
        .assert()
        .failure()
        .stderr(predicate::str::contains("unknown language tag"));
}

#[test]
fn describe_resolves_grounding_curies() {
    // The headline: grounding-namespace terms resolve from the embedded bundle via
    // their registered CURIE, on the shipped binary.
    for (term, needle) in [
        ("lang:Denotation", "lang:Denotation"),
        ("math:Function", "math:Function"),
        ("logic:Formula", "logic:Formula"),
    ] {
        gmeow()
            .args(["describe", term])
            .assert()
            .success()
            .stdout(predicate::str::contains(needle));
    }
}

#[test]
fn describe_resolves_grounding_full_iris() {
    for iri in [
        "https://blackcatinformatics.ca/lang/Denotation",
        "https://blackcatinformatics.ca/math/Function",
    ] {
        gmeow()
            .args(["describe", iri])
            .assert()
            .success()
            .stdout(predicate::str::contains("category: Class"));
    }
}

#[test]
fn describe_json_format_is_valid_card_json() {
    let out = gmeow()
        .args(["describe", "lang:Denotation", "--format", "json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let value: serde_json::Value =
        serde_json::from_slice(&out).expect("--format json must emit valid JSON");
    assert_eq!(
        value["iri"], "https://blackcatinformatics.ca/lang/Denotation",
        "the card JSON must carry the term IRI: {value}"
    );
    assert_eq!(value["category"], "Class");
    assert!(
        value["definition"].is_string(),
        "definition present: {value}"
    );
}

#[test]
fn describe_toon_format_emits_toon() {
    // TOON carries the same fields in the compact token-oriented form (the IRI value
    // contains `:` so it is quoted).
    gmeow()
        .args(["describe", "math:Function", "-f", "toon"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("iri: \"https://blackcatinformatics.ca/math/Function\"")
                .and(predicate::str::contains("category: Class")),
        );
}

#[test]
fn describe_help_documents_curie_prefixes() {
    gmeow()
        .args(["describe", "--help"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("logic:")
                .and(predicate::str::contains("math:"))
                .and(predicate::str::contains("lang:")),
        );
}

#[test]
fn describe_ambiguous_bare_name_emits_typed_code() {
    // A bare local name present in more than one namespace HARD-FAILS with the typed
    // `gmeow-cli.describe.ambiguous` code and the candidate CURIEs — no silent pick.
    // Driven through the shipped binary via the supported `--gts` flag on a real,
    // deterministic collision bundle.
    let dir = tempfile::TempDir::new().expect("temp dir");
    let path = dir.path().join("collision.gts");
    let mut nt = String::new();
    for prefix in ["math", "logic"] {
        let iri = format!("https://blackcatinformatics.ca/{prefix}/Widget");
        nt.push_str(&format!(
            "<{iri}> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <http://www.w3.org/2002/07/owl#Class> .\n"
        ));
        nt.push_str(&format!(
            "<{iri}> <http://www.w3.org/2000/01/rdf-schema#label> \"Widget\"@x-gmeow-english .\n"
        ));
        nt.push_str(&format!(
            "<{iri}> <http://www.w3.org/2000/01/rdf-schema#isDefinedBy> <https://blackcatinformatics.ca/gmeow/slices/{prefix}> .\n"
        ));
    }
    let ds = purrdf::parse_dataset(nt.as_bytes(), "application/n-triples", None)
        .expect("collision fixture parses");
    let bytes = purrdf::gts_write::to_gts(&ds, &purrdf::RdfLookaside::default(), "purrdf-test") // gmeow-test-input: synthetic-only
        .expect("collision fixture serializes");
    std::fs::write(&path, bytes).expect("write collision fixture");

    gmeow()
        .args(["describe", "--gts", path.to_str().unwrap(), "Widget"])
        .assert()
        .failure()
        .stderr(
            predicate::str::contains("gmeow-cli.describe.ambiguous")
                .and(predicate::str::contains("logic:Widget"))
                .and(predicate::str::contains("math:Widget")),
        );
}

// ── validate (test_validate_rdf.py) ──────────────────────────────────────────

#[test]
fn validate_clean_file_passes() {
    // test_validate_rdf_clean_file_passes.
    gmeow()
        .arg("validate")
        .arg(fixture("clean.ttl"))
        .assert()
        .success()
        .stdout(predicate::str::contains("validation passed"));
}

#[test]
fn validate_fail_file_exits_one_human() {
    // test_validate_rdf_human_format_exits_nonzero: names the offending constraints
    // on stderr.
    gmeow()
        .arg("validate")
        .arg(fixture("fail.nq"))
        .assert()
        .code(1)
        .stderr(
            predicate::str::contains("identity axis")
                .or(predicate::str::contains("reference frame")),
        );
}

#[test]
fn validate_fail_file_json_is_well_formed() {
    // test_validate_rdf_reports_two_errors_one_warning_with_locations: JSON on
    // stdout carries the findings; exit 1.
    let output = gmeow()
        .arg("validate")
        .arg(fixture("fail.nq"))
        .args(["--format", "json"])
        .assert()
        .code(1)
        .get_output()
        .stdout
        .clone();
    let text = String::from_utf8(output).expect("utf-8 json");
    let parsed: serde_json::Value = serde_json::from_str(&text).expect("valid JSON report");
    let findings = parsed["findings"].as_array().expect("findings array");
    // The closed-world validation-shape derivation adds disjointness shapes, so
    // fail.nq trips 4 errors + 1 warning: the original P9 disjointness
    // (IdentityAxisDisjointnessConstraintShape), the P17 sh:not pair
    // (Honorific-shape / PronounSet-shape), the under-mediated Commitment
    // (CommitmentShape), and the frame-relativity warning
    // (EventFrameRequirementShape). rdfs:domain/range are open-world by default
    // (inference axioms, no ClosedWorldClosure opt-in), so no domain/range shape
    // fires.
    assert_eq!(findings.len(), 5, "four errors + one warning: {findings:?}");
    let errors = findings.iter().filter(|f| f["severity"] == "error").count();
    let warnings = findings
        .iter()
        .filter(|f| f["severity"] == "warning")
        .count();
    assert_eq!(errors, 4, "{findings:?}");
    assert_eq!(warnings, 1, "{findings:?}");
}

#[test]
fn validate_fail_file_sarif_is_well_formed() {
    // test_validate_rdf_sarif_is_well_formed.
    let output = gmeow()
        .arg("validate")
        .arg(fixture("fail.nq"))
        .args(["--format", "sarif"])
        .assert()
        .code(1)
        .get_output()
        .stdout
        .clone();
    let text = String::from_utf8(output).expect("utf-8 sarif");
    let sarif: serde_json::Value = serde_json::from_str(&text).expect("valid SARIF");
    let results = sarif["runs"][0]["results"]
        .as_array()
        .expect("sarif results array");
    assert_eq!(results.len(), 5, "four errors + one warning");
}

#[test]
fn validate_unknown_extension_hard_fails() {
    // test_validate_unknown_extension_hard_fails.
    let (_tmp, dir) = scratch("badext");
    let bogus = dir.join("data.csv");
    std::fs::write(&bogus, "a,b,c\n").unwrap();
    gmeow()
        .arg("validate")
        .arg(&bogus)
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot infer format"));
}

// ── export / project / convert ───────────────────────────────────────────────

/// A tiny independent user bundle for exporter and projector command wiring.
fn user_view_bundle(dir: &Path) -> PathBuf {
    let dataset = purrdf::parse_dataset(
        br#"
@prefix g: <https://blackcatinformatics.ca/gmeow/> .
@prefix lang: <https://blackcatinformatics.ca/lang/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix skos: <http://www.w3.org/2004/02/skos/core#> .
g:cliEnglish a lang:LanguageVariety ; lang:carrierTag "x-gmeow-english" ; g:bcp47Tag "en" .
g:cliFrench a lang:LanguageVariety ; lang:carrierTag "x-gmeow-french" ; g:bcp47Tag "fr" .
g:CliParcel a owl:Class ; rdfs:label "Parcel"@x-gmeow-english, "Colis"@x-gmeow-french ;
  skos:definition "A user parcel."@x-gmeow-english ; rdfs:isDefinedBy g:cliVocabulary .
g:cliParcel a g:CliParcel ; <https://schema.org/name> "CLI parcel" .
"#,
        "text/turtle",
        None,
    )
    .unwrap();
    // gmeow-test-input: synthetic-only
    let bytes =
        purrdf::gts_write::to_gts(&dataset, &purrdf::RdfLookaside::default(), "cli-user-view")
            .unwrap();
    let path = dir.join("user.gts");
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn export_respects_language_selector() {
    // The selected French label and English definition fallback belong to a
    // tiny user term, so command wiring does not regenerate the shipped corpus.
    let (_tmp, out) = scratch("export");
    let source = user_view_bundle(&out);
    gmeow()
        .arg("export")
        .arg("--gts")
        .arg(&source)
        .arg("--out")
        .arg(&out)
        .args(["--lang", "fr"])
        .assert()
        .success();
    let jsonl = out.join("gmeow-terms.jsonl");
    assert!(jsonl.exists(), "gmeow-terms.jsonl written");
    let text = std::fs::read_to_string(&jsonl).unwrap();
    assert!(
        text.contains("Colis"),
        "the requested French user label is exported"
    );
    assert!(
        text.contains("\"fr\":"),
        "french label/definition key present"
    );
    assert!(
        text.contains("labelFallback") || text.contains("definitionFallback"),
        "fallback flag present"
    );
}

#[test]
fn project_schema_org_view_filter() {
    // The explicit user snapshot carries one schema.org edge to project.
    let (_tmp, out) = scratch("project");
    let source = user_view_bundle(&out);
    gmeow()
        .args(["project", "--profile", "schema-org"])
        .arg(&source)
        .arg("--out")
        .arg(&out)
        .assert()
        .success()
        .stdout(predicate::str::contains("schema-org.ttl"));
    let projection = std::fs::read_to_string(out.join("schema-org.ttl")).unwrap();
    assert!(
        projection.contains("CLI parcel"),
        "selected user name survives"
    );
}

#[test]
fn project_unknown_view_fails() {
    let (_tmp, out) = scratch("project-bad");
    let source = user_view_bundle(&out);
    gmeow()
        .args(["project", "--profile", "definitely-not-a-view"])
        .arg(&source)
        .arg("--out")
        .arg(&out)
        .assert()
        .failure()
        .stderr(predicate::str::contains("unknown view"));
}

#[test]
fn convert_turtle_to_ntriples() {
    // `gmeow convert --from turtle --to ntriples` round-trips a triple to stdout.
    let (_tmp, dir) = scratch("convert");
    let src = dir.join("in.ttl");
    std::fs::write(
        &src,
        "@prefix ex: <http://example.org/> .\nex:a ex:p ex:b .\n",
    )
    .unwrap();
    gmeow()
        .arg("convert")
        .arg(&src)
        .args(["--from", "turtle", "--to", "ntriples"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "<http://example.org/a> <http://example.org/p> <http://example.org/b> .",
        ));
}

/// `gmeow convert --to gts` over a REAL committed input writes GMEOW-authored GTS
/// bytes, so every payload frame carries the one mandated transform
/// (`zstd-rsyncable` @ level 12). This is the shipped consumer surface: before the
/// `convert` path was routed through the profile crate it emitted identity-framed
/// bytes, because `purrdf::gts_write::to_gts` authors its frames with no transform
/// chain at all.
#[test]
fn convert_to_gts_output_uses_the_mandated_frame_profile() {
    let (_tmp, dir) = scratch("convert-gts");
    let out = dir.join("out.gts");
    gmeow()
        .arg("convert")
        .arg(fixture("clean.ttl"))
        .args(["--from", "turtle", "--to", "gts"])
        .arg("--out")
        .arg(&out)
        .assert()
        .success();
    let bytes = std::fs::read(&out).expect("read the converted bundle");
    gmeow_pipeline::validate_mandated_frames(&bytes)
        .expect("`gmeow convert --to gts` output uses the mandated zstd-rsyncable-L12 profile");
}

#[test]
fn convert_unknown_codec_fails() {
    let (_tmp, dir) = scratch("convert-bad");
    let src = dir.join("in.ttl");
    std::fs::write(
        &src,
        "@prefix ex: <http://example.org/> .\nex:a ex:p ex:b .\n",
    )
    .unwrap();
    gmeow()
        .arg("convert")
        .arg(&src)
        .args(["--from", "turtle", "--to", "not-a-codec"])
        .assert()
        .failure();
}

// ── info / mcp / passthrough ─────────────────────────────────────────────────

#[test]
fn info_summarizes_the_bundle() {
    gmeow()
        .arg("info")
        .assert()
        .success()
        .stdout(predicate::str::contains("terms").and(predicate::str::contains("quads")));
}

#[test]
fn mcp_serves_a_native_jsonrpc_initialize() {
    // The consumer `gmeow mcp` runs the native stdio MCP server over the
    // embedded bundle: a JSON-RPC `initialize` request returns a well-formed
    // response identifying the server, and the transport closes cleanly on EOF.
    gmeow()
        .arg("mcp")
        .write_stdin("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n")
        .assert()
        .success()
        .stdout(
            predicate::str::contains("\"jsonrpc\":\"2.0\"")
                .and(predicate::str::contains("protocolVersion"))
                .and(predicate::str::contains("serverInfo")),
        );
}

/// A tiny, valid, UNSIGNED GTS file authored from synthetic data, written to `dir`.
fn tiny_gts(dir: &Path) -> PathBuf {
    let nt = "<https://example.org/a> <https://example.org/p> \"v\" .\n";
    let ds = purrdf::parse_dataset(nt.as_bytes(), "application/n-triples", None)
        .expect("synthetic fixture parses");
    let bytes = purrdf::gts_write::to_gts(&ds, &purrdf::RdfLookaside::default(), "purrdf-test") // gmeow-test-input: synthetic-only
        .expect("synthetic fixture serializes");
    let path = dir.join("tiny.gts");
    std::fs::write(&path, bytes).expect("write synthetic gts");
    path
}

#[test]
fn gts_heads_runs_in_process_with_no_path_and_no_environment() {
    // Protects the self-contained-binary contract: `gmeow gts heads` on the embedded bundle
    // needs no other executable and no inherited environment (no PATH search and no
    // staged temp copy of the bundle).
    let bin = assert_cmd::cargo::cargo_bin("gmeow");
    let output = StdCommand::new(bin)
        .args(["gts", "heads"])
        .env_clear()
        .env("PATH", "")
        .output()
        .expect("run gmeow gts heads");
    assert!(
        output.status.success(),
        "gts heads must succeed on the embedded bundle: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("\"schema\":\"gts-replication-heads-v1\"")
            && stdout.contains("\"clean\":true"),
        "heads JSON for a clean bundle: {stdout}"
    );
}

#[test]
fn gts_verify_rejects_a_truncated_file_with_a_named_reason() {
    // Protects `gts verify` against reporting success for damaged input: a file cut mid-frame
    // must fail with a non-zero exit and an integrity diagnostic, even when unsigned files
    // are otherwise accepted, so the refusal is the truncation and not the missing signature.
    let (_tmp, dir) = scratch("gts-truncated");
    let path = tiny_gts(&dir);
    let bytes = std::fs::read(&path).expect("read synthetic gts");

    gmeow()
        .args(["gts", "verify", "--allow-unsigned", path.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("signature check: NOT PERFORMED"));

    let cut = dir.join("cut.gts");
    std::fs::write(&cut, &bytes[..bytes.len() - 3]).expect("write truncated gts");
    gmeow()
        .args(["gts", "verify", "--allow-unsigned", cut.to_str().unwrap()])
        .assert()
        .failure()
        .stderr(predicate::str::contains("gmeow-cli.gts.verify.failed"))
        .stdout(predicate::str::contains("error:"));
}

#[test]
fn gts_unknown_verb_is_a_usage_error() {
    // Protects the closed verb set: anything outside it (including the verbs the old
    // external CLI offered) is rejected by the argument parser with the usage exit code, never forwarded.
    gmeow()
        .args(["gts", "to-sqlite"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("no subcommand is named"));
}

#[test]
fn gts_verify_missing_file_fails_without_falling_back_to_the_embedded_bundle() {
    // Protects the no-silent-fallback rule: a named file that cannot be read is an error,
    // never a reason to verify the embedded bundle instead.
    gmeow()
        .args(["gts", "verify", "/nonexistent-gts-fixture.gts"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("gmeow-cli.io.read"));
}

// ── affect intensity (Q10 production surface) ────────────────────────────────

/// The authenticated producer bundle, consumed in place. Missing identity selection,
/// missing bytes, or a digest mismatch fails closed; this test never rebuilds a slice.
fn affect_bundle() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    gmeow_bundle_import::authenticated_source_path(&root)
        .expect("authenticated producer bundle path; tests never produce it")
}

#[test]
fn affect_classify_finds_schadenfreude_prototype() {
    // Q9 on the production CLI surface: with no explicit `--prototype`, the schadenfreude
    // core vector is classified against the FULL canonical prototype set and its nearest
    // labelled prototype is the schadenfreude prototype (exact squared distance 0) —
    // "is this vector a schadenfreude?" answered yes, as a derived vantage-relative view.
    let fixture = affect_bundle();
    let gm = "https://blackcatinformatics.ca/gmeow/";
    gmeow()
        .args(["affect", "classify"])
        .arg(&fixture)
        .args(["--observation", &format!("{gm}schadenfreudeCoreVector")])
        .assert()
        .success()
        .stdout(
            predicate::str::contains(format!("nearest {gm}schadenfreudePrototype"))
                .and(predicate::str::contains("squared-distance 0 distance"))
                .and(predicate::str::contains("metric distance")),
        );
}

#[test]
fn affect_classify_missing_source_is_a_runtime_error() {
    gmeow()
        .args([
            "affect",
            "classify",
            "/nonexistent-affect-fixture.gts",
            "--observation",
            "urn:x",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Error:"));
}

#[test]
fn affect_classify_top_k_zero_is_rejected() {
    // A top-0 ranking is meaningless — the empty ranking is a hard fail, not a silent
    // empty result.
    let fixture = affect_bundle();
    let gm = "https://blackcatinformatics.ca/gmeow/";
    gmeow()
        .args(["affect", "classify"])
        .arg(&fixture)
        .args(["--observation", &format!("{gm}schadenfreudeCoreVector")])
        .args(["--top-k", "0"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--top-k must be at least 1"));
}

#[test]
fn affect_intensity_schadenfreude_is_computed_from_the_metric() {
    // Q10: the CLI computes √(xᵀGx) over the canonical coreAffectGram
    // (diagonal 1, valence–arousal coupling 1/4) for the schadenfreude vector
    // (valence 0.7, arousal 0.4): Q = 79/100, intensity 0.888819, dominant
    // valence. The metric-tensor norm is the load-bearing computation.
    let fixture = affect_bundle();
    gmeow()
        .args(["affect", "intensity"])
        .arg(&fixture)
        .args([
            "--observation",
            "https://blackcatinformatics.ca/gmeow/schadenfreudeIntensity",
        ])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("intensity 0.888819").and(predicate::str::contains(
                "dominant-axis https://blackcatinformatics.ca/gmeow/dimensionValence",
            )),
        );
}

// ── affect goemotions ingestion (the production surface) ─────────────────────

/// Absolute path of a committed crate fixture, relative to this crate.
fn crate_fixture(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(relative)
}

#[test]
fn affect_goemotions_ingest_recover_round_trips_through_the_cli() {
    let capture = crate_fixture("affect-ingest/fixtures/goemotions-sample.json");

    // Put leg: the captured GoEmotions JSON becomes attributed evidence Turtle,
    // resolving the label set + reviewed closeMatch from the EMBEDDED bundle. The
    // adapter is dispatched from the capture's declared label set — one generic
    // `ingest` subcommand, no per-model variant.
    let put = gmeow()
        .args(["affect", "ingest"])
        .arg(&capture)
        .assert()
        .success();
    let ttl = String::from_utf8(put.get_output().stdout.clone()).expect("utf-8 turtle");
    assert!(ttl.contains("ModelInferenceRun"), "run emitted");
    // lossless: an output for every one of the 28 GoEmotions labels, on every
    // captured target (the real fixture carries three).
    let outputs = ttl.matches("AffectClassifierOutput").count();
    assert!(
        outputs >= 28 && outputs.is_multiple_of(28),
        "28 labels per target: {outputs}"
    );
    // claim routing via the bundle's SSSOM correspondence: the joyful target's
    // `joy` crosses threshold AND closeMatches gmeow:emotionJoy.
    assert!(ttl.contains("the text expresses joy"));

    // Get leg: pipe the evidence back in; the label set is auto-detected from the
    // emitted labels and the reconstructed capture round-trips through the real CLI
    // (pinned model revision + real model identity).
    gmeow()
        .args(["affect", "recover", "-"])
        .write_stdin(ttl)
        .assert()
        .success()
        .stdout(
            predicate::str::contains("d75048347613a25d77de8cf6412eaae9fa7b26be")
                .and(predicate::str::contains("SamLowe/roberta-base-go_emotions")),
        );
}

#[test]
fn affect_goemotions_ingest_missing_source_is_a_runtime_error() {
    gmeow()
        .args(["affect", "ingest", "/nonexistent-capture.json"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Error:"));
}

#[test]
fn affect_intensity_missing_source_is_a_runtime_error() {
    // Mirror the music runtime-error path: an unreadable source → exit 1 with an
    // `Error:` prefix on stderr.
    gmeow()
        .args(["affect", "intensity", "/nonexistent-affect-fixture.gts"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Error:"));
}

#[test]
fn affect_intensity_to_without_observation_is_a_usage_error() {
    // `--to` declares `requires = "observation"` during argument parsing, so omitting
    // `--observation` fails fast with a usage error (exit 2) before the source is
    // ever read — no runtime `Error:` fallback.
    gmeow()
        .args(["affect", "intensity", "/dev/null", "--to", "urn:x"])
        .assert()
        .failure()
        .code(2)
        .stderr(predicate::str::contains("--observation").and(predicate::str::contains("Usage:")));
}

#[test]
fn music_render_missing_source_is_a_runtime_error() {
    // The music passthrough maps a runtime failure (unreadable source) to exit 1
    // with an `Error:` prefix; the unsupported-format → exit 2 mapping is pinned by
    // the gmeow-music crate's own tests (it needs a valid piece to reach the format
    // check).
    let (_tmp, dir) = scratch("music");
    let missing = dir.join("nope.gts");
    gmeow()
        .args(["music", "render"])
        .arg(&missing)
        .args(["--to", "midi"])
        .arg("--out")
        .arg(dir.join("out.mid"))
        .assert()
        .failure()
        .stderr(predicate::str::contains("Error:"));
}

// ── Conjecture production surface ───────────────────────────────────────────

const LOGIC_NS_TEST: &str = "https://blackcatinformatics.ca/logic/";

/// A universally-quantified Horn candidate whose head fires `rdf:type(x, ex:B)` —
/// the same shape the pipeline `conjecture_test` fixtures use.
fn forall_horn_candidate_ttl() -> String {
    format!(
        "@prefix logic: <{LOGIC_NS_TEST}> .\n\
         @prefix ex:  <http://ex/> .\n\
         @prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .\n\
         ex:cand a logic:Formula ;\n\
             logic:forall ex:body ;\n\
             logic:quantifiedVariable [ logic:termIndex 0 ; logic:termVariable \"x\" ] .\n\
         ex:body a logic:Formula ;\n\
             logic:antecedent ex:ant ;\n\
             logic:consequent ex:con .\n\
         ex:ant a logic:Formula ;\n\
             logic:relation ex:trigger ;\n\
             logic:argument [ logic:termIndex 0 ; logic:termVariable \"x\" ] ;\n\
             logic:argument [ logic:termIndex 1 ; logic:termIri ex:mark ] .\n\
         ex:con a logic:Formula ;\n\
             logic:relation rdf:type ;\n\
             logic:argument [ logic:termIndex 0 ; logic:termVariable \"x\" ] ;\n\
             logic:argument [ logic:termIndex 1 ; logic:termIri ex:B ] .\n"
    )
}

/// A KB where the head class `ex:B` is DISJOINT with `ex:a`'s asserted type, so
/// firing the candidate forces an `owl:Nothing` clash ⇒ refutation + witness.
fn refuting_kb_ttl() -> String {
    "@prefix ex:  <http://ex/> .\n\
     @prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .\n\
     @prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
     ex:a ex:trigger ex:mark .\n\
     ex:a rdf:type ex:A .\n\
     ex:A owl:disjointWith ex:B .\n"
        .to_owned()
}

/// A refuting KB persists a `refuted-in-standpoint` verdict + witness and GROWS
/// the append-only library; the standard (non-dry) run commits.
#[test]
fn conjecture_test_refutes_persists_and_grows_the_library() {
    let (_tmp, dir) = scratch("conjecture-commit");
    let formula = dir.join("candidate.ttl");
    let kb = dir.join("kb.ttl");
    let lib = dir.join("conjectures.gts");
    std::fs::write(&formula, forall_horn_candidate_ttl()).expect("write formula");
    std::fs::write(&kb, refuting_kb_ttl()).expect("write kb");

    assert!(
        !lib.exists(),
        "library must not exist before the first persist"
    );
    gmeow()
        .env("GMEOW_CONJECTURE_PATH", &lib)
        .args(["conjecture", "test", "--out"])
        .arg(dir.join("verdict.gts"))
        .arg("--formula")
        .arg(&formula)
        .arg("--kb")
        .arg(&kb)
        .args(["--standpoint", "http://ex/standpoint/alice"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("lifecycle refuted-in-standpoint")
                .and(predicate::str::contains("witness-individual http://ex/a"))
                .and(predicate::str::contains("witness-premise"))
                .and(predicate::str::contains("conjecture "))
                .and(predicate::str::contains("persisted committed")),
        );
    // The append-only library was written and is non-empty.
    let grown = std::fs::metadata(&lib).map(|m| m.len()).unwrap_or(0);
    assert!(grown > 0, "the committed run must have grown the library");
    let bytes = std::fs::read(dir.join("verdict.gts")).expect("complete persisted evaluation");
    let result = gmeow_logic::result_rdf::parse_reasoning_artifact(&bytes)
        .expect("admitted persisted conjecture artifact");
    assert_eq!(
        result.information,
        gmeow_logic::result::InformationState::Opposed
    );
}

/// A `--dry-run` computes the SAME verdict but WRITES NOTHING to the library.
/// Its standalone artifact cannot alias and replace the selected library.
/// A failed artifact export still discloses its identity and non-persisting state.
#[test]
fn conjecture_test_dry_run_writes_nothing() {
    let (_tmp, dir) = scratch("conjecture-dry");
    let formula = dir.join("candidate.ttl");
    let kb = dir.join("kb.ttl");
    let lib = dir.join("conjectures.gts");
    std::fs::write(&formula, forall_horn_candidate_ttl()).expect("write formula");
    std::fs::write(&kb, refuting_kb_ttl()).expect("write kb");

    gmeow()
        .env("GMEOW_CONJECTURE_PATH", &lib)
        .args(["conjecture", "test", "--out"])
        .arg(dir.join("verdict.gts"))
        .arg("--formula")
        .arg(&formula)
        .arg("--kb")
        .arg(&kb)
        .args(["--standpoint", "http://ex/standpoint/alice"])
        .arg("--dry-run")
        .assert()
        .success()
        .stdout(
            predicate::str::contains("lifecycle refuted-in-standpoint").and(
                predicate::str::contains("persisted dry-run (library unchanged)"),
            ),
        );
    // Nothing written: the library does not exist / is zero bytes.
    let written = lib.exists() && std::fs::metadata(&lib).map(|m| m.len()).unwrap_or(0) > 0;
    assert!(!written, "a dry run must write nothing to the library");
    let bytes = std::fs::read(dir.join("verdict.gts")).expect("complete dry-run evaluation");
    let result = gmeow_logic::result_rdf::parse_reasoning_artifact(&bytes)
        .expect("admitted dry-run conjecture artifact");
    assert_eq!(
        result.information,
        gmeow_logic::result::InformationState::Opposed
    );
    gmeow()
        .env("GMEOW_CONJECTURE_PATH", &lib)
        .args(["conjecture", "test", "--out"])
        .arg(&dir)
        .arg("--formula")
        .arg(&formula)
        .arg("--kb")
        .arg(&kb)
        .args(["--standpoint", "http://ex/standpoint/alice", "--dry-run"])
        .assert()
        .failure()
        .stderr(
            predicate::str::contains("; conjecture ")
                .and(predicate::str::contains("committed=false; dry_run=true")),
        );
    assert!(
        !lib.exists(),
        "failed dry-run export must not create a library"
    );
    std::fs::write(&lib, b"preserved conjecture history")
        .expect("seed the protected conjecture history");
    gmeow()
        .env("GMEOW_CONJECTURE_PATH", &lib)
        .args(["conjecture", "test", "--out"])
        .arg(&lib)
        .arg("--formula")
        .arg(&formula)
        .arg("--kb")
        .arg(&kb)
        .args(["--standpoint", "http://ex/standpoint/alice", "--dry-run"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("would replace the active library"));
    assert_eq!(
        std::fs::read(&lib).expect("read the protected conjecture history"),
        b"preserved conjecture history"
    );
}

/// A KB whose `ex:trigger` fires the candidate on SEVERAL individuals, so the
/// candidate's derived (non-EDB) closure is strictly larger than a bound of 1.
fn multi_trigger_kb_ttl() -> String {
    "@prefix ex:  <http://ex/> .\n\
     @prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .\n\
     ex:a ex:trigger ex:mark .\n\
     ex:b ex:trigger ex:mark .\n\
     ex:c ex:trigger ex:mark .\n\
     ex:a rdf:type ex:A .\n"
        .to_owned()
}

/// `--max-steps` is reachable from the SHIPPED CLI. A bound of 1 truncates
/// the multi-fact derived closure ⇒ evaluation budget-exhausted → lifecycle open →
/// discharge ObligationUnknown, and (being inconclusive) nothing is persisted-open
/// beyond the Open verdict.
#[test]
fn conjecture_test_max_steps_bound_forces_open() {
    let (_tmp, dir) = scratch("conjecture-budget");
    let formula = dir.join("candidate.ttl");
    let kb = dir.join("kb.ttl");
    let lib = dir.join("conjectures.gts");
    std::fs::write(&formula, forall_horn_candidate_ttl()).expect("write formula");
    std::fs::write(&kb, multi_trigger_kb_ttl()).expect("write kb");

    gmeow()
        .env("GMEOW_CONJECTURE_PATH", &lib)
        .args(["conjecture", "test", "--out"])
        .arg(dir.join("verdict.gts"))
        .arg("--formula")
        .arg(&formula)
        .arg("--kb")
        .arg(&kb)
        .args(["--standpoint", "http://ex/standpoint/alice"])
        .args(["--max-steps", "1"])
        .arg("--dry-run")
        .assert()
        .success()
        .stdout(
            predicate::str::contains("lifecycle open")
                .and(predicate::str::contains("evaluation budget-exhausted"))
                .and(predicate::str::contains("discharge ObligationUnknown")),
        );
    let bytes = std::fs::read(dir.join("verdict.gts")).expect("complete budget-cut evaluation");
    let result = gmeow_logic::result_rdf::parse_reasoning_artifact(&bytes)
        .expect("admitted budget-cut conjecture artifact");
    assert_eq!(
        result.evaluation,
        gmeow_logic::result::EvaluationStatus::BudgetExhausted
    );
}

// ── Hybrid query: external-relation provider on the shipped CLI ──────────────

/// Ordinary asserted RDF facts: two documents, one active and one inactive.
/// The hard RDF constraint `ex:status(D, ex:active)` filters the provider's
/// candidate join down to exactly `doc/one`.
fn hybrid_query_facts_ttl() -> String {
    "<https://example.org/doc/one> <https://example.org/status> <https://example.org/active> .\n\
     <https://example.org/doc/two> <https://example.org/status> <https://example.org/inactive> .\n"
        .to_owned()
}

/// A provider/RDF join program: `eligible(Q, D)` holds when the lexical
/// provider relation returns `D` for `Q` AND `D` is asserted `ex:active` —
/// the same join shape as `crates/logic/tests/external_relations.rs`'s
/// `bound_lexical_candidates_join_hard_rdf_constraints_in_one_fixpoint`.
fn hybrid_query_program() -> String {
    ":- prefix(ex, 'https://example.org/').\n\
     ex:eligible(Q, D) :- ex:relation/lexical(Q, D), ex:status(D, ex:active).\n\
     ?- ex:eligible(ex:cat, D).\n"
        .to_owned()
}

/// Three lexical candidate tuples: two for `cat` (one active, one inactive
/// document) and one for `dog` (irrelevant to the goal). Comments and blank
/// lines are deliberately included to exercise the candidate-file grammar.
fn hybrid_query_candidates_txt() -> String {
    "# query        document                        annotation order-key\n\
     \n\
     <https://example.org/cat> <https://example.org/doc/one> 7 001\n\
     <https://example.org/cat> <https://example.org/doc/two> 5 002\n\
     <https://example.org/dog> <https://example.org/doc/three> 3 003\n"
        .to_owned()
}

const HYBRID_QUERY_RELATION: &str = "https://example.org/relation/lexical";
const HYBRID_QUERY_PROVIDER_IRI: &str = "https://example.org/hybrid-query-test/provider";

/// The headline E3 acceptance test: `gmeow hybrid-query` registers a real
/// `TableRelationProvider` and drives the query end-to-end on the SHIPPED
/// binary, printing both the resolved answer binding (the RDF-constrained
/// join keeps only the active document) and the query receipt naming the
/// contributing provider — the observable proof this capability is reachable
/// outside `crates/logic`'s own test binary.
#[test]
fn hybrid_query_prints_answer_binding_and_provider_lineage_receipt() {
    let (_tmp, dir) = scratch("hybrid-query");
    let facts = dir.join("facts.ttl");
    let program = dir.join("query.logic");
    let candidates = dir.join("candidates.txt");
    std::fs::write(&facts, hybrid_query_facts_ttl()).expect("write facts");
    std::fs::write(&program, hybrid_query_program()).expect("write program");
    std::fs::write(&candidates, hybrid_query_candidates_txt()).expect("write candidates");

    gmeow()
        .arg("hybrid-query")
        .arg("--facts")
        .arg(&facts)
        .arg("--program")
        .arg(&program)
        .arg("--candidates")
        .arg(&candidates)
        .args(["--relation", HYBRID_QUERY_RELATION])
        .args(["--provider-iri", HYBRID_QUERY_PROVIDER_IRI])
        .assert()
        .success()
        .stdout(
            // The RDF join admits ONLY the active document, with the provider's
            // ZWeight annotation (7) composed against the asserted-fact identity
            // (the CLI supplies no asserted-RDF scoring function).
            predicate::str::contains("answer D=<https://example.org/doc/one> annotation=7")
                // The excluded, inactive candidate must never appear as an answer.
                .and(predicate::str::contains("doc/two").not())
                .and(predicate::str::contains("status Ok"))
                // The receipt must name the contributing provider by IRI — the
                // acceptance criterion that provider lineage is observable.
                .and(predicate::str::contains(format!(
                    "receipt contributing-provider {HYBRID_QUERY_PROVIDER_IRI}"
                )))
                .and(predicate::str::contains(format!(
                    "relation={HYBRID_QUERY_RELATION}"
                )))
                .and(predicate::str::contains(format!(
                    "provider={HYBRID_QUERY_PROVIDER_IRI}"
                )))
                .and(predicate::str::contains("status=Complete"))
                .and(predicate::str::contains("contributed=true")),
        );
}

/// A malformed `--candidates` line (only 3 fields, missing the order-key) is a
/// specific, honest parse failure — never a silently empty/degraded provider.
#[test]
fn hybrid_query_malformed_candidates_line_fails_with_a_specific_diagnostic() {
    let (_tmp, dir) = scratch("hybrid-query-bad-candidates");
    let facts = dir.join("facts.ttl");
    let program = dir.join("query.logic");
    let candidates = dir.join("candidates.txt");
    std::fs::write(&facts, hybrid_query_facts_ttl()).expect("write facts");
    std::fs::write(&program, hybrid_query_program()).expect("write program");
    std::fs::write(
        &candidates,
        "<https://example.org/cat> <https://example.org/doc/one> 7\n",
    )
    .expect("write malformed candidates");

    gmeow()
        .arg("hybrid-query")
        .arg("--facts")
        .arg(&facts)
        .arg("--program")
        .arg(&program)
        .arg("--candidates")
        .arg(&candidates)
        .args(["--relation", HYBRID_QUERY_RELATION])
        .assert()
        .failure()
        .stderr(
            predicate::str::contains("line 1").and(predicate::str::contains(
                "expected 4 whitespace-separated fields",
            )),
        );
}

/// A provider that is registered but never referenced by the program is
/// legitimate (mirrors the `unused_vector` fixture in
/// `crates/logic/tests/external_relations.rs`): the query still completes
/// normally, simply without touching the unused provider — a syntactically
/// valid, disjoint program is NOT an error path, and every asserted-RDF-only
/// answer carries the multiplicative identity annotation (`1`).
#[test]
fn hybrid_query_relation_not_referenced_by_program_still_succeeds() {
    let (_tmp, dir) = scratch("hybrid-query-unused-provider");
    let facts = dir.join("facts.ttl");
    let program = dir.join("query.logic");
    let candidates = dir.join("candidates.txt");
    std::fs::write(&facts, hybrid_query_facts_ttl()).expect("write facts");
    std::fs::write(
        &program,
        ":- prefix(ex, 'https://example.org/').\n\
         ?- ex:status(S, D).\n",
    )
    .expect("write program");
    std::fs::write(&candidates, hybrid_query_candidates_txt()).expect("write candidates");

    gmeow()
        .arg("hybrid-query")
        .arg("--facts")
        .arg(&facts)
        .arg("--program")
        .arg(&program)
        .arg("--candidates")
        .arg(&candidates)
        .args(["--relation", HYBRID_QUERY_RELATION])
        .assert()
        .success()
        .stdout(
            predicate::str::contains(
                "answer D=<https://example.org/active>, S=<https://example.org/doc/one> \
                 annotation=1",
            )
            .and(predicate::str::contains(
                "answer D=<https://example.org/inactive>, S=<https://example.org/doc/two> \
                 annotation=1",
            ))
            .and(predicate::str::contains("status Ok")),
        );
}

// ── Interactive backward-engine CLI surface ─────────────────────────────────

/// Independent user programs for command dispatch, selection and sort-input wiring.
/// Full Peano, reachability, membership and WFS corpus verdicts are consumed by
/// the authenticated `goal_directed_bundle` test in the pipeline suite.
fn backward_inputs() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let (guard, dir) = scratch("logic-backward");
    let programs = dir.join("programs.ttl");
    let sorts = dir.join("sorts.ttl");
    let mut source = String::from(
        "@prefix ex: <https://example.org/cli/> .\n\
         @prefix logic: <https://blackcatinformatics.ca/logic/> .\n\
         ex:parcel a ex:Parcel .\n",
    );
    for (name, sort) in [
        ("lookup", ""),
        ("sorted", "; logic:variableSort ex:Shipment"),
        ("control", "; logic:variableSort ex:Person"),
    ] {
        source.push_str(&format!(
            "ex:{name} a logic:ReasoningProgram ;
               logic:evaluationMode logic:BackwardEvaluation ;
               logic:programQuery [ a logic:Formula ; logic:relation ex:received ;
                 logic:argument [ logic:termIndex 0 ; logic:termVariable \"X\" {sort} ] ] ;
               logic:clause [ a logic:Formula ; logic:relation ex:received ;
                 logic:argument [ logic:termIndex 0 ; logic:termIri ex:parcel ] ] .\n"
        ));
    }
    std::fs::write(&programs, source).expect("write independent user programs");
    std::fs::write(
        &sorts,
        "@prefix ex: <https://example.org/cli/> .\n\
         @prefix logic: <https://blackcatinformatics.ca/logic/> .\n\
         ex:Parcel logic:subClassOf ex:Shipment .\n",
    )
    .expect("write independent user sort edge");
    (guard, programs, sorts)
}

/// Dispatch prints proof-checked answers and every selected user program. A
/// sorted query without the explicit sort input produces no answer.
#[test]
fn logic_backward_evaluates_user_programs() {
    let (_guard, programs, _sorts) = backward_inputs();
    gmeow()
        .args(["logic", "backward", "--program-file"])
        .arg(&programs)
        .assert()
        .success()
        .stdout(
            predicate::str::contains("program lookup")
                .and(predicate::str::contains(
                    "answer atom=https://example.org/cli/received(https://example.org/cli/parcel)",
                ))
                .and(predicate::str::contains(
                    "binding X = https://example.org/cli/parcel",
                ))
                .and(predicate::str::contains("proof-checked=true"))
                .and(predicate::str::contains("program sorted"))
                .and(predicate::str::contains("program control")),
        );
    gmeow()
        .args(["logic", "backward", "--program-file"])
        .arg(&programs)
        .args(["--program-iri", "https://example.org/cli/sorted"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("program sorted")
                .and(predicate::str::contains("answer atom=").not()),
        );
}

/// `--program-iri` selects exactly one program from an independent user file.
#[test]
fn logic_backward_program_iri_narrows_to_one_program() {
    let (_guard, programs, _sorts) = backward_inputs();
    gmeow()
        .args(["logic", "backward", "--program-file"])
        .arg(&programs)
        .args(["--program-iri", "https://example.org/cli/lookup"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("program lookup")
                .and(predicate::str::contains("program sorted").not())
                .and(predicate::str::contains("program control").not()),
        );
}

/// The explicit sort input enables the compatible query and keeps the
/// incomparable control empty. The complete math tower is producer-owned.
#[test]
fn logic_backward_subsort_source_seeds_the_order_sorted_lattice() {
    let (_guard, programs, sorts) = backward_inputs();
    gmeow()
        .args(["logic", "backward", "--program-file"])
        .arg(&programs)
        .args([
            "--program-iri",
            "https://example.org/cli/sorted",
            "--subsort-source",
        ])
        .arg(&sorts)
        .assert()
        .success()
        .stdout(
            predicate::str::contains("program sorted").and(predicate::str::contains(
                "binding X = https://example.org/cli/parcel",
            )),
        );
    gmeow()
        .args(["logic", "backward", "--program-file"])
        .arg(&programs)
        .args([
            "--program-iri",
            "https://example.org/cli/control",
            "--subsort-source",
        ])
        .arg(&sorts)
        .assert()
        .success()
        .stdout(
            predicate::str::contains("program control")
                .and(predicate::str::contains("answer atom=").not()),
        );
}

/// A missing `--program-file` is a hard fail (exit 1), never a silent empty
/// success.
#[test]
fn logic_backward_missing_program_file_hard_fails() {
    gmeow()
        .args(["logic", "backward"])
        .arg("--program-file")
        .arg("/nonexistent-reasoning-programs.ttl")
        .assert()
        .failure()
        .stderr(predicate::str::contains("does not exist"));
}

/// An unknown `--program-iri` is a hard fail listing the known program IRIs —
/// never a silently empty result set.
#[test]
fn logic_backward_unknown_program_iri_hard_fails() {
    let (_guard, programs, _sorts) = backward_inputs();
    gmeow()
        .args(["logic", "backward"])
        .arg("--program-file")
        .arg(&programs)
        .args(["--program-iri", "https://example.org/nope"])
        .assert()
        .failure()
        .stderr(
            predicate::str::contains("names no logic:ReasoningProgram")
                .and(predicate::str::contains("known:")),
        );
}

/// A cell carrying zero `logic:ReasoningProgram` individuals is a hard fail,
/// never a silent empty success.
#[test]
fn logic_backward_program_free_cell_hard_fails() {
    let (_tmp, dir) = scratch("logic-backward-empty");
    let empty = dir.join("empty.ttl");
    std::fs::write(&empty, "@prefix ex: <http://ex/> .\nex:a ex:knows ex:b .\n")
        .expect("write program-free cell");

    gmeow()
        .args(["logic", "backward"])
        .arg("--program-file")
        .arg(&empty)
        .assert()
        .failure()
        .stderr(predicate::str::contains("zero logic:ReasoningProgram"));
}

// ── Shipped decidability-surface query ───────────────────────────────────────

/// `gmeow logic fragments` reads the produced embedded bundle's shipped
/// decidability surface by graph queries and lists (1) every decided construct
/// family with its `logic:RefutationPattern` and completeness bound and (2) their
/// dual, the retained `logic:expressivenessBoundary` records with their technical
/// reasons. The assertions pin representative real manifest content (falsifiable, not
/// tautological): the seven decided families under their patterns and the FOUR
/// retained boundaries with their reasons — three classical DL withholds and the
/// residue of the RDF 1.2 statement-metadata lowering, which is the one an operator
/// meeting a nested triple term needs the verb to name.
#[test]
fn logic_fragments_lists_decided_families_and_retained_boundaries() {
    gmeow()
        .args(["logic", "fragments"])
        .assert()
        .success()
        .stdout(
            // The two section headers with their exact counts (7 decided, 5 retained).
            predicate::str::contains("decided-fragments 7")
                .and(predicate::str::contains("retained-boundaries 5"))
                // Decided families keyed to their patterns.
                .and(predicate::str::contains("fragment complement-refutation"))
                .and(predicate::str::contains("pattern complement-clash"))
                .and(predicate::str::contains(
                    "fragment number-cardinality-counting",
                ))
                .and(predicate::str::contains("pattern counting-pigeonhole"))
                .and(predicate::str::contains("fragment datatype-value-space"))
                .and(predicate::str::contains("pattern value-space-cardinality"))
                .and(predicate::str::contains(
                    "fragment inverse-functional-identity-collapse",
                ))
                .and(predicate::str::contains(
                    "pattern arithmetic-equality-collapse",
                ))
                .and(predicate::str::contains("source-admission-contracts 1"))
                .and(predicate::str::contains(
                    "source-admission nativeClassExpressionListAdmission",
                ))
                .and(predicate::str::contains("fragment malformed-rdf-list").not())
                .and(predicate::str::contains("pattern malformed-metamodel").not())
                // A representative completeness bound (real manifest text).
                .and(predicate::str::contains(
                    "native datatype definitions and primitive capacity evidence",
                ))
                // The four retained boundaries with their technical reasons.
                .and(predicate::str::contains("boundary xsd-pattern-facet"))
                .and(predicate::str::contains(
                    "XML Schema regular-expression dialect",
                ))
                .and(predicate::str::contains(
                    "boundary non-binary-property-chain",
                ))
                .and(predicate::str::contains(
                    "boundary entangled-existential-cardinality",
                ))
                .and(predicate::str::contains(
                    "couples witness generation with counting",
                ))
                .and(predicate::str::contains(
                    "boundary rdf12-nested-triple-term",
                ))
                .and(predicate::str::contains(
                    "has no non-term component to decompose into",
                )),
        );
}

/// `--format json` emits the same surface as a deterministic JSON document: the
/// decided families and retained boundaries as arrays of id/pattern/bound and
/// id/reason objects. Pins representative real content.
#[test]
fn logic_fragments_json_carries_the_manifest() {
    gmeow()
        .args(["logic", "fragments", "--format", "json"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("\"decided_fragments\"")
                .and(predicate::str::contains("\"retained_boundaries\""))
                .and(predicate::str::contains(
                    "\"id\": \"complement-refutation\"",
                ))
                .and(predicate::str::contains(
                    "\"pattern\": \"complement-clash\"",
                ))
                .and(predicate::str::contains("\"id\": \"xsd-pattern-facet\"")),
        );
}

/// The output is DETERMINISTIC: two runs over the same graph source produce
/// byte-identical stdout (the surface is sorted by id).
#[test]
fn logic_fragments_output_is_deterministic() {
    let first = gmeow()
        .args(["logic", "fragments"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let second = gmeow()
        .args(["logic", "fragments"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    assert_eq!(
        first, second,
        "logic fragments output must be byte-identical across runs"
    );
}

/// A graph source carrying NO decidability manifest is an honest HARD FAIL (never a
/// silent empty success) — the no-optionality / no-fake-consumer guarantee.
#[test]
fn logic_fragments_empty_source_hard_fails() {
    let (_tmp, dir) = scratch("logic-fragments-empty");
    let bare = dir.join("bare.ttl");
    std::fs::write(&bare, "@prefix ex: <http://ex/> .\nex:a ex:knows ex:b .\n")
        .expect("write manifest-free graph source");

    gmeow()
        .args(["logic", "fragments"])
        .arg("--bundle")
        .arg(&bare)
        .assert()
        .failure()
        .stderr(predicate::str::contains("no logic:DecidedFragment"));
}

/// The public manifest reader preserves the source-admission category and refuses
/// missing, contradictory or semantically misclassified contract metadata.
#[test]
fn logic_fragments_source_admission_records_are_complete_and_separate() {
    let (_tmp, dir) = scratch("logic-fragments-admission");
    let source = dir.join("admission.ttl");
    let prefix = "@prefix logic: <https://blackcatinformatics.ca/logic/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n";
    std::fs::write(&source, format!("{prefix}logic:chosen a logic:SourceAdmissionContract; rdfs:label \"chosen grammar\"; logic:sourceAdmissionRequirement \"selected owners only\" .")).unwrap();
    let output = gmeow()
        .args(["logic", "fragments", "--format", "json"])
        .arg("--bundle")
        .arg(&source)
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let value: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(value["decided_fragments"], serde_json::json!([]));
    assert_eq!(value["retained_boundaries"], serde_json::json!([]));
    assert_eq!(
        value["source_admission_contracts"],
        serde_json::json!([{
            "id": "chosen", "label": "chosen grammar", "requirement": [{
                "subject": "https://blackcatinformatics.ca/logic/chosen",
                "predicate": "https://blackcatinformatics.ca/logic/sourceAdmissionRequirement",
                "object": {"lexical_form": "selected owners only", "datatype": null, "language": null, "direction": null},
            }],
        }])
    );
    for body in [
        "logic:chosen a logic:SourceAdmissionContract .",
        "logic:chosen logic:sourceAdmissionRequirement \"untyped\" .",
        "logic:chosen a logic:SourceAdmissionContract; logic:sourceAdmissionRequirement \"one\", \"two\" .",
        "logic:chosen a logic:SourceAdmissionContract; logic:sourceAdmissionRequirement logic:Other .",
        "logic:chosen a logic:SourceAdmissionContract, logic:RefutationPattern; logic:sourceAdmissionRequirement \"grammar\" .",
        "logic:chosen a logic:SourceAdmissionContract, logic:DecidedFragment; logic:sourceAdmissionRequirement \"grammar\" .",
    ] {
        std::fs::write(&source, format!("{prefix}{body}")).unwrap();
        gmeow()
            .args(["logic", "fragments"])
            .arg("--bundle")
            .arg(&source)
            .assert()
            .failure()
            .stderr(predicate::str::contains("invalid-surface"));
    }
}

/// `gmeow logic fragments --format json` with NO `--bundle` — the DEFAULT
/// production path every real consumer of the shipped `gmeow` binary takes,
/// exercising the embedded `shipped bundle` (`crates/gmeow-cli/src/lib.rs`'s
/// `include_bytes!(env!("GMEOW_BUNDLE_PATH"))`) rather than the `--bundle
/// <logic module.ttl>` override the other `logic_fragments_*` tests above use to
/// reach the manifest independent of `make check`.
///
/// The other tests in this block prove the manifest is correctly SHAPED once a
/// graph source carries it (driven against the authored `module.ttl` source); this
/// test is the one that proves the manifest actually SHIPS in the artifact real
/// users run against. It pins the same real, falsifiable content as
/// `logic_fragments_json_carries_the_manifest`: all seven
/// `logic:DecidedFragment` ids and all three retained-boundary ids (with their
/// technical reasons), read back from `shipped bundle`.
///
/// A stale embedded bundle predating the manifest's addition to `module.ttl`
/// hits the verb's "empty-surface" hard fail (`gmeow-cli.logic-fragments.empty-surface`
/// in `commands.rs`) instead of emitting this content, so this test is red exactly
/// when the embedded bundle has not yet been regenerated by `make check` — that
/// staleness is the dark-feature gap this test exists to catch, not a flaw in the
/// test itself.
#[test]
fn logic_fragments_default_embedded_bundle_ships_the_manifest() {
    gmeow()
        .args(["logic", "fragments", "--format", "json"])
        .assert()
        .success()
        .stdout(
            predicate::str::contains("\"decided_fragments\"")
                .and(predicate::str::contains("\"retained_boundaries\""))
                // All seven certified-complete decided-fragment families.
                .and(predicate::str::contains(
                    "\"id\": \"complement-refutation\"",
                ))
                .and(predicate::str::contains(
                    "\"id\": \"number-cardinality-counting\"",
                ))
                .and(predicate::str::contains(
                    "\"id\": \"union-disjoint-case-split\"",
                ))
                .and(predicate::str::contains(
                    "\"id\": \"nominal-enumeration-counting\"",
                ))
                .and(predicate::str::contains("\"id\": \"datatype-value-space\""))
                .and(predicate::str::contains(
                    "\"id\": \"inverse-functional-identity-collapse\"",
                ))
                .and(predicate::str::contains(
                    "\"id\": \"nativeClassExpressionListAdmission\"",
                ))
                .and(predicate::str::contains("\"source_admission_contracts\""))
                .and(predicate::str::contains("\"id\": \"malformed-rdf-list\"").not())
                .and(predicate::str::contains("malformed-metamodel").not())
                .and(predicate::str::contains("\"id\": \"has-self-membership\""))
                // All three retained-boundary reason records.
                .and(predicate::str::contains("\"id\": \"xsd-pattern-facet\""))
                .and(predicate::str::contains(
                    "XML Schema regular-expression dialect",
                ))
                .and(predicate::str::contains(
                    "\"id\": \"non-binary-property-chain\"",
                ))
                .and(predicate::str::contains("n-ary role composition"))
                .and(predicate::str::contains(
                    "\"id\": \"entangled-existential-cardinality\"",
                ))
                .and(predicate::str::contains(
                    "couples witness generation with counting",
                )),
        );
}
