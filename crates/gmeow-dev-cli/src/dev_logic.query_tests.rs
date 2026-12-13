// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::resolve_query;

const HORN_PROFILE: &str = "https://blackcatinformatics.ca/logic/PositiveHornProfile";

#[test]
fn counterfactual_depth_refusal_does_not_build_an_unused_base_snapshot() {
    // The quoted-triple object is deliberately outside the snapshot reifier
    // contract. A depth-zero counterfactual returns before it needs any base
    // snapshot; the plain-query preparation path must not run speculatively.
    let nquads = "<https://ex/s> <https://ex/meta> \
                      <<( <https://ex/qs> <https://ex/qp> <https://ex/qo> )>> \
                      <http://world/base> .\n";
    let program = ":- prefix(ex, 'https://ex/').\n\
                       :- counterfactual('http://world/cf', 'http://world/base').\n\
                       :- depth_budget(0).\n\
                       :- assume(ex:p2(ex:s, ex:o2)).\n\
                       ?- ex:p(ex:s, Z).\n";

    let (answers, status, model) =
        resolve_query(nquads, program, HORN_PROFILE, None, None, None).unwrap();
    assert!(model.is_none());
    assert!(answers.is_empty());
    assert_eq!(status, "incomplete");
}

/// Preserve complete response packets, including variable collisions and a
/// computed marginal whose denominator exceeds machine precision.
#[test]
fn query_json_preserves_complete_authored_response_packets() {
    use super::Answer;
    let binding = |probability| Answer {
        vars: vec![
            ("z".into(), "first".into()),
            ("a".into(), "é中😀\n\"\\".into()),
            ("z".into(), "last".into()),
            ("probability".into(), "authored-binding".into()),
        ],
        probability,
    };
    let (answers, status, model) = resolve_query(
        "<https://ex/s> <https://ex/p> <https://ex/o> <http://world/base> .\n",
        ":- prefix(ex, 'https://ex/').\n\
         :- probability_model(full_independence).\n\
         :- probability(ex:b(ex:s, ex:a), 0.25).\n\
         :- probability(ex:b(ex:s, ex:b), 7e-80).\n\
         ?- ex:b(ex:s, X).\n",
        "https://blackcatinformatics.ca/logic/ProbabilisticProfile",
        None,
        None,
        None,
    )
    .expect("query with finite exact masses");
    assert!(model.is_none());
    let cases = [
        ("empty", Vec::new(), "completed é中😀"),
        (
            "collisions",
            vec![binding(None), binding(answers[0].probability.clone())],
            "budget-exhausted",
        ),
        ("exact-weights", answers, status.as_str()),
    ];
    let references = include_str!("dev_logic/fixtures/query-json-v2.txt");
    assert_eq!(references.lines().count(), 3);
    for (name, answers, status) in cases {
        let bytes =
            format!("{}\n", super::query_json(&answers, status, None).unwrap()).into_bytes();
        let row = references
            .lines()
            .find(|row| row.split_whitespace().next() == Some(name))
            .unwrap();
        let mut fields = row.split_whitespace();
        assert_eq!(fields.next(), Some(name));
        let digest = fields.next().unwrap();
        let original = purrdf_hash::hex::decode(fields.next().unwrap()).unwrap();
        assert!(fields.next().is_none());
        assert_eq!(purrdf::ContentDigest::of(&bytes).to_hex(), digest, "{name}");
        assert_eq!(bytes, original, "{name}");
    }
}
