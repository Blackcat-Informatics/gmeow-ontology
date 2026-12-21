// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

/// The print source is a function of the model and the generated listings alone:
/// two renders over the same tree agree, a changed bibliography changes the cited
/// bytes, and a missing listing is a hard failure rather than a shorter source.
#[test]
fn render_print_source_reads_the_generated_tree_and_fails_closed() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let write = |rel: &str, bytes: &[u8]| {
        let path = tmp.path().join(rel);
        std::fs::create_dir_all(path.parent().expect("a generated path has a parent"))
            .expect("mkdir");
        std::fs::write(path, bytes).expect("write");
    };
    for rel in AXIOM_FILES {
        write(rel, b"listing");
    }
    let model = DocsModel::default();

    assert!(
        render_print_source(tmp.path(), &model).is_err(),
        "a missing bibliography must fail"
    );
    write(BIB_PATH, b"@misc{a, title={A}}\n");
    let first = render_print_source(tmp.path(), &model).expect("render over a complete tree");
    let second = render_print_source(tmp.path(), &model).expect("render again");
    assert_eq!(first, second, "the source is deterministic");
    assert!(
        first.typ.contains("not evaluated"),
        "the shipped source carries no reasoning verdict"
    );

    write(AXIOM_FILES[0], b"changed listing");
    let changed = render_print_source(tmp.path(), &model).expect("render after a change");
    assert_ne!(first.typ, changed.typ, "the listing is part of the source");
}
