// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use gmeow_errors::{Code, intern_code};
use std::collections::HashSet;

/// The complete shippable-CLI diagnostic-code catalog, in registration order —
/// the kinds minted here plus the `explain`-command kinds defined beside their
/// use site. (Consumed by the collision test; the running CLI reaches its kinds
/// directly.)
const GMEOW_CLI_DIAG_CODES: &[&str] = &[
    ProverFailed::CODE,
    crate::commands::ReasoningInputFailure::CODE,
    RdfPipelineFailed::CODE,
    BundleReadFailed::CODE,
    SourceReadFailed::CODE,
    OutputEncodingFailed::CODE,
    DescribeUnresolved::CODE,
    DescribeAmbiguous::CODE,
    PurrembSelectionInvalid::CODE,
    crate::commands::UnknownExplainTarget::CODE,
    crate::commands::ExplainWalkFailed::CODE,
];

/// Eagerly intern every shippable-CLI diagnostic code (idempotent). Reachable for
/// startup seeding and exercised by the collision test.
fn register_all() -> Vec<Code> {
    vec![
        ProverFailed::register(),
        crate::commands::ReasoningInputFailure::register(),
        RdfPipelineFailed::register(),
        BundleReadFailed::register(),
        SourceReadFailed::register(),
        OutputEncodingFailed::register(),
        DescribeUnresolved::register(),
        DescribeAmbiguous::register(),
        PurrembSelectionInvalid::register(),
        crate::commands::UnknownExplainTarget::register(),
        crate::commands::ExplainWalkFailed::register(),
    ]
}

/// Registration remains idempotent and distinct for the complete CLI catalog.
#[test]
fn every_gmeow_cli_code_interns_with_no_collision() {
    let handles = register_all();
    assert_eq!(
        handles.len(),
        GMEOW_CLI_DIAG_CODES.len(),
        "register_all() and GMEOW_CLI_DIAG_CODES must enumerate the same kinds"
    );
    for code in GMEOW_CLI_DIAG_CODES {
        assert!(
            intern_code(code).is_ok(),
            "gmeow-cli code `{code}` did not intern after register_all()"
        );
    }
    let distinct_strings: HashSet<&&str, purrdf_hash::fixed::FixedState> =
        GMEOW_CLI_DIAG_CODES.iter().collect();
    assert_eq!(
        distinct_strings.len(),
        GMEOW_CLI_DIAG_CODES.len(),
        "duplicate gmeow-cli diagnostic code string detected"
    );
    let distinct_handles: HashSet<Code, purrdf_hash::fixed::FixedState> =
        handles.iter().copied().collect();
    assert_eq!(distinct_handles.len(), handles.len());
}
