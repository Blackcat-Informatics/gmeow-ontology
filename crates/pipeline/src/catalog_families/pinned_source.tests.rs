// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Pinned-source admission over a miniature synthetic release: two modules, a rule file, a
//! derived inventory, a registry and a citation ledger. No repository corpus is consumed.

use super::*;
use crate::catalog_families::{catalog_families_from_dataset, native_kernel};

const LOGIC: &str = "https://blackcatinformatics.ca/gmeow/slices/logic";
const SOURCE: &str = "https://example.org/rel/tree/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const NS: &str = "https://t.example/";

struct Release {
    dir: tempfile::TempDir,
    inventory: serde_json::Value,
}

fn module_ttl(ontology: &str, imports: Option<&str>, names: &[&str]) -> String {
    let mut text = String::from(
        "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n@prefix t: <https://t.example/> .\n",
    );
    text += &format!("<{ontology}> a owl:Ontology");
    if let Some(import) = imports {
        text += &format!(" ; owl:imports <{import}>");
    }
    text += " .\n";
    for name in names {
        text += &format!("t:{name} a owl:Class .\n");
    }
    text
}

impl Release {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("scratch directory");
        let foundation = module_ttl("https://t.example/", None, &["A", "B"]);
        let extension = module_ttl("https://t.example/ext", Some("https://t.example/"), &["C"]);
        let write = |name: &str, text: &str| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().expect("has parent")).expect("mkdir");
            std::fs::write(path, text).expect("write");
        };
        write("imports/t/foundation.ttl", &foundation);
        write("imports/t/ext.ttl", &extension);
        write("imports/t/rule.rq", "CONSTRUCT {} WHERE {}");
        write(
            "metadata/references.ttl",
            &format!(
                "@prefix g: <https://blackcatinformatics.ca/gmeow/> .\n<urn:act> a g:CitationAct ; g:citedEntity <{SOURCE}> .\n"
            ),
        );
        let (f, e) = (
            bytes_digest(foundation.as_bytes()),
            bytes_digest(extension.as_bytes()),
        );
        let row = |iri: &str, key: &str, sha: &str| serde_json::json!({"target":"named","module":key,"module_sha256":sha,"owner":iri});
        let inventory = serde_json::json!({
            "schema": INVENTORY_SCHEMA,
            "source": {"commit": "a".repeat(40)},
            "modules": [
                {"key":"f","file":"foundation.ttl","ontology_iri":"https://t.example/","sha256":f,"named_constructs":2},
                {"key":"e","file":"ext.ttl","ontology_iri":"https://t.example/ext","sha256":e,"named_constructs":1}
            ],
            "rule": {"file":"rule.rq","sha256":bytes_digest(b"CONSTRUCT {} WHERE {}")},
            "rows": [
                row("https://t.example/A","f",&f), row("https://t.example/B","f",&f),
                row("https://t.example/C","e",&e)
            ]
        });
        let release = Self { dir, inventory };
        release.write_inventory();
        release
    }

    fn write_inventory(&self) {
        std::fs::write(
            self.dir.path().join("imports/t/inventory.json"),
            serde_json::to_vec(&self.inventory).expect("json"),
        )
        .expect("write inventory");
    }

    fn registry_ttl(&self, owners: &str) -> String {
        let read = |name: &str| {
            bytes_digest(&std::fs::read(self.dir.path().join(name)).expect("vendored file"))
        };
        format!(
            r#"@prefix g: <https://blackcatinformatics.ca/gmeow/> .
@prefix dcterms: <http://purl.org/dc/terms/> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
<urn:family> a g:CatalogFamily, g:NativeKernelCatalogGuard ; g:catalogFamilyName "T" ;
    g:catalogNamespace "{NS}"^^xsd:anyURI ; g:catalogOwner {owners} ;
    g:catalogTargetMinimum 1 ; g:catalogSource <{SOURCE}> .
<{SOURCE}> a g:CatalogSource, g:CreativeWork ;
    g:versionFingerprint "swh:1:rev:{rev}" ; dcterms:license <{LICENSE}> ;
    g:attributionText "T credit" ; g:attributionUrl "https://t.example/"^^xsd:anyURI ;
    g:sourceInventory "imports/t/inventory.json" ;
    g:sourceModule <urn:m:f>, <urn:m:e> ; g:sourceRule <urn:rule> .
<urn:m:f> a g:CatalogSourceModule ; g:moduleOntology <https://t.example/> ;
    g:moduleNamedCount 2 ; dcterms:license <{LICENSE}> ;
    g:sourceLocation "imports/t/foundation.ttl" ;
    g:contentDigest "{f}"^^g:sha256Digest .
<urn:m:e> a g:CatalogSourceModule ; g:moduleOntology <https://t.example/ext> ;
    g:moduleImports <https://t.example/> ; g:moduleNamedCount 1 ;
    dcterms:license <{LICENSE}> ; g:sourceLocation "imports/t/ext.ttl" ;
    g:contentDigest "{e}"^^g:sha256Digest .
<urn:rule> dcterms:license <{LICENSE}> ; g:sourceLocation "imports/t/rule.rq" ;
    g:contentDigest "{r}"^^g:sha256Digest .
"#,
            rev = "a".repeat(40),
            f = read("imports/t/foundation.ttl"),
            e = read("imports/t/ext.ttl"),
            r = read("imports/t/rule.rq"),
        )
    }

    fn load(
        &self,
        ttl: &str,
    ) -> (
        CatalogRegistry,
        Result<Vec<PinnedSource>, gmeow_errors::Diag>,
    ) {
        let dataset = purrdf::parse_dataset(ttl.as_bytes(), "text/turtle", None).expect("registry");
        let families = catalog_families_from_dataset(&dataset).expect("families");
        let pins = pinned_sources_from_dataset(&dataset, &families);
        let registry = CatalogRegistry {
            families,
            exemptions: Vec::new(),
            native_kernel_families: native_kernel::families_from_dataset(&dataset).expect("guards"),
        };
        (registry, pins)
    }

    fn admit(
        &self,
        ttl: &str,
        rows: &[(&str, &str)],
        evidence: &[NativeKernelEvidence],
    ) -> Result<Vec<SourceTrace>, gmeow_errors::Diag> {
        let (registry, pins) = self.load(ttl);
        admit(
            self.dir.path(),
            &registry,
            &pins?,
            &rows.iter().copied(),
            evidence,
        )
    }
}

fn proof(correspondence: &str, owner: &str) -> NativeKernelEvidence {
    NativeKernelEvidence {
        family: "urn:family".into(),
        correspondence: correspondence.into(),
        semantic_key: "k".into(),
        source: "urn:src".into(),
        target: "https://t.example/A".into(),
        source_owner: LOGIC.into(),
        source_role: "module".into(),
        source_types: BTreeSet::new(),
        source_path: "slices/grounding/logic/module.ttl".into(),
        source_digest: "0".repeat(64),
        artifact_owner: owner.into(),
        artifact_path: "slices/grounding/logic/mappings/x.ttl".into(),
        artifact_digest: "0".repeat(64),
    }
}

fn message(result: Result<impl std::fmt::Debug, gmeow_errors::Diag>) -> String {
    result.expect_err("admission must refuse").to_string()
}

/// A complete release admits a row and a cited source can be followed to its module, target
/// and native owner.
#[test]
fn admitted_row_is_followed_from_cited_source_to_module_target_and_owner() {
    let release = Release::new();
    let ttl = release.registry_ttl(&format!("<{LOGIC}>"));
    let traces = release
        .admit(
            &ttl,
            &[("urn:c", "https://t.example/C")],
            &[proof("urn:c", LOGIC)],
        )
        .expect("complete release admits");
    let followed: Vec<_> = follow_cited_source(&traces, SOURCE).collect();
    assert_eq!(followed.len(), 1);
    assert_eq!(followed[0].module, "https://t.example/ext");
    assert_eq!(followed[0].target, "https://t.example/C");
    assert_eq!(followed[0].native_owner, LOGIC);
}

/// Removing one IRI and duplicating another keeps the total at three; the duplicate and the
/// per-module count each refuse it.
#[test]
fn removed_and_duplicated_iri_is_refused_at_an_unchanged_total() {
    let mut release = Release::new();
    let ttl = release.registry_ttl(&format!("<{LOGIC}>"));
    let rows = release.inventory["rows"].as_array_mut().expect("rows");
    let duplicate = rows[0].clone();
    rows[1] = duplicate;
    release.write_inventory();
    let text = message(release.admit(&ttl, &[], &[]));
    assert!(text.contains("declared twice"), "{text}");
}

/// Dropping an IRI without a duplicate leaves a module below its pinned count.
#[test]
fn removed_iri_leaves_module_below_its_pinned_count() {
    let mut release = Release::new();
    let ttl = release.registry_ttl(&format!("<{LOGIC}>"));
    release.inventory["rows"]
        .as_array_mut()
        .expect("rows")
        .pop();
    release.write_inventory();
    let text = message(release.admit(&ttl, &[], &[]));
    assert!(text.contains("an IRI was removed or added"), "{text}");
}

/// A vendored module whose bytes differ from the pinned digest is a wrong module identity.
#[test]
fn changed_module_bytes_are_a_wrong_module_identity() {
    let release = Release::new();
    let ttl = release.registry_ttl(&format!("<{LOGIC}>"));
    std::fs::write(
        release.dir.path().join("imports/t/ext.ttl"),
        module_ttl(
            "https://t.example/ext",
            Some("https://t.example/"),
            &["C", "D"],
        ),
    )
    .expect("tamper");
    let text = message(release.admit(&ttl, &[], &[]));
    assert!(text.contains("wrong module identity"), "{text}");
}

/// An inventory row attributed to a module with another digest is a wrong module identity.
#[test]
fn row_attributed_to_another_module_digest_is_refused() {
    let mut release = Release::new();
    let ttl = release.registry_ttl(&format!("<{LOGIC}>"));
    release.inventory["rows"][2]["module_sha256"] = "f".repeat(64).into();
    release.write_inventory();
    let text = message(release.admit(&ttl, &[], &[]));
    assert!(text.contains("wrong module identity"), "{text}");
}

/// One IRI declared by two modules, a family with two owners and a pin shared by two
/// families each leave a target without one owner.
#[test]
fn ambiguous_owner_is_refused() {
    let mut release = Release::new();
    let ttl = release.registry_ttl(&format!("<{LOGIC}>"));
    let rows = release.inventory["rows"].as_array_mut().expect("rows");
    let mut moved = rows[0].clone();
    moved["module"] = "e".into();
    moved["module_sha256"] = rows[2]["module_sha256"].clone();
    rows[2] = moved;
    release.write_inventory();
    let text = message(release.admit(&ttl, &[], &[]));
    assert!(text.contains("ambiguous owner"), "{text}");

    let release = Release::new();
    let two = release.registry_ttl(&format!(
        "<{LOGIC}>, <https://blackcatinformatics.ca/gmeow/slices/math>"
    ));
    let text = message(release.admit(&two, &[], &[]));
    assert!(text.contains("one unambiguous owner"), "{text}");

    let shared = format!(
        "{}\n<urn:family2> a <https://blackcatinformatics.ca/gmeow/CatalogFamily> ; \
         <https://blackcatinformatics.ca/gmeow/catalogFamilyName> \"U\" ; \
         <https://blackcatinformatics.ca/gmeow/catalogNamespace> \"https://u.example/\" ; \
         <https://blackcatinformatics.ca/gmeow/catalogOwner> <{LOGIC}> ; \
         <https://blackcatinformatics.ca/gmeow/catalogTargetMinimum> 1 ; \
         <https://blackcatinformatics.ca/gmeow/catalogSource> <{SOURCE}> .",
        release.registry_ttl(&format!("<{LOGIC}>"))
    );
    let text = message(release.admit(&shared, &[], &[]));
    assert!(text.contains("a pinned source has one family"), "{text}");
}

/// A target that is no named construct of a registered module, including a module's own
/// ontology IRI, is unregistered.
#[test]
fn target_outside_the_named_constructs_is_unregistered() {
    let release = Release::new();
    let ttl = release.registry_ttl(&format!("<{LOGIC}>"));
    for target in ["https://t.example/Z", "https://t.example/ext"] {
        let text = message(release.admit(&ttl, &[("urn:c", target)], &[proof("urn:c", LOGIC)]));
        assert!(text.contains("unregistered IRI"), "{text}");
    }
}

/// Grounding with no native evidence, or authored from another slice's artifact, is outside
/// the owning slice.
#[test]
fn grounding_outside_the_owning_slice_is_refused() {
    let release = Release::new();
    let ttl = release.registry_ttl(&format!("<{LOGIC}>"));
    let row = [("urn:c", "https://t.example/A")];
    let text = message(release.admit(&ttl, &row, &[]));
    assert!(text.contains("without native admission evidence"), "{text}");
    let off = proof(
        "urn:c",
        "https://blackcatinformatics.ca/gmeow/slices/finance",
    );
    let text = message(release.admit(&ttl, &row, &[off]));
    assert!(text.contains("outside the owning slice"), "{text}");
}

/// A pin nothing cites in the ledger is refused.
#[test]
fn uncited_source_is_refused() {
    let release = Release::new();
    let ttl = release.registry_ttl(&format!("<{LOGIC}>"));
    std::fs::write(release.dir.path().join("metadata/references.ttl"), "").expect("empty ledger");
    let text = message(release.admit(&ttl, &[], &[]));
    assert!(text.contains("cites no gmeow:CitationAct"), "{text}");
}
