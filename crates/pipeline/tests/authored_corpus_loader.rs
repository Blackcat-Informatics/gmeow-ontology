// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! One authored-corpus loader.
//!
//! The source catalog (`stages/parse_sources.rs`, built over `stages/source_load`) parses
//! the root ontology and every slice module once per run. A stage that needs the authored
//! graph takes it from that catalog. A stage that builds its own `DatasetAccumulator` and
//! feeds it authored Turtle is a second loader: it parses the corpus again and can drift
//! from the catalog's blank-node and graph handling. This gate fails when stage production
//! code names the accumulator or its Turtle entry point.

use std::path::{Path, PathBuf};

/// Tokens that only a private corpus loader needs in a stage.
const LOADER_TOKENS: [&str; 2] = ["DatasetAccumulator", ".add_turtle("];

/// Stage sources that own authored-corpus parsing and so may name the loaders: the
/// `source_load` module tree and the `parse_sources` catalog.
const OWNER_MODULES: [&str; 3] = ["source_load", "source_load.rs", "parse_sources.rs"];

/// Every stage source file, excluding the `.tests.rs` and `_tests.rs` companions and
/// the corpus-owner modules.
fn stage_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("the stages directory is readable")
        .map(|entry| entry.expect("a directory entry is readable").path())
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if OWNER_MODULES.contains(&name) {
            continue;
        }
        if path.is_dir() {
            stage_sources(&path, out);
            continue;
        }
        let is_test_companion = name.contains(".tests.") || name.contains("_tests.");
        if name.ends_with(".rs") && !is_test_companion {
            out.push(path);
        }
    }
}

/// Production region of a source: everything before its first `#[cfg(test)]` item.
fn production_region(source: &str) -> &str {
    source
        .find("\n#[cfg(test)]")
        .map_or(source, |idx| &source[..idx])
}

/// Names the offending tokens of one source, ignoring line comments.
fn loader_tokens_in(source: &str) -> Vec<&'static str> {
    let code = production_region(source)
        .lines()
        .map(|line| line.find("//").map_or(line, |idx| &line[..idx]))
        .collect::<Vec<_>>()
        .join("\n");
    LOADER_TOKENS
        .into_iter()
        .filter(|token| code.contains(token))
        .collect()
}

/// Protects the one-loader invariant: no stage parses authored Turtle through a private
/// accumulator.
#[test]
fn no_stage_builds_a_private_authored_corpus_loader() {
    let mut files = Vec::new();
    stage_sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src/stages"),
        &mut files,
    );
    assert!(!files.is_empty(), "the scan found no stage sources");
    let offenders: Vec<String> = files
        .iter()
        .filter_map(|path| {
            let source = std::fs::read_to_string(path).expect("a stage source is readable");
            let found = loader_tokens_in(&source);
            (!found.is_empty()).then(|| format!("{}: {}", path.display(), found.join(", ")))
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "stages must read the authored corpus from the source catalog, not parse it:\n{}",
        offenders.join("\n")
    );
}

/// The detector flags a private loader and passes a catalog consumer.
#[test]
fn the_detector_flags_a_private_loader_only() {
    let loader =
        "fn load() { let mut acc = DatasetAccumulator::new(); acc.add_turtle(b, None, c); }";
    assert_eq!(loader_tokens_in(loader).len(), 2);
    let consumer =
        "// DatasetAccumulator is not used\nfn run(i: &StageInput) { authored_query_dataset(i); }";
    assert!(loader_tokens_in(consumer).is_empty());
    let test_only = "fn run() {}\n#[cfg(test)]\nmod t { fn f() { acc.add_turtle(b, None, c); } }";
    assert!(loader_tokens_in(test_only).is_empty());
}
