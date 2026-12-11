// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use std::path::PathBuf;

use super::*;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn pinned() -> (Pin, Sources) {
    let pin = Pin::bfo();
    let sources = Sources::read(&repo_root().join(SOURCE_DIR), &pin)
        .expect("the vendored pinned source is present");
    (pin, sources)
}

fn kinds(inventory: &Inventory) -> BTreeSet<ViolationKind> {
    inventory.findings().iter().map(|v| v.kind).collect()
}

/// A pin whose digests describe `sources`, so only structural checks can fail.
fn rebased(pin: &Pin, sources: &Sources) -> Pin {
    let mut pin = pin.clone();
    for input in &mut pin.inputs {
        input.sha256 = bytes_digest(&sources.files[&input.file]);
    }
    pin
}

fn edited(sources: &Sources, file: &str, edit: impl FnOnce(String) -> String) -> Sources {
    let mut sources = sources.clone();
    let text = String::from_utf8(sources.files[file].clone()).expect("CLIF files are UTF-8");
    sources
        .files
        .insert(file.to_owned(), edit(text).into_bytes());
    sources
}

/// The pinned revision reproduces the October baseline of 342 core occurrences, 258 with a
/// ternary application and 547 ternary `instance-of` applications, with the 40 OWL core object
/// properties as a comparison, and the committed inventory is exactly this derivation.
#[test]
fn pinned_source_reproduces_the_baseline_and_matches_the_committed_inventory() {
    let (pin, sources) = pinned();
    let inventory = derive(&pin, &sources).expect("the pinned source parses");
    assert!(
        inventory.findings().is_empty(),
        "{:?}",
        inventory.findings()
    );
    assert_eq!(inventory.figures(), BASELINE);
    assert_eq!(inventory.occurrences.len(), 342);
    let committed =
        std::fs::read_to_string(repo_root().join(INVENTORY_PATH)).expect("inventory is published");
    assert_eq!(
        committed,
        gmeow_dev_support::dev_common::pretty_json(&inventory, "inventory").expect("renders")
    );
}

/// An axiom identifier shared by two modules is two occurrences, and the temporalized
/// relations, contribution, model and OWL rendering are inputs of their own roles that add no
/// core occurrence.
#[test]
fn repeated_identifiers_stay_separate_occurrences_and_other_inputs_keep_their_roles() {
    let (pin, sources) = pinned();
    let inventory = derive(&pin, &sources).expect("the pinned source parses");
    let shared: Vec<_> = inventory
        .occurrences
        .iter()
        .filter(|o| o.id == "uns-1")
        .map(|o| o.module.as_str())
        .collect();
    assert_eq!(shared, ["continuant-mereology", "existence-instantiation"]);
    let roles: BTreeSet<Role> = inventory.inputs.iter().map(|i| i.role).collect();
    assert_eq!(roles.len(), 6);
    let model = inventory
        .inputs
        .iter()
        .find(|i| i.role == Role::Model)
        .expect("the model is recorded");
    assert!(model.facts.is_some_and(|facts| facts > 0));
    assert!(
        model
            .module_iri
            .as_deref()
            .is_some_and(|iri| iri.ends_with("satisfying-model.cl"))
    );
}

/// Removing one sentence and duplicating another leaves every count unchanged, yet the
/// inventory fails: the repeated occurrence and the changed occurrence list are each diagnosed.
#[test]
fn removing_a_sentence_and_duplicating_another_fails_at_a_fixed_count() {
    let (pin, sources) = pinned();
    let file = "common-logic/history.cl";
    let mutated = edited(&sources, file, |text| {
        let (kept, rest) = text
            .split_once("  (cl:comment 'history-of and has-history are inverse")
            .expect("first sentence present");
        let (_first, tail) = rest.split_once("\n\n\n").expect("sentence boundary");
        let second_start = tail
            .find("  (cl:comment 'history-of is functional on second")
            .expect("second");
        let second_end = tail[second_start..].find("\n\n\n").expect("boundary") + second_start;
        let second = &tail[second_start..second_end];
        format!("{kept}{second}\n\n\n{tail}")
    });
    let inventory = derive(&rebased(&pin, &mutated), &mutated).expect("parses");
    let found = kinds(&inventory);
    assert!(
        !found.contains(&ViolationKind::ModuleCount),
        "the count is unchanged"
    );
    assert!(
        found.contains(&ViolationKind::DuplicateOccurrence),
        "{found:?}"
    );
    assert!(
        found.contains(&ViolationKind::ModuleOccurrences),
        "{found:?}"
    );
}

/// A changed module, a missing occurrence, a model supplied in place of theory axioms and a
/// wrong witness digest are each diagnosed under their own kind.
#[test]
fn changed_missing_substituted_and_miscertified_inputs_are_diagnosed() {
    let (pin, sources) = pinned();
    let changed = edited(&sources, "common-logic/order.cl", |t| {
        t.replacen("precedes", "follows", 1)
    });
    assert!(kinds(&derive(&pin, &changed).expect("parses")).contains(&ViolationKind::Digest));

    let missing = edited(&sources, "common-logic/history.cl", |t| {
        t.replacen(
            "(cl:comment 'every material-entity has a history",
            "(cl:comment 'ignored [okt-1] every material-entity has a history",
            1,
        )
        .replace("[okt-1]", "")
    });
    let found = kinds(&derive(&rebased(&pin, &missing), &missing).expect("parses"));
    assert!(found.contains(&ViolationKind::Identifier), "{found:?}");

    let mut substituted = sources.clone();
    let model = substituted.files["model/model.cl"].clone();
    substituted
        .files
        .insert("common-logic/history.cl".to_owned(), model);
    let found = kinds(&derive(&rebased(&pin, &substituted), &substituted).expect("parses"));
    assert!(found.contains(&ViolationKind::ModuleIri), "{found:?}");
    assert!(found.contains(&ViolationKind::NonSentence), "{found:?}");

    let mut wrong = pin.clone();
    let witness = wrong
        .inputs
        .iter_mut()
        .find(|i| i.role == Role::Model)
        .expect("model pinned");
    witness.sha256 = "0".repeat(64);
    let found = derive(&wrong, &sources).expect("parses");
    assert!(
        found
            .findings()
            .iter()
            .any(|v| v.kind == ViolationKind::Digest && v.detail.contains("Model"))
    );
}

/// Every relation of the core signature has one arity, is declared by the modules that apply it,
/// and a relation applied with two arities is diagnosed.
#[test]
fn the_relation_signature_has_one_arity_per_relation() {
    let (pin, sources) = pinned();
    let inventory = derive(&pin, &sources).expect("the pinned source parses");
    let arity = |name: &str| {
        inventory
            .relations()
            .iter()
            .find(|r| r.name == name)
            .map(|r| r.arity)
    };
    assert_eq!(arity("instance-of"), Some(3));
    assert_eq!(arity("exists-at"), Some(2));
    assert_eq!(arity("universal"), Some(1));
    assert!(
        inventory
            .relations()
            .iter()
            .all(|r| !r.declared_in.is_empty())
    );
    let skewed = edited(&sources, "common-logic/history.cl", |t| {
        t.replacen("(history-of a b)", "(history-of a b c)", 1)
    });
    let found = kinds(&derive(&rebased(&pin, &skewed), &skewed).expect("parses"));
    assert!(found.contains(&ViolationKind::ArityConflict), "{found:?}");
}
