<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Pinned textual regex datatype

`gmeow:linearRegex` is a lang-owned literal datatype for a declared external
textual syntax, reusable by downstream applications without moving grounding
ownership. The version-one contract fixes Rust regex 1.13.1 with regex-syntax
0.8.11, string-regex defaults except explicit inline flags, Unicode 16.0.0
property/simple-fold tables, and leftmost-first non-overlapping matches against
original Unicode text. A pattern permitting any zero-width match is malformed.

The locally inspected regex-syntax general-category and simple-fold files
declare Unicode 16.0.0. The fold relation uses C/S pairs, not full F expansions;
comparison by simple folding is independent of locale. A caller must not
substitute a host Unicode release, byte-regex dialect or SPARQL/SHACL pattern
semantics while retaining this datatype.

Regex's individual-search bound is O(m*n), linear in input length n for fixed
pattern size m. Its leftmost-first iteration has an O(m*n*n) worst case. The
datatype name promises no stronger total-enumeration bound. Checking only an
empty input does not prove a pattern cannot match zero-width in a nonempty
context.

Canonical constraints can require the datatype of supplied values. An operation that
claims lexical validity, nonempty matches or actual search must check those properties
and fail explicitly when it cannot. The worked example exercises one restricted fragment.

The cue application's phrase comparison and sentence scope are separate
contracts: its word categories/simple-fold pairs use Unicode 16.0.0; its default
UAX 29 sentence segmentation uses Unicode 17.0.0, matching the inspected
unicode-segmentation 1.13.3 table constant. Phrase folding never silently alters
regex input. Both preserve original literal identity and recover code-point
offsets against the original text.

## Two observations of ordered alternation

In the [worked example](../examples/regex-observations.ttl), each of `a|ab` and `ab|a` accepts
exactly the two literal words `a` and `ab` under whole-string matching. Each branch consists of
one literal word, so the two `math:FiniteSet` enumerations are exhaustive. The `logic:Formula`
quantifies equality of their membership predicates. This justifies reordering for that observation.

On input `ab`, leftmost-first extraction returns `[0, 1)` for the first pattern and `[0, 2)` for
the second. Both anchors use code-point offsets on the original input. The
[competency query](../queries/competency/regex-observations.rq) checks the enumerations,
formula linkage and recorded spans.

The [conformance producer](../../../../crates/pipeline/src/stages/conformance/regex_observations.rs)
reads both expressions and both denotation contexts from the example. It admits only an
alternation of nonempty literal words. Every branch of the parsed expression contributes
one word, so enumerating the branches rules out additional accepted words. The producer
checks the declared cardinalities and member identities, reconstructs the membership
formula and runs both whole-string recognizers against the complete enumeration.

Each unanchored search uses the original input. The producer converts the returned UTF-8
byte range to code-point offsets and checks the anchor source, offset space and both
endpoints. The grounding observations record the source digest, input, accepted words,
expressions and distinct first spans. This evidence applies to the selected example.
It grants no general permission to reorder alternatives.

External authorities and inspected software sources are recorded in the canonical
[reference ledger](../../../../metadata/references.ttl). They are by-reference
syntax/algorithm sources, not equivalent ontology classes or evidence that a
runtime operation was executed. The downstream [cue design](../../../core/refinement-cues/design/REFINEMENT-CUES.md)
consumes this contract without authoring a second external correspondence.
