// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use purrdf::{RdfDatasetBuilder, RdfLiteral, RdfQuad};

const W: &str = "http://ex/w";

fn quad(s: &str, p: &str, o: &str) -> RdfQuad {
    RdfQuad::new(RdfTerm::iri(s), p, RdfTerm::iri(o)).in_graph(RdfTerm::iri(W))
}
fn bnode_quad(s: &str, p: &str, o: RdfTerm) -> RdfQuad {
    RdfQuad::new(RdfTerm::iri(s), p, o).in_graph(RdfTerm::iri(W))
}

fn dataset(quads: Vec<RdfQuad>) -> std::sync::Arc<RdfDataset> {
    let mut b = RdfDatasetBuilder::new();
    for q in quads {
        b.push_owned_quad(&q).unwrap();
    }
    b.freeze().expect("freeze")
}

fn is_inconsistent(edb: &RdfDataset) -> bool {
    matches!(
        decide(edb),
        Some(RefutationCertificate::InFragment {
            decision: Decision::Inconsistent,
            ..
        })
    )
}
fn is_consistent(edb: &RdfDataset) -> bool {
    matches!(
        decide(edb),
        Some(RefutationCertificate::InFragment {
            decision: Decision::Consistent,
            ..
        })
    )
}
fn withholds(edb: &RdfDataset) -> bool {
    matches!(
        decide(edb),
        Some(RefutationCertificate::OutOfFragment { .. })
    )
}

/// A WIDE + DEEP cyclic class expression mirroring webont-i5-26-007
/// (`_:B = B ⊓ (_:B ⊔ C)`) but with MANY individuals typed to the cyclic node.
/// The `owl:unionOf` re-offers a non-progressing `And`-disjunct branch at every
/// level; before the non-progress bound in [`search`] this recursed toward
/// [`SEARCH_DEPTH`], deep-cloning the full `State` per frame and exploding the
/// heap. The decider must WITHHOLD (`OutOfFragment`) in bounded memory rather
/// than OOM. Regression guard for the cyclic-TBox memory sink.
#[test]
fn cyclic_class_expression_withholds_without_memory_explosion() {
    let b = "http://ex/B";
    let u = "http://ex/U";
    let mut quads = vec![
        quad(b, RDF_TYPE, OWL_CLASS),
        quad(b, OWL_INTERSECTION_OF, "http://ex/il0"),
        // intersection list: [ B_named, U ]
        quad("http://ex/il0", RDF_FIRST, "http://ex/Bn"),
        quad("http://ex/il0", RDF_REST, "http://ex/il1"),
        quad("http://ex/il1", RDF_FIRST, u),
        quad("http://ex/il1", RDF_REST, RDF_NIL),
        quad(u, OWL_UNION_OF, "http://ex/ul0"),
    ];
    // union list: [ _:B, C ] — the cyclic self-reference `_:B` re-offered forever.
    quads.push(quad("http://ex/ul0", RDF_FIRST, b));
    quads.push(quad("http://ex/ul0", RDF_REST, "http://ex/ul1"));
    quads.push(quad("http://ex/ul1", RDF_FIRST, "http://ex/C"));
    quads.push(quad("http://ex/ul1", RDF_REST, RDF_NIL));
    for n in 0..300 {
        quads.push(quad(&format!("http://ex/ind{n}"), RDF_TYPE, b));
    }
    let edb = dataset(quads);
    // Bounded, sound withhold — never a decided verdict off a truncated cycle.
    assert!(withholds(edb.as_ref()));
}

/// The first alternative merges two individuals and derives a clash. The next
/// alternative must see both original labels and the original distinct roots.
#[test]
fn rejected_nominal_merge_leaves_the_second_choice_open() {
    let mut rows = one_of("urn:choice", "urn:head", &["urn:a", "urn:b"]);
    rows.extend([
        quad("urn:x", RDF_TYPE, "urn:choice"),
        quad("urn:x", RDF_TYPE, "urn:fixed"),
        quad("urn:a", RDF_TYPE, "urn:excluded"),
        quad("urn:excluded", OWL_DISJOINT_WITH, "urn:fixed"),
        quad("urn:a", OWL_DIFFERENT_FROM, "urn:b"),
    ]);
    assert!(is_consistent(&dataset(rows)));
}

#[test]
fn empty_edb_does_not_engage() {
    let edb = RdfDatasetBuilder::new().freeze().unwrap();
    assert!(decide(edb.as_ref()).is_none());
}

#[test]
fn selected_list_nil_first_is_a_source_boundary() {
    let edb = dataset(vec![
        quad("urn:selected:enumeration", OWL_ONE_OF, RDF_NIL),
        bnode_quad(RDF_NIL, RDF_FIRST, RdfTerm::blank_node("x")),
    ]);
    assert!(matches!(
        decide(edb.as_ref()),
        Some(RefutationCertificate::OutOfFragment {
            reason: FragmentBoundary::SourceAdmission { .. }
        })
    ));
}

#[test]
fn selected_list_nil_rest_is_a_source_boundary() {
    let edb = dataset(vec![
        quad("urn:selected:enumeration", OWL_ONE_OF, RDF_NIL),
        bnode_quad(RDF_NIL, RDF_REST, RdfTerm::blank_node("x")),
    ]);
    assert!(matches!(
        decide(edb.as_ref()),
        Some(RefutationCertificate::OutOfFragment {
            reason: FragmentBoundary::SourceAdmission { .. }
        })
    ));
}

#[test]
fn complement_membership_clash_is_inconsistent() {
    // x : C, x : ¬C  (via a complement node) ⇒ inconsistent.
    let edb = dataset(vec![
        quad("http://ex/x", RDF_TYPE, "http://ex/C"),
        quad("http://ex/x", RDF_TYPE, "http://ex/notC"),
        quad("http://ex/notC", OWL_COMPLEMENT_OF, "http://ex/C"),
    ]);
    assert!(is_inconsistent(edb.as_ref()));
}

/// A three-node `rdf:List` `head → [a, b] → nil` over plain IRIs, so a node's
/// subject key and its object references always coincide.
fn list2(head: &str, a: &str, b: &str, tail: &str) -> Vec<RdfQuad> {
    vec![
        quad(head, RDF_FIRST, a),
        quad(head, RDF_REST, tail),
        quad(tail, RDF_FIRST, b),
        quad(tail, RDF_REST, RDF_NIL),
    ]
}

#[test]
fn disjoint_union_with_complement_is_consistent() {
    // Child = Boy ⊎ Girl; Stewie : Child, Stewie : ¬Girl ⇒ Stewie ∈ Boy,
    // consistent (mirrors new-feature-disjointunion-001).
    let mut quads = vec![
        quad("http://ex/Child", RDF_TYPE, OWL_CLASS),
        quad("http://ex/Child", OWL_DISJOINT_UNION_OF, "http://ex/l0"),
        quad("http://ex/Stewie", RDF_TYPE, "http://ex/Child"),
        quad("http://ex/Stewie", RDF_TYPE, "http://ex/notgirl"),
        quad("http://ex/notgirl", OWL_COMPLEMENT_OF, "http://ex/Girl"),
    ];
    quads.extend(list2(
        "http://ex/l0",
        "http://ex/Boy",
        "http://ex/Girl",
        "http://ex/l1",
    ));
    let edb = dataset(quads);
    assert!(is_consistent(edb.as_ref()));
}

#[test]
fn union_disjoint_unsat_is_inconsistent() {
    // x : Test; Test ⊑ (A ⊔ B); Test ⊑ ¬A (via disjoint); Test ⊑ ¬B ⇒ every
    // branch closes ⇒ inconsistent.
    let mut quads = vec![
        quad("http://ex/x", RDF_TYPE, "http://ex/Test"),
        quad("http://ex/Test", RDFS_SUBCLASSOF, "http://ex/union"),
        quad("http://ex/union", OWL_UNION_OF, "http://ex/u0"),
        // Test disjoint with both A and B ⇒ x can be in neither.
        quad("http://ex/Test", OWL_DISJOINT_WITH, "http://ex/A"),
        quad("http://ex/Test", OWL_DISJOINT_WITH, "http://ex/B"),
    ];
    quads.extend(list2(
        "http://ex/u0",
        "http://ex/A",
        "http://ex/B",
        "http://ex/u1",
    ));
    let edb = dataset(quads);
    assert!(is_inconsistent(edb.as_ref()));
}

#[test]
fn union_disjoint_sat_is_consistent() {
    // x : Test; Test ⊑ (A ⊔ B); A disjoint B (no forced clash) ⇒ consistent.
    let mut quads = vec![
        quad("http://ex/x", RDF_TYPE, "http://ex/Test"),
        quad("http://ex/Test", RDFS_SUBCLASSOF, "http://ex/union"),
        quad("http://ex/union", OWL_UNION_OF, "http://ex/u0"),
        quad("http://ex/A", OWL_DISJOINT_WITH, "http://ex/B"),
    ];
    quads.extend(list2(
        "http://ex/u0",
        "http://ex/A",
        "http://ex/B",
        "http://ex/u1",
    ));
    let edb = dataset(quads);
    assert!(is_consistent(edb.as_ref()));
}

#[test]
fn nominal_equality_differentfrom_clash_is_inconsistent() {
    // x : {a}; y : {a}; x differentFrom y ⇒ x = a = y contradicts distinctness.
    let edb = dataset(vec![
        quad("http://ex/x", RDF_TYPE, "http://ex/oneA"),
        quad("http://ex/oneA", OWL_ONE_OF, "http://ex/la"),
        quad("http://ex/la", RDF_FIRST, "http://ex/a"),
        quad("http://ex/la", RDF_REST, RDF_NIL),
        quad("http://ex/y", RDF_TYPE, "http://ex/oneA2"),
        quad("http://ex/oneA2", OWL_ONE_OF, "http://ex/lb"),
        quad("http://ex/lb", RDF_FIRST, "http://ex/a"),
        quad("http://ex/lb", RDF_REST, RDF_NIL),
        quad("http://ex/x", OWL_DIFFERENT_FROM, "http://ex/y"),
    ]);
    assert!(is_inconsistent(edb.as_ref()));
}

/// An unused property can stay empty when no root needs the exact count.
/// A named member or a universal obligation on the fresh root needs an edge,
/// so neither admits that model.
#[test]
fn exact_count_requires_an_uninhabited_restriction_for_an_empty_property() {
    let mut rows = vec![
        quad("urn:not-d", OWL_COMPLEMENT_OF, "urn:d"),
        quad("urn:p", RDFS_DOMAIN, "urn:d"),
        quad("urn:c", RDFS_SUBCLASSOF, "urn:r"),
        quad("urn:r", RDF_TYPE, OWL_RESTRICTION),
        quad("urn:r", "http://www.w3.org/2002/07/owl#onProperty", "urn:p"),
        quad("urn:r", "http://www.w3.org/2002/07/owl#onClass", "urn:f"),
        bnode_quad(
            "urn:r",
            "http://www.w3.org/2002/07/owl#qualifiedCardinality",
            RdfTerm::Literal(RdfLiteral::typed(
                "1",
                "http://www.w3.org/2001/XMLSchema#nonNegativeInteger",
            )),
        ),
    ];
    assert!(is_consistent(&dataset(rows.clone())));
    rows.push(quad("urn:x", RDF_TYPE, "urn:c"));
    assert!(withholds(&dataset(rows.clone())));
    rows.pop();
    rows.push(quad(OWL_THING, RDFS_SUBCLASSOF, "urn:c"));
    assert!(withholds(&dataset(rows)));
}

#[test]
fn existential_present_blocks_consistent_withholds() {
    // A benign complement plus a someValuesFrom restriction: the complement
    // engages the decider, but the existential blocks a `Consistent` verdict
    // (no clash) ⇒ honest withhold.
    let edb = dataset(vec![
        quad("http://ex/x", RDF_TYPE, "http://ex/C"),
        quad("http://ex/notD", OWL_COMPLEMENT_OF, "http://ex/D"),
        quad("http://ex/C", RDFS_SUBCLASSOF, "http://ex/r"),
        quad("http://ex/r", RDF_TYPE, OWL_RESTRICTION),
        quad(
            "http://ex/r",
            "http://www.w3.org/2002/07/owl#onProperty",
            "http://ex/p",
        ),
        quad(
            "http://ex/r",
            "http://www.w3.org/2002/07/owl#someValuesFrom",
            "http://ex/D",
        ),
    ]);
    assert!(withholds(edb.as_ref()));
}

#[test]
fn determinism_byte_stable() {
    let edb = dataset(vec![
        quad("http://ex/x", RDF_TYPE, "http://ex/C"),
        quad("http://ex/x", RDF_TYPE, "http://ex/notC"),
        quad("http://ex/notC", OWL_COMPLEMENT_OF, "http://ex/C"),
    ]);
    let a = format!("{:?}", decide(edb.as_ref()));
    let b = format!("{:?}", decide(edb.as_ref()));
    assert_eq!(a, b);
}

#[test]
fn literal_oneof_is_not_engaged_as_nominal() {
    // A pure datatype (literal) oneOf is owned by the datatype sub-decider; the
    // case-split decider must not certify it consistent as a nominal.
    let edb = dataset(vec![
        quad("http://ex/x", RDF_TYPE, "http://ex/enum"),
        quad("http://ex/enum", OWL_ONE_OF, "http://ex/ll"),
        bnode_quad(
            "http://ex/ll",
            RDF_FIRST,
            RdfTerm::Literal(RdfLiteral::typed(
                "1",
                "http://www.w3.org/2001/XMLSchema#integer",
            )),
        ),
        quad("http://ex/ll", RDF_REST, RDF_NIL),
    ]);
    // No clash; the literal enumeration blocks `Consistent` ⇒ withhold.
    assert!(withholds(edb.as_ref()));
}

/// A cardinality restriction over a sub-property is not decided as an isolated atom when
/// the super-property carries a restriction of its own. With `p ⊑ q`, `∃p.⊤ ⊓ ¬∃q.⊤` is
/// unsatisfiable: every p-successor is a q-successor. The class model must not report
/// `Consistent` for it; it withholds.
#[test]
fn cardinality_over_a_subproperty_is_not_decided_as_isolated() {
    const OWL: &str = "http://www.w3.org/2002/07/owl#";
    let min_one = || {
        RdfTerm::Literal(RdfLiteral::typed(
            "1",
            "http://www.w3.org/2001/XMLSchema#nonNegativeInteger",
        ))
    };
    let edb = dataset(vec![
        quad(
            "http://ex/p",
            "http://www.w3.org/2000/01/rdf-schema#subPropertyOf",
            "http://ex/q",
        ),
        quad("http://ex/R1", RDF_TYPE, OWL_RESTRICTION),
        quad("http://ex/R1", &format!("{OWL}onProperty"), "http://ex/p"),
        bnode_quad("http://ex/R1", &format!("{OWL}minCardinality"), min_one()),
        quad("http://ex/x", RDF_TYPE, "http://ex/R1"),
        quad("http://ex/R2", RDF_TYPE, OWL_RESTRICTION),
        quad("http://ex/R2", &format!("{OWL}onProperty"), "http://ex/q"),
        bnode_quad("http://ex/R2", &format!("{OWL}minCardinality"), min_one()),
        quad("http://ex/B", OWL_COMPLEMENT_OF, "http://ex/R2"),
        quad("http://ex/x", RDF_TYPE, "http://ex/B"),
    ]);
    assert!(withholds(edb.as_ref()));
}

/// A domain on a property asserted between individuals stays a retained obstruction. With
/// `x p y`, `p rdfs:domain D` and `x ∈ ¬D` the world is inconsistent, but the class model
/// does not see property assertions, so it must withhold rather than report `Consistent`.
#[test]
fn a_domain_on_an_asserted_property_withholds() {
    let edb = dataset(vec![
        quad("http://ex/notD", OWL_COMPLEMENT_OF, "http://ex/D"),
        quad("http://ex/x", RDF_TYPE, "http://ex/notD"),
        quad("http://ex/x", "http://ex/p", "http://ex/y"),
        quad("http://ex/p", RDFS_DOMAIN, "http://ex/D"),
    ]);
    assert!(withholds(edb.as_ref()));
}

/// A universal restriction in a negative position keeps its property's domain undecided.
/// With `∀p.F ⊑ X`, `p rdfs:domain D` and `x ∈ ¬X ⊓ ¬D`, the member `x` needs a p-successor
/// outside F, which puts it in D: the world is inconsistent. The empty interpretation of `p`
/// does not hold here, so the class model must withhold rather than report `Consistent`.
#[test]
fn a_universal_restriction_in_a_negative_position_withholds() {
    let edb = dataset(vec![
        quad("http://ex/notX", OWL_COMPLEMENT_OF, "http://ex/X"),
        quad("http://ex/notD", OWL_COMPLEMENT_OF, "http://ex/D"),
        quad("http://ex/x", RDF_TYPE, "http://ex/notX"),
        quad("http://ex/x", RDF_TYPE, "http://ex/notD"),
        quad("http://ex/r", RDF_TYPE, OWL_RESTRICTION),
        quad(
            "http://ex/r",
            "http://www.w3.org/2002/07/owl#onProperty",
            "http://ex/p",
        ),
        quad(
            "http://ex/r",
            "http://www.w3.org/2002/07/owl#allValuesFrom",
            "http://ex/F",
        ),
        quad("http://ex/r", RDFS_SUBCLASSOF, "http://ex/X"),
        quad("http://ex/p", RDFS_DOMAIN, "http://ex/D"),
    ]);
    assert!(withholds(edb.as_ref()));
}

/// A property that is a sub-property of an asserted one is not empty on its own account,
/// and the property it specializes keeps its domain undecided. With `q ⊑ p`, `a q b`,
/// `p rdfs:domain D` and `a ∈ ¬D`, the edge `a p b` puts `a` in D: the world is
/// inconsistent, so the class model must withhold rather than report `Consistent`.
#[test]
fn a_domain_reached_through_an_asserted_sub_property_withholds() {
    let edb = dataset(vec![
        quad("http://ex/notD", OWL_COMPLEMENT_OF, "http://ex/D"),
        quad("http://ex/a", RDF_TYPE, "http://ex/notD"),
        quad("http://ex/a", "http://ex/q", "http://ex/b"),
        quad("http://ex/q", RDFS_SUBPROPERTYOF, "http://ex/p"),
        quad("http://ex/p", RDFS_DOMAIN, "http://ex/D"),
    ]);
    assert!(withholds(edb.as_ref()));
}

/// `owner owl:oneOf (members…)` as a list whose nodes are named `{head}/{index}`.
fn one_of(owner: &str, head: &str, members: &[&str]) -> Vec<RdfQuad> {
    let nodes: Vec<String> = (0..members.len())
        .map(|index| format!("{head}/{index}"))
        .collect();
    let vocab = purrdf_core::collections::ListVocab {
        first: RDF_FIRST,
        rest: RDF_REST,
        nil: RDF_NIL,
    };
    let mut quads = Vec::new();
    let list_head = purrdf_core::collections::build_rdf_list(
        members.iter().copied(),
        &vocab,
        |index| nodes[index].as_str(),
        |subject, predicate, object| quads.push(quad(subject, predicate, object)),
    );
    quads.insert(0, quad(owner, OWL_ONE_OF, list_head));
    quads
}

/// Set-equality, superset half: every enumerated individual is a member of its nominal
/// class, so the class's subsumer reaches it. With `C ≡ {a}`, `C ⊑ D` and `a ∈ ¬D` the world
/// is inconsistent even though nothing is typed `C`.
#[test]
fn an_enumerated_member_inherits_its_nominal_class_subsumer() {
    let mut quads = one_of("http://ex/C", "http://ex/l", &["http://ex/a"]);
    quads.extend([
        quad("http://ex/C", RDFS_SUBCLASSOF, "http://ex/D"),
        quad("http://ex/notD", OWL_COMPLEMENT_OF, "http://ex/D"),
        quad("http://ex/a", RDF_TYPE, "http://ex/notD"),
    ]);
    assert!(is_inconsistent(dataset(quads).as_ref()));
}

/// A nominal class in a negative position is decided: `¬C` holds of exactly the elements
/// outside the enumeration. With `C ≡ {a}` and `a ∈ ¬C` the world is inconsistent, and with
/// `C ≡ {a}` and `x ∈ ¬C` it is consistent (x is some element other than a).
#[test]
fn the_complement_of_a_nominal_class_is_decided() {
    let complement = |subject: &str| {
        let mut quads = one_of("http://ex/C", "http://ex/l", &["http://ex/a"]);
        quads.extend([
            quad("http://ex/notC", OWL_COMPLEMENT_OF, "http://ex/C"),
            quad(subject, RDF_TYPE, "http://ex/notC"),
        ]);
        dataset(quads)
    };
    assert!(is_inconsistent(complement("http://ex/a").as_ref()));
    assert!(is_consistent(complement("http://ex/x").as_ref()));
}

/// A class disjoint with a nominal class excludes the enumerated individuals, from either
/// side of the axiom. With `C ≡ {a, b}`, `D disjointWith C` and `b ∈ D` the world is
/// inconsistent; with `x ∈ D` and `x ∈ C` it is inconsistent too, and with `x ∈ D` alone it
/// is consistent.
#[test]
fn disjointness_with_a_nominal_class_is_decided() {
    let world = |extra: Vec<RdfQuad>| {
        let mut quads = one_of(
            "http://ex/C",
            "http://ex/l",
            &["http://ex/a", "http://ex/b"],
        );
        quads.push(quad("http://ex/D", OWL_DISJOINT_WITH, "http://ex/C"));
        quads.extend(extra);
        dataset(quads)
    };
    assert!(is_inconsistent(
        world(vec![quad("http://ex/b", RDF_TYPE, "http://ex/D")]).as_ref()
    ));
    assert!(is_inconsistent(
        world(vec![
            quad("http://ex/x", RDF_TYPE, "http://ex/D"),
            quad("http://ex/x", RDF_TYPE, "http://ex/C"),
        ])
        .as_ref()
    ));
    assert!(is_consistent(
        world(vec![quad("http://ex/x", RDF_TYPE, "http://ex/D")]).as_ref()
    ));
}

/// Every definition of one owner holds, in both directions. With `C ≡ {a}` and `C ≡ ¬D`:
/// a member x of C is a, so `x differentFrom a` is inconsistent; and an element y of ¬D is
/// in C, so with `B disjointWith D`, `y ∈ B` and `y differentFrom a` the world is
/// inconsistent too. The enumerated individual a is in C, so `a ∈ D` is inconsistent with
/// no other assertion. Resolving C to one definition, or keeping only their conjunction,
/// reports a model for one of them.
#[test]
fn a_nominal_owner_with_a_second_definition_keeps_both() {
    let world = |extra: Vec<RdfQuad>| {
        let mut quads = one_of("http://ex/C", "http://ex/l", &["http://ex/a"]);
        quads.push(quad("http://ex/C", OWL_COMPLEMENT_OF, "http://ex/D"));
        quads.extend(extra);
        dataset(quads)
    };
    assert!(is_inconsistent(
        world(vec![
            quad("http://ex/x", RDF_TYPE, "http://ex/C"),
            quad("http://ex/x", OWL_DIFFERENT_FROM, "http://ex/a"),
        ])
        .as_ref()
    ));
    assert!(is_inconsistent(
        world(vec![
            quad("http://ex/B", OWL_DISJOINT_WITH, "http://ex/D"),
            quad("http://ex/y", RDF_TYPE, "http://ex/B"),
            quad("http://ex/y", OWL_DIFFERENT_FROM, "http://ex/a"),
        ])
        .as_ref()
    ));
    assert!(is_inconsistent(
        world(vec![quad("http://ex/a", RDF_TYPE, "http://ex/D")]).as_ref()
    ));
}

/// A universal obligation binds every enumerated individual, typed or not. With
/// `owl:Thing ≡ ¬D`, `C ≡ {a}` and `C ⊑ D`, the individual a must be in D and outside it.
#[test]
fn a_universal_obligation_binds_every_enumerated_member() {
    let mut quads = one_of("http://ex/C", "http://ex/l", &["http://ex/a"]);
    quads.extend([
        quad("http://ex/notD", OWL_COMPLEMENT_OF, "http://ex/D"),
        quad(OWL_THING, OWL_EQUIVALENT_CLASS, "http://ex/notD"),
        quad("http://ex/C", RDFS_SUBCLASSOF, "http://ex/D"),
    ]);
    assert!(is_inconsistent(dataset(quads).as_ref()));
}

/// Boundary: a nominal value set under a universal restriction over an asserted property
/// still withholds. With `x p y`, `x ∈ ∀p.{a}` and `y differentFrom a` the world is
/// inconsistent, but the class model does not follow property edges, so it must withhold
/// rather than report `Consistent`.
#[test]
fn a_nominal_filler_of_a_restriction_over_an_asserted_property_withholds() {
    let mut quads = one_of("http://ex/E", "http://ex/l", &["http://ex/a"]);
    quads.extend([
        quad("http://ex/r", RDF_TYPE, OWL_RESTRICTION),
        quad(
            "http://ex/r",
            "http://www.w3.org/2002/07/owl#onProperty",
            "http://ex/p",
        ),
        quad(
            "http://ex/r",
            "http://www.w3.org/2002/07/owl#allValuesFrom",
            "http://ex/E",
        ),
        quad("http://ex/x", RDF_TYPE, "http://ex/r"),
        quad("http://ex/x", "http://ex/p", "http://ex/y"),
        quad("http://ex/y", OWL_DIFFERENT_FROM, "http://ex/a"),
    ]);
    assert!(withholds(dataset(quads).as_ref()));
}

/// An axiom whose subject is a class expression holds of every inhabitant. With
/// `U ≡ A ⊔ B`, `U ⊑ D` and `x ∈ A ⊓ ¬D` the world is inconsistent; so is
/// `(A ⊔ B) disjointWith (C ⊔ E)` with `x ∈ A ⊓ C`. Keying either axiom on a label that no
/// individual carries would report a model.
#[test]
fn an_axiom_with_an_expression_subject_binds_its_inhabitants() {
    let union = |owner: &str, head: &str, tail: &str, a: &str, b: &str| {
        let mut quads = vec![quad(owner, OWL_UNION_OF, head)];
        quads.extend(list2(head, a, b, tail));
        quads
    };
    let mut subsumption = union(
        "http://ex/U",
        "http://ex/u0",
        "http://ex/u1",
        "http://ex/A",
        "http://ex/B",
    );
    subsumption.extend([
        quad("http://ex/U", RDFS_SUBCLASSOF, "http://ex/D"),
        quad("http://ex/notD", OWL_COMPLEMENT_OF, "http://ex/D"),
        quad("http://ex/x", RDF_TYPE, "http://ex/A"),
        quad("http://ex/x", RDF_TYPE, "http://ex/notD"),
    ]);
    assert!(is_inconsistent(dataset(subsumption).as_ref()));
    let mut disjoint = union(
        "http://ex/U",
        "http://ex/u0",
        "http://ex/u1",
        "http://ex/A",
        "http://ex/B",
    );
    disjoint.extend(union(
        "http://ex/V",
        "http://ex/v0",
        "http://ex/v1",
        "http://ex/C",
        "http://ex/E",
    ));
    disjoint.extend([
        quad("http://ex/U", OWL_DISJOINT_WITH, "http://ex/V"),
        quad("http://ex/x", RDF_TYPE, "http://ex/A"),
        quad("http://ex/x", RDF_TYPE, "http://ex/C"),
    ]);
    assert!(is_inconsistent(dataset(disjoint).as_ref()));
}

/// Boundary: an enumeration that every element must join bounds the domain, so a decided
/// restriction atom that needs fresh successors withholds. With `owl:Thing ⊑ C`, `C ≡ {m}`
/// and `x ∈ ≥2 p` the domain has one element and x has no two distinct p-successors: the
/// world is inconsistent, and the class model must not report `Consistent`.
#[test]
fn an_enumeration_that_bounds_the_domain_withholds() {
    let mut quads = one_of("http://ex/C", "http://ex/l", &["http://ex/m"]);
    quads.extend([
        quad(OWL_THING, RDFS_SUBCLASSOF, "http://ex/C"),
        quad("http://ex/R", RDF_TYPE, OWL_RESTRICTION),
        quad(
            "http://ex/R",
            "http://www.w3.org/2002/07/owl#onProperty",
            "http://ex/p",
        ),
        bnode_quad(
            "http://ex/R",
            "http://www.w3.org/2002/07/owl#minCardinality",
            RdfTerm::Literal(RdfLiteral::typed(
                "2",
                "http://www.w3.org/2001/XMLSchema#nonNegativeInteger",
            )),
        ),
        quad("http://ex/x", RDF_TYPE, "http://ex/R"),
    ]);
    assert!(withholds(dataset(quads).as_ref()));
}

/// Boundary: a domain is never empty, so universal obligations that no element satisfies
/// withhold even when the world names no individual. `owl:Thing ⊑ C` with `C ≡ {}` (and,
/// with no enumeration, `owl:Thing ⊑ ⊔()`) is inconsistent, and the class model must not
/// report `Consistent` for a world with no element to test.
#[test]
fn universal_obligations_without_an_individual_are_tested_on_an_element() {
    let empty = |predicate: &str| {
        dataset(vec![
            quad("http://ex/C", predicate, RDF_NIL),
            quad(OWL_THING, RDFS_SUBCLASSOF, "http://ex/C"),
        ])
    };
    for predicate in [OWL_ONE_OF, OWL_UNION_OF] {
        assert!(
            withholds(empty(predicate).as_ref()),
            "{predicate} of the empty list"
        );
    }
}

/// `N ≡ A ⊔ B` gives every inhabitant `(¬A ⊓ ¬B) ⊔ N`. An interpretation
/// with empty A and B satisfies it simultaneously for more individuals
/// than there are search levels.
#[test]
fn a_conjunctive_disjunct_satisfies_its_disjunction() {
    let mut quads = vec![
        quad("http://ex/U", OWL_UNION_OF, "http://ex/u0"),
        quad("http://ex/N", OWL_EQUIVALENT_CLASS, "http://ex/U"),
        quad("http://ex/notD", OWL_COMPLEMENT_OF, "http://ex/D"),
    ];
    quads.extend(list2(
        "http://ex/u0",
        "http://ex/A",
        "http://ex/B",
        "http://ex/u1",
    ));
    for index in 0..=SEARCH_DEPTH {
        quads.push(quad(&format!("urn:y:{index}"), RDF_TYPE, "http://ex/D"));
    }
    assert!(is_consistent(dataset(quads).as_ref()));
}

/// A chain of definitions over `Nᵢ` built from `shape` for every level below `levels`,
/// with `x ∈ N0`.
fn definition_chain(
    levels: usize,
    shape: impl Fn(&str, &str, usize) -> Vec<RdfQuad>,
) -> Vec<RdfQuad> {
    let node = |level: usize| format!("http://ex/N{level}");
    let mut quads = vec![quad("http://ex/x", RDF_TYPE, &node(0))];
    for level in 0..levels {
        quads.extend(shape(&node(level), &node(level + 1), level));
    }
    quads
}

/// A one- or two-member list at `head`.
fn members(head: &str, first: &str, second: Option<&str>) -> Vec<RdfQuad> {
    let Some(second) = second else {
        return vec![quad(head, RDF_FIRST, first), quad(head, RDF_REST, RDF_NIL)];
    };
    let tail = format!("{head}/rest");
    vec![
        quad(head, RDF_FIRST, first),
        quad(head, RDF_REST, &tail),
        quad(&tail, RDF_FIRST, second),
        quad(&tail, RDF_REST, RDF_NIL),
    ]
}

/// Resolution expands a shared child once and builds conjunctions and disjunctions in
/// canonical form, so definitions that name the same child twice stay small however
/// deeply they nest. Over 17 levels: `Nᵢ ≡ Nᵢ₊₁ ⊔ Nᵢ₊₁` and `Nᵢ ≡ (Nᵢ₊₁) ⊓ (Nᵢ₊₁)` with
/// `Nᵢ ≡ ⊔(Nᵢ₊₁)` are consistent, and `Nᵢ ≡ ¬Nᵢ₊₁` with `Nᵢ ≡ ⊔(Nᵢ₊₁)` makes every
/// `Nᵢ` empty, so `x ∈ N0` is inconsistent.
#[test]
fn definitions_sharing_a_child_are_decided_at_any_depth() {
    let twice = definition_chain(17, |node, child, level| {
        let list = format!("http://ex/u{level}");
        let mut quads = vec![quad(node, OWL_UNION_OF, &list)];
        quads.extend(members(&list, child, Some(child)));
        quads
    });
    assert!(is_consistent(dataset(twice).as_ref()));
    let both = definition_chain(17, |node, child, level| {
        let (and, or) = (format!("http://ex/i{level}"), format!("http://ex/u{level}"));
        let mut quads = vec![
            quad(node, OWL_INTERSECTION_OF, &and),
            quad(node, OWL_UNION_OF, &or),
        ];
        quads.extend(members(&and, child, None));
        quads.extend(members(&or, child, None));
        quads
    });
    assert!(is_consistent(dataset(both).as_ref()));
    let complement = definition_chain(17, |node, child, level| {
        let or = format!("http://ex/u{level}");
        let mut quads = vec![
            quad(node, OWL_COMPLEMENT_OF, child),
            quad(node, OWL_UNION_OF, &or),
        ];
        quads.extend(members(&or, child, None));
        quads
    });
    assert!(is_inconsistent(dataset(complement).as_ref()));
}

/// Resolving a class definition is bounded in the concept nodes it materializes. With
/// `Nᵢ ≡ Nᵢ₊₁ ⊔ (Nᵢ₊₁ ⊓ Aᵢ)` for distinct `Aᵢ` nothing simplifies, so the definition of
/// `N0` unfolds into a tree that doubles with each of its 13 levels. The world is
/// satisfiable, and a resolution past its allowance is an unsupported definition, so the
/// world withholds with that obstruction instead of materializing the tree.
#[test]
fn a_definition_beyond_the_expansion_allowance_withholds() {
    let quads = definition_chain(13, |node, child, level| {
        let (or, inner, and) = (
            format!("http://ex/u{level}"),
            format!("http://ex/I{level}"),
            format!("http://ex/i{level}"),
        );
        let mut quads = vec![
            quad(node, OWL_UNION_OF, &or),
            quad(&inner, OWL_INTERSECTION_OF, &and),
        ];
        quads.extend(members(&or, child, Some(&inner)));
        quads.extend(members(&and, child, Some(&format!("http://ex/A{level}"))));
        quads
    });
    let Some(RefutationCertificate::OutOfFragment { reason }) = decide(dataset(quads).as_ref())
    else {
        panic!("an expansion beyond the allowance is not decided")
    };
    assert!(
        format!("{reason:?}").contains("unsupported selected definition on <http://ex/N0>"),
        "{reason:?}"
    );
}

/// The universal obligations of a world are bounded in total size before any search. Each
/// `Nᵢ` here has `owl:complementOf Nᵢ₊₁` and `owl:unionOf (Nᵢ₊₁ Aᵢ)`, so the axioms that
/// make its two definitions equivalent each carry the definition below it, and over 15
/// levels they exceed the allowance. Sixteen individuals are typed `N0`; the world
/// withholds with that obstruction instead of asserting the obligations of each one.
#[test]
fn universal_obligations_beyond_their_allowance_withhold() {
    let mut quads = definition_chain(15, |node, child, level| {
        let or = format!("http://ex/u{level}");
        let mut quads = vec![
            quad(node, OWL_COMPLEMENT_OF, child),
            quad(node, OWL_UNION_OF, &or),
        ];
        quads.extend(members(&or, child, Some(&format!("http://ex/A{level}"))));
        quads
    });
    for individual in 1..16 {
        quads.push(quad(
            &format!("http://ex/x{individual}"),
            RDF_TYPE,
            "http://ex/N0",
        ));
    }
    let Some(RefutationCertificate::OutOfFragment { reason }) = decide(dataset(quads).as_ref())
    else {
        panic!("obligations beyond the allowance are not decided")
    };
    assert!(
        format!("{reason:?}")
            .contains("universal class obligations exceed the class model's allowance"),
        "{reason:?}"
    );
}

/// The obstruction for a bounded domain carries the argument that closes it. With
/// `C ≡ {a}`, `owl:Thing ⊑ B` and `B ⊑ C`, an element outside the enumeration is in B and
/// so in C; the published support names `B ⊑ C`, without which its premises admit such an
/// element.
#[test]
fn a_bounded_domain_obstruction_carries_its_closing_argument() {
    let mut quads = one_of("http://ex/C", "http://ex/l", &["http://ex/a"]);
    quads.extend([
        quad(OWL_THING, RDFS_SUBCLASSOF, "http://ex/B"),
        quad("http://ex/B", RDFS_SUBCLASSOF, "http://ex/C"),
    ]);
    let edb = dataset(quads);
    let scan = Scan::of(edb.as_ref());
    let mut budget = test_support::SEARCH_BUDGET;
    let (_, obstructions) = scan.run_world_budget(W, &mut budget);
    let support = obstructions
        .get("nominal class closure admits no element outside every enumeration")
        .expect("the enumeration bounds the domain");
    assert!(
        support.rows().iter().any(|row| {
            row.subject == TermValue::iri("http://ex/B")
                && row.predicate == RDFS_SUBCLASSOF
                && row.object == TermValue::iri("http://ex/C")
        }),
        "{:?}",
        support.rows()
    );
}
