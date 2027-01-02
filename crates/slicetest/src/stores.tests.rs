// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

#[test]
fn rdfs_close_infers_type_and_subclass() {
    // A synthetic graph exercising the entailments competency questions rely
    // on: a domain typing (rdfs2) and type propagation up a subclass chain
    // (rdfs9 + rdfs11) — neither present in the asserted data.
    let nt = concat!(
        "<https://example.org/hasPet> <http://www.w3.org/2000/01/rdf-schema#domain> <https://example.org/Owner> .\n",
        "<https://example.org/Owner> <http://www.w3.org/2000/01/rdf-schema#subClassOf> <https://example.org/Person> .\n",
        "<https://example.org/Person> <http://www.w3.org/2000/01/rdf-schema#subClassOf> <https://example.org/Agent> .\n",
        "<https://example.org/ada> <https://example.org/hasPet> <https://example.org/cat> .\n",
    );
    let base = purrdf::parse_dataset(nt.as_bytes(), "application/n-triples", None)
        .expect("synthetic NT must load");
    let closed = rdfs_close(base).expect("rdfs closure must converge");

    // rdfs2: ada hasPet => ada a Owner. rdfs9/11: => Person, => Agent.
    for cls in ["Owner", "Person", "Agent"] {
        assert!(
            ask_type(
                &closed,
                "https://example.org/ada",
                &format!("https://example.org/{cls}")
            ),
            "expected ex:ada to be inferred a ex:{cls}"
        );
    }
}

fn ask_type(store: &Arc<RdfDataset>, s: &str, c: &str) -> bool {
    let q = format!("ASK {{ <{s}> <http://www.w3.org/1999/02/22-rdf-syntax-ns#type> <{c}> }}");
    matches!(
        native_query::query(store, &q).expect("ask"),
        SparqlResult::Boolean(true)
    )
}

/// A named theory keeps every premise its laws are built from (reified rule atoms, which have
/// no ordinary statement, and named sub-formulas), leaves other named resources out, and
/// refuses a root the sources never describe.
#[test]
fn named_theory_keeps_rule_atoms_and_sub_formulas_and_refuses_an_absent_root() {
    let source = crate::native_query::dataset_from_turtle(
        "@prefix logic: <https://blackcatinformatics.ca/logic/> .
         @prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
         @prefix ex: <https://example.org/> .
         ex:rule a logic:Rule ; ex:about ex:neighbour ;
             logic:head [ rdf:reifies <<( ex:a ex:q ex:b )>> ] .
         ex:law a logic:Formula ; logic:not ex:part .
         ex:part a logic:Formula ; logic:relation ex:p .
         ex:neighbour ex:p ex:b .",
    )
    .expect("the fixture is valid Turtle");
    let select = |local: &str| {
        crate::native_query::select_theory(&source, &[format!("https://example.org/{local}")])
    };

    let rule = select("rule").expect("the rule is described");
    assert_eq!(rule.owned_reifiers().count(), 1, "the rule head survives");
    assert_eq!(rule.owned_quads().count(), 3, "the neighbour stays out");
    let law = select("law").expect("the law is described");
    assert_eq!(
        law.owned_quads().count(),
        4,
        "the named sub-formula follows"
    );
    assert!(select("absent").is_err());
}
