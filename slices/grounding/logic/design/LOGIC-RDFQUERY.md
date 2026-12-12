<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Logic — RDFQuery design

[Grounding](../../README.md) · [Logic](../docs.md) · [Mathematical expressions](../../math/design/MATHEMATICS-EXPRESSIONS.md) · [Form and syntax](../../lang/design/LANG-FORMS.md)

RDFQuery is a design for an input language. No grammar, parser or execution
claim is attached to the name. The design commits to a typed query in the
[intermediate representation](LOGIC-IR.md) and a named consumer under
Principle 15.

## What GMEOW already owns

Consider a request for every organization within two steps of a supplied node.
A [named path](LOGIC-PATHS.md) supplies the traversal. The proposed input
language would bind the node and maximum depth, choose a world and identify
whether the caller wants unique endpoints or individual routes.

[SPARQL 1.1 Query, §§9 and 15.3](https://www.w3.org/TR/sparql11-query/)<!-- cite:logic-rdfquery-sparql -->
gives a useful comparison for endpoint matching and duplicate elimination.
An export also needs a disposition for any context or provenance that the
query result omits. Under the [reasoning contract](LOGIC-CONTRACT.md), a
budget-limited search returning no bindings is distinguishable from a complete
search with an empty answer.

## The named consumer (P15)

The proposed consumer combines RDF transcoding, editor support and diagnostic
reporting. Its query must identify the source expression behind a diagnostic
and retain the evaluation status when rendering answers. A syntax qualifies
when that consumer can parse a query, check its bindings, evaluate it under a
declared contract and report the result with its evidence.

## Where this sits

| Concern | Document |
|---|---|
| The projection doctrine this surface obeys | [`LOGIC.md`](LOGIC.md), [`LOGIC-META-SEMANTICS.md`](LOGIC-META-SEMANTICS.md) |
| The typed IR an RDFQuery surface parses into | [`LOGIC-IR.md`](LOGIC-IR.md) |
| The reasoning result every answer carries | [`LOGIC-SEMANTICS.md`](LOGIC-SEMANTICS.md), [`LOGIC-CONTRACT.md`](LOGIC-CONTRACT.md) |
| Named, parametric, composable units (rules, paths, functions) | [`LOGIC-PATHS.md`](LOGIC-PATHS.md), [`LOGIC-CORRESPONDENCE.md`](LOGIC-CORRESPONDENCE.md) |
| The computation-surface sibling (derivation/aggregation → SHACL-AF) | [`LOGIC-SHACL-AF.md`](LOGIC-SHACL-AF.md) |
| The loss ledger and preservation contract any surface declares | [`LOGIC-CONFORMANCE.md`](LOGIC-CONFORMANCE.md) |

See the [vocabulary](../module.ttl) for the canonical terms.
