// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

/// The 8 arity-3 patterns (every subset of `{0,1,2}`), for exhaustive lattice-law
/// coverage.
fn all_arity3() -> Vec<BindingPattern> {
    (0..8u8)
        .map(|m| BindingPattern::from_bools((0..3).map(|i| (m >> i) & 1 == 1)))
        .collect()
}

/// A pattern of the given `arity` with exactly the listed positions bound.
fn pattern_with_bound<const N: usize>(arity: usize, positions: [usize; N]) -> BindingPattern {
    BindingPattern::from_bools((0..arity).map(|i| positions.contains(&i)))
}

#[test]
fn arity_and_is_bound_agree_with_constructors() {
    let p = BindingPattern::from_bools([true, false, true]);
    assert_eq!(p.arity(), 3);
    assert!(p.is_bound(0));
    assert!(!p.is_bound(1));
    assert!(p.is_bound(2));
    assert!(!p.is_bound(3), "out-of-range position is never bound");

    let q = pattern_with_bound(3, [0, 2]);
    assert_eq!(p, q, "the bool and position spellings agree");
    assert_eq!(
        q.bound_positions().collect::<Vec<_>>(),
        vec![0, 2],
        "bound_positions ascending"
    );
}

#[test]
fn is_all_free_only_when_nothing_bound() {
    assert!(BindingPattern::from_bools([false, false, false]).is_all_free());
    assert!(!BindingPattern::from_bools([false, true, false]).is_all_free());
}

#[test]
fn subsumes_is_reflexive() {
    for p in all_arity3() {
        assert!(p.subsumes(&p), "reflexive: {} ⊑ {}", p.code(), p.code());
    }
}

#[test]
fn subsumes_is_antisymmetric() {
    for a in all_arity3() {
        for b in all_arity3() {
            if a.subsumes(&b) && b.subsumes(&a) {
                assert_eq!(a, b, "antisymmetry: {} ⊑⊒ {} ⇒ equal", a.code(), b.code());
            }
        }
    }
}

#[test]
fn subsumes_is_transitive() {
    for a in all_arity3() {
        for b in all_arity3() {
            for c in all_arity3() {
                if a.subsumes(&b) && b.subsumes(&c) {
                    assert!(
                        a.subsumes(&c),
                        "transitivity: {} ⊑ {} ⊑ {}",
                        a.code(),
                        b.code(),
                        c.code()
                    );
                }
            }
        }
    }
}

#[test]
fn all_free_subsumes_everything_top_subsumes_nothing_else() {
    let bottom = pattern_with_bound(3, []);
    let top = pattern_with_bound(3, [0, 1, 2]);
    for p in all_arity3() {
        assert!(bottom.subsumes(&p), "⊥ (all-free) is the most general");
        assert!(p.subsumes(&top), "⊤ (all-bound) is the most specific");
    }
}

#[test]
fn code_round_trips_arity2() {
    for code in ["bb", "bf", "fb", "ff"] {
        let p = BindingPattern::from_code(code);
        assert_eq!(p.arity(), 2);
        assert_eq!(p.code(), code, "arity-2 code round-trips");
    }
}

#[test]
fn code_round_trips_arity3() {
    for m in 0..8u8 {
        let p = BindingPattern::from_bools((0..3).map(|i| (m >> i) & 1 == 1));
        let round = BindingPattern::from_code(&p.code());
        assert_eq!(p, round, "arity-3 code round-trips");
    }
}

#[test]
fn arity2_codes_are_the_legacy_binary_adornments() {
    // The exact legacy Adorn::code mapping — critical for magic-IRI stability
    // (the binary regression tests depend on byte-identical magic predicate IRIs).
    assert_eq!(pattern_with_bound(2, [0, 1]).code(), "bb");
    assert_eq!(pattern_with_bound(2, [0]).code(), "bf");
    assert_eq!(pattern_with_bound(2, [1]).code(), "fb");
    assert_eq!(pattern_with_bound(2, []).code(), "ff");
}
