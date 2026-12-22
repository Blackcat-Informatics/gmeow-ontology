// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use purrdf::{BlankScope, RdfDatasetBuilder};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const EX: &str = "http://example.org/";

/// Build a small default-graph dataset from `(s, p, o)` triples where each term is
/// `i:<iri>`, `l:<lexical>` (a plain literal), or `b:<label>`.
fn dataset(triples: &[(&str, &str, &str)]) -> std::sync::Arc<RdfDataset> {
    let mut b = RdfDatasetBuilder::new();
    let intern = |b: &mut RdfDatasetBuilder, t: &str| -> TermId {
        if let Some(rest) = t.strip_prefix("i:") {
            b.intern_iri(rest).unwrap()
        } else if let Some(rest) = t.strip_prefix("b:") {
            b.intern_blank(rest, BlankScope::DEFAULT).unwrap()
        } else if let Some(rest) = t.strip_prefix("l:") {
            b.intern_literal(purrdf::RdfLiteral::simple(rest.to_owned()))
                .unwrap()
        } else {
            panic!("bad test term {t}")
        }
    };
    for (s, p, o) in triples {
        let s = intern(&mut b, s);
        let pid = match p.strip_prefix("i:") {
            Some(rest) => b.intern_iri(rest).unwrap(),
            None => panic!("predicate must be i:<iri>"),
        };
        let o = intern(&mut b, o);
        b.push_quad(s, pid, o, None).unwrap();
    }
    b.freeze().expect("freeze")
}

#[test]
fn subjects_of_type_sorted_and_deduped() {
    let t = format!("i:{RDF_TYPE}");
    let cls = format!("i:{EX}Cls");
    let ds = dataset(&[
        (&format!("i:{EX}b"), &t, &cls),
        (&format!("i:{EX}a"), &t, &cls),
        (&format!("i:{EX}a"), &t, &cls),
    ]);
    let v = DslView::new(&ds);
    assert_eq!(
        v.subjects_of_type(&format!("{EX}Cls")),
        vec![format!("{EX}a"), format!("{EX}b")]
    );
}

#[test]
fn object_accessors() {
    let ds = dataset(&[
        (
            &format!("i:{EX}s"),
            &format!("i:{EX}p"),
            &format!("i:{EX}o"),
        ),
        (&format!("i:{EX}s"), &format!("i:{EX}lit"), "l:hello"),
    ]);
    let v = DslView::new(&ds);
    assert_eq!(
        v.object_iri(&format!("{EX}s"), &format!("{EX}p")),
        Some(format!("{EX}o"))
    );
    assert_eq!(
        v.object_literal(&format!("{EX}s"), &format!("{EX}lit")),
        Some("hello".to_owned())
    );
    assert_eq!(
        v.object_iri(&format!("{EX}s"), &format!("{EX}missing")),
        None
    );
}

#[test]
fn rdf_list_in_order_through_blanks() {
    let first = format!("i:{RDF_FIRST}");
    let rest = format!("i:{RDF_REST}");
    let nil = format!("i:{RDF_NIL}");
    // ( ex:x ex:y ) as _:l1 -> _:l2 -> nil
    let ds = dataset(&[
        ("b:l1", &first, &format!("i:{EX}x")),
        ("b:l1", &rest, "b:l2"),
        ("b:l2", &first, &format!("i:{EX}y")),
        ("b:l2", &rest, &nil),
    ]);
    let v = DslView::new(&ds);
    let head = DslTerm::Blank {
        label: "l1".to_owned(),
        scope: BlankScope::DEFAULT,
    };
    let items: Vec<String> = v
        .rdf_list(Some(&head))
        .into_iter()
        .filter_map(|t| t.as_iri().map(str::to_owned))
        .collect();
    assert_eq!(items, vec![format!("{EX}x"), format!("{EX}y")]);
}

#[test]
fn reified_statement_and_annotation_accessors_round_trip() {
    use purrdf::{RdfAnnotation, RdfLiteral, RdfReifier, RdfTerm, RdfTriple};

    let subj = format!("{EX}VirtualLocation");
    let pred = "http://www.w3.org/2004/02/skos/core#closeMatch";
    let obj = format!("{EX}Target");
    let reifier = RdfTerm::iri(format!("{EX}cell1"));
    let base = RdfTriple::new(RdfTerm::iri(&subj), pred, RdfTerm::iri(&obj));

    let mut b = RdfDatasetBuilder::new();
    b.push_owned_reifier(&RdfReifier::new(reifier.clone(), base))
        .unwrap();
    // An IRI annotation, two literal annotations under one predicate (multi), a typed
    // annotation (the grounding flag), and a numeric literal.
    b.push_owned_annotation(&RdfAnnotation::new(
        reifier.clone(),
        format!("{EX}justification"),
        RdfTerm::iri("https://w3id.org/semapv/vocab/ManualMappingCuration"),
    ))
    .unwrap();
    b.push_owned_annotation(&RdfAnnotation::new(
        reifier.clone(),
        format!("{EX}lossyDrop"),
        RdfTerm::literal(RdfLiteral::simple("beta")),
    ))
    .unwrap();
    b.push_owned_annotation(&RdfAnnotation::new(
        reifier.clone(),
        format!("{EX}lossyDrop"),
        RdfTerm::literal(RdfLiteral::simple("alpha")),
    ))
    .unwrap();
    b.push_owned_annotation(&RdfAnnotation::new(
        reifier.clone(),
        format!("{EX}confidence"),
        RdfTerm::literal(RdfLiteral::simple("0.9")),
    ))
    .unwrap();
    b.push_owned_annotation(&RdfAnnotation::new(
        reifier.clone(),
        RDF_TYPE,
        RdfTerm::iri(format!("{EX}GroundingCorrespondence")),
    ))
    .unwrap();
    let ds = b.freeze().expect("freeze rdf-1.2 dataset");
    let v = DslView::new(&ds);

    let stmts: Vec<_> = v.reified_statements().collect();
    assert_eq!(stmts.len(), 1);
    let stmt = &stmts[0];
    assert!(matches!(stmt.reifier(), TermRef::Iri(iri) if iri == format!("{EX}cell1")));
    let (s, p, o) = stmt.triple().unwrap();
    assert!(matches!(s, TermRef::Iri(iri) if iri == subj));
    assert!(matches!(p, TermRef::Iri(iri) if iri == pred));
    assert!(matches!(o, TermRef::Iri(iri) if iri == obj));

    assert_eq!(
        stmt.annotation_iri(&format!("{EX}justification")).unwrap(),
        Some("https://w3id.org/semapv/vocab/ManualMappingCuration")
    );
    assert_eq!(
        stmt.annotation_literal(&format!("{EX}confidence")).unwrap(),
        Some("0.9")
    );
    assert_eq!(
        stmt.annotation_literals(&format!("{EX}lossyDrop")).unwrap(),
        vec!["alpha".to_owned(), "beta".to_owned()]
    );
    assert!(stmt.annotation_has_type(&format!("{EX}GroundingCorrespondence")));
    assert!(!stmt.annotation_has_type(&format!("{EX}Nope")));
    // A predicate/reifier miss yields nothing.
    assert_eq!(stmt.annotation_iri(&format!("{EX}missing")).unwrap(), None);
}

/// Several distinct named classes under one spelling are all returned, sorted; the
/// reader makes no first-in-dataset-order choice.
#[test]
fn several_domains_of_one_spelling_are_all_returned_sorted() {
    let domain = format!("i:{}", gmeow_ns::LOGIC_DOMAIN);
    let ds = dataset(&[
        ("i:http://example.org/p", &domain, "i:http://example.org/B"),
        ("i:http://example.org/p", &domain, "i:http://example.org/A"),
    ]);
    let view = DslView::new(&ds);
    let signature = view
        .named_property_signature("http://example.org/p")
        .expect("two named domains are a valid signature");
    assert_eq!(
        signature.domain,
        vec![
            "http://example.org/A".to_owned(),
            "http://example.org/B".to_owned()
        ]
    );
}

/// A domain that is a class expression (a blank node here) is refused with a message
/// that says so, instead of reading as "no domain".
#[test]
fn class_expression_domain_is_refused_with_a_reason() {
    let domain = format!("i:{}", gmeow_ns::LOGIC_DOMAIN);
    let ds = dataset(&[("i:http://example.org/p", &domain, "b:expr")]);
    let view = DslView::new(&ds);
    let err = view
        .named_property_signature("http://example.org/p")
        .err()
        .expect("a blank-node domain is a class expression and is refused");
    assert!(
        err.to_string().contains("class expression"),
        "refusal must name the cause: {err}"
    );
}

/// A domain that is a `logic:unionOf` of named classes reads as its members, so a
/// union authored on a slice's domain is not refused and not read as "no domain".
#[test]
fn union_domain_of_named_classes_reads_its_members() {
    let domain = format!("i:{}", gmeow_ns::LOGIC_DOMAIN);
    let union = "i:https://blackcatinformatics.ca/logic/unionOf";
    let rdf_first = "i:http://www.w3.org/1999/02/22-rdf-syntax-ns#first";
    let rdf_rest = "i:http://www.w3.org/1999/02/22-rdf-syntax-ns#rest";
    let rdf_nil = "i:http://www.w3.org/1999/02/22-rdf-syntax-ns#nil";
    let ds = dataset(&[
        ("i:http://example.org/p", &domain, "b:u"),
        ("b:u", union, "b:l1"),
        ("b:l1", rdf_first, "i:http://example.org/B"),
        ("b:l1", rdf_rest, "b:l2"),
        ("b:l2", rdf_first, "i:http://example.org/A"),
        ("b:l2", rdf_rest, rdf_nil),
    ]);
    let view = DslView::new(&ds);
    let signature = view
        .named_property_signature("http://example.org/p")
        .expect("a union of named classes is a valid domain");
    assert_eq!(
        signature.domain,
        vec![
            "http://example.org/A".to_owned(),
            "http://example.org/B".to_owned()
        ]
    );
}

/// A union domain with a member that is itself an expression is refused, naming the
/// member rule, rather than silently dropping that member.
#[test]
fn union_domain_with_an_anonymous_member_is_refused() {
    let domain = format!("i:{}", gmeow_ns::LOGIC_DOMAIN);
    let union = "i:https://blackcatinformatics.ca/logic/unionOf";
    let rdf_first = "i:http://www.w3.org/1999/02/22-rdf-syntax-ns#first";
    let rdf_rest = "i:http://www.w3.org/1999/02/22-rdf-syntax-ns#rest";
    let rdf_nil = "i:http://www.w3.org/1999/02/22-rdf-syntax-ns#nil";
    let ds = dataset(&[
        ("i:http://example.org/p", &domain, "b:u"),
        ("b:u", union, "b:l1"),
        ("b:l1", rdf_first, "b:anon"),
        ("b:l1", rdf_rest, rdf_nil),
    ]);
    let view = DslView::new(&ds);
    let err = view
        .named_property_signature("http://example.org/p")
        .err()
        .expect("an anonymous union member is refused");
    assert!(
        err.to_string().contains("must be an IRI"),
        "refusal must name the member rule: {err}"
    );
}

/// Production code reads `rdfs:domain` and `rdfs:range` only in the files recorded
/// here. A new production file that names either spelling fails this test, so a new
/// authored-data read goes through `DslView::named_property_signature` or is recorded
/// deliberately. The list only shrinks as sites move to the shared reader.
#[test]
fn production_rdfs_domain_and_range_reads_are_ratcheted() {
    const RECORDED: &[&str] = &[
        "docs-model/src/describe.rs",
        "docs-model/src/svg.rs",
        "gmeow-dev-cli/src/dev_project.rs",
        "gmeow-dev-cli/src/dev_shapes.rs",
        "logic-compile/src/frontend/source_shapes.rs",
        "logic-compile/src/ingest/dataset.rs",
        "logic-compile/src/projections/correspondence_soundness.rs",
        "logic-compile/src/projections/edoal.rs",
        "logic-compile/src/projections/fno.rs",
        "logic-compile/src/projections/sparql.rs",
        "logic-compile/src/tptp/writer.rs",
        "logic/src/physical/seminaive/joint/families.rs",
        "logic/src/reason/dl.rs",
        "logic/src/reason/leave_one_out.rs",
        "logic/src/reason/refute/casesplit/empty_property.rs",
        "logic/src/reason/refute/casesplit.rs",
        "logic/src/reason/refute/datatype.rs",
        "logic/src/reason/schema.rs",
        "logic/src/reason/source_admission/accounting.rs",
        "math-lift/src/projection.rs",
        "ns/src/calculus.rs",
        "ns/src/lib.rs",
        "pipeline/src/projections.rs",
        "pipeline/src/scoreboards.rs",
        "pipeline/src/stages/constraint_shapes.rs",
        "pipeline/src/stages/correspondence_soundness.rs",
        "pipeline/src/stages/schema_compile/ontology.rs",
        "pipeline/src/stages/value_vocab.rs",
        "pipeline/src/transform.rs",
        "slice-quality/src/reasoner.rs",
        "validate/src/model.rs",
        "validate/src/repo_static.rs",
        "validate/src/slice_peerage.rs",
    ];
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .expect("crates directory exists");
    let mut found = BTreeSet::new();
    scan_for_rdfs_domain_or_range(&crates, &crates, &mut found);
    let recorded: BTreeSet<&str> = RECORDED.iter().copied().collect();
    let new: Vec<&String> = found
        .iter()
        .filter(|path| !recorded.contains(path.as_str()))
        .collect();
    assert!(
        new.is_empty(),
        "new production file(s) read rdfs:domain or rdfs:range outside the shared reader: {new:?}"
    );
}

fn scan_for_rdfs_domain_or_range(root: &Path, dir: &Path, found: &mut BTreeSet<String>) {
    let entries = std::fs::read_dir(dir).expect("readable crates directory");
    for entry in entries {
        let path: PathBuf = entry.expect("directory entry").path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name != "target" && name != "tests" && !name.starts_with('.') {
                scan_for_rdfs_domain_or_range(root, &path, found);
            }
            continue;
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !name.ends_with(".rs") || name.ends_with("tests.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("readable source file");
        if [
            "rdf-schema#domain",
            "rdf-schema#range",
            "RDFS_DOMAIN",
            "RDFS_RANGE",
        ]
        .iter()
        .any(|pattern| text.contains(pattern))
        {
            let relative = path.strip_prefix(root).expect("path under crates");
            found.insert(relative.to_string_lossy().replace('\\', "/"));
        }
    }
}
