// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use crate::model::{DocMarkdownDocument, DocSlice};
use crate::source_map::{DocLinkResolution, TargetLocation};

/// Cross-owner links and citations must identify the correct passage, even when
/// the Markdown heading contains formatting, Unicode and repeated separators.
#[test]
fn publication_links_and_evidence() {
    let temp = tempfile::tempdir().expect("isolated publication");
    let root = temp.path();
    for (path, source) in [
        (GROUNDING, "# Grounding\n\n[Logic](logic/docs.md#é_a--b-1)"),
        (BOXES, "# Boxes"),
        (
            "docs/POSITIONS/README.md",
            "# Positions\n\n[See](example.md)",
        ),
        (
            "docs/POSITIONS/example.md",
            "# Why\n\n[Guide](../../slices/grounding/README.md)\n\n[Source](https://example.org/)<!-- cite:example -->",
        ),
        (
            LEDGER,
            r#"@prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .
            <https://blackcatinformatics.ca/gmeow/references/citation/example> a gmeow:CitationAct ;
                gmeow:citingEntity <https://blackcatinformatics.ca/gmeow/repo/docs/POSITIONS/example.md> ;
                gmeow:citedEntity <https://example.org/> ;
                gmeow:citationIntent gmeow:intentSupports ;
                gmeow:viaSelector <https://example.org/section> .
            <https://blackcatinformatics.ca/gmeow/repo/docs/POSITIONS/example.md> a gmeow:CreativeWork .
            <https://example.org/section> a gmeow:Selector ; gmeow:locusHref "https://example.org/" ; gmeow:selectorLocator "Section 2" .
            <https://example.org/> a gmeow:CreativeWork ; gmeow:bibliographicCitation "An example." ."#,
        ),
    ] {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().expect("parent")).expect("directory");
        std::fs::write(file, source).expect("source");
    }
    let iri = "https://example.org/logic";
    let mut model = DocsModel::empty_for_test();
    model
        .publications
        .roots
        .insert(iri.into(), "slices/grounding/logic".into());
    let logic = DocMarkdownDocument {
        slice_iri: iri.into(),
        slice_slug: "logic".into(),
        source_path: "docs.md".into(),
        title: "Logic".into(),
        source_text:
            "# Logic\n\n## É_A — B\n\n## É_A — B\n\n[Position](../../../docs/POSITIONS/example.md)"
                .into(),
        raw_digest: "a".repeat(64),
    };
    model.slices.push(DocSlice::bare_for_test(iri, vec![logic]));
    model.read_pages(root).expect("coherent publication");
    let map = SourceToPageMap::build(&model).expect("map");
    let guide = &model.publications.pages["grounding"];
    assert_eq!(
        map.classify_doc_link(&guide.iri, &guide.path, "logic/docs.md#é_a--b-1"),
        DocLinkResolution::Corpus(TargetLocation {
            page: "slices/logic/".into(),
            anchor: Some("é_a--b-1".into())
        })
    );
    let page = &model.publications.pages["positions/example"];
    let rendered = map.body("positions/example/", &page.source);
    assert!(rendered.contains("[Section 2](https://example.org/) ([passage](#why))"));
    assert!(!rendered.contains("<!-- cite:"));
    assert!(matches!(
        map.classify_doc_link(iri, "docs.md", "../../../docs/POSITIONS/example.md#missing"),
        DocLinkResolution::Dangling { .. }
    ));
    std::fs::write(root.join(LEDGER), "").expect("remove citation");
    model.publications.pages.clear();
    assert!(
        model
            .read_pages(root)
            .expect_err("missing act")
            .to_string()
            .contains("citingEntity")
    );
}
