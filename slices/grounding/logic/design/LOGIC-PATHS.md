<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Logic — Named & Parametric Predicate Paths

[Grounding](../../README.md) · [Logic](../docs.md) · [Relations and sets](../../math/design/MATHEMATICS-NUMBERS-AND-SETS.md) · [Pattern languages](../../lang/design/LANG-REGEX.md)

A named `logic:PathShape` lets a [correspondence](LOGIC-CORRESPONDENCE.md)
or query reuse a traversal with different bounds. The target must preserve
the meaning of a step and the allowed lengths.

## What SPARQL §9 cannot say

[SPARQL 1.1 Query, §§9.1 and 9.3](https://www.w3.org/TR/sparql11-query/)<!-- cite:logic-paths-sparql -->
defines `?`, `*` and `+`, sequences, alternatives and negated property sets.
It has no counted repetition token `{n,m}` or named path invocation with
parameter binding. A missing token does not imply a missing reachability query.

For one to three hops along `:p`, use `(:p|:p/:p|:p/:p/:p)`. For any forward
predicate, `(:p|!:p)` includes both `:p` and every other predicate. A finite
union of triple patterns with a fresh predicate variable at each step also
allows a namespace filter on each variable. Use `SELECT DISTINCT` on the
endpoints when the contract asks only for reachable pairs. The number of
matching routes can differ from the number of distinct pairs.

These are ways to express the query. The [projection](#two-projections-and-where-the-loss-is)
and its recorded loss determine what a particular consumer receives.

## The PathShape construct

A [`logic:PathShape`](../module.ttl) is a **named, parametric predicate-path traversal
specification** — a reusable description of how to walk the graph. It carries exactly
three facets.

1. **A base step** — either a named predicate ([`logic:pathStepPredicate`](../module.ttl))
   *or* a predicate wildcard ([`logic:pathWildcard`](../module.ttl) `true`). The two
   are mutually exclusive: a step is one named edge XOR any edge. A shape carrying
   both (or an unrecognized `pathWildcard` literal) is malformed: the frontend
   extractor emits a diagnostic and skips the shape — it is never silently dropped
   and never causes a hard process abort, consistent with the project-wide
   frontend-extractor convention.
2. **A bounded depth** — [`logic:pathMinDepth`](../module.ttl) …
   [`logic:pathMaxDepth`](../module.ttl). The minimum defaults to one hop when absent;
   an absent maximum means *unbounded* (the `+` / transitive-closure reading). When
   the maximum is present the path is a bounded `{min,max}` traversal — the construct
   SPARQL §9 lacks. A minimum above the maximum is malformed and is surfaced as a
   diagnostic; the shape is skipped.
3. **A predicate-namespace scope** — [`logic:pathNamespaceScope`](../module.ttl), an
   IRI prefix that bounds a wildcard step to a single vocabulary. An unscoped wildcard
   matches predicates in any namespace. A prefix limits which predicates match
   but imposes no fixed bound on the number of matching neighbors.

The shape is the **canonical** form. It is not OWL, not SPARQL, not Datalog — it is
the `logic:` individual those surfaces are projected *from* (Principle 17). Authoring
it once gives a term that competency questions, rules, and tooling reference by IRI.

## Named, parametric invocation

A [`logic:PathInvocation`](../module.ttl) is the reified form of a by-name call. It
binds the shape's declared depth parameter ([`logic:pathDepthParam`](../module.ttl),
e.g. `"maxDepth"`) to a concrete value ([`logic:pathDepthArg`](../module.ttl)) via
[`logic:invokesPathShape`](../module.ttl). The surface syntax

```text
:nearbyOrgs(?maxDepth := 2)
```

is a *rendering* of that individual, not a parallel construct: parsing the call
produces the invocation, and the invocation alone is what the engine reasons over.
This is the same reification discipline the rest of the logic set uses — a parametric
call is data, not a privileged syntax.

## Two projections, and where the loss is

A PathShape is rendered to two evaluable surfaces. Each projection declares its
preservation in the loss ledger ([`LOGIC-CONFORMANCE.md`](LOGIC-CONFORMANCE.md),
`target_meta`), never silently.

### Datalog — exact, and the runtime

A bounded `{min,max}` path lowers to a **stratified, terminating** Datalog program by
unrolling the depth without recursion:

```prolog
edge(X, Y)  :- triple(X, P, Y).            % P restricted to the namespace scope, if set
reach1(X,Y) :- edge(X, Y).
reachK(X,Y) :- reach«K-1»(X, Z), edge(Z, Y).
reachable(X,Y) :- reachK(X, Y).            % for K in min..=max
```

For a finite input and a positive minimum, the expansion computes the union of
the endpoint pairs for the requested lengths. For an unbounded maximum, compute
the minimum prefix and close under additional steps to a least fixed point.
A zero-length case requires a separate identity relation over the selected
nodes. The graph-descent resolver for [lifting](LOGIC-CORRESPONDENCE.md)
answers a different question about reconstructing source assertions.

### SPARQL property paths — extended, with declared exit loss

The canonical PathShape also projects to the SPARQL property-path algebra. Per the
SUBSUME-EXTEND-ENHANCE doctrine, GMEOW **extends** that algebra rather than crippling
the path to fit §9:

- A named-predicate `{min,max}` path projects to a bounded-range node — losslessly
  representable in the extended algebra, and unrollable to a finite
  alternative-of-sequences (`p | p/p | p/p/p`) for a standard consumer.
- A wildcard step projects to an any-predicate node, optionally namespace-scoped.

The target `logic:PropertyPathProjection` must distinguish exact expansion
from approximation. For example, dropping a namespace filter can introduce
extra answers. A consumer of the extended algebra may support a wildcard even
when a standard export cannot carry the same scoped node directly.

#### A declared asymmetry

GMEOW parses and serializes extended `p{n,m}` syntax. The predicate wildcard
is emit-only in the GMEOW query surface. Its serialization alone provides
no round-trip guarantee.

## Where this sits

| Concern | Document |
|---|---|
| The projection doctrine these surfaces obey | [`LOGIC.md`](LOGIC.md), [`LOGIC-FOUNDATION.md`](LOGIC-FOUNDATION.md) |
| The typed IR a PathShape compiles through | [`LOGIC-IR.md`](LOGIC-IR.md) |
| The loss ledger and preservation kinds | [`LOGIC-CONFORMANCE.md`](LOGIC-CONFORMANCE.md) |
| The least-model runtime that evaluates the Datalog projection | [`LOGIC-RUNTIME.md`](LOGIC-RUNTIME.md) |
| Transaction-logic *state* paths (a different "path") | [`LOGIC-TRANSACTION.md`](LOGIC-TRANSACTION.md) |

The vocabulary is in [`../module.ttl`](../module.ttl); a worked example —
`:nearbyOrgs(?maxDepth := 2)` and a named-predicate `:ancestorsTo3` — is in
[`../examples/predicate-paths.ttl`](../examples/predicate-paths.ttl).
