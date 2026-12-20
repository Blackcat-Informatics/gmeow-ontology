// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

use std::collections::BTreeSet;

use proptest::prelude::*;
use purrdf::TermValue;

impl SortOrder {
    /// Build the order from covering `(sub, super)` edges with its reflexive-transitive
    /// closure.
    pub(crate) fn from_subclass_edges(edges: &[(NodeId, NodeId)]) -> Self {
        let mut universe: HashSet<NodeId> = HashSet::new();
        let mut direct: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
        for &(sub, sup) in edges {
            universe.insert(sub);
            universe.insert(sup);
            direct.entry(sub).or_default().push(sup);
        }
        // Reflexive-transitive upward closure per node (DFS over the covering edges).
        let mut up: HashMap<NodeId, HashSet<NodeId>> = HashMap::new();
        for &node in &universe {
            let mut reach: HashSet<NodeId> = HashSet::new();
            reach.insert(node);
            let mut stack = vec![node];
            while let Some(cur) = stack.pop() {
                if let Some(sups) = direct.get(&cur) {
                    for &sup in sups {
                        if reach.insert(sup) {
                            stack.push(sup);
                        }
                    }
                }
            }
            up.insert(node, reach);
        }
        Self { up, universe }
    }
}

impl SortContext {
    /// Bundle a subsort order with the rigid-term sort tagging and the function rank map.
    pub(crate) fn new(
        order: SortOrder,
        term_sorts: HashMap<NodeId, NodeId>,
        op_result_sort: HashMap<NodeId, NodeId>,
    ) -> Self {
        Self {
            order,
            term_sorts,
            op_result_sort,
        }
    }
}

/// Unify under a context that declares no sorts.
fn unify(dag: &mut TermDag, a: NodeId, b: NodeId, s: &mut Subst) -> Unified {
    unify_sorted(dag, a, b, s, &SortContext::default())
}

fn config() -> ProptestConfig {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(256);
    ProptestConfig {
        cases,
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

fn iri(dag: &mut TermDag, s: &str) -> NodeId {
    dag.intern_leaf(&TermValue::iri(s))
}

/// A from-scratch (cache-independent) recomputation of a node's free-metavariable set,
/// used to prove the DAG's cache stays exact after `apply`/`shift`.
fn recompute_fm(dag: &TermDag, node: NodeId, out: &mut BTreeSet<MetaId>) {
    match dag.data(node) {
        NodeData::Meta(m) => {
            out.insert(*m);
        }
        NodeData::Leaf(_) | NodeData::Free(_) | NodeData::Bound { .. } => {}
        NodeData::App { op, args } => {
            recompute_fm(dag, *op, out);
            for &a in args.iter() {
                recompute_fm(dag, a, out);
            }
        }
        NodeData::Binder { op, sorts, body } => {
            recompute_fm(dag, *op, out);
            for &x in sorts.iter() {
                recompute_fm(dag, x, out);
            }
            recompute_fm(dag, *body, out);
        }
    }
}

/// Assert the cache equals the from-scratch recomputation for `node` and every node
/// reachable from it.
fn assert_fm_exact(dag: &TermDag, node: NodeId, seen: &mut BTreeSet<NodeId>) {
    if !seen.insert(node) {
        return;
    }
    let mut expected = BTreeSet::new();
    recompute_fm(dag, node, &mut expected);
    let cached: BTreeSet<MetaId> = dag.free_meta(node).iter().collect();
    assert_eq!(
        cached, expected,
        "free_meta cache for {node:?} drifted from a from-scratch recomputation"
    );
    match dag.data(node).clone() {
        NodeData::Leaf(_) | NodeData::Free(_) | NodeData::Bound { .. } | NodeData::Meta(_) => {}
        NodeData::App { op, args } => {
            assert_fm_exact(dag, op, seen);
            for a in args.iter() {
                assert_fm_exact(dag, *a, seen);
            }
        }
        NodeData::Binder { op, sorts, body } => {
            assert_fm_exact(dag, op, seen);
            for x in sorts.iter() {
                assert_fm_exact(dag, *x, seen);
            }
            assert_fm_exact(dag, body, seen);
        }
    }
}

// ── Test 1: occurs-check ────────────────────────────────────────────────────────────

#[test]
fn occurs_check_rejects_cyclic_and_accepts_well_founded() {
    // X = f(X) has no finite unifier: the occurs-check must fire.
    let mut dag = TermDag::new();
    let f = iri(&mut dag, "https://example.org/f");
    let (x, x_node) = dag.fresh_meta();
    let f_of_x = dag.intern_app(f, vec![x_node]);
    let mut s = Subst::new();
    let outcome = unify(&mut dag, x_node, f_of_x, &mut s);
    assert!(
        matches!(outcome, Unified::Occurs { meta, .. } if meta == x),
        "X = f(X) must fail the occurs-check, got {outcome:?}"
    );
    assert_eq!(s.bound_count(), 0, "a failed unification binds nothing");

    // X = f(a) is well-founded: it succeeds and binds X := f(a).
    let a = iri(&mut dag, "https://example.org/a");
    let f_of_a = dag.intern_app(f, vec![a]);
    let mut s = Subst::new();
    let outcome = unify(&mut dag, x_node, f_of_a, &mut s);
    assert_eq!(outcome, Unified::Ok, "X = f(a) must unify");
    assert_eq!(s.resolve(&dag, x_node), f_of_a, "X resolves to f(a)");
    assert_eq!(
        apply(&mut dag, &s, x_node),
        f_of_a,
        "apply expands X to f(a)"
    );
}

#[test]
fn occurs_check_is_sound_through_substitution() {
    // p(N, M) vs p(g(M), f(N)) demands N = g(M) and M = f(N), i.e. M = f(g(M)) — no
    // finite unifier. The occurs-check must fire through the substitution, never forge
    // the cyclic term.
    let mut dag = TermDag::new();
    let p = iri(&mut dag, "https://example.org/p");
    let f = iri(&mut dag, "https://example.org/f");
    let g = iri(&mut dag, "https://example.org/g");
    let (_n, n_node) = dag.fresh_meta();
    let (_m, m_node) = dag.fresh_meta();
    let g_of_m = dag.intern_app(g, vec![m_node]);
    let f_of_n = dag.intern_app(f, vec![n_node]);
    let left = dag.intern_app(p, vec![n_node, m_node]);
    let right = dag.intern_app(p, vec![g_of_m, f_of_n]);
    let mut s = Subst::new();
    let outcome = unify(&mut dag, left, right, &mut s);
    assert!(
        matches!(outcome, Unified::Occurs { .. }),
        "the cyclic demand must be rejected by the occurs-check, got {outcome:?}"
    );
}

// ── Test 1c: a clash AFTER an argument already bound leaves NO bindings ─────────────

#[test]
fn failed_unification_after_partial_bind_leaves_no_bindings() {
    // G11 regression: unifying p(X,a) against p(b,c) binds X := b while unifying
    // argument 0, THEN clashes on argument 1 (a vs c). The module's documented
    // contract is "a failed unification binds nothing" — `unify` must roll back the
    // argument-0 bind, not merely report the clash while leaving X bound.
    let mut dag = TermDag::new();
    let p = iri(&mut dag, "https://example.org/p");
    let a = iri(&mut dag, "https://example.org/a");
    let b = iri(&mut dag, "https://example.org/b");
    let c = iri(&mut dag, "https://example.org/c");
    let (_x, x_node) = dag.fresh_meta();

    let left = dag.intern_app(p, vec![x_node, a]);
    let right = dag.intern_app(p, vec![b, c]);

    let mut s = Subst::new();
    let outcome = unify(&mut dag, left, right, &mut s);
    assert!(
        matches!(outcome, Unified::Clash { .. }),
        "p(X,a) vs p(b,c) must clash on argument 1 (a vs c), got {outcome:?}"
    );
    assert_eq!(
        s.bound_count(),
        0,
        "a failed unification must bind NOTHING, even though X was bound to b \
             while unifying argument 0 before the argument-1 clash"
    );
    assert_eq!(
        s.resolve(&dag, x_node),
        x_node,
        "X must remain its own (unbound) representative after the rollback"
    );
}

// ── Test 1d: a DEEP nested clash after a partial bind leaves NO bindings ────────────

#[test]
fn deep_nested_clash_after_partial_bind_leaves_no_bindings() {
    // G11(b) regression: the SAME rollback contract as
    // `failed_unification_after_partial_bind_leaves_no_bindings`, but the mismatch is
    // several constructor layers down rather than at the top level — the arena
    // lowering makes deep structure reachable, so the guard must hold at depth too.
    // `f(X, s(s(s(zero))))` vs `f(a, s(s(zero)))` binds `X := a` on argument 0, THEN
    // descends three `s` constructors deep into argument 1 before clashing
    // (`s(zero)` — a compound `App` — against the rigid `Leaf` `zero`).
    let mut dag = TermDag::new();
    let f = iri(&mut dag, "https://example.org/f");
    let s = iri(&mut dag, "https://example.org/s");
    let zero = iri(&mut dag, "https://example.org/zero");
    let a = iri(&mut dag, "https://example.org/a");
    let (_x, x_node) = dag.fresh_meta();

    // s(s(s(zero))) — three nested `s` constructors deep.
    let s_zero = dag.intern_app(s, vec![zero]);
    let s_s_zero = dag.intern_app(s, vec![s_zero]);
    let left_deep = dag.intern_app(s, vec![s_s_zero]);
    // s(s(zero)) — one constructor shallower, so the mismatch surfaces two `s`
    // constructors down (`s(zero)` vs the bare `zero`).
    let right_deep = dag.intern_app(s, vec![s_zero]);

    let left = dag.intern_app(f, vec![x_node, left_deep]);
    let right = dag.intern_app(f, vec![a, right_deep]);

    let mut subst = Subst::new();
    let outcome = unify(&mut dag, left, right, &mut subst);
    assert!(
        matches!(outcome, Unified::Clash { .. }),
        "f(X,s(s(s(zero)))) vs f(a,s(s(zero))) must clash several constructors deep, \
             got {outcome:?}"
    );
    assert_eq!(
        subst.bound_count(),
        0,
        "a failed unification must bind NOTHING even at depth, though X was bound to a \
             while unifying argument 0 before the deep argument-1 clash"
    );
    assert_eq!(
        subst.resolve(&dag, x_node),
        x_node,
        "X must remain its own (unbound) representative after the rollback"
    );
}

// ── Test 2: substitution round-trip / no capture ────────────────────────────────────

#[test]
fn apply_is_identity_on_ground_terms() {
    let mut dag = TermDag::new();
    let f = iri(&mut dag, "https://example.org/f");
    let a = iri(&mut dag, "https://example.org/a");
    let ground = dag.intern_app(f, vec![a]);
    let s = Subst::new();
    assert_eq!(
        apply(&mut dag, &s, ground),
        ground,
        "apply over a ground term with an empty substitution is the identity"
    );
}

#[test]
fn shift_lifts_only_free_occurrences() {
    // Inside `binder[sort]. f(bound{0,0}, bound{1,0})`, `bound{0,0}` is LOCAL to the
    // binder and `bound{1,0}` is FREE (it refers one binder further out). Shifting the
    // whole binder by 2 must lift only the free one: 1 → 3, leaving the local 0 alone.
    let mut dag = TermDag::new();
    let f = iri(&mut dag, "https://example.org/f");
    let sort = iri(&mut dag, "https://example.org/sort");
    let local = dag.intern_bound(0, 0);
    let free = dag.intern_bound(1, 0);
    let body = dag.intern_app(f, vec![local, free]);
    let binder = dag.intern_binder(f, vec![sort], body);

    let shifted = shift(&mut dag, binder, 2);

    let expected_local = dag.intern_bound(0, 0);
    let expected_free = dag.intern_bound(3, 0);
    let expected_body = dag.intern_app(f, vec![expected_local, expected_free]);
    let expected = dag.intern_binder(f, vec![sort], expected_body);
    assert_eq!(
        shifted, expected,
        "shift by 2 lifts only the free occurrence (1 → 3), not the local (0)"
    );
}

#[test]
fn apply_under_binders_avoids_capture() {
    // X is bound to a FREE de-Bruijn occurrence `bound{0,0}` (it points at whatever
    // binder encloses X's home scope). Splice X under one binder: `binder[sort]. g(X)`.
    // If apply naively kept `bound{0,0}`, it would be CAPTURED by the intervening
    // binder; the shift must push it out to `bound{1,0}`.
    let mut dag = TermDag::new();
    let g = iri(&mut dag, "https://example.org/g");
    let sort = iri(&mut dag, "https://example.org/sort");
    let (x, x_node) = dag.fresh_meta();
    let free_occ = dag.intern_bound(0, 0);
    let mut s = Subst::new();
    s.bind(x, free_occ);

    let g_of_x = dag.intern_app(g, vec![x_node]);
    let term = dag.intern_binder(g, vec![sort], g_of_x);
    let applied = apply(&mut dag, &s, term);

    let pushed = dag.intern_bound(1, 0);
    let g_of_pushed = dag.intern_app(g, vec![pushed]);
    let expected = dag.intern_binder(g, vec![sort], g_of_pushed);
    assert_eq!(
        applied, expected,
        "the free occurrence in X must be shifted past the intervening binder (0 → 1), \
             never captured"
    );

    // Round-trip: at binder depth 0 (no intervening binder), X keeps its occurrence.
    let g_top = dag.intern_app(g, vec![x_node]);
    let applied_top = apply(&mut dag, &s, g_top);
    let expected_top = dag.intern_app(g, vec![free_occ]);
    assert_eq!(
        applied_top, expected_top,
        "at depth 0 the occurrence is spliced unshifted (open/close round-trip)"
    );
}

// ── Test 3: free_meta exactness after apply/shift (proptest) ────────────────────────

/// A tiny term specification over a fixed metavariable pool, for the property tests.
#[derive(Clone, Debug)]
enum TSpec {
    /// A constant leaf `c{i}`.
    Const(u8),
    /// A metavariable, by index into the pool.
    Meta(u8),
    /// A bound occurrence at de-Bruijn `(debruijn, slot)`.
    Bound(u32, u16),
    /// A unary application `f(child)` (operator `f`).
    F1(Box<TSpec>),
    /// A binary application `g(left, right)` (operator `g`).
    G2(Box<TSpec>, Box<TSpec>),
    /// A single-sorted binder `q[sort]. body`.
    Q(Box<TSpec>),
}

/// Two metavariables suffice to exhibit sharing, cycles, and generality.
const POOL: usize = 2;

fn build(dag: &mut TermDag, pool: &[NodeId], spec: &TSpec) -> NodeId {
    match spec {
        TSpec::Const(i) => iri(dag, &format!("https://example.org/c{i}")),
        TSpec::Meta(i) => pool[*i as usize % POOL],
        TSpec::Bound(d, slot) => dag.intern_bound(*d, *slot),
        TSpec::F1(c) => {
            let f = iri(dag, "https://example.org/f");
            let c = build(dag, pool, c);
            dag.intern_app(f, vec![c])
        }
        TSpec::G2(l, r) => {
            let g = iri(dag, "https://example.org/g");
            let l = build(dag, pool, l);
            let r = build(dag, pool, r);
            dag.intern_app(g, vec![l, r])
        }
        TSpec::Q(body) => {
            let q = iri(dag, "https://example.org/q");
            let sort = iri(dag, "https://example.org/sort");
            let body = build(dag, pool, body);
            dag.intern_binder(q, vec![sort], body)
        }
    }
}

fn arb_spec() -> impl Strategy<Value = TSpec> {
    let leaf = prop_oneof![
        (0u8..3).prop_map(TSpec::Const),
        (0u8..POOL as u8).prop_map(TSpec::Meta),
        (0u32..3, 0u16..2).prop_map(|(d, s)| TSpec::Bound(d, s)),
    ];
    leaf.prop_recursive(4, 24, 2, |inner| {
        prop_oneof![
            inner.clone().prop_map(|c| TSpec::F1(Box::new(c))),
            (inner.clone(), inner.clone()).prop_map(|(l, r)| TSpec::G2(Box::new(l), Box::new(r))),
            inner.prop_map(|b| TSpec::Q(Box::new(b))),
        ]
    })
}

/// Mint a fresh pool of `POOL` metavariables in `dag`.
fn fresh_pool(dag: &mut TermDag) -> (Vec<MetaId>, Vec<NodeId>) {
    let mut metas = Vec::with_capacity(POOL);
    let mut nodes = Vec::with_capacity(POOL);
    for _ in 0..POOL {
        let (m, n) = dag.fresh_meta();
        metas.push(m);
        nodes.push(n);
    }
    (metas, nodes)
}

proptest! {
    #![proptest_config(config())]

    /// After ANY `apply`/`shift`, every newly-interned node's cached free-metavariable
    /// set equals a from-scratch recomputation — the cache is never stale.
    #[test]
    fn free_meta_exact_after_apply_and_shift(
        term in arb_spec(),
        binding0 in arb_spec(),
        by in 0u32..4,
    ) {
        let mut dag = TermDag::new();
        let (metas, nodes) = fresh_pool(&mut dag);
        let term_node = build(&mut dag, &nodes, &term);

        // A substitution binding the first pool metavariable to some term (occurs-check
        // permitting — an occurs failure just leaves it unbound, still a valid input).
        let bind_node = build(&mut dag, &nodes, &binding0);
        let mut s = Subst::new();
        if !occurs_through(&s, &dag, metas[0], bind_node) {
            s.bind(metas[0], bind_node);
        }

        let applied = apply(&mut dag, &s, term_node);
        let mut seen = BTreeSet::new();
        assert_fm_exact(&dag, applied, &mut seen);

        let shifted = shift(&mut dag, term_node, by);
        assert_fm_exact(&dag, shifted, &mut seen);
    }
}

// ── Test 4: soundness + MGU generality (proptest, brute-forced on tiny terms) ───────

/// The small ground universe every metavariable is exhaustively instantiated to, for the
/// brute-force unifier enumeration. Rich enough that any unifiable tiny-term pair has a
/// ground unifier in the enumerated set (so the completeness biconditional holds).
fn ground_universe(dag: &mut TermDag) -> Vec<NodeId> {
    let c0 = iri(dag, "https://example.org/c0");
    let c1 = iri(dag, "https://example.org/c1");
    let c2 = iri(dag, "https://example.org/c2");
    let f = iri(dag, "https://example.org/f");
    let g = iri(dag, "https://example.org/g");
    let f_c0 = dag.intern_app(f, vec![c0]);
    let f_c1 = dag.intern_app(f, vec![c1]);
    let g_c0_c1 = dag.intern_app(g, vec![c0, c1]);
    vec![c0, c1, c2, f_c0, f_c1, g_c0_c1]
}

/// Build the substitution assigning each pool metavariable a ground term per `assign`.
fn ground_subst(metas: &[MetaId], universe: &[NodeId], assign: &[usize]) -> Subst {
    let mut s = Subst::new();
    for (i, &g) in assign.iter().enumerate() {
        s.bind(metas[i], universe[g]);
    }
    s
}

/// Enumerate every assignment of the `POOL` metavariables to `universe`.
fn all_assignments(universe_len: usize) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new()];
    for _ in 0..POOL {
        let mut next = Vec::new();
        for prefix in &out {
            for g in 0..universe_len {
                let mut extended = prefix.clone();
                extended.push(g);
                next.push(extended);
            }
        }
        out = next;
    }
    out
}

proptest! {
    #![proptest_config(config())]

    /// Soundness: if `unify` returns `Ok`, the substitution IS a unifier
    /// (`apply(s,a) == apply(s,b)`). Completeness: `unify` returns `Ok` exactly when a
    /// ground unifier exists in the enumerated universe. Generality: every ground
    /// unifier factors through the produced substitution (it can be reached by further
    /// instantiating the residual metavariables).
    #[test]
    fn unify_is_sound_complete_and_most_general(a in arb_spec(), b in arb_spec()) {
        let mut dag = TermDag::new();
        let universe = ground_universe(&mut dag);
        let (metas, nodes) = fresh_pool(&mut dag);
        let a_node = build(&mut dag, &nodes, &a);
        let b_node = build(&mut dag, &nodes, &b);

        let mut s = Subst::new();
        let outcome = unify(&mut dag, a_node, b_node, &mut s);

        // Independently enumerate every ground unifier over the universe.
        let assignments = all_assignments(universe.len());
        let mut ground_unifiers: Vec<Vec<usize>> = Vec::new();
        for assign in &assignments {
            let u = ground_subst(&metas, &universe, assign);
            let ua = apply(&mut dag, &u, a_node);
            let ub = apply(&mut dag, &u, b_node);
            if ua == ub {
                ground_unifiers.push(assign.clone());
            }
        }

        match outcome {
            Unified::Ok => {
                // Soundness.
                let sa = apply(&mut dag, &s, a_node);
                let sb = apply(&mut dag, &s, b_node);
                prop_assert_eq!(sa, sb, "unify Ok but apply(s,a) != apply(s,b)");

                // (No "ground unifier must exist" assertion: the MGU can be more general
                // than any instance in the finite universe — e.g. X = f(c2) when f(c2) is
                // outside it — so an empty ground set here is not a contradiction.)

                // Generality: every ground unifier factors through s — instantiating the
                // residual metavariables of apply(s, ·) reproduces it.
                for assign in &ground_unifiers {
                    let u = ground_subst(&metas, &universe, assign);
                    // Solve for the residual r by unifying apply(s, meta) against
                    // u(meta) for each pool metavariable; it must succeed and reproduce u.
                    let mut r = Subst::new();
                    let mut factors = true;
                    for &mnode in &nodes {
                        let s_img = apply(&mut dag, &s, mnode);
                        let u_img = apply(&mut dag, &u, mnode);
                        if unify(&mut dag, s_img, u_img, &mut r) != Unified::Ok {
                            factors = false;
                            break;
                        }
                    }
                    prop_assert!(
                        factors,
                        "ground unifier {:?} does not factor through the MGU",
                        assign
                    );
                    for &mnode in &nodes {
                        let composed = {
                            let s_img = apply(&mut dag, &s, mnode);
                            apply(&mut dag, &r, s_img)
                        };
                        let direct = apply(&mut dag, &u, mnode);
                        prop_assert_eq!(
                            composed, direct,
                            "r ∘ s disagrees with the ground unifier on a metavariable"
                        );
                    }
                }
            }
            Unified::Clash { .. } | Unified::Occurs { .. } => {
                // Completeness: a non-Ok verdict means NO ground unifier may exist.
                prop_assert!(
                    ground_unifiers.is_empty(),
                    "unify reported {:?} but a ground unifier exists: {:?}",
                    outcome, ground_unifiers
                );
            }
        }
    }
}

// ── Test 5: binder structural unification ───────────────────────────────────────────

#[test]
fn alpha_equivalent_binders_unify_trivially() {
    // Two independently-built `∀[sort]. p(bound{0,0})` binders are the SAME NodeId
    // (hash-consing over locally-nameless de-Bruijn), so they unify with the empty
    // substitution — the O(1) short-circuit, no alpha-renaming.
    let mut dag = TermDag::new();
    let build_forall = |dag: &mut TermDag| {
        let forall = iri(dag, "https://example.org/forall");
        let sort = iri(dag, "https://example.org/sort");
        let p = iri(dag, "https://example.org/p");
        let bound = dag.intern_bound(0, 0);
        let body = dag.intern_app(p, vec![bound]);
        dag.intern_binder(forall, vec![sort], body)
    };
    let left = build_forall(&mut dag);
    let right = build_forall(&mut dag);
    assert_eq!(
        left, right,
        "alpha-equivalent binders hash-cons to one node"
    );
    let mut s = Subst::new();
    assert_eq!(unify(&mut dag, left, right, &mut s), Unified::Ok);
    assert_eq!(
        s.bound_count(),
        0,
        "already-equal binders unify with the empty substitution"
    );
}

#[test]
fn binder_with_metavar_body_unifies_by_binding() {
    // `∀[sort]. X` unifies with `∀[sort]. p(a)` (an ambient constant `a`, NOT the bound
    // variable) by binding the ambient metavariable X to `p(a)`; applying reproduces the
    // concrete binder.
    let mut dag = TermDag::new();
    let forall = iri(&mut dag, "https://example.org/forall");
    let sort = iri(&mut dag, "https://example.org/sort");
    let p = iri(&mut dag, "https://example.org/p");
    let a = iri(&mut dag, "https://example.org/a");
    let (_x, x_node) = dag.fresh_meta();
    let binder_meta = dag.intern_binder(forall, vec![sort], x_node);

    let concrete_body = dag.intern_app(p, vec![a]);
    let binder_concrete = dag.intern_binder(forall, vec![sort], concrete_body);

    let mut s = Subst::new();
    assert_eq!(
        unify(&mut dag, binder_meta, binder_concrete, &mut s),
        Unified::Ok
    );
    assert_eq!(
        s.resolve(&dag, x_node),
        concrete_body,
        "X binds to the concrete (ambient) binder body"
    );
    assert_eq!(
        apply(&mut dag, &s, binder_meta),
        binder_concrete,
        "applying the unifier makes the two binders identical"
    );
}

#[test]
fn binder_body_capturing_bound_var_clashes() {
    // `∀[sort]. X` against `∀[sort]. p(bound{0,0})` has NO first-order unifier: the
    // ambient metavariable X cannot be the bound variable `bound{0,0}` (it would escape
    // the binder), so the scope check clashes rather than forging an unsound binding.
    let mut dag = TermDag::new();
    let forall = iri(&mut dag, "https://example.org/forall");
    let sort = iri(&mut dag, "https://example.org/sort");
    let p = iri(&mut dag, "https://example.org/p");
    let (_x, x_node) = dag.fresh_meta();
    let binder_meta = dag.intern_binder(forall, vec![sort], x_node);

    let bound = dag.intern_bound(0, 0);
    let captured_body = dag.intern_app(p, vec![bound]);
    let binder_captured = dag.intern_binder(forall, vec![sort], captured_body);

    let mut s = Subst::new();
    assert!(
        matches!(
            unify(&mut dag, binder_meta, binder_captured, &mut s),
            Unified::Clash { .. }
        ),
        "an ambient metavariable cannot capture a local bound variable"
    );
    assert_eq!(s.bound_count(), 0, "a failed unification binds nothing");
}

#[test]
fn binder_over_distinct_sorts_clashes() {
    // Sort fidelity: a binder over sort A and one over sort B are ill-sorted to unify,
    // and clash structurally (sort EQUALITY, enforced by the sorts being children).
    let mut dag = TermDag::new();
    let forall = iri(&mut dag, "https://example.org/forall");
    let sort_a = iri(&mut dag, "https://example.org/A");
    let sort_b = iri(&mut dag, "https://example.org/B");
    let body = dag.intern_bound(0, 0);
    let binder_a = dag.intern_binder(forall, vec![sort_a], body);
    let binder_b = dag.intern_binder(forall, vec![sort_b], body);
    let mut s = Subst::new();
    assert!(
        matches!(
            unify(&mut dag, binder_a, binder_b, &mut s),
            Unified::Clash { .. }
        ),
        "binders over distinct sorts must clash (sort equality)"
    );
}

// ── Test 6: order-sorted unification over the math subsort lattice ───────────────────

/// The authored `math:` number tower `ℕ ⊑ ℤ ⊑ ℚ ⊑ ℝ ⊑ ℂ`, minted as sort leaves plus the
/// covering `SortOrder` — the caller-derived lattice the order-sorted unifier consults.
struct NumberTower {
    nat: NodeId,
    int: NodeId,
    real: NodeId,
    complex: NodeId,
    order: SortOrder,
}

fn number_tower(dag: &mut TermDag) -> NumberTower {
    let nat = iri(dag, "https://gmeow.dev/math/NaturalNumber");
    let int = iri(dag, "https://gmeow.dev/math/Integer");
    let rat = iri(dag, "https://gmeow.dev/math/RationalNumber");
    let real = iri(dag, "https://gmeow.dev/math/RealNumber");
    let complex = iri(dag, "https://gmeow.dev/math/ComplexNumber");
    let order =
        SortOrder::from_subclass_edges(&[(nat, int), (int, rat), (rat, real), (real, complex)]);
    NumberTower {
        nat,
        int,
        real,
        complex,
        order,
    }
}

#[test]
fn subsort_metavar_binds_a_narrower_term_but_not_a_wider_one() {
    // A metavar X:ℝ unifies with a term of sort ℤ (ℤ ⊑ ℝ) — the subsort binding the
    // unsorted equality rule would wrongly reject. The reverse, Y:ℤ against a term of
    // sort ℝ, clashes (ℝ ⋢ ℤ).
    let mut dag = TermDag::new();
    let tower = number_tower(&mut dag);
    let three = iri(&mut dag, "https://example.org/three"); // a constant of sort ℤ
    let pi = iri(&mut dag, "https://example.org/pi"); // a constant of sort ℝ
    let term_sorts = HashMap::from([(three, tower.int), (pi, tower.real)]);
    let ctx = SortContext::new(tower.order.clone(), term_sorts, HashMap::new());

    // X:ℝ vs three:ℤ → Ok, binds X := three.
    let (x, x_node) = dag.fresh_meta();
    let mut s = Subst::new();
    s.declare_meta_sort(x, tower.real);
    assert_eq!(
        unify_sorted(&mut dag, x_node, three, &mut s, &ctx),
        Unified::Ok,
        "ℤ ⊑ ℝ: a metavar of sort ℝ must accept a term of sort ℤ"
    );
    assert_eq!(s.resolve(&dag, x_node), three, "X binds to the ℤ term");

    // Y:ℤ vs pi:ℝ → Clash (ℝ ⋢ ℤ).
    let (y, y_node) = dag.fresh_meta();
    let mut s = Subst::new();
    s.declare_meta_sort(y, tower.int);
    assert!(
        matches!(
            unify_sorted(&mut dag, y_node, pi, &mut s, &ctx),
            Unified::Clash { .. }
        ),
        "ℝ ⋢ ℤ: a metavar of sort ℤ must reject a term of sort ℝ"
    );
    assert_eq!(s.bound_count(), 0, "a sort clash binds nothing");
}

#[test]
fn sorted_metavar_metavar_union_takes_the_meet() {
    // X:ℝ unified with Y:ℤ succeeds, and both resolve to one metavariable whose refined
    // sort is meet(ℝ,ℤ) = ℤ (the narrower of the chain).
    let mut dag = TermDag::new();
    let tower = number_tower(&mut dag);
    let ctx = SortContext::new(tower.order.clone(), HashMap::new(), HashMap::new());

    let (x, x_node) = dag.fresh_meta();
    let (y, y_node) = dag.fresh_meta();
    let mut s = Subst::new();
    s.declare_meta_sort(x, tower.real);
    s.declare_meta_sort(y, tower.int);

    assert_eq!(
        unify_sorted(&mut dag, x_node, y_node, &mut s, &ctx),
        Unified::Ok,
        "two comparable sorted metavars must unify"
    );
    let rx = s.resolve(&dag, x_node);
    let ry = s.resolve(&dag, y_node);
    assert_eq!(rx, ry, "both metavars resolve to one representative");
    assert!(
        matches!(dag.data(rx), NodeData::Meta(_)),
        "the representative is still an (unbound) metavariable"
    );
    assert_eq!(
        ctx.sort_of(&dag, rx, &s),
        Some(tower.int),
        "the representative's sort is meet(ℝ,ℤ) = ℤ"
    );
}

#[test]
fn incomparable_sorts_clash() {
    // A sort `Bool` sits outside the number tower (no covering edge to it). A metavar of a
    // number sort cannot bind a term of sort `Bool` — the sorts are incomparable.
    let mut dag = TermDag::new();
    let tower = number_tower(&mut dag);
    let bool_sort = iri(&mut dag, "https://example.org/Bool");
    let flag = iri(&mut dag, "https://example.org/flag"); // a constant of sort Bool
    let term_sorts = HashMap::from([(flag, bool_sort)]);
    let ctx = SortContext::new(tower.order.clone(), term_sorts, HashMap::new());

    let (m, m_node) = dag.fresh_meta();
    let mut s = Subst::new();
    s.declare_meta_sort(m, tower.real); // a number sort
    assert!(
        matches!(
            unify_sorted(&mut dag, m_node, flag, &mut s, &ctx),
            Unified::Clash { .. }
        ),
        "Bool ⋢ ℝ (incomparable): a number metavar must reject a Bool term"
    );
    assert_eq!(
        s.bound_count(),
        0,
        "an incomparable sort clash binds nothing"
    );
}

#[test]
fn sort_order_closure_and_meet() {
    // from_subclass_edges over the number tower's covering edges gives the full
    // reflexive-transitive subsort order and the chain meets.
    let mut dag = TermDag::new();
    let tower = number_tower(&mut dag);
    let o = &tower.order;

    assert!(o.leq(tower.nat, tower.nat), "leq is reflexive");
    assert!(o.leq(tower.nat, tower.real), "ℕ ⊑ ℝ through the closure");
    assert!(o.leq(tower.nat, tower.complex), "ℕ ⊑ ℂ through the closure");
    assert!(
        !o.leq(tower.real, tower.nat),
        "ℝ ⋢ ℕ (order is not symmetric)"
    );
    assert_eq!(
        o.meet(tower.int, tower.real),
        Some(tower.int),
        "meet(ℤ,ℝ) = ℤ"
    );
    assert_eq!(
        o.meet(tower.nat, tower.complex),
        Some(tower.nat),
        "meet(ℕ,ℂ) = ℕ"
    );
    assert_eq!(
        o.meet(tower.real, tower.int),
        Some(tower.int),
        "meet is symmetric"
    );
}
