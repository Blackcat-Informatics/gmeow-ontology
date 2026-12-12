// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use crate::is_exact_correspondence;

const LEXICON: &str = r#"
@prefix lang: <https://blackcatinformatics.ca/lang/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix ex:   <http://example.org/lang/> .

ex:lexCat a lang:Lexeme ; rdfs:label "cat" ; lang:partOfSpeech lang:noun .
ex:senseCat a lang:Sense ; rdfs:label "the animal sense of 'cat'" ; lang:senseOf ex:lexCat ; lang:evokes ex:felid .
ex:den a lang:Denotation ; lang:denotedForm ex:wfCats ;
    lang:denotationKind lang:denotesEntity ; lang:denotationTarget ex:animal ; lang:viaSense ex:senseCat .
ex:wfCats a lang:WordForm ; rdfs:label "cats" ; lang:lexemeOf ex:lexCat ;
    lang:morphFeature ex:featPlur .
ex:featPlur a lang:MorphFeature ; lang:featureKey lang:featNumber ; lang:featureValue lang:valPlur .
"#;

fn source() -> NamedSource {
    NamedSource {
        name: "lex".to_owned(),
        bytes: LEXICON.as_bytes().to_vec(),
    }
}

#[test]
fn lexeme_inventory_projects_forward_to_ontolex() {
    let input = LangProjectionInput {
        lang_models: vec![source()],
        ..Default::default()
    };
    let emissions = OntoLexTarget.emit(&input).expect("emit");
    assert_eq!(
        emissions.len(),
        1,
        "one lexicon emission for a lexeme-bearing surface"
    );
    let e = &emissions[0];
    let ttl = String::from_utf8(e.artifacts[0].bytes.clone()).unwrap();

    // Faithful form/sense/reference structure: entry, canonical form + writtenRep, sense.
    assert!(
        ttl.contains(&format!("<{ONTOLEX_NS}LexicalEntry>")),
        "{ttl}"
    );
    assert!(
        ttl.contains(&format!("<{ONTOLEX_NS}canonicalForm>")),
        "{ttl}"
    );
    assert!(
        ttl.contains(&format!("<{ONTOLEX_NS}writtenRep> \"cat\"")),
        "{ttl}"
    );
    assert!(ttl.contains(&format!("<{ONTOLEX_NS}otherForm>")), "{ttl}");
    assert!(
        ttl.contains(&format!("<{ONTOLEX_NS}writtenRep> \"cats\"")),
        "{ttl}"
    );
    assert!(
        ttl.contains(&format!("<{ONTOLEX_NS}LexicalSense>")),
        "{ttl}"
    );
    assert!(ttl.contains("ontolex#isLexicalizedSenseOf> <http://example.org/lang/felid>"));
    assert!(ttl.contains("ontolex#reference> <http://example.org/lang/animal>"));
    assert!(ttl.contains("ontolex#denotes> <http://example.org/lang/animal>"));
    let bridge = OntoLexBridge {
        source_vantage: "urn:source".to_owned(),
    };
    let lifted = bridge
        .lift(ttl.as_bytes())
        .expect("forward projection is a valid lexicon");
    let view = &lifted.ledger[0].content;
    assert!(view.contains("/lang/evokes>") && view.contains("/lang/viaSense>"));
    assert!(view.contains("/lang/denotationTarget> <http://example.org/lang/animal>"));
    let replay = OntoLexTarget
        .emit(&LangProjectionInput {
            lang_models: vec![NamedSource {
                name: "roundtrip".to_owned(),
                bytes: view.as_bytes().to_vec(),
            }],
            ..Default::default()
        })
        .expect("reproject lifted lexical structure");
    let replay = std::str::from_utf8(&replay[0].artifacts[0].bytes).expect("UTF-8 projection");
    assert!(
        replay.contains("ontolex#isLexicalizedSenseOf>") && replay.contains("ontolex#reference>")
    );
    assert!(replay.contains("lexinfo#plural>") && replay.contains("writtenRep> \"cats\""));
    // The gloss the ingest lift shed is carried FORWARD as skos:definition.
    assert!(
        ttl.contains(&format!(
            "<{SKOS_NS}definition> \"the animal sense of 'cat'\""
        )),
        "{ttl}"
    );
    // UD-aligned features lowered to lexinfo: POS + number/plural.
    assert!(
        ttl.contains(&format!("<{LEXINFO_NS}partOfSpeech> <{LEXINFO_NS}noun>")),
        "{ttl}"
    );
    assert!(
        ttl.contains(&format!("<{LEXINFO_NS}number> <{LEXINFO_NS}plural>")),
        "{ttl}"
    );
    assert!(e.artifacts[0].is_rdf);
    assert!(e.artifacts[0].path_suffix.starts_with("ontolex-lemon/"));

    // Honest preservation: never exact; SoundUnder with the flattened epistemic strata named.
    assert!(!is_exact_correspondence(&e.correspondence));
    assert_eq!(e.lossy_kind, PreservationKind::SoundUnder);
    let joined = e.unsupported.join("\n");
    assert!(joined.contains("vantage"), "{joined}");
    assert!(joined.contains("lang:InterpretationAct"), "{joined}");
}

#[test]
fn unmapped_pos_is_carried_verbatim_and_flagged() {
    let src = r#"
@prefix lang: <https://blackcatinformatics.ca/lang/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix ex:   <http://example.org/lang/> .
ex:lexOnom a lang:Lexeme ; rdfs:label "meow" ; lang:partOfSpeech lang:onomatopoeia .
"#;
    let input = LangProjectionInput {
        lang_models: vec![NamedSource {
            name: "x".to_owned(),
            bytes: src.as_bytes().to_vec(),
        }],
        ..Default::default()
    };
    let e = &OntoLexTarget.emit(&input).expect("emit")[0];
    let ttl = String::from_utf8(e.artifacts[0].bytes.clone()).unwrap();
    // No lexinfo POS invented; the lang: POS is carried verbatim and flagged as residue.
    assert!(
        ttl.contains(&format!("<{LANG_NS}partOfSpeech> <{LANG_NS}onomatopoeia>")),
        "{ttl}"
    );
    assert!(
        e.unsupported
            .iter()
            .any(|r| r.contains("no lexinfo class mapping")),
        "{:?}",
        e.unsupported
    );
}

/// Anonymous sense identities are local to their source, even for a single homograph.
#[test]
fn distinct_blank_senses_retain_all_concepts() {
    let lexicon = br#"@prefix o: <http://www.w3.org/ns/lemon/ontolex#> .
    <urn:lead> a o:LexicalEntry ; o:canonicalForm [ o:writtenRep "lead" ] ;
        o:sense [o:isLexicalizedSenseOf <urn:metal>], [o:isLexicalizedSenseOf <urn:role>, <urn:direction>] ."#;
    let bridge = OntoLexBridge {
        source_vantage: "urn:source".to_owned(),
    };
    let graph = bridge.lift_to_ntriples(lexicon).expect("two blank senses");
    let text = std::str::from_utf8(&graph).expect("N-Triples");
    assert_eq!(text.matches("/lang/Sense> .").count(), 2);
    assert_eq!(text.matches("/lang/evokes>").count(), 3);
    let reordered = br#"@prefix o: <http://www.w3.org/ns/lemon/ontolex#> .
    <urn:lead> o:sense [o:isLexicalizedSenseOf <urn:direction>, <urn:role>], [o:isLexicalizedSenseOf <urn:metal>] ;
        o:canonicalForm [ o:writtenRep "lead" ] ; a o:LexicalEntry ."#;
    assert_eq!(
        graph,
        bridge.lift_to_ntriples(reordered).expect("same graph")
    );
    let other = OntoLexBridge {
        source_vantage: "urn:other".to_owned(),
    }
    .lift_to_ntriples(lexicon)
    .expect("independent source");
    let other = std::str::from_utf8(&other).expect("N-Triples");
    assert!(
        text.lines()
            .filter(|line| line.contains("/lang/Sense> ."))
            .all(|line| !other.contains(line))
    );
}

#[test]
fn no_lexeme_surface_does_not_emit() {
    let src = r#"
@prefix lang: <https://blackcatinformatics.ca/lang/> .
@prefix ex:   <http://example.org/lang/> .
ex:sys a lang:SignSystem .
"#;
    let input = LangProjectionInput {
        lang_models: vec![NamedSource {
            name: "nolex".to_owned(),
            bytes: src.as_bytes().to_vec(),
        }],
        ..Default::default()
    };
    assert!(OntoLexTarget.emit(&input).expect("emit").is_empty());
}

#[test]
fn emitter_is_byte_reproducible() {
    let input = LangProjectionInput {
        lang_models: vec![source()],
        ..Default::default()
    };
    let a = OntoLexTarget.emit(&input).expect("a");
    let b = OntoLexTarget.emit(&input).expect("b");
    assert_eq!(a[0].artifacts[0].bytes, b[0].artifacts[0].bytes);
}
