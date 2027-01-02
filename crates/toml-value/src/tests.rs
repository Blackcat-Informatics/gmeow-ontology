// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::{Table, Value};

/// Manifests mix dotted keys, inline tables and arrays of tables; the tree must
/// give every one the same shape a reader of the file expects, with sorted keys.
#[test]
fn manifest_shapes_materialize_as_one_tree() {
    let value: Value = r#"
[package]
name = "demo"
version = "1.2.3"
[dependencies]
a.workspace = true
b = { version = "1", features = ["x", "y"] }
[[bin]]
name = "one"
[[bin]]
name = "two"
"#
    .parse()
    .expect("a valid manifest parses");
    assert_eq!(
        value
            .get("package")
            .and_then(|p| p.get("name"))
            .and_then(Value::as_str),
        Some("demo")
    );
    let dependencies = value
        .get("dependencies")
        .and_then(Value::as_table)
        .expect("table");
    assert_eq!(
        dependencies.keys().map(String::as_str).collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert_eq!(
        dependencies["a"].get("workspace").and_then(Value::as_bool),
        Some(true)
    );
    let features = dependencies["b"]
        .get("features")
        .and_then(Value::as_array)
        .expect("array");
    assert_eq!(features.len(), 2);
    let bins = value
        .get("bin")
        .and_then(Value::as_array)
        .expect("array of tables");
    assert_eq!(
        bins.iter()
            .filter_map(|bin| bin.get("name")?.as_str())
            .collect::<Vec<_>>(),
        ["one", "two"]
    );
}

/// A duplicate key is a grammar error, never a silent last-wins.
#[test]
fn a_duplicate_key_is_refused() {
    assert!(Value::parse("a = 1\na = 2\n").is_err());
}

/// Edits through `get_mut` and the table map are what callers use to prune a
/// manifest before hashing it.
#[test]
fn tables_are_editable_in_place() {
    let mut value = Value::parse("[a]\nx = 1\ny = 2\n").expect("parses");
    let table: &mut Table = value
        .get_mut("a")
        .and_then(Value::as_table_mut)
        .expect("table");
    table.remove("x");
    assert_eq!(value.get("a").and_then(|a| a.get("x")), None);
    assert_eq!(
        value
            .get("a")
            .and_then(|a| a.get("y"))
            .and_then(Value::as_integer),
        Some(2)
    );
}

/// A number outside its decoded type is refused with its spelling, never wrapped or
/// widened.
#[test]
fn an_integer_outside_the_signed_64_bit_range_is_refused() {
    assert_eq!(
        Value::parse("n = -0x1")
            .err()
            .map(|error| matches!(error, super::Error::Syntax(_))),
        Some(true)
    );
    assert_eq!(
        Value::parse("n = 0x7fff_ffff_ffff_ffff")
            .expect("the maximum parses")
            .get("n")
            .and_then(Value::as_integer),
        Some(i64::MAX)
    );
    assert!(matches!(
        Value::parse("n = 9_223_372_036_854_775_808"),
        Err(super::Error::IntegerRange { digits, radix: 10, .. }) if digits == "9223372036854775808"
    ));
}

/// Temporal and non-finite scalars keep their distinct types so a digest
/// projection can refuse the ones it cannot represent.
#[test]
fn temporal_and_nonfinite_scalars_keep_their_types() {
    let value =
        Value::parse("d = 2026-01-02\nt = 2026-01-02 03:04Z\nf = inf\ng = -inf\n").expect("parses");
    assert_eq!(
        value.get("t"),
        Some(&Value::Datetime("2026-01-02T03:04:00Z".to_owned()))
    );
    assert!(matches!(value.get("d"), Some(Value::Datetime(_))));
    assert!(matches!(value.get("f"), Some(Value::Float(f)) if f.is_infinite() && *f > 0.0));
    assert!(matches!(value.get("g"), Some(Value::Float(f)) if f.is_infinite() && *f < 0.0));
}
