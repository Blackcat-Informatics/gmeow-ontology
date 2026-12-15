// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The `docs-print-pdf` program in check mode: a stale or missing PDF must fail,
//! so a docs verification run cannot accept a PDF that no longer matches its source.

use std::process::Command;

#[test]
fn check_mode_fails_on_a_stale_or_missing_pdf() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (typ, bib, pdf) = (
        tmp.path().join("gmeow.typ"),
        tmp.path().join("references.bib"),
        tmp.path().join("gmeow.pdf"),
    );
    std::fs::write(&typ, "= Title\n\nBody.\n").expect("write typ");
    std::fs::write(&bib, "").expect("write bib");
    let run = |check: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_docs-print-pdf"));
        if check {
            command.arg("--check");
        }
        command
            .args([&typ, &bib, &pdf])
            .status()
            .expect("run docs-print-pdf")
            .success()
    };

    assert!(!run(true), "a missing PDF must fail check mode");
    assert!(run(false), "compiling the PDF must succeed");
    assert!(run(true), "a fresh PDF must pass check mode");
    std::fs::write(&typ, "= Title\n\nChanged body.\n").expect("edit typ");
    assert!(
        !run(true),
        "a PDF older than its source must fail check mode"
    );
}
