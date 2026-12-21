// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

/// A source formula whose temporal lowering expands the wire nesting still
/// survives prepared-canon publication and binds its original compiler trace.
#[test]
fn prepared_canon_restores_deep_compiler_admitted_formula() {
    use std::fmt::Write as _;

    let mut source = String::from(
        r#"
@prefix logic: <https://blackcatinformatics.ca/logic/> .
@prefix ex: <urn:canon-depth:> .
ex:right a logic:Formula ; logic:relation ex:q ; logic:argument ex:arg .
ex:left a logic:Formula ; logic:relation ex:p ; logic:argument ex:arg .
ex:arg a logic:TermCarrier ; logic:termIndex 0 ; logic:termIri ex:item .
"#,
    );
    let depth = 65;
    for level in 0..depth {
        let child = if level + 1 == depth {
            "ex:left".into()
        } else {
            format!("ex:node{}", level + 1)
        };
        writeln!(
            source,
            "ex:node{level} a logic:Formula ; logic:until ex:right ; logic:untilLeft {child} ."
        )
        .expect("append an authored temporal constructor");
    }
    let source = purrdf::parse_dataset(source.as_bytes(), "text/turtle", None)
        .expect("authored temporal source parses");
    let theory = gmeow_logic_compile::frontend::PreparedLogicSource::new(&source)
        .expect("prepare authored temporal source")
        .into_compiled(None)
        .expect("compile the admitted temporal chain");
    assert_eq!(theory.program().formulas.len(), 1);
    let inventory = SourceInventory::new(&theory, SourceSelection::all_classical_roots(&theory));
    let bytes = PreparedCanonProof::encode(&inventory, MAX_PREPARED_CANON_BYTES)
        .expect("publish the original deep formula");
    let (restored, lowering) = PreparedCanonProof::decode(&bytes, bytes.len())
        .expect("read the compiler-admitted nesting")
        .restore_compiler()
        .expect("restore ordered compiler output");
    let restored = SourceInventory::new(&restored, SourceSelection::all_classical_roots(&restored));
    lowering
        .bind(&restored)
        .expect("the restored formula retains its source and preparation identities");
}

/// The selected payload keeps the denial owner and the disjunctive lowering
/// boundary, and a reader cannot admit a truncated or oversize publication.
#[test]
fn complete_native_publication_keeps_proof_attribution_and_refusals() {
    let source = purrdf::parse_dataset(
        br#"
@prefix logic: <https://blackcatinformatics.ca/logic/> .
@prefix ex: <https://example.org/> .
ex:Theory a logic:Module ; logic:imports ex:Support .
ex:Support a logic:Module .
ex:ban a logic:ForbiddenPatternConstraint ;
    logic:onClass ex:Guard ; logic:forbiddenPredicate ex:edge ;
    logic:formalizes ex:Guard .
ex:alternatives a logic:Formula ; logic:or ex:first, ex:second .
ex:first a logic:Formula ; logic:relation ex:firstRelation ; logic:argument ex:a, ex:b .
ex:second a logic:Formula ; logic:relation ex:secondRelation ; logic:argument ex:a, ex:b .
ex:a a logic:TermCarrier ; logic:termIndex 0 ; logic:termIri ex:itemA .
ex:b a logic:TermCarrier ; logic:termIndex 1 ; logic:termIri ex:itemB .
"#,
        "text/turtle",
        None,
    )
    .expect("synthetic source parses");
    let theory = gmeow_logic_compile::frontend::PreparedLogicSource::new(&source)
        .expect("synthetic source prepares")
        .into_compiled(None)
        .expect("synthetic source compiles");
    let inventory = SourceInventory::new(&theory, SourceSelection::all_classical_roots(&theory));
    let bytes = PreparedCanonProof::encode(&inventory, 32_768).expect("native artifact encodes");
    let mut decoded =
        PreparedCanonProof::decode(&bytes, bytes.len()).expect("native artifact reads");

    let mut observed = serde_json::to_value(&decoded.binding().selection)
        .expect("the decoded selection remains portable");
    assert_eq!(observed["imports"][0]["carrier"], "statement");
    observed["imports"][0]["carrier"] = serde_json::Value::String("unknown".into());
    assert!(
        serde_json::from_value::<TheorySelectionObservation>(observed).is_err(),
        "an unrecognized import carrier must not decode"
    );

    assert_eq!(
        decoded.binding().selection.source_digest,
        inventory.source_digest()
    );
    assert_eq!(
        decoded.binding().selection.program_digest,
        inventory.program_digest()
    );
    assert_eq!(
        decoded.binding().compiler_trace,
        inventory.compiler_trace_digest()
    );
    let owner = "https://example.org/ban";
    assert!(
        decoded
            .record
            .lowering
            .rules
            .iter()
            .any(|rule| decoded.denial_owner(&rule.rule_iri) == Some(owner)),
        "the executable denial retains its original owner"
    );
    assert!(
        decoded.incomplete_formulas().iter().any(|index| decoded
            .record
            .authored_formulas
            .get(index)
            .is_some_and(|names| names.contains("https://example.org/alternatives"))),
        "an unsupported root keeps its exact source name and incomplete lowering"
    );
    let (restored, lowering) = PreparedCanonProof::decode(&bytes, bytes.len())
        .expect("published compiler snapshot decodes")
        .restore_compiler()
        .expect("restore the producer's source and compiler trace");
    assert!(
        !restored
            .source()
            .identity()
            .matches(&theory.source().identity())
    );
    let restored_inventory =
        SourceInventory::new(&restored, SourceSelection::all_classical_roots(&restored));
    let selected = lowering
        .bind(&restored_inventory)
        .expect("producer's compiler and lowering identities agree");
    assert_eq!(
        restored_inventory.compiler_trace_digest(),
        inventory.compiler_trace_digest()
    );
    assert_eq!(
        obligations_digest(&restored_inventory),
        obligations_digest(&inventory),
    );
    assert_eq!(
        selected.selection.observation().identity,
        decoded.binding().selection.identity,
    );
    assert!(PreparedCanonProof::decode(&bytes, bytes.len() - 1).is_err());
    assert!(PreparedCanonProof::encode(&inventory, bytes.len() - 1).is_err());
    assert!(PreparedCanonProof::decode(&bytes[..bytes.len() - 1], bytes.len()).is_err());
    decoded.record.binding.selection.program_digest = "ab".repeat(32);
    let mut mismatched = Vec::new();
    ciborium::ser::into_writer(&decoded.record, &mut mismatched)
        .expect("malformed fixture encodes");
    assert!(PreparedCanonProof::decode(&mismatched, mismatched.len()).is_err());
    let mut trailing = bytes;
    trailing.push(0);
    assert!(PreparedCanonProof::decode(&trailing, trailing.len()).is_err());
}

/// A restored canon supplies its original chain, and only caller premises can complete it.
#[test]
fn embedded_canon_goal_is_queried_without_becoming_a_premise() {
    use gmeow_gts_profile::archive::{PREPARED_CANON_MEDIA_TYPE, PREPARED_CANON_REP};
    use gmeow_logic_compile::frontend::{PreparedLogicSource, SourceAssertion};
    use gmeow_logic_compile::ir::AtomicTerm;

    let source = purrdf::parse_dataset(
        br#"
@prefix logic: <https://blackcatinformatics.ca/logic/> .
@prefix ex: <urn:canon:> .
ex:chain logic:propertyChainAxiom ( ex:first ex:second ) .
ex:start ex:first ex:middle .
"#,
        "text/turtle",
        None,
    )
    .expect("synthetic source parses");
    let theory = PreparedLogicSource::new(&source)
        .expect("canonical source")
        .into_compiled(None)
        .expect("compile the chain");
    let inventory = SourceInventory::new(&theory, SourceSelection::all_classical_roots(&theory));
    let bytes = PreparedCanonProof::encode(&inventory, 128 * 1024).expect("publish the chain");
    // gmeow-test-input: synthetic-only
    let mut writer = gmeow_gts_profile::GmeowGtsWriter::new("ai-package");
    writer
        .add_blob(bytes, PREPARED_CANON_MEDIA_TYPE, PREPARED_CANON_REP)
        .expect("publish the synthetic canon representation");
    let bundle = writer.into_bytes();
    let identity = Digest32::new(*purrdf_hash::blake3::hash(&bundle).as_bytes());
    assert!(AuthenticatedPreparedCanon::open(&bundle, Digest32::default()).is_err());
    let assertion = |subject: &str, predicate: &str, object: &str| SourceAssertion {
        subject: AtomicTerm::Iri(format!("urn:canon:{subject}")),
        predicate: format!("urn:canon:{predicate}"),
        object: AtomicTerm::Iri(format!("urn:canon:{object}")),
    };
    let mut request = CanonProofRequest {
        premises: Vec::new(),
        goal: assertion("start", "chain", "end"),
    };
    let evaluate = |request: &CanonProofRequest| {
        AuthenticatedPreparedCanon::open(&bundle, identity)
            .expect("authenticate the prepared canon against the trusted bundle")
            .evaluate(request, None)
            .expect("execute from prepared canon")
    };
    let absent = evaluate(&request);
    assert_eq!(absent.verdict, CanonGoalVerdict::NotDecided);
    assert!(absent.goal_evidence.is_none());

    request.premises.push(assertion("middle", "second", "end"));
    let established = evaluate(&request);
    assert_eq!(established.verdict, CanonGoalVerdict::Proved);
    assert!(
        !established
            .goal_evidence
            .expect("the chain derives the goal")
            .is_edb
    );
    request.premises.push(SourceAssertion {
        subject: AtomicTerm::Iri("urn:canon:new-rule".into()),
        predicate: "http://www.w3.org/1999/02/22-rdf-syntax-ns#type".into(),
        object: AtomicTerm::Iri(
            "https://blackcatinformatics.ca/gmeow/logic/existential#ExistentialRule".into(),
        ),
    });
    let refusal = AuthenticatedPreparedCanon::open(&bundle, identity)
        .expect("authenticate the prepared canon")
        .evaluate(&request, None)
        .expect_err("caller premises cannot add executable source definitions");
    assert!(refusal.is::<crate::error::CanonProofRequest>());
}
