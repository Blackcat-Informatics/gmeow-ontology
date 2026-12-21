// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use std::path::PathBuf;

use super::*;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn committed(relative: &str) -> Vec<u8> {
    std::fs::read(repo_root().join(relative)).expect("the committed input is present")
}

fn plan() -> Plan {
    serde_json::from_slice(&committed(PLAN_PATH)).expect("the committed plan parses")
}

fn survey() -> Survey {
    Survey::read(&repo_root()).expect("the slice tree is readable")
}

fn kinds(coverage: &Coverage) -> BTreeSet<FindingKind> {
    coverage.findings().iter().map(|f| f.kind).collect()
}

fn derive_with(plan: &Plan) -> Coverage {
    derive(plan, &committed(INVENTORY_PATH), &survey()).expect("derivation")
}

/// The committed plan covers every inventory target exactly once and the committed coverage
/// inventory is its derivation; no proposed row is counted as coverage, so only the targets
/// of the verified families (determination and concretization) count as verified.
#[test]
fn committed_coverage_is_the_derivation_of_its_inputs() {
    let coverage = derive_with(&plan());
    assert!(coverage.findings().is_empty(), "{:?}", coverage.findings());
    assert_eq!(
        coverage.counts.targets, 110,
        "109 named constructs and the rule"
    );
    assert_eq!(coverage.counts.verified_targets, 4);
    assert_eq!(
        gmeow_dev_support::dev_common::pretty_json(&coverage, "coverage")
            .expect("render")
            .into_bytes(),
        committed(COVERAGE_PATH),
        "run `gmeow-dev loze-coverage --write`"
    );
}

/// An uncovered target, a target in two families and an unknown target each fail.
#[test]
fn target_coverage_must_be_exact() {
    let mut missing = plan();
    missing.families[0].targets.pop();
    assert!(kinds(&derive_with(&missing)).contains(&FindingKind::UncoveredTarget));

    let mut twice = plan();
    let stolen = twice.families[1].targets[0].clone();
    twice.families[0].targets.push(stolen);
    assert!(kinds(&derive_with(&twice)).contains(&FindingKind::DuplicateTarget));

    let mut unknown = plan();
    unknown.families[0].targets.push("NoSuchTerm".into());
    assert!(kinds(&derive_with(&unknown)).contains(&FindingKind::UnknownTarget));
}

/// A row cannot be verified without a named query that exists, and a verified row with
/// one is accepted.
#[test]
fn verified_requires_an_existing_named_query() {
    let mut verified = plan();
    let already_verified = derive_with(&verified).counts.verified_targets;
    let added = verified.families[0].targets.len();
    verified.families[0].status = Status::Verified;
    assert!(kinds(&derive_with(&verified)).contains(&FindingKind::VerifiedWithoutQuery));
    verified.families[0].query = Some("grounding-bridge-surface".into());
    let coverage = derive_with(&verified);
    assert!(coverage.findings().is_empty(), "{:?}", coverage.findings());
    assert_eq!(coverage.counts.verified_targets, already_verified + added);
}

/// A false friend without a reason, or naming an undeclared candidate, fails.
#[test]
fn false_friend_needs_a_reason_and_a_declared_candidate() {
    let mut blank = plan();
    blank.false_friends[0].reason = " ".into();
    assert!(kinds(&derive_with(&blank)).contains(&FindingKind::FalseFriend));

    let mut ghost = plan();
    ghost.false_friends[0].candidate = "https://example.org/ghost".into();
    assert!(kinds(&derive_with(&ghost)).contains(&FindingKind::UndeclaredNative));
}

/// Native owners must be declared terms, owner-less families must name consumers and every
/// slice must have a manifest.
#[test]
fn owners_consumers_and_slices_must_exist() {
    let mut phantom = plan();
    phantom.families[0].native_owner = OwnerPlan::Term {
        iri: "https://example.org/ghost".into(),
    };
    assert!(kinds(&derive_with(&phantom)).contains(&FindingKind::UndeclaredNative));

    let mut orphan = plan();
    let family = orphan
        .families
        .iter_mut()
        .find(|f| matches!(f.native_owner, OwnerPlan::None))
        .expect("a family without a native owner");
    family.intended_consumers.clear();
    assert!(kinds(&derive_with(&orphan)).contains(&FindingKind::MissingConsumer));

    let mut unknown = plan();
    unknown.families[0].implementation_owner = format!("{SLICE_PREFIX}no-such-slice");
    assert!(kinds(&derive_with(&unknown)).contains(&FindingKind::UnknownSlice));
}
