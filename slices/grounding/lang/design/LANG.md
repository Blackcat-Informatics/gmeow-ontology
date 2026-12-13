<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Language, expression and interpretation

Two people can agree on every character of *I saw her duck* and disagree
about whether anyone moved. A system that stores one reading on the text
cannot represent that agreement or locate the disagreement. GMEOW gives
the surface, each analysis, each reading and each claim about a reading a
separate identity.

## Where language fits

Under the [shared grounding contract](../../README.md), the three peers answer
different questions about one assertion.

| Question | Owner | Example |
|---|---|---|
| What expression was used and how was it read? | [Language](../docs.md) | *Two is less than three* has a subject, a multiword predicate and an object. |
| Which mathematical relation is involved? | [Mathematics](../../math/docs.md) | A strict order relates two numbers. |
| What is the proposition and what follows from it? | [Logic](../../logic/docs.md) | The formula fixes the relation and argument order. |

Follow both paths in the [strict-order example](../examples/shared-inequality.ttl).
The two routes to a formula make the reading auditable. Sharing the formula
leaves the wording and the mathematical statement independently identifiable.
The [meaning guide](LANG-MEANING.md) explains the scope of the comparison.

The [manifest](../manifest.ttl) declares the core slice. Domain models reuse
it. [Core language](../../../core/language/docs.md) assigns a language to a
document and [languages](../../../extensions/languages/docs.md) describes
proficiency, varieties and change. The [position on language identity](../../../../docs/POSITIONS/languages.md)
explains why an external registry is insufficient as an identity system.

## From a source to a claim

1. Identify a sign system and the evidence actually available. Preserve a
   supplied string with its language and direction. A raw surface may be all
   the evidence there is.
2. Describe a [form](LANG-FORMS.md) when structure matters. A script change
   may preserve that structure. A change of word order may change it.
3. Record alternatives under separate analyses. A lexical sense can be
   shared across occurrences while its referent varies with context.
4. Bind a [denotation](LANG-MEANING.md) to the form, kind, target and
   context. An interpretation act produces a reading. Give a claim about
   that reading a standpoint. Assert content only when the act warrants it.
5. State what a [translation](LANG-TRANSLATION.md) or
   [projection](LANG-PROJECTIONS.md) preserves, under what assumptions
   and with what losses. Store unresolved readings alongside the result.

The distinction between a common structure and its realizations has a
useful analogue in the [Grammatical Framework tutorial, lesson 1](https://www.grammaticalframework.org/doc/tutorial/gf-tutorial.html)<!-- cite:lang-intro-gf -->.
There, concrete syntaxes give language-specific expressions to a shared
abstract syntax. Here the identity of a form includes its sign system.
A translation between sign systems therefore needs a correspondence,
even if both readings denote one formula.

## Choosing a representation

Use the [runtime guide](LANG-RUNTIME.md) to import an analysis or attribute
an engine result. [GMN](LANG-GMN.md) gives a model a compact means of
expressing a selected graph. A GMN decoding is a claim about structure.
An interpreter still needs evidence to endorse what that structure says.

The [ordered alternation example](LANG-REGEX.md) illustrates why a preservation
judgment includes an observation. Equality of accepted words permits one
substitution. First-match extraction exposes a counterexample to another.
Consult the [conformance matrix](LANG-CONFORMANCE.md) for refusal classes,
the [survey](LANG-REFERENCES.md) for external source boundaries and the
[design index](../docs.md#the-design-set) for the evidence attached to each guide.
