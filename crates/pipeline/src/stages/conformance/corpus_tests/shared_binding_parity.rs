// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Pin that the two producer controls may bind their validation view by shared handle.

use std::path::Path;
use std::sync::Arc;

use super::super::advice_wing::INPUT as ADVICE_INPUT;
use super::super::flagship_unwired::UNWIRED_SCENARIO;
use super::super::production_shapes::PreparedProductionShapes;

/// `bind_shared_dataset` over the lowered validation view must report exactly what
/// `bind_dataset` (which re-projects into an owned flat copy) reports, for the exact
/// inputs and production shape profile the advice-wing and flagship-unwired controls
/// run. The producer observations are byte-identical only while this holds.
#[test]
fn shared_binding_reports_exactly_what_projected_binding_reports() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let shapes = String::from_utf8(
        gmeow_bundle_import::load_authenticated_corpus_artifact(
            &root,
            "validate-production-shapes.ttl",
        )
        .expect("explicit producer supplies the production shapes"),
    )
    .expect("production shapes are UTF-8");
    let prepared = PreparedProductionShapes::new(&shapes).expect("prepare production shapes");

    for (name, text, media) in [
        ("advice-wing", ADVICE_INPUT, "application/n-triples"),
        ("flagship-unwired", UNWIRED_SCENARIO, "text/turtle"),
    ] {
        let data = purrdf::parse_dataset(text.as_bytes(), media, None).expect("parse control");
        let view = gmeow_logic_compile::statement_lowering::validation_view(&data)
            .expect("validation view");
        let projected = prepared
            .shapes
            .bind_dataset(view.dataset())
            .expect("projected binding")
            .validate()
            .expect("projected validation");
        let shared = prepared
            .shapes
            .bind_shared_dataset(view.lowered_shared().unwrap_or_else(|| Arc::clone(&data)))
            .expect("shared binding")
            .validate()
            .expect("shared validation");
        assert_eq!(
            format!("{projected:#?}"),
            format!("{shared:#?}"),
            "{name}: shared and projected binding must report identically"
        );
        assert!(
            !projected.results.is_empty() || name == "advice-wing",
            "{name}: the control must exercise a finding"
        );
    }
}
