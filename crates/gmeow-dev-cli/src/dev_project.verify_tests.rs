// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

/// Check mode must fail when the files on disk are not exactly the rendered ones:
/// a missing file, different bytes, or a file the sources no longer produce. Only
/// a member named as extra (the compiled PDF) may sit beside the rendered files.
#[test]
fn verify_tree_on_disk_requires_the_exact_rendered_file_set() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let tree = BTreeMap::from([("a.txt".to_string(), b"one".to_vec())]);
    let on_disk = |name: &str, bytes: &[u8]| {
        std::fs::write(tmp.path().join(name), bytes).expect("write file");
    };

    assert!(
        verify_tree_on_disk(tmp.path(), &tree, &[]).is_err(),
        "missing file"
    );
    on_disk("a.txt", b"two");
    assert!(
        verify_tree_on_disk(tmp.path(), &tree, &[]).is_err(),
        "stale bytes"
    );
    on_disk("a.txt", b"one");
    assert!(
        verify_tree_on_disk(tmp.path(), &tree, &[]).is_ok(),
        "exact set"
    );
    on_disk("gone.txt", b"x");
    assert!(
        verify_tree_on_disk(tmp.path(), &tree, &[]).is_err(),
        "a file the sources no longer produce"
    );
    assert!(
        verify_tree_on_disk(tmp.path(), &tree, &["gone.txt"]).is_ok(),
        "a named extra member is allowed"
    );
}
