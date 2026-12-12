// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

fn catalog_unit(msgctxt: &str, msgid: &str, msgstr: &str, lang: &str, tgt_script: &str) -> Unit {
    build_unit(
        &PoEntry {
            msgctxt: msgctxt.into(),
            msgid: msgid.into(),
            msgstr: msgstr.into(),
            fuzzy: false,
        },
        lang,
        tgt_script,
    )
}

#[test]
fn gap_path_is_unsupported_with_nonempty_residue() {
    // A synthetic gap (empty msgstr) is typed Unsupported on the floor rung with the
    // English carrier carried as residue — untranslatability-as-data.
    let unit = catalog_unit(
        "https://blackcatinformatics.ca/gmeow/Foo|rdfs:label",
        "Foo",
        "",
        "fr",
        "latinScript",
    );
    assert!(!unit.present);
    let mut loss = LossLedger::new();
    let row = unit_ledger_row(&unit, &mut loss);
    assert_eq!(row.preservation, PreservationKind::Unsupported);
    assert!(
        loss.projection_drops_for(&row.target)
            .iter()
            .any(|d| d.contains("Foo"))
    );
}

#[test]
fn fuzzy_entry_is_not_a_live_crossing() {
    let ctx = "https://blackcatinformatics.ca/gmeow/Foo|rdfs:label";
    let fuzzy = PoEntry {
        msgctxt: ctx.to_string(),
        msgid: "Foo".to_string(),
        msgstr: "Machine seed".to_string(),
        fuzzy: true,
    };
    let reviewed = PoEntry {
        fuzzy: false,
        ..fuzzy.clone()
    };
    let fuzzy_unit = build_unit(&fuzzy, "fr", "latinScript");
    let reviewed_unit = build_unit(&reviewed, "fr", "latinScript");
    assert!(
        !fuzzy_unit.present,
        "a #, fuzzy entry must not be a present (live) translation crossing"
    );
    assert!(
        reviewed_unit.present,
        "removing the #, fuzzy flag makes the same entry a present crossing"
    );
    let untranslated_unit = catalog_unit(ctx, "Foo", "", "fr", "latinScript");
    assert_eq!(fuzzy_unit.tgt_surface, untranslated_unit.tgt_surface);
    let text = String::from_utf8(emit_ntriples(&[fuzzy_unit])).expect("N-Triples");
    assert!(text.contains("/catalogFuzzy> \"true\""));
    assert!(!text.contains("Machine seed"));
    let empty = String::from_utf8(emit_ntriples(&[untranslated_unit])).expect("N-Triples");
    assert!(empty.contains("/catalogFuzzy> \"false\""));
}

/// Review status cannot attest the translator. Material identity includes the actual
/// normalization of the bytes and remains stable across catalog contexts.
#[test]
fn catalog_import_and_gap_have_distinct_provenance() {
    let first = catalog_unit("urn:a|rdfs:label", "key", "cle\u{301}", "fr", "latinScript");
    let second = catalog_unit("urn:b|rdfs:label", "key", "cle\u{301}", "fr", "latinScript");
    let gap = catalog_unit("urn:d|rdfs:label", "gap", "", "fr", "latinScript");
    assert_eq!(first.tgt_surface, second.tgt_surface);
    assert_ne!(first.unit_iri, second.unit_iri);
    let surface = first.tgt_surface.clone();
    let unit = gap.unit_iri.clone();
    let text = String::from_utf8(emit_ntriples(&[first, second, gap])).expect("catalog graph");
    assert!(text.contains(&format!(
        "<{surface}> <{LANG_NS}unicodeNormalization> \"NFD\""
    )));
    assert!(text.contains(&format!(
        "<{surface}> <{LANG_NS}analysisLevel> <{LANG_NS}rawLevel>"
    )));
    assert!(text.contains(&format!(
        "<{unit}> <{LANG_NS}translationMethod> <{LANG_NS}methodUntranslated>"
    )));
    assert!(text.contains("/methodCatalog>") && !text.contains("/methodHuman>"));
}

#[test]
fn weakest_dominates_is_the_order_independent_weakest_join() {
    use PreservationKind::{Exact, Unsupported, ValidationOnly};
    // Weakest = max under strongest-first Ord, regardless of iteration order.
    assert_eq!(
        weakest_dominates([ValidationOnly, Exact].into_iter()),
        ValidationOnly,
        "a weaker ValidationOnly must dominate a stronger Exact"
    );
    assert_eq!(
        weakest_dominates([Exact, ValidationOnly].into_iter()),
        ValidationOnly,
        "the join must be order-independent"
    );
    // Any Unsupported gap (the floor) dominates the whole document.
    assert_eq!(
        weakest_dominates([ValidationOnly, Unsupported, Exact].into_iter()),
        Unsupported
    );
    // A document of all-Exact units rolls up Exact; the vacuous case floors at ValidationOnly.
    assert_eq!(weakest_dominates([Exact, Exact].into_iter()), Exact);
    assert_eq!(weakest_dominates(std::iter::empty()), ValidationOnly);
}

#[test]
fn script_for_lang_maps_known_and_hard_fails_unknown() {
    assert_eq!(script_for_lang("en").unwrap(), "latinScript");
    assert_eq!(script_for_lang("fr").unwrap(), "latinScript");
    assert_eq!(script_for_lang("zh").unwrap(), "hanScript");
    assert_eq!(script_for_lang("zh-Hans").unwrap(), "hanScript");
    // An unmapped language is a HARD FAIL, never a silent default surface.
    let err = script_for_lang("qtz").expect_err("unknown language must hard-fail");
    assert!(format!("{err}").contains("no lang:Script mapping"));
}
