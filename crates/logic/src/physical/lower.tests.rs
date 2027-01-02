// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;

use gmeow_term_arena::engine::TermDag;

impl MathGraph {
    /// Build a [`MathGraph`] from a Turtle document of the `math:` expression vocabulary.
    pub(crate) fn from_turtle(turtle: &[u8]) -> Result<Self> {
        let dataset = purrdf::parse_dataset(turtle, "text/turtle", None)
            .map_err(|err| ir_err(format!("cannot parse math expression Turtle: {err}")))?;
        Ok(Self::from_dataset(&dataset))
    }
}

// ── math: slotIndex ordering is respected; a slot gap hard-fails ────────────────────

fn application_ttl(slots: &[(i64, &str)]) -> String {
    let mut ttl = String::from(
        "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
             @prefix ex: <https://example.org/> .\n\
             ex:app a math:ApplicationExpression ; math:operator ex:p ",
    );
    for (i, _) in slots.iter().enumerate() {
        ttl.push_str(&format!("; math:argumentSlot ex:s{i} "));
    }
    ttl.push_str(".\n");
    for (i, (index, expr)) in slots.iter().enumerate() {
        ttl.push_str(&format!(
            "ex:s{i} a math:ArgumentSlot ; math:slotIndex {index} ; math:slotExpression {expr} .\n"
        ));
    }
    ttl
}

#[test]
fn math_slot_index_orders_operands_regardless_of_authoring_order() {
    let mut dag = TermDag::new();
    // p(a, b) authored slots-forward and slots-reversed must intern identically.
    let forward = MathGraph::from_turtle(application_ttl(&[(0, "ex:a"), (1, "ex:b")]).as_bytes())
        .expect("parse");
    let reversed = MathGraph::from_turtle(application_ttl(&[(1, "ex:b"), (0, "ex:a")]).as_bytes())
        .expect("parse");
    let n_forward =
        lower_math_expression(&mut dag, &forward, "https://example.org/app").expect("forward");
    let n_reversed =
        lower_math_expression(&mut dag, &reversed, "https://example.org/app").expect("reversed");
    assert_eq!(
        n_forward, n_reversed,
        "operand order is carried by slotIndex, not authoring order"
    );

    // Swapping the operands (p(b, a)) is a DISTINCT node — order is identity-bearing.
    let swapped = MathGraph::from_turtle(application_ttl(&[(0, "ex:b"), (1, "ex:a")]).as_bytes())
        .expect("parse");
    let n_swapped =
        lower_math_expression(&mut dag, &swapped, "https://example.org/app").expect("swapped");
    assert_ne!(n_forward, n_swapped, "p(a,b) and p(b,a) are distinct");
}

#[test]
fn math_slot_gap_hard_fails() {
    let mut dag = TermDag::new();
    // Indexes {0, 2} are not contiguous — a hard fail, never a silent renumber.
    let graph = MathGraph::from_turtle(application_ttl(&[(0, "ex:a"), (2, "ex:b")]).as_bytes())
        .expect("parse");
    let err = lower_math_expression(&mut dag, &graph, "https://example.org/app")
        .expect_err("slot gap must hard-fail");
    assert_eq!(
        err,
        MathLoweringError::NonContiguousArgumentSlots {
            node: "https://example.org/app".to_owned(),
            index: 2,
            expected_position: 1,
        },
        "gap diagnostic names the non-contiguous slot family: {err:?}"
    );
    assert_eq!(
        err.failure_class(),
        "https://blackcatinformatics.ca/math/NonContiguousArgumentSlots"
    );
}

#[test]
fn math_duplicate_slot_index_hard_fails_distinctly_from_a_gap() {
    // Indexes {0, 0} are a DUPLICATE, not a gap — a distinct rejection variant/class.
    let mut dag = TermDag::new();
    let graph = MathGraph::from_turtle(application_ttl(&[(0, "ex:a"), (0, "ex:b")]).as_bytes())
        .expect("parse");
    let err = lower_math_expression(&mut dag, &graph, "https://example.org/app")
        .expect_err("duplicate slot index must hard-fail");
    assert_eq!(
        err,
        MathLoweringError::DuplicateArgumentSlotIndex {
            node: "https://example.org/app".to_owned(),
            index: 0,
        }
    );
    assert_eq!(
        err.failure_class(),
        "https://blackcatinformatics.ca/math/DuplicateArgumentSlotIndex"
    );
}

#[test]
fn math_negative_slot_index_hard_fails_as_malformed() {
    let mut dag = TermDag::new();
    let graph = MathGraph::from_turtle(application_ttl(&[(-1, "ex:a")]).as_bytes()).expect("parse");
    let err = lower_math_expression(&mut dag, &graph, "https://example.org/app")
        .expect_err("negative slot index must hard-fail");
    assert!(
        matches!(
            err,
            MathLoweringError::NegativeArgumentSlotIndex { index: -1, .. }
        ),
        "{err:?}"
    );
    assert_eq!(
        err.failure_class(),
        "https://blackcatinformatics.ca/math/MalformedArgumentSlot"
    );
}

// ── math: a declared bound-variable domain becomes a distinct sort child ────────────

/// A binder over SEVERAL indexed operands folds to its operator applied to them, in slot
/// order — and a binder over ONE keeps the bare body.
///
/// The slice authors both shapes (`math:BindingExpression` "names its body through indexed
/// math:argumentSlot cells"; a `math:ModelFormula` is "a binder over indexed
/// math:ArgumentSlot operands"), and the many-operand fold is a canonical form nothing else
/// in this crate exercises: every other binder here has one slot, and the generator's
/// `GenExpr::Bind` carries a single body, so the property generator cannot reach it either. Without
/// this, a regrouping or an operand-order regression would be invisible to every direct
/// test and caught only end-to-end by the R-lift fixture.
#[test]
fn a_multi_operand_binder_folds_to_its_operator_applied_in_slot_order() {
    fn multi_binder_ttl(first: &str, second: &str) -> String {
        format!(
            "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
                 @prefix ex: <https://example.org/> .\n\
                 @prefix op: <https://blackcatinformatics.ca/logic/dag/op/> .\n\
                 ex:binder a math:BindingExpression ;\n\
                 \x20 math:operator op:tilde ;\n\
                 \x20 math:boundVariable ex:xDecl ;\n\
                 \x20 math:argumentSlot ex:s0 , ex:s1 .\n\
                 ex:xDecl a math:VariableDeclaration .\n\
                 ex:s0 a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression {first} .\n\
                 ex:s1 a math:ArgumentSlot ; math:slotIndex 1 ; math:slotExpression {second} .\n\
                 ex:a a math:SymbolReference ; math:hasMathematicalSymbol ex:symA .\n\
                 ex:b a math:SymbolReference ; math:hasMathematicalSymbol ex:symB .\n"
        )
    }

    let graph = MathGraph::from_turtle(multi_binder_ttl("ex:a", "ex:b").as_bytes())
        .expect("two-operand binder parses");
    let mut dag = TermDag::new();
    let lowered = lower_math_expression(&mut dag, &graph, "https://example.org/binder")
        .expect("a binder over two indexed operands lowers");

    // Hand-build the SAME term: bind(op, [sort], app(op, [a, b])).
    let op = dag.intern_leaf(&TermValue::iri(
        "https://blackcatinformatics.ca/logic/dag/op/tilde",
    ));
    let sort = dag.intern_leaf(&TermValue::iri(canon::SORT_INDIVIDUAL));
    let a = dag.intern_leaf(&TermValue::iri("https://example.org/symA"));
    let b = dag.intern_leaf(&TermValue::iri("https://example.org/symB"));
    let body = dag.intern_app(op, vec![a, b]);
    let expected = dag.intern_binder(op, vec![sort], body);
    assert_eq!(
        lowered, expected,
        "a binder over indexed operands must fold to its own operator applied to them"
    );

    // Operand ORDER is identity-bearing: swapping which symbol sits at index 0 is a
    // DIFFERENT term, so the fold cannot be collapsing the slots into a set.
    let swapped = MathGraph::from_turtle(multi_binder_ttl("ex:b", "ex:a").as_bytes())
        .expect("the swapped binder parses");
    let mut swapped_dag = TermDag::new();
    let swapped_node =
        lower_math_expression(&mut swapped_dag, &swapped, "https://example.org/binder")
            .expect("the swapped binder lowers");
    assert_ne!(
        structural_digest(&dag, lowered),
        structural_digest(&swapped_dag, swapped_node),
        "swapping the operands at index 0 and 1 must change the structural digest"
    );
}

fn binder_ttl(domain: Option<&str>) -> String {
    let domain_line = match domain {
        Some(d) => format!("ex:xDecl a math:VariableDeclaration ; math:domain {d} .\n"),
        None => "ex:xDecl a math:VariableDeclaration .\n".to_owned(),
    };
    format!(
        "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
             @prefix ex: <https://example.org/> .\n\
             @prefix op: <https://blackcatinformatics.ca/logic/dag/op/> .\n\
             ex:binder a math:BindingExpression ;\n\
             \x20 math:operator op:forall ;\n\
             \x20 math:boundVariable ex:xDecl ;\n\
             \x20 math:argumentSlot ex:bodySlot .\n\
             {domain_line}\
             ex:bodySlot a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression ex:app .\n\
             ex:app a math:ApplicationExpression ; math:operator ex:p ; math:argumentSlot ex:s0 .\n\
             ex:s0 a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression ex:xOcc .\n\
             ex:xOcc a math:VariableExpression ; math:variableOccurrence ex:xOccurrence .\n\
             ex:xOccurrence a math:VariableOccurrence ; math:declaredVariable ex:xDecl .\n"
    )
}

#[test]
fn math_declared_domain_changes_binder_sort_child() {
    let mut dag = TermDag::new();
    let untyped = MathGraph::from_turtle(binder_ttl(None).as_bytes()).expect("parse");
    let typed = MathGraph::from_turtle(binder_ttl(Some("ex:Reals")).as_bytes()).expect("parse");
    let n_untyped =
        lower_math_expression(&mut dag, &untyped, "https://example.org/binder").expect("untyped");
    let n_typed =
        lower_math_expression(&mut dag, &typed, "https://example.org/binder").expect("typed");
    assert_ne!(
        n_untyped, n_typed,
        "a declared bound-variable domain is a distinct sort child (not lost)"
    );
    assert_ne!(
        dag.key(n_untyped),
        dag.key(n_typed),
        "distinct content keys"
    );
}

// ── math: free vs unscoped occurrences ──────────────────────────────────────────────

#[test]
fn math_free_declaration_lowers_to_free_and_unscoped_hard_fails() {
    // A free occurrence (declaration is a math:FreeVariableDeclaration) → a Free node.
    let free_ttl = "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
             @prefix ex: <https://example.org/> .\n\
             ex:app a math:ApplicationExpression ; math:operator ex:p ; math:argumentSlot ex:s0 .\n\
             ex:s0 a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression ex:yOcc .\n\
             ex:yOcc a math:VariableExpression ; math:variableOccurrence ex:yOccurrence .\n\
             ex:yOccurrence a math:VariableOccurrence ; math:declaredVariable ex:yDecl .\n\
             ex:yDecl a math:FreeVariableDeclaration .\n";
    let mut dag = TermDag::new();
    let graph = MathGraph::from_turtle(free_ttl.as_bytes()).expect("parse");
    let node = lower_math_expression(&mut dag, &graph, "https://example.org/app")
        .expect("free occurrence lowers");
    // p(free y): the argument is a Free node (kind tag `V`), not a Bound one.
    assert!(
        dag.key(node).contains('V'),
        "free var → Free node: {}",
        dag.key(node)
    );

    // An occurrence whose declaration is neither bound nor free-declared is a hard fail.
    let unscoped_ttl = "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
             @prefix ex: <https://example.org/> .\n\
             ex:app a math:ApplicationExpression ; math:operator ex:p ; math:argumentSlot ex:s0 .\n\
             ex:s0 a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression ex:zOcc .\n\
             ex:zOcc a math:VariableExpression ; math:variableOccurrence ex:zOccurrence .\n\
             ex:zOccurrence a math:VariableOccurrence ; math:declaredVariable ex:zDecl .\n\
             ex:zDecl a math:VariableDeclaration .\n";
    let graph = MathGraph::from_turtle(unscoped_ttl.as_bytes()).expect("parse");
    let err = lower_math_expression(&mut dag, &graph, "https://example.org/app")
        .expect_err("unscoped occurrence hard-fails");
    assert!(
        matches!(err, MathLoweringError::UnscopedOccurrence { .. }),
        "diagnostic names the unscoped occurrence: {err:?}"
    );
    assert_eq!(
        err.failure_class(),
        "https://blackcatinformatics.ca/math/UnscopedVariableOccurrence"
    );
}

// ── overflow guard: minting a Bound occurrence past the field width hard-fails ──────

/// A bound occurrence whose binder slot or de-Bruijn distance exceeds the node's field
/// width hard-fails instead of silently wrapping into a variable-capture bug.
#[test]
fn bound_occurrence_overflow_hard_fails() {
    let mut dag = TermDag::new();
    let slot_err = intern_bound_checked(&mut dag, 0, u16::MAX as usize + 1)
        .expect_err("slot overflow hard-fails");
    assert!(
        slot_err.message().contains("u16::MAX") && slot_err.message().contains("slot"),
        "diagnostic names the slot overflow: {}",
        slot_err.message()
    );
    let distance_err = intern_bound_checked(&mut dag, u32::MAX as usize + 1, 0)
        .expect_err("distance overflow hard-fails");
    assert!(
        distance_err.message().contains("u32::MAX"),
        "diagnostic names the distance overflow: {}",
        distance_err.message()
    );
}

// ── a math:NumberLiteral's typed literalValue lowers, datatype preserved ────────

#[test]
fn g7_math_number_literal_preserves_typed_datatype() {
    // `math:literalValue` as a genuine RDF typed literal (`"42"^^xsd:integer`) must
    // lower to a TYPED leaf — not hard-fail, and not silently drop the datatype.
    let ttl = "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
             @prefix xsd: <http://www.w3.org/2001/XMLSchema#> .\n\
             @prefix ex: <https://example.org/> .\n\
             ex:lit a math:NumberLiteral ; math:literalValue \"42\"^^xsd:integer .\n";
    let mut dag = TermDag::new();
    let graph = MathGraph::from_turtle(ttl.as_bytes()).expect("parse");
    let node = lower_math_expression(&mut dag, &graph, "https://example.org/lit")
        .expect("typed math:NumberLiteral lowers, not a hard fail");

    let gmeow_term_arena::engine::NodeData::Leaf(value) = dag.data(node) else {
        panic!("math:NumberLiteral must lower to a native leaf");
    };
    assert_eq!(
        dag.atom_value(*value),
        &TermValue::typed_literal("42", "http://www.w3.org/2001/XMLSchema#integer")
    );

    // It interns to the SAME node as a by-hand `typed_literal` build through the arena.
    let hand_built = dag.intern_leaf(&TermValue::typed_literal(
        "42",
        "http://www.w3.org/2001/XMLSchema#integer",
    ));
    assert_eq!(
        node, hand_built,
        "math:NumberLiteral lowering interns to the SAME node as a by-hand typed literal"
    );
}

/// Expression identity keeps the full index's first-value precedence across
/// graphs, even among unrelated authored statements.
#[test]
fn projected_expression_index_preserves_cross_graph_object_precedence() {
    let dataset = purrdf::parse_dataset(
        br"
            @prefix ex: <https://example.org/> .
            @prefix math: <https://blackcatinformatics.ca/math/> .
            ex:other ex:metadata 4 .
            ex:first { ex:lit a math:NumberLiteral ; math:literalValue 7 . }
            ex:second { ex:lit math:literalValue 7, 11 ; ex:metadata 12 . }
        ",
        "application/trig",
        None,
    )
    .expect("parse the expression and metadata");
    let root = "https://example.org/lit";
    let full = MathGraph {
        index: gmeow_math::index_dataset(dataset.as_ref()),
    };
    let expected = arena_structural_key(&full, root).expect("full index lowers the expression");
    assert_eq!(
        math_expression_structural_keys(dataset.as_ref()).get(root),
        Some(&Ok(expected))
    );
}

// ── math: a cyclic slotExpression graph hard-fails, never stack-overflows ──────────

#[test]
fn math_cyclic_expression_graph_hard_fails() {
    // ex:a's argument slot points at ex:b, whose argument slot points back at ex:a —
    // a two-triple cycle through `math:slotExpression`.
    let cyclic_ttl = "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
             @prefix ex: <https://example.org/> .\n\
             ex:a a math:ApplicationExpression ; math:operator ex:p ; math:argumentSlot ex:sa .\n\
             ex:sa a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression ex:b .\n\
             ex:b a math:ApplicationExpression ; math:operator ex:q ; math:argumentSlot ex:sb .\n\
             ex:sb a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression ex:a .\n";
    let mut dag = TermDag::new();
    let graph = MathGraph::from_turtle(cyclic_ttl.as_bytes()).expect("parse");
    let err = lower_math_expression(&mut dag, &graph, "https://example.org/a")
        .expect_err("a cyclic slotExpression graph must hard-fail, not stack-overflow");
    assert!(
        matches!(err, MathLoweringError::CyclicExpressionGraph { .. }),
        "{err:?}"
    );
    assert_eq!(
        err.failure_class(),
        "https://blackcatinformatics.ca/math/CyclicExpressionGraph"
    );
}

// ── a ROOTLESS (fully closed) cyclic component is still reached and rejected ──

/// A fully closed 2-node cycle — `ex:a`'s argument slot points at `ex:b`, whose
/// argument slot points back at `ex:a`, and NEITHER is referenced from outside the
/// cycle — has NO node satisfying [`MathGraph::expression_roots`]'s "not referenced"
/// test: EVERY member is both candidate-typed AND referenced by the OTHER member of
/// the SAME component. Before the `expression_typed_nodes` orphan-seeding pass,
/// [`math_expression_structural_keys`] therefore NEVER lowered either node at all —
/// `lower_math_expression` was never called, so `math:CyclicExpressionGraph` could
/// never fire and this case was silently invisible (zero entries, zero findings, ZERO
/// coverage) rather than a rejected root. This asserts the CAPABILITY: the closed
/// component is discovered and its cycle guard actually fires.
#[test]
fn math_expression_structural_keys_reaches_a_rootless_cyclic_component() {
    let ttl = "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
             @prefix ex: <https://example.org/> .\n\
             ex:a a math:ApplicationExpression ; math:operator ex:p ; math:argumentSlot ex:sa .\n\
             ex:sa a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression ex:b .\n\
             ex:b a math:ApplicationExpression ; math:operator ex:q ; math:argumentSlot ex:sb .\n\
             ex:sb a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression ex:a .\n";
    let dataset = purrdf::parse_dataset(ttl.as_bytes(), "text/turtle", None).expect("parse");

    // Confirm the premise: NEITHER ex:a nor ex:b is a root under the pure
    // "not referenced" test — the closed cycle has no unreferenced member.
    let graph = MathGraph::from_turtle(ttl.as_bytes()).expect("parse graph");
    assert!(
        graph.expression_roots().is_empty(),
        "a fully closed cycle has NO unreferenced member: {:?}",
        graph.expression_roots()
    );

    let results = math_expression_structural_keys(&dataset);
    assert!(
        !results.is_empty(),
        "the closed cyclic component must still be SEEDED and lowered at least once, \
             not silently skipped: {results:?}"
    );
    // Every entry must be the SAME typed rejection: the cycle guard actually fires,
    // never a silent Ok (accepting a cyclic node as an opaque leaf) and never some
    // OTHER unrelated rejection reason.
    for (node, result) in &results {
        match result {
            Err(MathLoweringError::CyclicExpressionGraph { .. }) => {}
            other => panic!("{node}: expected CyclicExpressionGraph, got {other:?}"),
        }
    }
}

// ── math: a pathologically deep application chain hard-fails on depth ─────────────

#[test]
fn math_expression_depth_exceeded_hard_fails() {
    // A chain of NESTED single-argument applications, several times deeper than
    // MAX_MATH_EXPRESSION_DEPTH, generated programmatically (not hand-authored) —
    // ex:app0(ex:app1(ex:app2(...(ex:leaf)...))).
    const CHAIN_LEN: usize = 2_000;
    let mut ttl = String::from(
        "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
             @prefix ex: <https://example.org/> .\n\
             ex:leaf a math:NumberLiteral ; math:literalValue \"1\" .\n",
    );
    for i in 0..CHAIN_LEN {
        let child = if i + 1 == CHAIN_LEN {
            "ex:leaf".to_owned()
        } else {
            format!("ex:app{}", i + 1)
        };
        ttl.push_str(&format!(
            "ex:app{i} a math:ApplicationExpression ; math:operator ex:p ; \
                 math:argumentSlot ex:s{i} .\n\
                 ex:s{i} a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression {child} .\n"
        ));
    }
    let mut dag = TermDag::new();
    let graph = MathGraph::from_turtle(ttl.as_bytes()).expect("parse");
    let err = lower_math_expression(&mut dag, &graph, "https://example.org/app0")
        .expect_err("a chain far deeper than the recursion bound must hard-fail");
    assert!(
        matches!(err, MathLoweringError::ExpressionDepthExceeded { .. }),
        "{err:?}"
    );
    assert_eq!(
        err.failure_class(),
        "https://blackcatinformatics.ca/math/ExpressionDepthExceeded"
    );
}

// ── math: per-root structural keys isolate one bad root from the rest ─────────────

#[test]
fn math_expression_structural_keys_isolates_a_bad_root_from_good_roots() {
    // Two INDEPENDENT root expressions in one dataset: ex:good is well-formed,
    // ex:bad has a slot gap. Neither is referenced as any other node's
    // math:slotExpression, so both are candidate roots.
    let ttl = "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
             @prefix ex: <https://example.org/> .\n\
             ex:good a math:ApplicationExpression ; math:operator ex:p ; \
             math:argumentSlot ex:gs0 .\n\
             ex:gs0 a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression ex:a .\n\
             ex:bad a math:ApplicationExpression ; math:operator ex:q ; \
             math:argumentSlot ex:bs0 , ex:bs2 .\n\
             ex:bs0 a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression ex:b .\n\
             ex:bs2 a math:ArgumentSlot ; math:slotIndex 2 ; math:slotExpression ex:c .\n";
    let dataset = purrdf::parse_dataset(ttl.as_bytes(), "text/turtle", None).expect("parse");
    let results = math_expression_structural_keys(&dataset);

    assert_eq!(results.len(), 2, "both roots are candidates: {results:?}");
    let good = results
        .get("https://example.org/good")
        .expect("ex:good present");
    assert!(good.is_ok(), "the well-formed root still lowers: {good:?}");

    let bad = results
        .get("https://example.org/bad")
        .expect("ex:bad present");
    let err = bad.as_ref().expect_err("the malformed root still fails");
    assert!(
        matches!(err, MathLoweringError::NonContiguousArgumentSlots { .. }),
        "{err:?}"
    );
}

// ── math: structural_digest / alpha_class_iri_for_digest are deterministic ─────────

#[test]
fn structural_digest_matches_for_alpha_equivalent_roots_and_differs_otherwise() {
    // p(a, b) authored slots-forward vs slots-reversed: the SAME expression, so the
    // SAME structural digest (they already intern to the same NodeId — this checks
    // the digest built on top of that identity agrees too).
    let forward = MathGraph::from_turtle(application_ttl(&[(0, "ex:a"), (1, "ex:b")]).as_bytes())
        .expect("parse");
    let reversed = MathGraph::from_turtle(application_ttl(&[(1, "ex:b"), (0, "ex:a")]).as_bytes())
        .expect("parse");

    let digest_a =
        arena_structural_key(&forward, "https://example.org/app").expect("forward lowers");
    let digest_b =
        arena_structural_key(&reversed, "https://example.org/app").expect("reversed lowers");

    assert_eq!(
        digest_a, digest_b,
        "alpha-equivalent expressions share one structural digest"
    );
    // Deterministic: computing it again from the same graph is byte-identical.
    assert_eq!(
        digest_a,
        arena_structural_key(&forward, "https://example.org/app").expect("forward lowers")
    );

    // p(b, a) is a DISTINCT expression (operand order is identity-bearing) — a
    // DIFFERENT digest.
    let swapped = MathGraph::from_turtle(application_ttl(&[(0, "ex:b"), (1, "ex:a")]).as_bytes())
        .expect("parse");

    let digest_c =
        arena_structural_key(&swapped, "https://example.org/app").expect("swapped lowers");
    assert_ne!(digest_a, digest_c, "p(a,b) and p(b,a) get distinct digests");

    // The live minting entry point — the SAME one production calls — is content-stable
    // over the digest and injective across distinct digests.
    let iri_a = alpha_class_iri_for_digest(&digest_a);
    assert_eq!(
        iri_a,
        alpha_class_iri_for_digest(&digest_a),
        "minting is deterministic"
    );
    assert_ne!(
        iri_a,
        alpha_class_iri_for_digest(&digest_c),
        "distinct digests mint distinct alpha-class IRIs"
    );
}

/// Build a one-variable-binder `math:` expression `∀x. p(x)` whose every
/// declaration/occurrence/slot subject is suffixed by `suffix` — a family of
/// alpha-variants differing ONLY in the bound-variable declaration's IRI (and its
/// `rdfs:label`) can therefore be generated programmatically instead of
/// hand-authoring near-duplicate fixtures.
fn one_var_binder_variant_ttl(suffix: &str) -> String {
    format!(
        "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
             @prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\
             @prefix ex: <https://example.org/> .\n\
             @prefix op: <https://blackcatinformatics.ca/logic/dag/op/> .\n\
             ex:binder{suffix} a math:BindingExpression ;\n\
             \x20 math:operator op:forall ;\n\
             \x20 math:boundVariable ex:decl{suffix} ;\n\
             \x20 math:argumentSlot ex:bodySlot{suffix} .\n\
             ex:decl{suffix} a math:VariableDeclaration ; rdfs:label \"{suffix}\"@en .\n\
             ex:bodySlot{suffix} a math:ArgumentSlot ; math:slotIndex 0 ; \
             math:slotExpression ex:app{suffix} .\n\
             ex:app{suffix} a math:ApplicationExpression ; math:operator ex:p ; \
             math:argumentSlot ex:s0{suffix} .\n\
             ex:s0{suffix} a math:ArgumentSlot ; math:slotIndex 0 ; \
             math:slotExpression ex:occ{suffix} .\n\
             ex:occ{suffix} a math:VariableExpression ; math:variableOccurrence ex:o{suffix} .\n\
             ex:o{suffix} a math:VariableOccurrence ; math:declaredVariable ex:decl{suffix} .\n"
    )
}

fn one_var_binder_variant_root(suffix: &str) -> String {
    format!("https://example.org/binder{suffix}")
}

// ── 1. Alpha-equivalence: see the `interning` property-test module below ─────────
//
// The hand-enumerated "a handful of hardcoded suffixes share one digest" case that
// used to live here is now STRICTLY SUBSUMED by
// `interning::bound_variable_renaming_does_not_change_digest` (arbitrary generated
// renamings, not five fixed strings) and `interning::shadowing_changes_binder_resolution_and_digest`
// (the nested-shadowing case, generated rather than hand-authored) — both drive the
// REAL `MathGraph`/`lower_math_expression` pipeline the same way this test did, over
// a generated rather than enumerated input space. Deleted per the no-duplicate-of-
// record standing instruction rather than kept alongside its own superset.

// ── the leaf fallback HARD-FAILS an ill-typed node, never degrades it ─────────

/// A `math:slotExpression` pointed directly at a bare `math:VariableOccurrence` (the
/// SHAPE the committed alpha-equivalence fixtures originally used, before they were
/// corrected to the `math:VariableExpression`-wrapped shape) is a genuine type error —
/// `math:VariableOccurrence` is not itself a `math:MathematicalExpression`. It must be
/// REJECTED, never silently accepted as an opaque IRI leaf keyed on the occurrence's
/// own subject (which would let two non-alpha-equivalent expressions collide, or let
/// an authored `math:structuralKey` claim an identity for a thing the grammar itself
/// refutes).
#[test]
fn bare_variable_occurrence_as_slot_expression_hard_fails() {
    let ttl = "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
             @prefix ex: <https://example.org/> .\n\
             ex:app a math:ApplicationExpression ; math:operator ex:p ; \
             math:argumentSlot ex:s0 .\n\
             ex:s0 a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression ex:occ .\n\
             ex:occ a math:VariableOccurrence ; math:declaredVariable ex:decl .\n\
             ex:decl a math:VariableDeclaration .\n";
    let graph = MathGraph::from_turtle(ttl.as_bytes()).expect("parse");
    let mut dag = TermDag::new();
    let err = lower_math_expression(&mut dag, &graph, "https://example.org/app")
        .expect_err("a bare math:VariableOccurrence slot target must hard-fail");
    match &err {
        MathLoweringError::UnrecognizedExpressionType { node, types } => {
            assert_eq!(node, "https://example.org/occ");
            assert_eq!(
                types,
                &vec!["https://blackcatinformatics.ca/math/VariableOccurrence".to_owned()]
            );
        }
        other => panic!("expected UnrecognizedExpressionType, got {other:?}"),
    }
    assert_eq!(
        err.failure_class(),
        "https://blackcatinformatics.ca/math/UnrecognizedExpressionType"
    );
}

/// A node carrying a genuinely UNKNOWN/typo'd `math:` type (never authored anywhere
/// in the `math:` vocabulary) used as a slot operand must hard-fail exactly the same
/// way — the fallback is not merely a denylist of the classes this file happens to
/// know about.
#[test]
fn typo_math_type_as_slot_expression_hard_fails() {
    let ttl = "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
             @prefix ex: <https://example.org/> .\n\
             ex:app a math:ApplicationExpression ; math:operator ex:p ; \
             math:argumentSlot ex:s0 .\n\
             ex:s0 a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression ex:bogus .\n\
             ex:bogus a math:MathematicalSttaement .\n";
    let graph = MathGraph::from_turtle(ttl.as_bytes()).expect("parse");
    let mut dag = TermDag::new();
    let err = lower_math_expression(&mut dag, &graph, "https://example.org/app").expect_err(
        "a typo'd math: class on a slot target must hard-fail, never silently \
                         degrade to an opaque leaf",
    );
    assert!(
        matches!(err, MathLoweringError::UnrecognizedExpressionType { .. }),
        "{err:?}"
    );
}

/// A `math:SymbolReference` leaf (the RECOGNIZED constant-operand type, e.g.
/// `slices/grounding/math/examples/reference-ast-act.ttl`'s `ex:leftMatrixRef`) is
/// still accepted through the fallback, interning its own IRI exactly like an
/// untyped external constant — the stricter fallback rejects UNRECOGNIZED `math:`
/// types, never every `math:` type whatsoever.
#[test]
fn symbol_reference_leaf_interns_on_its_symbol_not_its_own_iri() {
    // TWO independently authored copies of the same expression over the SAME symbols,
    // differing only in their occurrence-wrapper IRIs. This is the case the shipped
    // reference example cannot express, because it reuses one pair of occurrence nodes
    // across both of its expressions — holding constant the very IRIs the defect moved
    // with, which is why a digest keyed on the wrapper looked correct there.
    let ttl = |refl: &str, refr: &str, app: &str, s0: &str, s1: &str| {
        format!(
            "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
                 @prefix ex: <https://example.org/> .\n\
                 ex:{app} a math:ApplicationExpression ; math:operator ex:p ; \
                 math:argumentSlot ex:{s0} , ex:{s1} .\n\
                 ex:{s0} a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression ex:{refl} .\n\
                 ex:{s1} a math:ArgumentSlot ; math:slotIndex 1 ; math:slotExpression ex:{refr} .\n\
                 ex:{refl} a math:SymbolReference ; math:hasMathematicalSymbol ex:symL .\n\
                 ex:{refr} a math:SymbolReference ; math:hasMathematicalSymbol ex:symR .\n\
                 ex:symL a math:MathematicalSymbol .\n\
                 ex:symR a math:MathematicalSymbol .\n"
        )
    };
    let digest_of = |text: &str, root: &str| {
        let graph = MathGraph::from_turtle(text.as_bytes()).expect("parse");
        let mut dag = TermDag::new();
        let node = lower_math_expression(&mut dag, &graph, root).expect("lowers");
        structural_digest(&dag, node)
    };
    let a = digest_of(
        &ttl("refA0", "refA1", "appA", "sA0", "sA1"),
        "https://example.org/appA",
    );
    let b = digest_of(
        &ttl("refB0", "refB1", "appB", "sB0", "sB1"),
        "https://example.org/appB",
    );
    assert_eq!(
        a, b,
        "two independently authored copies of one expression over the SAME symbols must \
             intern to ONE key; a digest that moves with the occurrence-wrapper IRI is a label, \
             not a content key, and the alpha-equivalence contract is false"
    );

    // Different SYMBOLS must still separate — the fix must not collapse distinct content.
    let other = digest_of(
        &ttl("refA0", "refA1", "appA", "sA0", "sA1").replace("ex:symR", "ex:symZ"),
        "https://example.org/appA",
    );
    assert_ne!(
        a, other,
        "expressions over DIFFERENT symbols must not collide"
    );
}

// ── 2. Injectivity: structurally DISTINCT expressions get DIFFERENT digests ───────

#[test]
fn structurally_distinct_expressions_get_distinct_digests() {
    let mut dag = TermDag::new();

    // f(a, b) vs f(b, a): swapped slot indexes at the same operator — operand order
    // is always identity-bearing for a `math:ApplicationExpression`.
    let fab = MathGraph::from_turtle(application_ttl(&[(0, "ex:a"), (1, "ex:b")]).as_bytes())
        .expect("parse f(a,b)");
    let fba = MathGraph::from_turtle(application_ttl(&[(0, "ex:b"), (1, "ex:a")]).as_bytes())
        .expect("parse f(b,a)");
    let n_fab = lower_math_expression(&mut dag, &fab, "https://example.org/app").expect("f(a,b)");
    let n_fba = lower_math_expression(&mut dag, &fba, "https://example.org/app").expect("f(b,a)");

    // A DIFFERENT operator entirely, over the SAME operands/shape as f(a,b).
    let ttl_g = "@prefix math: <https://blackcatinformatics.ca/math/> .\n\
             @prefix ex: <https://example.org/> .\n\
             ex:app a math:ApplicationExpression ; math:operator ex:g ; \
             math:argumentSlot ex:s0 , ex:s1 .\n\
             ex:s0 a math:ArgumentSlot ; math:slotIndex 0 ; math:slotExpression ex:a .\n\
             ex:s1 a math:ArgumentSlot ; math:slotIndex 1 ; math:slotExpression ex:b .\n";
    let g_graph = MathGraph::from_turtle(ttl_g.as_bytes()).expect("parse g(a,b)");
    let n_g = lower_math_expression(&mut dag, &g_graph, "https://example.org/app").expect("g(a,b)");

    // A different binder sort/domain over an otherwise identical binder shape.
    let untyped = MathGraph::from_turtle(binder_ttl(None).as_bytes()).expect("parse untyped");
    let typed =
        MathGraph::from_turtle(binder_ttl(Some("ex:Reals")).as_bytes()).expect("parse typed");
    let n_untyped = lower_math_expression(&mut dag, &untyped, "https://example.org/binder")
        .expect("untyped binder");
    let n_typed = lower_math_expression(&mut dag, &typed, "https://example.org/binder")
        .expect("typed binder");

    let labeled_digests = [
        ("f(a,b)", structural_digest(&dag, n_fab)),
        ("f(b,a)", structural_digest(&dag, n_fba)),
        ("g(a,b)", structural_digest(&dag, n_g)),
        ("untyped binder", structural_digest(&dag, n_untyped)),
        ("typed binder", structural_digest(&dag, n_typed)),
    ];
    for i in 0..labeled_digests.len() {
        for j in (i + 1)..labeled_digests.len() {
            let (name_i, digest_i) = &labeled_digests[i];
            let (name_j, digest_j) = &labeled_digests[j];
            assert_ne!(
                digest_i, digest_j,
                "{name_i} and {name_j} are structurally distinct and must get distinct \
                     digests"
            );
        }
    }
}

// ── 3. Interning: α-variants of ONE expression add nodes for the distinct ─────────
// ──    structure only, never once per variant ─────────────────────────────────────

#[test]
fn alpha_variants_of_one_expression_intern_to_a_fixed_node_count() {
    let mut dag = TermDag::new();
    let len_before = dag.len();

    // A single one-variable-binder expression is built from exactly 6 distinct
    // constituent nodes (its `forall` op leaf, the untyped-individual sort leaf,
    // `p`'s op leaf, the bound occurrence, the `App` node, the `Binder` node
    // itself) — so this family must be STRICTLY larger than 6 for "grew by far
    // fewer nodes than variants lowered" to be a meaningful (non-vacuous) claim.
    let variants = [
        "Alpha", "Beta", "Gamma", "Delta", "Epsilon", "Zeta", "Eta", "Theta", "Iota", "Kappa",
    ];
    let mut nodes = Vec::new();
    for suffix in variants {
        let ttl = one_var_binder_variant_ttl(suffix);
        let graph = MathGraph::from_turtle(ttl.as_bytes()).expect("variant parses");
        let root = one_var_binder_variant_root(suffix);
        let node = lower_math_expression(&mut dag, &graph, &root).expect("variant lowers");
        nodes.push(node);
    }

    // Every variant interns to the SAME node (hash-consing under alpha-equivalence).
    assert!(
        nodes.windows(2).all(|w| w[0] == w[1]),
        "all α-variants intern to one NodeId: {nodes:?}"
    );

    // The dag grew by the FIXED, small number of distinct constituent nodes a single
    // one-variable-binder expression is built from (its `forall` op leaf, the
    // untyped-individual sort leaf, `p`'s op leaf, the bound occurrence, the App
    // node, the Binder node) — strictly fewer nodes than the number of α-variants
    // lowered, never one new node per variant.
    let distinct_nodes_added = dag.len() - len_before;
    assert!(
        distinct_nodes_added > 0,
        "the dag actually grew by lowering the first variant"
    );
    assert!(
        distinct_nodes_added < variants.len(),
        "{distinct_nodes_added} distinct nodes added for {} α-variants of ONE expression — \
             must intern to far fewer nodes than variants lowered, never grow linearly with N",
        variants.len()
    );

    // Re-lowering the SAME shapes a second time must add ZERO new nodes at all (pure
    // re-interning) — proving the count above was not an accident of some
    // sub-structure not being fully shared.
    let stable_len = dag.len();
    for suffix in variants {
        let ttl = one_var_binder_variant_ttl(suffix);
        let graph = MathGraph::from_turtle(ttl.as_bytes()).expect("variant re-parses");
        let root = one_var_binder_variant_root(suffix);
        let _ = lower_math_expression(&mut dag, &graph, &root).expect("variant re-lowers");
    }
    assert_eq!(
        dag.len(),
        stable_len,
        "re-lowering the same α-variants a second time adds ZERO new nodes"
    );
}
