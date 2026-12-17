// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use std::path::PathBuf;

use super::*;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn pinned_sources() -> (Pin, Sources) {
    let pin = Pin::loze();
    let sources = Sources::read(&repo_root().join(SOURCE_DIR), &pin)
        .expect("the vendored pinned source is present");
    (pin, sources)
}

/// A pin whose digests describe `sources`, so only structural checks can fail.
fn rebased(pin: &Pin, sources: &Sources) -> Pin {
    let mut pin = pin.clone();
    for (module, bytes) in pin.modules.iter_mut().zip(&sources.modules) {
        module.sha256 = bytes_digest(bytes);
    }
    pin.rule_sha256 = bytes_digest(&sources.rule);
    pin
}

fn kinds(inventory: &Inventory) -> BTreeSet<ViolationKind> {
    inventory.findings().iter().map(|v| v.kind).collect()
}

fn edited(sources: &Sources, module: usize, from: &str, to: &str) -> Sources {
    let mut modules = sources.modules.clone();
    let text = String::from_utf8(modules[module].clone()).expect("modules are UTF-8");
    assert!(
        text.contains(from),
        "fixture edit target `{from}` is present"
    );
    modules[module] = text.replacen(from, to, 1).into_bytes();
    Sources {
        modules,
        rule: sources.rule.clone(),
    }
}

/// The pinned release derives the baseline: 63, 8, 15, 9 and 14 named constructs, 109 in
/// total, with no finding, and the committed inventory is exactly this derivation.
#[test]
fn pinned_source_derives_the_baseline_and_matches_the_committed_inventory() {
    let (pin, sources) = pinned_sources();
    let inventory = derive(&pin, &sources).expect("the pinned source parses");
    assert!(
        inventory.findings().is_empty(),
        "{:?}",
        inventory.findings()
    );
    let counts: Vec<usize> = inventory
        .modules()
        .iter()
        .map(|m| m.named_constructs)
        .collect();
    assert_eq!(counts, [63, 8, 15, 9, 14]);
    assert_eq!(inventory.named_constructs, 109);
    let committed = std::fs::read_to_string(repo_root().join(INVENTORY_PATH))
        .expect("the inventory is published");
    assert_eq!(
        committed,
        gmeow_dev_support::dev_common::pretty_json(&inventory, "inventory").expect("renders")
    );
}

/// Every row names its module, that module's digest and an owning construct; axioms are owned
/// by the named construct that authors them, including the anonymous ones and both independent
/// partitions of the particular.
#[test]
fn rows_carry_provenance_and_attach_laws_to_their_owners() {
    let (pin, sources) = pinned_sources();
    let inventory = derive(&pin, &sources).expect("the pinned source parses");
    for row in inventory.rows() {
        assert!(!row.module.is_empty() && row.module_sha256.len() == 64 && !row.owner.is_empty());
    }
    let ns = |local: &str| format!("{NAMESPACE}{local}");
    let axioms = |owner: &str, form: &str| {
        inventory
            .rows()
            .iter()
            .filter(|r| r.target == Target::Axiom && r.owner == ns(owner) && r.form == form)
            .collect::<Vec<_>>()
    };
    let particular = axioms("Particular", "partition");
    assert_eq!(particular.len(), 2);
    assert!(
        particular
            .iter()
            .all(|r| r.partition.map(|p| p.of) == Some(2))
    );
    assert_eq!(axioms("isDeterminationOf", "transitive").len(), 1);
    assert_eq!(axioms("hasConcretization", "inverse-of").len(), 1);
    let substance = axioms("Substance", "sub-class-of");
    assert!(
        substance
            .iter()
            .any(|r| r.anonymous && r.detail.contains("unionOf"))
    );
    assert!(substance.iter().any(|r| !r.anonymous));
    assert!(inventory.rows().iter().all(|r| match r.target {
        Target::Definition => r.commitment == Some(Commitment::DefinitionOnly),
        Target::Axiom | Target::Rule => r.commitment == Some(Commitment::FormalAxiom),
        Target::Named => r.commitment.is_none(),
    }));
    let rule: Vec<&Row> = inventory
        .rows()
        .iter()
        .filter(|r| r.target == Target::Rule)
        .collect();
    assert_eq!(rule.len(), 1);
    assert_eq!(rule[0].module_sha256, RULE_SHA256);
    assert!(rule[0].detail.contains(&ns("isDeterminationOf")));
}

/// Removing one upstream IRI and duplicating another keeps every per-module count and the
/// total at the baseline, and the check still fails on the duplicate; removal alone fails the
/// counts.
#[test]
fn removed_and_duplicated_iri_fails_even_when_the_total_stays_109() {
    let (pin, sources) = pinned_sources();
    // `Aggregate` leaves the foundation and `Group`, declared by the social extension, is
    // declared a second time there.
    let fixture = edited(
        &sources,
        0,
        "loze:Aggregate a owl:Class ;",
        "loze:Group a owl:Class ;",
    );
    let inventory = derive(&rebased(&pin, &fixture), &fixture).expect("the fixture parses");
    assert_eq!(inventory.named_constructs, 109);
    assert_eq!(
        kinds(&inventory),
        BTreeSet::from([ViolationKind::DuplicateIri])
    );

    let removal = edited(
        &sources,
        0,
        "loze:Aggregate a owl:Class ;",
        "loze:Aggregate a owl:NamedIndividual ;",
    );
    let inventory = derive(&rebased(&pin, &removal), &removal).expect("the fixture parses");
    assert!(kinds(&inventory).contains(&ViolationKind::ModuleCount));
    assert!(kinds(&inventory).contains(&ViolationKind::TotalCount));
}

/// A module that differs from the pinned bytes fails on its digest, whatever it contains.
#[test]
fn drifted_module_bytes_fail_the_digest_check() {
    let (pin, sources) = pinned_sources();
    let fixture = edited(&sources, 2, "Temporal Relations", "Temporal Relation");
    let inventory = derive(&pin, &fixture).expect("the fixture parses");
    assert_eq!(kinds(&inventory), BTreeSet::from([ViolationKind::Digest]));
}

/// An anonymous node no named construct owns, a statement the derivation cannot classify and a
/// rule that mentions an undeclared construct are findings, never silently dropped.
#[test]
fn unowned_unclassified_and_unresolved_statements_are_findings() {
    let pin = Pin {
        modules: vec![ModuleSpec {
            key: "mini".to_owned(),
            file: "mini.ttl".to_owned(),
            ontology_iri: format!("{NAMESPACE}mini"),
            sha256: String::new(),
            baseline: 1,
        }],
        total: 1,
        ..Pin::loze()
    };
    let module = format!(
        "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n\
         @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
         <{ns}mini> a owl:Ontology .\n\
         <{ns}A> a owl:Class ; owl:hasKey ( <{ns}p> ) .\n\
         [] a owl:Class ; owl:unionOf ( <{ns}A> ) .\n",
        ns = NAMESPACE
    );
    let rule = format!(
        "CONSTRUCT {{ ?x <{ns}A> ?y . }} WHERE {{ ?x <{ns}Missing> ?y }}",
        ns = NAMESPACE
    );
    let sources = Sources {
        modules: vec![module.into_bytes()],
        rule: rule.into_bytes(),
    };
    let inventory = derive(&rebased(&pin, &sources), &sources).expect("the fixture parses");
    assert_eq!(
        kinds(&inventory),
        BTreeSet::from([
            ViolationKind::Unclassified,
            ViolationKind::UnownedAnonymous,
            ViolationKind::Rule
        ])
    );
}

/// Deriving and checking never modify the pinned source: the
/// check succeeds and every pinned file is byte-identical afterwards.
#[test]
fn check_leaves_the_pinned_source_untouched() {
    let (pin, _) = pinned_sources();
    let dir = repo_root().join(SOURCE_DIR);
    let snapshot = || {
        pin.modules
            .iter()
            .map(|m| m.file.clone())
            .chain([pin.rule_path.clone()])
            .map(|f| bytes_digest(&std::fs::read(dir.join(&f)).expect("pinned file")))
            .collect::<Vec<_>>()
    };
    let before = snapshot();
    execute(&repo_root(), Mode::Check).expect("the committed inventory matches the pinned source");
    assert_eq!(before, snapshot());
}
