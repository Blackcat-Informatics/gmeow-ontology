<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# What does “two is less than three” take?

A translator changes the words. A typesetter writes `2 < 3`. A programmer
reverses the operands by accident. Which of those changes alters what the
sentence says?

**GMEOW gives expression, mathematical structure and logical content their
own criteria for identity.** That makes it possible to ask what a translation
preserved and to distinguish a change of notation from a change of claim.

## Follow one comparison

The [worked inequality](../../slices/grounding/lang/examples/shared-inequality.ttl)
records three connected descriptions.

1. [Language](../../slices/grounding/lang/design/LANG-MEANING.md) identifies a
   reading of three constituents. “Is less than” occupies one predicate slot
   even though its written form spans three words.
2. [Mathematics](../../slices/grounding/math/design/MATHEMATICS-EXPRESSIONS.md)
   identifies two exact integers, an operator and an ordered pair of argument
   slots. Swapping the slots changes the comparison.
3. [Logic](../../slices/grounding/logic/design/LOGIC-SEMANTICS.md) identifies
   the formula that the reading and the mathematical expression both reach.
   A formula can be mentioned, asserted or evaluated. Those acts differ.

There is a useful precedent for separating mathematical content from display.
[Content MathML § 4.2](https://www.w3.org/TR/MathML3/chapter4.html)<!-- cite:position-mathml -->
can encode the structure of an application. GMEOW asks an additional question
about this example. Which reading of the sentence denotes that application,
and what evidence connects both representations to the same proposition?

## Why accept the extra machinery?

A single string is cheaper to store. Three connected descriptions require
explicit links, ordered arguments and an account of what each conversion
loses. The payoff appears when a reading is ambiguous or a conversion
silently drops a distinction. A consumer can locate the step where two
accounts diverge. It can also retain the original wording without claiming to
have parsed it.

The example establishes a particular correspondence. It supplies no guarantee
that arbitrary prose can be translated into mathematics or proved true.

See the [shared grounding contract](../../slices/grounding/README.md),
[correspondence laws](../../slices/grounding/logic/design/LOGIC-CORRESPONDENCE.md)
and [Principle 19](../../CONSTITUTION.md). [All positions](README.md).
