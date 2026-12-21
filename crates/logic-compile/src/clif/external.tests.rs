// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! External CLIF compilation: the published BFO axiomatization read untouched, the argument
//! order and connective direction that decide a formula's meaning, and the refusals that keep a
//! malformed document from becoming a partial theory.

use std::path::PathBuf;

use super::external::{ClifAuthority, ClifDocument, clif_authority, read_clif, read_external_clif};
use crate::ir::{Formula, Term};

const NS: &str = "https://basic-formal-ontology.org/2020/formulas/clif/symbol/";

fn bfo(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../imports/bfo-2020")
        .join(relative);
    std::fs::read_to_string(&path).expect("the vendored BFO file is present")
}

fn sym(name: &str) -> Term {
    Term::iri(format!("{NS}{name}")).expect("an IRI")
}

fn var(name: &str) -> Term {
    Term::var(name).expect("a variable")
}

fn atom(relation: &str, args: Vec<Term>) -> Formula {
    Formula::atom(sym(relation), args).expect("an atom")
}

fn only_formula(text: &str) -> Formula {
    let theory = read_external_clif("snippet", text, NS).expect("the snippet compiles");
    let mut all = theory.modules.into_iter().flat_map(|m| m.sentences);
    let first = all.next().expect("one sentence").formula;
    assert!(all.next().is_none(), "exactly one sentence");
    first
}

/// Every BFO CLIF file the repository vendors compiles with no GMEOW metadata, and each module
/// keeps its name, its declared relations and its sentence identifiers.
#[test]
fn every_vendored_bfo_file_compiles_untouched() {
    let files = [
        "common-logic/continuant-mereology.cl",
        "common-logic/existence-instantiation.cl",
        "common-logic/generic-dependence.cl",
        "common-logic/history.cl",
        "common-logic/material-entity.cl",
        "common-logic/occurrent-mereology.cl",
        "common-logic/order.cl",
        "common-logic/participation.cl",
        "common-logic/spatial.cl",
        "common-logic/spatiotemporal.cl",
        "common-logic/specific-dependency.cl",
        "common-logic/temporal-region.cl",
        "common-logic/temporalized-relations.cl",
        "common-logic/universal-declaration.cl",
        "common-logic/contributions/allen-relation-definitions.cl",
        "common-logic/profiles/temporalized-relations.cl",
        "model/model.cl",
    ];
    for file in files {
        let text = bfo(file);
        assert_eq!(
            clif_authority(&text),
            ClifAuthority::ExternalSource,
            "{file}"
        );
        let theory = read_external_clif(file, &text, NS)
            .unwrap_or_else(|error| panic!("{file}: {}", error.message()));
        let module = theory
            .modules
            .iter()
            .find(|m| m.iri.is_some() && !m.sentences.is_empty())
            .unwrap_or_else(|| panic!("{file}: no module with sentences"));
        assert!(!module.outdiscourse.is_empty(), "{file}");
        if file != "model/model.cl" {
            assert!(module.sentences.iter().all(|s| s.id.is_some()), "{file}");
        }
    }
}

/// Timed parthood and its inverse are read with argument order and nested quantification intact,
/// against a formula authored here from the published text of the sentence.
#[test]
fn timed_parthood_and_its_inverse_keep_argument_order() {
    let theory = read_external_clif(
        "continuant-mereology.cl",
        &bfo("common-logic/continuant-mereology.cl"),
        NS,
    )
    .expect("the module compiles");
    let module = &theory.modules[0];
    assert_eq!(
        module.iri.as_deref(),
        Some("https://basic-formal-ontology.org/2020/formulas/clif/continuant-mereology.cl")
    );
    let inverse = module
        .sentences
        .iter()
        .find(|s| s.id.as_deref() == Some("eld-1"))
        .expect("the inverse sentence");
    let expected = Formula::Forall {
        vars: vec!["t".into(), "a".into(), "b".into()],
        body: Box::new(Formula::Iff(
            Box::new(atom(
                "continuant-part-of",
                vec![var("a"), var("b"), var("t")],
            )),
            Box::new(atom(
                "has-continuant-part",
                vec![var("b"), var("a"), var("t")],
            )),
        )),
    };
    assert_eq!(inverse.formula, expected);
    assert_eq!(theory.relations["continuant-part-of"].arity, 3);

    let reflexive = module
        .sentences
        .iter()
        .find(|s| s.id.as_deref() == Some("mcd-1"))
        .expect("the reflexivity sentence");
    let expected = Formula::Forall {
        vars: vec!["a".into(), "t".into()],
        body: Box::new(Formula::Implies(
            Box::new(atom(
                "instance-of",
                vec![var("a"), sym("independent-continuant"), var("t")],
            )),
            Box::new(atom(
                "continuant-part-of",
                vec![var("a"), var("a"), var("t")],
            )),
        )),
    };
    assert_eq!(reflexive.formula, expected);
}

/// An existential nested inside a universal biconditional, and equality, compile as the
/// published sentence reads.
#[test]
fn nested_quantifiers_and_equality_compile_structurally() {
    let allen = read_external_clif(
        "allen",
        &bfo("common-logic/contributions/allen-relation-definitions.cl"),
        NS,
    )
    .expect("the contribution compiles");
    let before = allen
        .modules
        .iter()
        .flat_map(|m| &m.sentences)
        .find(|s| s.id.as_deref() == Some("zmj-1"))
        .expect("the before definition");
    let expected = Formula::Forall {
        vars: vec!["x".into(), "y".into()],
        body: Box::new(Formula::Iff(
            Box::new(atom("before", vec![var("x"), var("y")])),
            Box::new(Formula::And(vec![
                atom(
                    "instance-of",
                    vec![var("x"), sym("temporal-interval"), var("x")],
                ),
                atom(
                    "instance-of",
                    vec![var("y"), sym("temporal-interval"), var("y")],
                ),
                Formula::Exists {
                    vars: vec!["xe".into(), "ys".into()],
                    body: Box::new(Formula::And(vec![
                        atom("has-last-instant", vec![var("x"), var("xe")]),
                        atom("has-first-instant", vec![var("y"), var("ys")]),
                        atom("precedes", vec![var("xe"), var("ys")]),
                    ])),
                },
            ])),
        )),
    };
    assert_eq!(before.formula, expected);

    let equality = only_formula("(forall (p q) (if (r p q) (= p q)))");
    assert!(matches!(
        equality,
        Formula::Forall { ref body, .. } if matches!(
            **body,
            Formula::Implies(_, ref consequent) if matches!(
                **consequent,
                Formula::Atom { relation: Term::Iri(ref iri), .. }
                    if iri == "http://www.w3.org/2002/07/owl#sameAs"
            )
        )
    ));
}

/// The time argument and the direction of an implication are part of a formula's meaning.
#[test]
fn swapping_time_or_reversing_implication_changes_the_formula() {
    let base = only_formula("(forall (a b t) (if (p a b t) (q a b t)))");
    let swapped_time = only_formula("(forall (a b t) (if (p a b t) (q a t b)))");
    let reversed = only_formula("(forall (a b t) (if (q a b t) (p a b t)))");
    assert_ne!(base.content_key(), swapped_time.content_key());
    assert_ne!(base.content_key(), reversed.content_key());
    assert_ne!(base, swapped_time);
    assert_ne!(base, reversed);
}

/// An inner binder shadows an outer one of the same name: renaming the inner variable keeps the
/// meaning, and referring to the outer variable instead changes it.
#[test]
fn an_inner_binder_shadows_the_outer_variable() {
    let shadowed = only_formula("(forall (x) (and (p x) (forall (x) (q x))))");
    let renamed = only_formula("(forall (x) (and (p x) (forall (y) (q y))))");
    let outer = only_formula("(forall (x) (and (p x) (forall (y) (q x))))");
    assert_eq!(shadowed.content_key(), renamed.content_key());
    assert_ne!(shadowed.content_key(), outer.content_key());
}

/// A document that is malformed or outside the supported structure fails with its location and
/// never yields a theory.
#[test]
fn malformed_documents_fail_with_module_and_location() {
    let cases: [(&str, &[&str]); 8] = [
        ("(forall (x) (p x)", &["doc:1:1", "never closed"]),
        ("(forall (x) (p x)))", &["doc:1:19", "unbalanced ')'"]),
        ("", &["no sentence"]),
        (
            "(forall (x) (and))",
            &["doc:1:", "and takes at least one sentence"],
        ),
        (
            "(cl:ttl \"urn:m\"\n (cl:outdiscourse p)\n (forall (x) (and (p x) (p x x))))",
            &["doc:3:", "module <urn:m>", "2 arguments here but to 1"],
        ),
        (
            "(cl:ttl \"urn:m\"\n (cl:outdiscourse p)\n (p ?v))",
            &["doc:3:", "`?v` is not bound"],
        ),
        (
            "(cl:ttl \"urn:m\"\n (cl:outdiscourse p)\n (forall (x) (q x)))",
            &["doc:3:", "`q` is applied but not listed in cl:outdiscourse"],
        ),
        (
            "(cl:ttl \"urn:m\" (cl:frob 1) (p a))",
            &["doc:1:", "unrecognized Common Logic form `cl:frob`"],
        ),
    ];
    for (text, expected) in cases {
        let error = read_external_clif("doc", text, NS).expect_err(text);
        for fragment in expected {
            assert!(
                error.message().contains(fragment),
                "{text:?}: {:?} lacks {fragment:?}",
                error.message()
            );
        }
    }
}

/// A native export is read from its payload and external CLIF from its sentences; neither is
/// ever read under the other's authority.
#[test]
fn authority_selects_exactly_one_reader() {
    let external = "(forall (x) (p x x))";
    assert_eq!(clif_authority(external), ClifAuthority::ExternalSource);
    let ClifDocument::External(theory) =
        read_clif("doc", external, NS, None).expect("an external document")
    else {
        panic!("external text was read as a native payload");
    };
    assert_eq!(theory.relations["p"].arity, 2);

    let export = crate::clif::project_clif(&super::tests::shape_program())
        .expect("a native export")
        .content;
    assert_eq!(clif_authority(&export), ClifAuthority::NativePayload);
    assert!(matches!(
        read_clif("doc", &export, NS, None).expect("the export reads"),
        ClifDocument::Native(..)
    ));
}
