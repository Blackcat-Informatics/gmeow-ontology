// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

const AUTHORITY_TERM: &str = "https://blackcatinformatics.ca/gmeow/Term";
const PRIOR_TERM_WIRE: &str = concat!(
    r#"{"digest":"blake3:"#,
    "0000000000000000000000000000000000000000000000000000000000000000",
    r#"","first_seen":"1.0.0"}"#,
);

fn authority_wire(terms: &str) -> String {
    format!(
        r#"{{"schema":"gmeow.term-content-authority.v1","release":"1.2.0","terms":{{{terms}}}}}"#
    )
}

#[test]
fn native_release_authority_preserves_canonical_wire_and_history() {
    let wire = authority_wire(&format!(r#""{AUTHORITY_TERM}":{PRIOR_TERM_WIRE}"#));
    let mut document = json::read_slice(wire.as_bytes(), json::Limits::DEFAULT)
        .expect("authored authority document");
    document["future"] = Value::Null;
    document["terms"][AUTHORITY_TERM]["future"] = Value::Array(Vec::new());
    let mut authority = ReleaseAuthority::from_json(&document).expect("named authority records");
    validate_release_authority(&authority).expect("authority domain admission");
    assert_eq!(json::record::to_vec(&authority), wire.as_bytes());
    assert!(authority.terms[AUTHORITY_TERM].changed_versions.is_empty());

    authority
        .terms
        .get_mut(AUTHORITY_TERM)
        .expect("selected term")
        .changed_versions = vec!["1.1.0".to_owned(), "1.2.0".to_owned()];
    let bytes = json::record::to_vec(&authority);
    let decoded: ReleaseAuthority = json::record::from_slice(&bytes).expect("complete authority");
    assert_eq!(decoded, authority);
    validate_release_authority(&decoded).expect("retained release history");
}

#[test]
fn native_release_authority_reader_refuses_ambiguous_or_invalid_evidence() {
    let wire = authority_wire(&format!(r#""{AUTHORITY_TERM}":{PRIOR_TERM_WIRE}"#));
    let root = tempfile::tempdir().expect("synthetic authority directory");
    let path = root.path().join(TERM_RELEASE_AUTHORITY_PATH);
    std::fs::create_dir_all(path.parent().expect("authority parent")).expect("authority parent");
    std::fs::write(&path, &wire).expect("valid authored authority");
    read_release_authority(root.path()).expect("valid evidence before mutations");

    for (name, bytes, message) in [
        (
            "duplicate schema",
            wire.replace(r#""schema":"#, r#""schema":"duplicate","schema":"#),
            "duplicate field",
        ),
        (
            "duplicate digest",
            wire.replace(r#""digest":"#, r#""digest":"duplicate","digest":"#),
            "duplicate field",
        ),
        (
            "duplicate term owner",
            authority_wire(&format!(
                r#""{AUTHORITY_TERM}":{PRIOR_TERM_WIRE},"{AUTHORITY_TERM}":{PRIOR_TERM_WIRE}"#
            )),
            "duplicate field",
        ),
        (
            "null history",
            wire.replace(
                r#""first_seen":"1.0.0""#,
                r#""first_seen":"1.0.0","changed_versions":null"#,
            ),
            "changed_versions",
        ),
        (
            "positional envelope",
            format!(
                r#"["gmeow.term-content-authority.v1","1.2.0",{{"{AUTHORITY_TERM}":{PRIOR_TERM_WIRE}}}]"#
            ),
            "authority object",
        ),
        (
            "positional term record",
            wire.replace(
                PRIOR_TERM_WIRE,
                &format!(r#"["blake3:{}","1.0.0",[]]"#, "0".repeat(64)),
            ),
            "prior term authority object",
        ),
        (
            "unsupported schema",
            wire.replace("gmeow.term-content-authority.v1", "future"),
            "declares schema",
        ),
        (
            "empty term inventory",
            authority_wire(""),
            "carries no term records",
        ),
    ] {
        std::fs::write(&path, bytes).expect("authored invalid evidence");
        let error = read_release_authority(root.path())
            .expect_err(name)
            .to_string();
        assert!(error.contains(message), "{name}: {error}");
    }
}

fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .expect("canonical repository root")
}

fn synthetic_manifest_dataset() -> Dataset {
    Dataset::parse_turtle(
            br#"
@prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .
@prefix logic: <https://blackcatinformatics.ca/logic/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .

<https://blackcatinformatics.ca/gmeow> owl:versionInfo "9.9.9" .
gmeow:SyntheticClass a owl:Class ; rdfs:label "Synthetic class" .
logic:syntheticProperty a owl:ObjectProperty ; rdfs:label "Synthetic property" .
gmeow:CanonicalClass a logic:Class ; rdfs:label "Canonical class" .
logic:canonicalObjectProperty a logic:ObjectProperty ; rdfs:label "Canonical object property" .
gmeow:canonicalDatatypeProperty a logic:DatatypeProperty ; rdfs:label "Canonical datatype property" .
gmeow:canonicalAnnotationProperty a logic:AnnotationProperty ; rdfs:label "Canonical annotation property" .
gmeow:canonicalIndividual a logic:NamedIndividual ; rdfs:label "Canonical individual" .
"#, None,
            "synthetic term manifest graph")
        .expect("parse synthetic term manifest graph")
}

fn digest_for(turtle: &[u8], term: &str) -> String {
    let dataset = Dataset::parse_turtle(turtle, None, "synthetic digest graph")
        .expect("parse synthetic digest graph");
    let quads: Vec<RdfQuad> = dataset
        .inner()
        .owned_quads()
        .filter(|quad| quad.graph_name.is_none())
        .collect();
    let mut index: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (position, quad) in quads.iter().enumerate() {
        if let Some(key) = subject_key(&quad.subject) {
            index.entry(key).or_default().push(position);
        }
    }
    definition_digest(&quads, &index, term).expect("definition digest")
}

#[test]
fn manifest_fanout_iri_is_auto_derived() {
    // The declared graph IRI must equal what the superset helper derives from the
    // committed path, so the fold reconstructs the committed 4th column.
    assert_eq!(
        crate::stages::superset::rdf_fanout_graph_iri(TERM_MANIFEST_RDF_PATH).as_deref(),
        Some(TERM_MANIFEST_GRAPH_IRI)
    );
}

#[test]
fn every_gmeow_typed_term_gets_a_digest() {
    let dataset = synthetic_manifest_dataset();
    let terms = documented_terms(&dataset).expect("documented terms");
    assert_eq!(terms.len(), 7, "the synthetic graph declares seven terms");
    let records =
        resolve_term_records(&dataset, &BTreeMap::new()).expect("resolve synthetic manifest");
    let text = manifest_nquads(&records);
    for term in &terms {
        assert!(
            text.contains(&format!("<{term}> <{DEFINITION_DIGEST}>")),
            "missing definition digest for term {term}"
        );
    }
    // Every quad carries the fanout 4th column and a blake3 digest is present.
    assert!(text.contains(TERM_MANIFEST_GRAPH_IRI));
    assert!(text.contains("blake3:"));
}

#[test]
fn term_manifest_includes_all_registered_grounding_namespaces() {
    let dataset = Dataset::parse_turtle(
        br#"
        @prefix l: <https://blackcatinformatics.ca/logic/> .
        @prefix m: <https://blackcatinformatics.ca/math/> .
        @prefix lang: <https://blackcatinformatics.ca/lang/> .
        @prefix g: <https://blackcatinformatics.ca/gmeow/> .
        @prefix owl: <http://www.w3.org/2002/07/owl#> .
        <https://blackcatinformatics.ca/gmeow> owl:versionInfo "1.0.0" .
        l:Example a l:Class . m:Example a l:Class .
        lang:Example a l:Class . g:Example a l:Class .
        <https://example.org/Other> a l:Class .
    "#,
        None,
        "synthetic registered namespaces",
    )
    .unwrap();
    let records = resolve_term_records(&dataset, &BTreeMap::new()).unwrap();
    assert_eq!(records.len(), 4);
    for namespace in gmeow_ns::TERM_NAMESPACES {
        let term = format!("{namespace}Example");
        assert!(records[&term].digest.starts_with("blake3:"));
    }
}

/// Term pages and digests must agree for named individuals that project as
/// classes. A worked example has no owner, and a declared class keeps its rank.
#[test]
fn projected_sort_instances_have_matching_term_pages_and_digests() {
    use gmeow_docs::model::DocTermCategory;
    let root = tempfile::tempdir().expect("synthetic slice root");
    let dir = root.path().join("example");
    std::fs::create_dir(&dir).expect("slice directory");
    std::fs::write(
        dir.join("manifest.ttl"),
        r#"
        @prefix g: <https://blackcatinformatics.ca/gmeow/> .
        <https://blackcatinformatics.ca/gmeow/slices/example> a g:Slice ; g:sliceTier g:tierCore ;
            <http://purl.org/dc/terms/creator> "Test Author" .
    "#,
    )
    .expect("manifest");
    let module = r#"
        @prefix g: <https://blackcatinformatics.ca/gmeow/> .
        @prefix l: <https://blackcatinformatics.ca/logic/> .
        @prefix r: <http://www.w3.org/2000/01/rdf-schema#> .
        @prefix s: <http://www.w3.org/2004/02/skos/core#> .
        @prefix owner: <https://blackcatinformatics.ca/gmeow/slices/> .
        g:relation a l:Type ; r:isDefinedBy owner:example ; r:label "relation" ; s:definition "A relation." .
        g:order a l:QualityValue ; r:isDefinedBy owner:example ; r:label "order" ; s:definition "An order." .
        g:ready a l:Situation ; r:isDefinedBy owner:example ; r:label "ready" ; s:definition "Readiness." .
        g:Failure a l:Situation, l:Class ; r:isDefinedBy owner:example ; r:label "failure" ; s:definition "A failure." .
        g:example a l:Type .
    "#;
    std::fs::write(dir.join("module.ttl"), module).expect("module");
    let model = gmeow_docs::DocsModel::from_slice_dir(root.path()).expect("slice documentation");
    let dataset =
        Dataset::parse_turtle(module.as_bytes(), None, "synthetic sorts").expect("module");
    let terms = documented_terms(&dataset).expect("manifest selection");
    assert_eq!(terms.len(), 4);
    assert_eq!(model.terms.len(), terms.len());
    for term in &model.terms {
        assert!(terms.contains(&term.iri));
        let category = if term.iri.ends_with("/Failure") {
            DocTermCategory::Class
        } else {
            DocTermCategory::Individual
        };
        assert_eq!(term.category, category);
    }
}

#[test]
fn digest_excludes_provenance_predicates() {
    // A term's digest is over its defining triples only; adding a provenance
    // predicate (e.g. addedInVersion) must not change it.
    let term = "https://blackcatinformatics.ca/gmeow/SyntheticTerm";
    let base = br#"
@prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
gmeow:SyntheticTerm a owl:Class ; rdfs:label "Stable definition" .
"#;
    let with_provenance = br#"
@prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
gmeow:SyntheticTerm a owl:Class ;
    rdfs:label "Stable definition" ;
    gmeow:addedInVersion "9.9.9" ;
    gmeow:definitionDigest "blake3:prior" .
"#;
    let without = digest_for(base, term);
    let with = digest_for(with_provenance, term);
    assert_eq!(
        without, with,
        "provenance must not perturb definition identity"
    );
    assert!(without.starts_with("blake3:"));
}

#[test]
fn generated_manifest_is_not_a_stage_input() {
    let root = repo_root();
    let files = TermManifestStage::new()
        .input_files(&root)
        .expect("term-manifest inputs");
    assert!(
        files.contains(&root.join(TERM_RELEASE_AUTHORITY_PATH)),
        "the tracked previous-release authority must salt the stage"
    );
    assert!(
        !files.contains(&root.join(TERM_MANIFEST_RDF_PATH)),
        "the stage's ignored generated output must never feed its semantic history"
    );
}

fn one_term_dataset(release: &str, label: &str, authored_note: Option<&str>) -> Dataset {
    let authored = authored_note.map_or_else(String::new, |note| {
        format!(
            r#"
    gmeow:hasChangelogEntry [
        a gmeow:ChangelogEntry ;
        gmeow:entryVersion "1.0.0" ;
        gmeow:entryNote "{note}" ] ;"#
        )
    });
    let turtle = format!(
        r#"
@prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .

<https://blackcatinformatics.ca/gmeow> owl:versionInfo "{release}" .
gmeow:BoundaryTerm a owl:Class ;
    rdfs:label "{label}" ;{authored}
    gmeow:addedInVersion "1.0.0" .
"#
    );
    Dataset::parse_turtle(turtle.as_bytes(), None, "release-boundary term graph")
        .expect("parse release-boundary term graph")
}

#[test]
fn real_definition_change_persists_on_the_second_fixed_point() {
    let before = one_term_dataset("1.0.0", "Before release", None);
    let authority = resolve_term_records(&before, &BTreeMap::new()).expect("seed previous release");
    let after = one_term_dataset("1.1.0", "After release", None);

    let first = render_with_authority(&after, &authority).expect("first post-change render");
    let second = render_with_authority(&after, &authority).expect("warm fixed-point render");
    assert_eq!(
        first, second,
        "the materialized first output must not become the next run's semantic prior"
    );
    let text = String::from_utf8(first).expect("manifest is UTF-8 N-Quads");
    assert!(text.contains(HAS_CHANGELOG_ENTRY), "{text}");
    assert!(
        text.contains(&format!("<{ENTRY_VERSION}> \"1.1.0\"")),
        "{text}"
    );
    assert_eq!(
        text.matches(CHANGE_NOTE).count(),
        1,
        "one real changed term produces one persistent computed entry"
    );
}

/// Preserve release history across refusal, advancement and no-op publication on tiny data.
#[test]
fn release_authority_is_ordered_and_same_release_rewrites_fail_closed() {
    let guard = tempfile::tempdir().expect("release authority repo");
    let root = guard.path();
    let initial = one_term_dataset("1.0.0", "Accepted definition", None);
    let (release, terms, wrote) = publish_release_authority(root, true, || Ok(initial))
        .expect("bootstrap accepted release from a synthetic dataset");
    assert_eq!((release.as_str(), terms, wrote), ("1.0.0", 1, true));
    let path = root.join(TERM_RELEASE_AUTHORITY_PATH);
    let accepted = std::fs::read(&path).expect("accepted authority bytes");
    let error = publish_release_authority(root, true, || {
        panic!("a refused bootstrap must not invoke the dataset loader")
    })
    .expect_err("bootstrap must never overwrite an accepted authority")
    .to_string();
    assert!(error.contains("refusing to bootstrap"), "{error}");
    assert_eq!(
        std::fs::read(&path).expect("authority after bootstrap refusal"),
        accepted
    );
    assert_eq!(
        accepted.iter().filter(|byte| **byte == b'\n').count(),
        1,
        "tracked authority uses one compact JSON record plus its terminal newline"
    );

    let accepted_authority = read_release_authority(root).expect("read accepted authority");
    let older = one_term_dataset("0.9.0", "Older source", None);
    let error = release_boundary_order(&older, &accepted_authority)
        .expect_err("an ontology older than its authority must fail closed")
        .to_string();
    assert!(error.contains("future evidence"), "{error}");

    let rewritten = one_term_dataset("1.0.0", "Unreleased rewrite", None);
    let error = publish_release_authority(root, false, || Ok(rewritten))
        .expect_err("same-release content must not move accepted authority")
        .to_string();
    assert!(error.contains("unchanged ontology release"), "{error}");
    assert_eq!(
        std::fs::read(&path).expect("authority after refusal"),
        accepted,
        "a refused refresh preserves every accepted byte"
    );

    let next = one_term_dataset("1.1.0", "Accepted next definition", None);
    let (release, terms, wrote) = publish_release_authority(root, false, || Ok(next))
        .expect("advance at newer release from a synthetic dataset");
    assert_eq!((release.as_str(), terms, wrote), ("1.1.0", 1, true));
    let advanced = std::fs::read(&path).expect("advanced authority bytes");
    assert_ne!(
        advanced, accepted,
        "a new release advances authority identity"
    );
    let unchanged = one_term_dataset("1.1.0", "Accepted next definition", None);
    let (_, _, wrote) = publish_release_authority(root, false, || Ok(unchanged))
        .expect("same-release fixed-point no-op");
    assert!(
        !wrote,
        "an identical same-release refresh must not rewrite bytes"
    );
    assert_eq!(
        std::fs::read(&path).expect("authority after no-op"),
        advanced,
        "same-release no-op preserves authority identity"
    );
}

/// Read the same accepted authority before and after writing synthetic output, preserving docs.
#[test]
fn fresh_and_warm_fixed_points_render_byte_identical_term_docs() {
    let guard = tempfile::tempdir().expect("synthetic clean worktree");
    let root = guard.path();
    let before = one_term_dataset("1.0.0", "Before release", None);
    let prior = resolve_term_records(&before, &BTreeMap::new())
        .expect("accepted synthetic previous release");
    let authority = ReleaseAuthority {
        schema: TERM_RELEASE_AUTHORITY_SCHEMA.to_string(),
        release: "1.0.0".to_string(),
        terms: prior.clone(),
    };
    validate_release_authority(&authority).expect("valid synthetic release authority");
    let authority_path = root.join(TERM_RELEASE_AUTHORITY_PATH);
    std::fs::create_dir_all(authority_path.parent().expect("authority parent"))
        .expect("authority directory");
    std::fs::write(&authority_path, json::write_pretty(&authority.to_json()))
        .expect("write synthetic authority");
    let after = one_term_dataset("1.1.0", "After release", None);

    // The tiny fixture contains only release evidence. Explicit synthetic data
    // supplies the terms; no test discovers or compiles repository sources.
    let materialized = root.join(TERM_MANIFEST_RDF_PATH);
    assert!(
        !materialized.exists(),
        "fresh synthetic worktree starts with no generated manifest"
    );

    let fresh_authority = read_release_authority(root).expect("authority before output");
    release_boundary_order(&after, &fresh_authority).expect("newer synthetic release");
    let fresh = render_with_authority(&after, &fresh_authority.terms)
        .expect("render the supplied one-term dataset");
    std::fs::create_dir_all(materialized.parent().expect("manifest parent"))
        .expect("first materialization directory");
    std::fs::write(&materialized, &fresh).expect("materialize first manifest output");
    let warm_authority = read_release_authority(root).expect("authority after output");
    release_boundary_order(&after, &warm_authority).expect("same synthetic release boundary");
    let warm = render_with_authority(&after, &warm_authority.terms)
        .expect("render again from the supplied dataset and accepted authority");
    assert_eq!(fresh, warm, "manifest bytes must be fixed-point stable");
    assert_eq!(
        std::fs::read(&materialized).expect("read first materialization"),
        fresh,
        "warm rendering must neither read back nor rewrite the first generated output"
    );

    let fresh_records = resolve_term_records(&after, &prior).expect("fresh resolved records");
    let warm_records = resolve_term_records(&after, &prior).expect("warm resolved records");
    assert_eq!(
        canonical_manifest_bytes(&manifest_nquads(&fresh_records))
            .expect("fresh canonical manifest"),
        fresh
    );
    assert_eq!(
        canonical_manifest_bytes(&manifest_nquads(&warm_records)).expect("warm canonical manifest"),
        warm
    );

    /// Render the synthetic term and changelog pages with distinct authored and computed notes.
    fn docs_pages(records: &BTreeMap<String, PriorTerm>) -> (String, String) {
        let term_iri = format!("{}BoundaryTerm", gmeow_ns::GMEOW_NS);
        let record = records.get(&term_iri).expect("BoundaryTerm record");
        let mut changelog = vec![gmeow_docs::model::DocChangelogEntry {
            version: "1.1.0".to_string(),
            note: Some("Authored release note.".to_string()),
            source: gmeow_docs::model::DocChangelogSource::Authored,
        }];
        changelog.extend(record.changed_versions.iter().map(|version| {
            gmeow_docs::model::DocChangelogEntry {
                version: version.clone(),
                note: Some(CHANGE_NOTE.to_string()),
                source: gmeow_docs::model::DocChangelogSource::Computed,
            }
        }));
        let term = gmeow_docs::model::DocTerm {
            iri: term_iri,
            curie: "gmeow:BoundaryTerm".to_string(),
            label: Some("After release".to_string()),
            category: gmeow_docs::model::DocTermCategory::Class,
            content_digest: record.digest.clone(),
            added_in_version: Some(record.first_seen.clone()),
            changelog,
            ..Default::default()
        };
        let slug = gmeow_docs::slug::term_slug(&term);
        let model = gmeow_docs::DocsModel {
            title: "Synthetic lifecycle".to_string(),
            version: "1.1.0".to_string(),
            terms: vec![term],
            ..Default::default()
        };
        (
            gmeow_docs::to_markdown(&model, &gmeow_docs::Page::Term(slug))
                .expect("the selected term manifest page renders"),
            gmeow_docs::to_markdown(&model, &gmeow_docs::Page::Changelog)
                .expect("the authored changelog renders"),
        )
    }

    let (fresh_page, fresh_changelog) = docs_pages(&fresh_records);
    let (warm_page, warm_changelog) = docs_pages(&warm_records);
    assert_eq!(
        fresh_page.as_bytes(),
        warm_page.as_bytes(),
        "term documentation must be byte-identical before and after materialization"
    );
    assert_eq!(
        fresh_changelog.as_bytes(),
        warm_changelog.as_bytes(),
        "global changelog must be byte-identical before and after materialization"
    );
    for (surface, markdown) in [
        ("term page", &fresh_page),
        ("global changelog", &fresh_changelog),
    ] {
        let authored = markdown.find("(authored)").unwrap_or_else(|| {
            panic!("authored changelog identity must be visible on the {surface}")
        });
        let computed = markdown.find("(computed)").unwrap_or_else(|| {
            panic!("computed changelog identity must be visible on the {surface}")
        });
        assert!(
            authored < computed,
            "same-version authored and computed entries must remain distinct and deterministic \
                 on the {surface}"
        );
    }
}
