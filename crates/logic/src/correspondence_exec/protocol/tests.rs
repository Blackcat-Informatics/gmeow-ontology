// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

const SOURCE: &str = r#"
@prefix l: <https://blackcatinformatics.ca/logic/> .
@prefix e: <urn:test:> .
@prefix g: <https://blackcatinformatics.ca/gmeow/> .
e:c a g:Commitment ; g:committedAgent e:provider ; g:commitmentBeneficiary e:requester ; g:intentionGoal e:delivery .
e:p a l:Plan ; l:planGoal e:delivery ; l:planSuccessMode l:StrongPlanSuccess ;
    l:protocolMessage e:request, e:confirm, e:deliver .
e:delivery a g:Goal .
e:a a l:ProtocolScope ; l:protocolIdentity e:p ; l:protocolRole e:Alice ; l:protocolAgent e:provider .
e:b a l:ProtocolScope ; l:protocolIdentity e:p ; l:protocolRole e:Bob ; l:protocolAgent e:requester .
e:request l:capability e:send ; l:precondition e:open .
e:confirm l:capability e:send ; l:precondition e:requested .
e:deliver l:capability e:send ; l:precondition e:confirmed .
e:request a l:ProtocolMessage ; l:messageSender e:a ; l:messageReceiver e:b ; l:messageMove e:create .
e:confirm a l:ProtocolMessage ; l:messageSender e:b ; l:messageReceiver e:a ; l:messageMove e:detach ; l:messagePrerequisite e:request .
e:deliver a l:ProtocolMessage ; l:messageSender e:a ; l:messageReceiver e:b ; l:messageMove e:fulfil ; l:messagePrerequisite e:confirm .
e:create a l:AxisMove ; l:moveAuthority e:a ; l:moveCommitment e:c ; l:moveFromPosition l:ApprovalNull ; l:moveToPosition l:ApprovalCreated .
e:detach a l:AxisMove ; l:moveAuthority e:b ; l:moveCommitment e:c ; l:moveFromPosition l:ApprovalCreated ; l:moveToPosition l:ApprovalDetached .
e:fulfil a l:AxisMove ; l:moveAuthority e:a ; l:moveCommitment e:c ; l:moveFromPosition l:ApprovalDetached ; l:moveToPosition l:ApprovalDischarged .
e:observed l:instantiatesPlan e:p ; l:instantiatesSchema e:request ; g:wasAssociatedWith e:provider .
"#;

// This protocol permits discharge only after detachment. Lower its local
// constraint through the native enactment path with no repository fixtures.
const LAW: &str = r#"
@prefix l: <https://blackcatinformatics.ca/logic/> .
@prefix e: <urn:test:> .
@prefix g: <https://blackcatinformatics.ca/gmeow/> .
l:ApprovalStateTransitionConstraint a l:Constraint ;
    g:enforcesFailureClass l:EnactmentIntegrityViolation ;
    l:severity "Violation" ; l:message "Expected discharge" ;
    l:integrity e:all .
e:all a l:Formula ; l:quantifiedVariable [ l:termIndex 0 ; l:termVariable "this" ] ;
    l:forall e:rule .
e:rule a l:Formula ; l:antecedent e:from ; l:consequent e:to .
e:from a l:Formula ; l:relation l:moveFromPosition ;
    l:argument [ l:termIndex 0 ; l:termVariable "this" ], [ l:termIndex 1 ; l:termIri l:ApprovalDetached ] .
e:to a l:Formula ; l:relation l:moveToPosition ;
    l:argument [ l:termIndex 0 ; l:termVariable "this" ], [ l:termIndex 1 ; l:termIri l:ApprovalDischarged ] .
"#;

fn run(text: &str) -> Projection {
    let dataset =
        purrdf::parse_dataset(text.as_bytes(), "text/turtle", None).expect("named protocol");
    let module = purrdf::parse_dataset(LAW.as_bytes(), "text/turtle", None).expect("approval law");
    let compiled = PreparedLogicSource::new(&module)
        .expect("law source")
        .into_compiled(None)
        .expect("local law compiles");
    let laws = crate::reason::enactment::prepare_rules(compiled.program()).expect("approval rules");
    let digest = format!(
        "{:x}",
        <sha2::Sha256 as sha2::Digest>::digest(LAW.as_bytes())
    );
    project_with_laws(&dataset, "urn:test:p", "urn:test:Alice", &laws, &digest)
        .expect("well-formed finite protocol")
}

/// A plan must never fabricate a commitment discharge. An observed prefix,
/// authority and the sender's actual prerequisites remain independently checked.
#[test]
fn projections_preserve_observed_prefix_and_reject_hidden_or_unauthorized_moves() {
    let projected = run(SOURCE);
    assert!(projected.is_projectable(), "{:?}", projected.report);
    let report = String::from_utf8(projected.report()).expect("JSON is UTF-8");
    assert!(
        report.contains("\"urn:test:c\": \"https://blackcatinformatics.ca/logic/ApprovalCreated\"")
    );
    for (case, reason) in [
        (
            SOURCE.replace(
                "wasAssociatedWith e:provider",
                "wasAssociatedWith e:requester",
            ),
            Refusal::UnauthorizedMove,
        ),
        (
            SOURCE.replace("ApprovalDischarged", "ApprovalReleased"),
            Refusal::UnauthorizedMove,
        ),
        (
            SOURCE.replace("moveAuthority e:a", "moveAuthority e:b"),
            Refusal::UnauthorizedMove,
        ),
        (
            SOURCE.replace(
                "instantiatesSchema e:request",
                "instantiatesSchema e:deliver",
            ),
            Refusal::MissingObservation,
        ),
        (
            SOURCE.replace("ApprovalDischarged", "ApprovalCancelled"),
            Refusal::InvalidTransition,
        ),
        (
            SOURCE.replace(
                "messageMove e:create .",
                "messageMove e:create ; l:messagePrerequisite e:deliver .",
            ),
            Refusal::CyclicDependency,
        ),
        (
            format!(
                "{}\ne:z a l:ProtocolScope ; l:protocolIdentity e:p ; l:protocolRole e:Supplier ; l:protocolAgent e:provider .",
                SOURCE
                    .replacen("messageSender e:a", "messageSender e:z", 1)
                    .replacen("moveAuthority e:a", "moveAuthority e:z", 1)
            ),
            Refusal::HiddenPrerequisite,
        ),
    ] {
        assert_eq!(run(&case).refusal(), Some(reason));
    }
}
