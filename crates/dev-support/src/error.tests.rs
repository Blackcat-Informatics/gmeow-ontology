// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use gmeow_errors::{Code, intern_code};
use std::collections::HashSet;

/// The complete developer-CLI diagnostic-code catalog, in registration order.
const GMEOW_DEV_CLI_DIAG_CODES: &[&str] = &[
    RdfPipelineFailed::CODE,
    BundleReadFailed::CODE,
    SourceReadFailed::CODE,
    OutputEncodingFailed::CODE,
    ReasoningFailed::CODE,
    LogicQueryFailed::CODE,
    FeedbackBundleFailed::CODE,
    TargetRefreshFailed::CODE,
    VendoredCorpusDescriptorInvalid::CODE,
    ShapeClearanceUngrounded::CODE,
    SyncFailed::CODE,
];

/// Eagerly intern every developer-CLI diagnostic code (idempotent).
fn register_all() -> Vec<Code> {
    vec![
        RdfPipelineFailed::register(),
        BundleReadFailed::register(),
        SourceReadFailed::register(),
        OutputEncodingFailed::register(),
        ReasoningFailed::register(),
        LogicQueryFailed::register(),
        FeedbackBundleFailed::register(),
        TargetRefreshFailed::register(),
        VendoredCorpusDescriptorInvalid::register(),
        ShapeClearanceUngrounded::register(),
        SyncFailed::register(),
    ]
}

#[test]
fn every_gmeow_dev_cli_code_interns_with_no_collision() {
    let handles = register_all();
    assert_eq!(
        handles.len(),
        GMEOW_DEV_CLI_DIAG_CODES.len(),
        "register_all() and GMEOW_DEV_CLI_DIAG_CODES must enumerate the same kinds"
    );
    for code in GMEOW_DEV_CLI_DIAG_CODES {
        assert!(
            intern_code(code).is_ok(),
            "gmeow-dev-cli code `{code}` did not intern after register_all()"
        );
    }
    let distinct_strings: HashSet<&&str> = GMEOW_DEV_CLI_DIAG_CODES.iter().collect();
    assert_eq!(
        distinct_strings.len(),
        GMEOW_DEV_CLI_DIAG_CODES.len(),
        "duplicate gmeow-dev-cli diagnostic code string detected"
    );
    let distinct_handles: HashSet<Code> = handles.iter().copied().collect();
    assert_eq!(distinct_handles.len(), handles.len());
}
