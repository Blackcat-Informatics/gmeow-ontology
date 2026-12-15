// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The `docs-print-pdf` program: its check mode fails on a stale or missing PDF,
//! and an update run with a current record leaves the PDF alone.

use std::process::Command;

#[test]
fn pdf_freshness_follows_the_recorded_source_digest() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (typ, bib, pdf, record) = (
        tmp.path().join("gmeow.typ"),
        tmp.path().join("references.bib"),
        tmp.path().join("gmeow.pdf"),
        tmp.path().join("record"),
    );
    std::fs::write(&typ, "= Title\n\nBody.\n").expect("write typ");
    std::fs::write(&bib, "").expect("write bib");
    let run = |check: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_docs-print-pdf"));
        if check {
            command.arg("--check");
        }
        command
            .args([&typ, &bib, &pdf, &record])
            .status()
            .expect("run docs-print-pdf")
            .success()
    };

    assert!(!run(true), "a missing PDF must fail check mode");
    assert!(run(false), "compiling the PDF must succeed");
    assert!(run(true), "a fresh PDF must pass check mode");

    // A current record skips compilation: a marker written over the PDF survives.
    std::fs::write(&pdf, b"marker").expect("overwrite pdf");
    assert!(run(false), "an up-to-date run must succeed");
    assert_eq!(
        std::fs::read(&pdf).expect("read pdf"),
        b"marker",
        "a PDF whose record is current must not be recompiled"
    );
    assert!(
        !run(true),
        "a PDF that differs from its source must fail check mode"
    );

    // An edited source invalidates the record: update recompiles, check refuses first.
    std::fs::write(&typ, "= Title\n\nChanged body.\n").expect("edit typ");
    assert!(
        !run(true),
        "a PDF older than its source must fail check mode"
    );
    assert!(run(false), "recompiling after a source change must succeed");
    assert!(
        std::fs::read(&pdf).expect("read pdf").starts_with(b"%PDF"),
        "a changed source must be recompiled"
    );
    assert!(run(true), "the recompiled PDF must pass check mode");
}
