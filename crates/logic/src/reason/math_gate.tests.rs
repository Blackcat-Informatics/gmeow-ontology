// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use purrdf::RdfTerm;

/// The embedded `math/module.ttl` compiles cleanly (no error-severity diagnostic) and
/// carries the two builtin-bound-consequent dimension-gate constraints PLUS the three
/// `math:UndimensionedQuantity` coverage obligations (R4: every `math:homogeneousOperand`
/// / integral `math:integrand` / `math:withRespectTo` target itself carries a
/// `math:hasDimension`, closing the gap the `math:Quantity`-scoped `hasDimension min 1`
/// restriction alone does not reach). This does NOT exercise the `verify()` production
/// surface (that is `dimension_gate.rs`'s job) — it pins the compile-source contract the
/// `make-validate` SHACL surface then derives from, so a future authoring mistake in
/// `module.ttl` is caught here rather than only downstream.
#[test]
fn embedded_module_ttl_compiles_and_carries_the_dimension_gate_constraints() {
    let observed = &crate::verify::prepared_gates::shared().math_compilation;
    let errors: Vec<_> = observed
        .diagnostics
        .iter()
        .filter(|d| d.severity == gmeow_logic_compile::frontend::Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "the embedded math/module.ttl must compile with no error diagnostics: {errors:?}"
    );

    let expect_constraint = |name: &str, expected_target: &str, expected_class: &str| {
        let constraint = observed
            .constraints
            .iter()
            .find(|c| c.iri.ends_with(name))
            .unwrap_or_else(|| panic!("expected constraint {name} to be present"));
        assert_eq!(
            constraint.target, expected_target,
            "{name} must target {expected_target}"
        );
        assert_eq!(
            constraint.failure_class.as_deref(),
            Some(expected_class),
            "{name} must enforce {expected_class}"
        );
        // The SHACL/SPARQL derivation the make-validate surface consumes must render
        // non-empty — proves the Exists-consequent constraint shape is projectable, not
        // just parseable.
        let sparql = &constraint.projected_sparql;
        assert!(
            !sparql.trim().is_empty(),
            "{name} must project a non-empty sh:SPARQLConstraint"
        );
    };
    expect_constraint(
        "HomogeneousOperandDimensionedConstraint",
        "ObjectsOf(\"https://blackcatinformatics.ca/math/homogeneousOperand\")",
        "https://blackcatinformatics.ca/math/UndimensionedQuantity",
    );
    expect_constraint(
        "IntegrandDimensionedConstraint",
        "ObjectsOf(\"https://blackcatinformatics.ca/math/integrand\")",
        "https://blackcatinformatics.ca/math/UndimensionedQuantity",
    );
    expect_constraint(
        "WithRespectToDimensionedConstraint",
        "ObjectsOf(\"https://blackcatinformatics.ca/math/withRespectTo\")",
        "https://blackcatinformatics.ca/math/UndimensionedQuantity",
    );
}

const MATH: &str = "https://blackcatinformatics.ca/math/";
const INHOMOGENEITY: &str = "https://blackcatinformatics.ca/math/DimensionalInhomogeneity";

/// The violation-rule shape `lower_constraint_violation_rules` emits for the
/// homogeneity law: two operands of one expression whose dimensions are not equal.
fn inhomogeneity_rule() -> crate::rule_ir::EvalRule {
    use crate::query_ir::QBuiltin;
    use crate::rule_ir::{EvalAtom, EvalRule, EvalTerm};
    let var = |name: &str| EvalTerm::Var(name.to_owned());
    let body =
        |s: &str, p: &str, o: &str| EvalAtom::positive(var(s), &format!("{MATH}{p}"), var(o));
    let mut rule = EvalRule::positive(
        "urn:test:math-gate:inhomogeneity",
        EvalAtom::positive(
            var("?e"),
            "http://www.w3.org/1999/02/22-rdf-syntax-ns#type",
            EvalTerm::ConstNamed(INHOMOGENEITY.to_owned()),
        ),
        vec![
            body("?e", "homogeneousOperand", "?a"),
            body("?e", "homogeneousOperand", "?b"),
            body("?a", "hasDimension", "?da"),
            body("?b", "hasDimension", "?db"),
        ],
    );
    rule.constraint_tag = Some("urn:test:math-gate:law".to_owned());
    rule.builtins.push(QBuiltin::DimEqual {
        d1: crate::query_ir::QTerm::Var("?da".to_owned()),
        d2: crate::query_ir::QTerm::Var("?db".to_owned()),
    });
    rule
}

fn gate_markers(ttl: &str, derived: &[purrdf::RdfQuad]) -> Vec<(String, String)> {
    let source = purrdf::parse_dataset(ttl.as_bytes(), "text/turtle", None).expect("valid Turtle");
    super::dimension_gate_markers_with_rules(&source, derived, &[inhomogeneity_rule()])
        .expect("the gate runs through the reasoning path")
}

const AREA_CELLS: &str = "\
@prefix math: <https://blackcatinformatics.ca/math/> .
@prefix ex: <http://example.org/math/> .
ex:area a math:DerivedDimension ; math:baseDimensionExponent ex:areaCell .
ex:areaCell math:exponentOfDimension math:lengthDimension ;
    math:exponentNumerator 2 ; math:exponentDenominator 1 .
ex:q1 math:hasDimension ex:area .
ex:q2 math:hasDimension math:lengthDimension .
";

/// The dimension builtin reads exact-rational exponent literals asserted in the default
/// graph through the single reasoning path: a derived `L^2` dimension differs from `L`
/// and is reported, and the same cells make two quantities of equal derived dimension
/// homogeneous. Protects the invariant that moving the gate onto the reasoning path
/// loses neither default-graph quads nor literal objects.
#[test]
fn dimension_gate_reads_default_graph_literal_exponent_cells_through_the_reasoning_path() {
    let inhomogeneous = format!("{AREA_CELLS}ex:mix math:homogeneousOperand ex:q1 , ex:q2 .\n");
    assert_eq!(
        gate_markers(&inhomogeneous, &[]),
        [(
            "http://example.org/math/mix".to_owned(),
            INHOMOGENEITY.to_owned()
        )]
    );

    let homogeneous = format!(
        "{AREA_CELLS}ex:q3 math:hasDimension ex:area .\n\
         ex:same math:homogeneousOperand ex:q1 , ex:q3 .\n"
    );
    assert!(gate_markers(&homogeneous, &[]).is_empty());
}

/// A dimension edge that exists only in the reasoned closure's derived edges still
/// participates, and a row the reasoner derives that is not one of the gate's own
/// violation rules is never reported as a marker.
#[test]
fn dimension_gate_gates_derived_edges_and_reports_only_its_own_rows() {
    let asserted = format!("{AREA_CELLS}ex:mix math:homogeneousOperand ex:q1 , ex:q4 .\n");
    assert!(
        gate_markers(&asserted, &[]).is_empty(),
        "an operand with no dimension cannot be compared"
    );
    let derived = [purrdf::RdfQuad::new(
        RdfTerm::iri("http://example.org/math/q4"),
        format!("{MATH}hasDimension"),
        RdfTerm::iri(format!("{MATH}lengthDimension")),
    )];
    assert_eq!(
        gate_markers(&asserted, &derived),
        [(
            "http://example.org/math/mix".to_owned(),
            INHOMOGENEITY.to_owned()
        )]
    );
}
