// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The two-reading GECCO correspondence, exercised through its production API.

use gmeow_logic_compile::blood_pressure::{Blutdruck, Carrier, Projection, Witness};
use purrdf_lex::json::{self, Number, Value};

const OPT: &[u8] = include_bytes!("../../../validations/openehr-bloodpressure/Blutdruck.opt");
const SOURCE: &str =
    include_str!("../../../validations/openehr-bloodpressure/fixtures/blood_pressure.source.ttl");
const COMPLEMENT: &[u8] = include_bytes!(
    "../../../validations/openehr-bloodpressure/fixtures/blood_pressure.complement.ttl"
);
const RM: &[u8] = include_bytes!(
    "../../../validations/openehr-bloodpressure/fixtures/blood_pressure.source.json"
);
const AUGMENTED: &[u8] = include_bytes!(
    "../../../validations/openehr-bloodpressure/fixtures/blood_pressure.augmented.json"
);

fn canonical(bytes: &[u8]) -> String {
    let data = purrdf::parse_dataset(bytes, "text/turtle", None).expect("RDF 1.2 fixture graph");
    purrdf::rdfc12::try_canonicalize(
        &data,
        &mut purrdf::CanonicalizationControl::new(purrdf::rdfc12::RDFC_V2_CORPUS_POLICY, None),
    )
    .expect("bounded graph canonicalizes")
    .nquads()
    .to_owned()
}

fn json(bytes: &[u8]) -> Value {
    json::read_slice(bytes, json::Limits::DEFAULT).expect("valid RM fixture or serialized view")
}

fn witness(projection: &Projection, carrier: Carrier) -> Witness<'_> {
    match carrier {
        Carrier::Embedded => {
            assert!(projection.sidecar.is_none());
            Witness::Embedded
        }
        Carrier::Sidecar => {
            Witness::Sidecar(projection.sidecar.as_deref().expect("selected sidecar"))
        }
    }
}

fn edited(bytes: &[u8], systolic: &str) -> Vec<u8> {
    let mut view = json(bytes);
    view["content"][0]["data"]["events"][0]["data"]["items"][0]["value"]["magnitude"] =
        Value::Number(Number::from_lexeme(systolic).expect("test magnitude is a JSON number"));
    json::write_pretty(&view).into_bytes()
}

/// Both carriers preserve the original RM tree and recover the complete source,
/// including a competing claim, German readings and RDF 1.2 reifier annotations.
#[test]
fn source_recovery_and_unchanged_put_preserve_all_assertions() {
    let lens = Blutdruck::from_opt(OPT).expect("pinned Blutdruck template");
    for carrier in [Carrier::Embedded, Carrier::Sidecar] {
        let projection = lens
            .get(SOURCE.as_bytes(), RM, carrier)
            .expect("valid projection");
        let witness = witness(&projection, carrier);
        let view = &projection.composition;
        let mut rm = json(view);
        let turtle = match witness {
            Witness::Embedded => {
                assert_eq!(view, AUGMENTED);
                let content = rm["feeder_audit"]
                    .as_object_mut()
                    .expect("audit")
                    .remove("original_content")
                    .expect("embedded payload");
                assert_eq!(content["formalism"].as_str(), Some("text/turtle"));
                content["value"]
                    .as_str()
                    .expect("Turtle payload")
                    .to_owned()
            }
            Witness::Sidecar(bytes) => json(bytes)["turtle"]
                .as_str()
                .expect("sidecar payload")
                .to_owned(),
        };
        assert_eq!(rm, json(RM));
        assert_eq!(canonical(turtle.as_bytes()), canonical(COMPLEMENT));
        let recovered = lens.recover(view, witness).expect("valid witness");
        assert_eq!(canonical(&recovered), canonical(SOURCE.as_bytes()));
        assert_eq!(
            lens.put(SOURCE.as_bytes(), view, witness, view)
                .expect("unchanged put"),
            recovered
        );
    }
}

/// The two successive edits and a direct final edit agree. Only the selected
/// value changes, even when another standpoint reports the same quality.
#[test]
fn edited_magnitudes_reproject_without_disturbing_the_other_standpoint() {
    let lens = Blutdruck::from_opt(OPT).expect("pinned Blutdruck template");
    for carrier in [Carrier::Embedded, Carrier::Sidecar] {
        let initial = lens
            .get(SOURCE.as_bytes(), RM, carrier)
            .expect("valid source");
        let first = edited(&initial.composition, "0.0");
        let updated = lens
            .put(
                SOURCE.as_bytes(),
                &initial.composition,
                witness(&initial, carrier),
                &first,
            )
            .expect("lower bound is inclusive");
        let next = lens
            .get(&updated, RM, carrier)
            .expect("reproject changed source");
        assert_eq!(json(&next.composition)["content"], json(&first)["content"]);
        let last = "999.999999999999999999";
        let second = lens
            .put(
                &updated,
                &next.composition,
                witness(&next, carrier),
                &edited(&next.composition, last),
            )
            .expect("arbitrarily close to the exclusive upper bound");
        let direct = lens
            .put(
                SOURCE.as_bytes(),
                &initial.composition,
                witness(&initial, carrier),
                &edited(&initial.composition, last),
            )
            .expect("direct final edit");
        assert_eq!(second, direct);
        let expected = SOURCE.replace(
            "math:quantityValue 1.0",
            &format!("math:quantityValue {last}"),
        );
        assert_eq!(canonical(&direct), canonical(expected.as_bytes()));
        assert!(
            lens.put(
                &updated,
                &initial.composition,
                witness(&initial, carrier),
                &first
            )
            .is_err()
        );
        for invalid in ["-0.0001", "1000", "1001"] {
            assert!(
                lens.put(
                    SOURCE.as_bytes(),
                    &initial.composition,
                    witness(&initial, carrier),
                    &edited(&initial.composition, invalid)
                )
                .is_err()
            );
        }
    }
}

/// Separate witness selection protects incoming feeder material. A stale file,
/// damaged complement or missing witness is never recovered through another carrier.
#[test]
fn occupied_feeder_and_untrusted_witnesses_fail_closed() {
    let lens = Blutdruck::from_opt(OPT).expect("pinned Blutdruck template");
    let mut prior = json(RM);
    prior["feeder_audit"]["original_content"] = Value::object([
        ("_type", "DV_PARSABLE"),
        ("formalism", "text/plain"),
        ("value", "prior feeder"),
    ]);
    let prior_bytes = json::write_compact(&prior);
    assert!(
        lens.get(SOURCE.as_bytes(), prior_bytes.as_bytes(), Carrier::Embedded)
            .is_err()
    );
    let projection = lens
        .get(SOURCE.as_bytes(), prior_bytes.as_bytes(), Carrier::Sidecar)
        .expect("sidecar coexists with original_content");
    let view = &projection.composition;
    let sidecar = projection.sidecar.as_deref().expect("requested sidecar");
    assert_eq!(json(view), prior);
    assert!(lens.recover(view, Witness::Sidecar(sidecar)).is_ok());
    assert!(lens.recover(view, Witness::Embedded).is_err());
    assert!(lens.recover(view, Witness::Sidecar(&[])).is_err());
    let mut substituted = view.clone();
    substituted.push(b' ');
    assert!(
        lens.recover(&substituted, Witness::Sidecar(sidecar))
            .is_err()
    );
    let mut damaged = json(sidecar);
    damaged["turtle"] = Value::from("");
    assert!(
        lens.recover(
            view,
            Witness::Sidecar(json::write_compact(&damaged).as_bytes())
        )
        .is_err()
    );
    let mut embedded = json(AUGMENTED);
    embedded["feeder_audit"]["original_content"]["value"] = Value::from("invalid Turtle");
    assert!(
        lens.recover(json::write_compact(&embedded).as_bytes(), Witness::Embedded)
            .is_err()
    );
    assert!(lens.recover(RM, Witness::Embedded).is_err());
}

/// Complete paths disambiguate matching node codes in unrelated parts of the
/// composition. Equivalent item ordering is accepted at acquisition.
#[test]
fn coordinates_require_unique_paths_and_bound_provenance() {
    let lens = Blutdruck::from_opt(OPT).expect("pinned Blutdruck template");
    assert!(Blutdruck::from_opt(&OPT[1..]).is_err());
    let mut reordered = json(RM);
    reordered["content"][0]["data"]["events"][0]["data"]["items"]
        .as_array_mut()
        .expect("items")
        .reverse();
    let projection = lens
        .get(
            SOURCE.as_bytes(),
            json::write_compact(&reordered).as_bytes(),
            Carrier::Sidecar,
        )
        .expect("finds both item IDs after reordering");
    assert_eq!(json(&projection.composition), reordered);
    let swapped = SOURCE
        .replace("items[at0004]", "items[swap]")
        .replace("items[at0005]", "items[at0004]")
        .replace("items[swap]", "items[at0005]");
    assert!(lens.get(swapped.as_bytes(), RM, Carrier::Embedded).is_err());
    for (from, to) in [
        (
            "gmeow:pathStep math:quantityValue",
            "gmeow:pathStep math:other",
        ),
        ("logic:putLeg bp:put", "logic:putLeg bp:get"),
        ("logic:mnemomorphic true", "logic:mnemomorphic false"),
        (
            "gmeow:accordingTo <urn:gmeow:standpoint:clinic-DE>",
            "gmeow:accordingTo bp:otherStandpoint",
        ),
        ("items[at0004]", "items[at0005]"),
        ("role:at0004", "role:at0005"),
        ("rdf:reifies", "logic:reifies"),
        ("math:exponentNumerator -2", "math:exponentNumerator 2"),
        (
            "clinicFrame a gmeow:ReferenceFrame",
            "clinicFrame a gmeow:Entity",
        ),
        ("_history/1", "_history/2"),
    ] {
        let invalid = SOURCE.replacen(from, to, 1);
        assert!(
            lens.get(invalid.as_bytes(), RM, Carrier::Sidecar).is_err(),
            "{from}"
        );
    }
    let mut changed = json(&projection.composition);
    changed["feeder_audit"]["originating_system_audit"]["system_id"] = Value::from("other");
    assert!(
        lens.put(
            SOURCE.as_bytes(),
            &projection.composition,
            witness(&projection, Carrier::Sidecar),
            json::write_compact(&changed).as_bytes()
        )
        .is_err()
    );
}
