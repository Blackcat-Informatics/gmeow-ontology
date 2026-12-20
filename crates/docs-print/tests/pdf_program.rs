// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The `docs-print-pdf` program: its check mode fails on a stale or missing PDF, and
//! an update run with a current record leaves the PDF alone. The record keys every
//! compile input, so a changed source or a changed bibliography each force a compile.

use std::process::Command;

#[test]
fn pdf_freshness_follows_the_compile_inputs() {
    let tmp = tempfile::tempdir().expect("tempdir");
    // The record lives at a fixed path relative to the working directory.
    let (typ, bib, pdf) = ("gmeow.typ", "references.bib", "gmeow.pdf");
    let path = |name: &str| tmp.path().join(name);
    std::fs::write(path(typ), "= Title\n\nBody.\n").expect("write typ");
    std::fs::write(path(bib), "").expect("write bib");
    let run = |check: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_docs-print-pdf"));
        command.current_dir(tmp.path());
        if check {
            command.arg("--check");
        }
        command
            .args([typ, bib, pdf])
            .status()
            .expect("run docs-print-pdf")
            .success()
    };

    assert!(!run(true), "check mode must fail with no record and no PDF");
    assert!(run(false), "compiling the PDF must succeed");
    assert!(run(true), "a fresh PDF must pass check mode");

    // A current record skips compilation: the PDF's bytes survive an update run.
    let compiled = std::fs::read(path(pdf)).expect("read pdf");
    assert!(run(false), "an up-to-date run must succeed");
    assert_eq!(
        std::fs::read(path(pdf)).expect("read pdf"),
        compiled,
        "a PDF whose record is current must not be recompiled"
    );

    // The record names the PDF's digest, so replacing the PDF makes it stale: check mode
    // fails and update recompiles it.
    std::fs::write(path(pdf), b"marker").expect("overwrite pdf");
    assert!(
        !run(true),
        "a PDF that differs from its record must fail check mode"
    );
    assert!(
        run(false),
        "update must repair a PDF that differs from its record"
    );
    assert!(
        std::fs::read(path(pdf))
            .expect("read pdf")
            .starts_with(b"%PDF"),
        "a replaced PDF must be recompiled"
    );

    // An edited source invalidates the record.
    std::fs::write(path(typ), "= Title\n\nChanged body.\n").expect("edit typ");
    assert!(
        !run(true),
        "a PDF older than its source must fail check mode"
    );
    assert!(run(false), "recompiling after a source change must succeed");
    assert!(
        std::fs::read(path(pdf))
            .expect("read pdf")
            .starts_with(b"%PDF"),
        "a changed source must be recompiled"
    );
    assert!(run(true), "the recompiled PDF must pass check mode");

    // A bibliography change alone invalidates the record too.
    std::fs::write(
        path(bib),
        "@article{k,\n  title = {T},\n  author = {A},\n  year = {2026},\n  journal = {J},\n}\n",
    )
    .expect("edit bib");
    assert!(
        !run(true),
        "a PDF older than its bibliography must fail check mode"
    );
    std::fs::write(path(pdf), b"marker").expect("overwrite pdf");
    assert!(
        run(false),
        "recompiling after a bibliography change must succeed"
    );
    assert!(
        std::fs::read(path(pdf))
            .expect("read pdf")
            .starts_with(b"%PDF"),
        "a changed bibliography must be recompiled"
    );
}
