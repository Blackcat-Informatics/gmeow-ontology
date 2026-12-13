// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

const SCENE: &str = r#"
@prefix ex: <https://blackcatinformatics.ca/gmeow/examples/lang/regex/> .
@prefix l: <https://blackcatinformatics.ca/lang/> .
@prefix m: <https://blackcatinformatics.ca/math/> .
@prefix f: <https://blackcatinformatics.ca/logic/> .
@prefix g: <https://blackcatinformatics.ca/gmeow/> .
@prefix s: <http://www.w3.org/2004/02/skos/core#> .
ex:short a l:Form ; s:notation "é|éλ"^^g:linearRegex .
ex:long a l:Form ; s:notation "éλ|é"^^g:linearRegex .
ex:leftClaim a l:Denotation ; l:denotedForm ex:short ;
    l:denotationContext ex:wholeString ; l:denotationTarget ex:left .
ex:rightClaim a l:Denotation ; l:denotedForm ex:long ;
    l:denotationContext ex:wholeString ; l:denotationTarget ex:right .
ex:left a m:FiniteSet ; m:hasCardinality m:cardinalityFinite ; m:quantityValue 2 ;
    m:hasElement ex:one , ex:two .
ex:right a m:FiniteSet ; m:hasCardinality m:cardinalityFinite ; m:quantityValue 2 ;
    m:hasElement ex:one , ex:two .
ex:one s:notation "é" .
ex:two s:notation "éλ" .
ex:wholeString f:hasFormula ex:claim .
ex:claim a f:Formula ; f:quantifiedVariable [ f:termIndex 0 ; f:termVariable "x" ] ;
    f:forall [ a f:Formula ; f:iff
        [ a f:Formula ; f:relation m:hasElement ;
          f:argument [ f:termIndex 0 ; f:termIri ex:left ] , ex:x ] ,
        [ a f:Formula ; f:relation m:hasElement ;
          f:argument [ f:termIndex 0 ; f:termIri ex:right ] , ex:x ] ] .
ex:x f:termIndex 1 ; f:termVariable "x" .
ex:shortHit a l:Denotation ; l:denotedForm ex:short ;
    l:denotationContext ex:firstMatch ; l:denotationTarget ex:prefix .
ex:longHit a l:Denotation ; l:denotedForm ex:long ;
    l:denotationContext ex:firstMatch ; l:denotationTarget ex:full .
ex:input l:surfaceText "🌙éλ" ; l:surfaceAnchor ex:prefix , ex:full .
ex:prefix a l:SurfaceAnchor ; l:anchorSource ex:input ; l:offsetSpace l:codepointOffset ;
    l:anchorStart 1 ; l:anchorEnd 2 .
ex:full a l:SurfaceAnchor ; l:anchorSource ex:input ; l:offsetSpace l:codepointOffset ;
    l:anchorStart 1 ; l:anchorEnd 3 .
"#;

fn check(source: &str) -> Result<Observation> {
    let dataset = purrdf::parse_dataset(source.as_bytes(), "text/turtle", None)
        .expect("synthetic regex scene is valid Turtle");
    observe(
        &dataset,
        &gmeow_action_cache::bytes_digest(source.as_bytes()),
    )
}

/// A multibyte prefix and alternatives separate code-point indices from byte
/// indices. A real search must reject the recorded offsets after order reversal.
#[test]
fn first_match_uses_the_authored_order_input_and_offset_space() {
    let result = check(SCENE).expect("literal alternatives on the original Unicode input");
    assert_eq!(result.forms[&format!("{EX}short")].span, 1..2);
    assert_eq!(result.forms[&format!("{EX}long")].span, 1..3);
    for changed in [
        SCENE.replace("é|éλ", "éλ|é"),
        SCENE.replace("🌙éλ", "éλ"),
        SCENE.replace("anchorEnd 2", "anchorEnd 3"),
        SCENE.replace("codepointOffset", "byteOffset"),
        SCENE.replace(
            "denotationTarget ex:prefix",
            "denotationTarget ex:prefix, ex:full",
        ),
    ] {
        assert!(check(&changed).is_err());
    }
}

/// Accepting each listed member is insufficient when the recognizer also
/// accepts an unlisted word or the formula compares different sets.
#[test]
fn complete_language_and_claim_must_agree() {
    for changed in [
        SCENE.replace("é|éλ", "é|éλ|β"),
        SCENE.replace("é|éλ", "é|éλ*"),
        SCENE.replace("é|éλ", "é|éλ|"),
        SCENE.replace("é|éλ", "é|["),
        SCENE.replace("g:linearRegex", "g:unknownRegex"),
        SCENE.replace("termIri ex:right", "termIri ex:left"),
        SCENE.replace("quantityValue 2", "quantityValue 3"),
        SCENE.replace("ex:two s:notation \"éλ\"", "ex:two s:notation \"éβ\""),
    ] {
        assert!(check(&changed).is_err());
    }
}
