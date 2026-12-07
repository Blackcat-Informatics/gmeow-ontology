// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::{CASES_DIR, run};

/// Every shipped case reproduces its frozen answer through the public dispatch
/// surface, and a drifted expectation is reported by name. Protects the on-gate
/// guarantee that answer drift in the moded builtins fails `reason-verify`.
#[test]
fn shipped_cases_reproduce_their_frozen_answers_and_drift_is_named() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let checked = run(&root).expect("the shipped moded-builtin cases hold");
    assert!(checked >= 7, "the whole family is shipped, got {checked}");

    let scratch = tempfile::tempdir().expect("scratch directory");
    let case = std::fs::read_to_string(root.join(CASES_DIR).join("rational_multiply.json"))
        .expect("shipped case");
    let drifted = case.replace("\"expected\": \"3/2\"", "\"expected\": \"2/3\"");
    assert_ne!(
        drifted, case,
        "the fixture edit must change the expectation"
    );
    let dir = scratch.path().join(CASES_DIR);
    std::fs::create_dir_all(&dir).expect("case directory");
    std::fs::write(dir.join("rational_multiply.json"), drifted).expect("write");
    let error = run(scratch.path())
        .expect_err("drifted gold must fail")
        .to_string();
    assert!(error.contains("rational_multiply.json"), "{error}");
}
