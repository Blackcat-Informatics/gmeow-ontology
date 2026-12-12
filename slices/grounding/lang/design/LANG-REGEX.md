<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Pinned textual regex datatype

`gmeow:linearRegex` names a syntax grounded in the language slice.
Version one uses [Rust regex 1.13.1](https://docs.rs/regex/1.13.1/regex/)<!-- cite:rust-regex-v1 -->
with [regex-syntax 0.8.11](https://docs.rs/regex-syntax/0.8.11/regex_syntax/)<!-- cite:`rust-regex-syntax-unicode16` -->.
Use string-regex defaults except for explicit inline flags. Search original
Unicode text with leftmost-first, non-overlapping matches. A pattern that
can yield a zero-width match is malformed. Testing an empty input alone
cannot rule out an empty match in a nonempty context.

A single search has a worst-case bound of `O(m × n)` for pattern size
`m` and input length `n`. Iteration can take `O(m × n²)`. The name of the
datatype promises no stronger enumeration bound. Checking the RDF datatype
alone establishes neither lexical validity nor a search result. Operations
claiming either must perform the corresponding check or refuse the input.

## Unicode versions

The [general-category table](https://docs.rs/crate/regex-syntax/0.8.11/source/src/unicode_tables/general_category.rs)<!-- cite:lang-regex-regcat -->
and [simple-fold table](https://docs.rs/crate/regex-syntax/0.8.11/source/src/unicode_tables/case_folding_simple.rs)<!-- cite:lang-regex-regfold -->
both declare Unicode 16.0.0. Use the common and simple mappings (C and S)
in [CaseFolding.txt](https://www.unicode.org/Public/16.0.0/ucd/CaseFolding.txt)<!-- cite:`unicode16-case-fold` -->.
Full expansions and locale-specific substitutions change this comparison.

The [cue application](../../../core/refinement-cues/design/REFINEMENT-CUES.md)
uses the same version for phrase categories and simple folding. Its default
sentence boundaries follow [UAX 29, §5](https://www.unicode.org/reports/tr29/tr29-47.html)<!-- cite:lang-regex-uax29 -->
for [Unicode 17.0.0](https://www.unicode.org/versions/Unicode17.0.0/)<!-- cite:`unicode17-segmentation` -->.
See the sentence boundary iterators in
[unicode-segmentation 1.13.3](https://docs.rs/unicode-segmentation/1.13.3/unicode_segmentation/)<!-- cite:rust-unicode-segmentation-17 -->
and its [table version](https://docs.rs/crate/unicode-segmentation/1.13.3/source/src/tables.rs)<!-- cite:lang-regex-regseg -->.
Phrase folding leaves the regex input unchanged. Report code-point spans
against the [original surface](LANG-FORMS.md).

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

See the [mathematical set model](../../math/design/MATHEMATICS-NUMBERS-AND-SETS.md),
[logical semantics](../../logic/design/LOGIC-SEMANTICS.md) and the
[grounding contract](../../README.md) for the three parts of this comparison.
