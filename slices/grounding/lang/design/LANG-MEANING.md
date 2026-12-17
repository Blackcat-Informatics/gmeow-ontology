<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Meaning, reference and denotation

A spelling such as *bank* can occur in different lexical readings. Even
when two speakers mean the same kind of institution, they may be referring
to different institutions. The [form tree](LANG-FORMS.md) records structure.
A meaning assignment must say which form, which target and in what context.

## Three distinct records

The [module](../module.ttl) makes `lang:Form`, `lang:Sense` and
`lang:Denotation` disjoint. The referent is the **target** of the denotation
record. A claim about the denotation can therefore be revised without changing
the identity of its target.

A sense attaches to a form or lexeme through `lang:senseOf` and can evoke a
`lang:LexicalConcept` through `lang:evokes`. Shared concept membership
provides a way to find lexical alternatives. It does not imply that any two
occurrences refer to the same thing or can be interchanged in context.
For comparison, the [OntoLex report](https://www.w3.org/2016/05/ontolex/)<!-- cite:lang-meaning-lex -->
defines `ontolex:evokes` on lexical entries and
`ontolex:isLexicalizedSenseOf` on lexical senses. The distinction matters
when [projecting the lexicon](LANG-PROJECTIONS.md).

A `lang:SenseRelation` with `lang:senseRelationKind` such as
`lang:hypernymy` or `lang:hyponymy` records a sourced lexical relation.
Reason about subsumption through the corresponding `logic:Type` objects
under [logical semantics](../../logic/design/LOGIC-SEMANTICS.md).
A lexical alignment alone supplies no proof of subsumption.

## The denotation record

In the [sentence example](../examples/forms-and-sign-systems.ttl), the
following excerpt locates a meaning assignment by its four required fields.

```turtle
ex:denCatsChaseMice a lang:Denotation ;
    lang:denotedForm ex:sentCatsChaseMice ;
    lang:denotationKind lang:denotesLogicFormula ;
    lang:denotationTarget ex:formulaCatsChaseMice ;
    lang:denotationContext ex:ctxPlainAssertion .
```

Attach the record above the surface level. Match the target's type to the
declared kind. The vocabulary distinguishes an entity, a class, a logical
formula, a term, a type, a query and a description. A description allows
an intensional reading when a particular referent has yet to be identified.
Keep contexts separate when the theory, register or discourse changes.

Resolve the denoted lexeme directly, through a word's `lang:lexemeOf` or `lang:inflectionOf`,
or through a composed form's `lang:formHead` and the same word links. Where the head lexeme
has multiple senses, `lang:viaSense` must name a sense whose `lang:senseOf` reaches that lexeme.
Keep alternative readings as separate denotations with their own contexts.

### The one-way bridge into logic

A compositional reading names its `lang:CompositionRule` with
`lang:composedBy` and its constituent denotations with `lang:composedFrom`.
Declare preservation at each stage. The result may reach a logical formula
without making that formula true. Denotation runs from language to logic.
Logic's use of GMN signs for operators is a separate relationship in the
[grounding contract](../../README.md).

The [quantified example](../tests/conformance-fixtures/meaning-cats-chase-mice.ttl) assigns
*Every cat chases a mouse* the formula `∀x(cat(x) → ∃y(mouse(y) ∧ chase(x,y)))`. The producer
checks the denotation's target and the lowered formula by structural key modulo bound-variable
renaming. The ordered stages and key accompany the resolvable formula. This result covers the
modeled quantified subject–verb–object fragment.

Two cats chasing different mice satisfy this formula even if they share no witness. A cat with
no mice in a fully specified finite domain falsifies it. Missing assertions in an open graph do
not establish that condition. The [universal Horn fixture](../tests/conformance-fixtures/meaning-universal-horn.ttl)
uses a different sentence and a different quantifier scope.

### A shared mathematical proposition

In the [strict-order example](../examples/shared-inequality.ttl), *Two is less than three*
has an analysis with a subject, a multiword predicate and an object. Its denotation and the
conclusion of the mathematical statement reach the same closed `logic:Formula`. The
[competency query](../queries/competency/shared-inequality.rq) follows both paths and compares
the number identities, dimension, predicate and argument order. The mathematical identity
check compares three expression roots. Changing the typeface preserves identity. Reversing
the two operands changes it.

The example also requests content MathML. The [mathematical expression
contract](../../math/design/MATHEMATICS-EXPRESSIONS.md) defines the identity
being compared. A [GMN](LANG-GMN.md) round trip checks a different
observation. Neither check establishes an unrestricted prose parser.

## Interpretation and ambiguity

A `lang:InterpretationAct` is a `gmeow:Activity` with inputs, method and
provenance. It produces `lang:Reading` results. The claim that a reading
is correct is a separate `gmeow:Observation` with a `gmeow:vantage`.
A preference recorded as `logic:confidence` has no probabilistic
interpretation without a [probability model](../../math/design/MATHEMATICS-PROBABILITY.md).

For *I saw her duck*, the example gives two analyses. In one, *duck* is
a noun modified by *her*. In the other, *duck* is a verb. Give the two
interpretations separate readings and denotations. A decision to prefer one
needs attributable support. A request for a single formula must either
select a reading explicitly or report the ambiguity.

Anchor *I*, *here* and *yesterday* to the speaker, place or time through a
`lang:IndexicalAnchor`. Preserve the anchor when resolving the reference.
Keep communicative force on the `lang:CommunicativeAct`. Asking *Is the
door closed?* does not assert that the door is closed.

See [translation and paraphrase](LANG-TRANSLATION.md) for claims of shared
meaning, [runtime](LANG-RUNTIME.md) for engine attribution and the
[conformance matrix](LANG-CONFORMANCE.md) for the associated constraints.
