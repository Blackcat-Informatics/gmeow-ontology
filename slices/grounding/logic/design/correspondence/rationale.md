<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Why correspondence needs evidence

A mapping can answer several questions. Which source concept did the
author mean? What can a recipient reconstruct? What happens when that
recipient edits the projected value? A single match score answers none
of them. The [correspondence calculus](../LOGIC-CORRESPONDENCE.md) gives
these questions separate, testable meanings.

## A person and a contact point

Suppose an address book says that a person can be reached through a
department. The [FOAF Person definition](https://xmlns.com/foaf/spec/#term_Person)<!-- cite:contact-person -->
describes a person. The [schema.org ContactPoint definition](https://schema.org/ContactPoint)<!-- cite:contact-channel -->
can describe a complaints department. A shared name or telephone number
does not establish that these two records identify the same thing.

The [contacts slice](../../../../core/contacts/docs.md) can express the
connection directly.

```turtle
ex:person a gmeow:Person ;
    gmeow:hasContactPoint ex:desk .
ex:desk a gmeow:ContactPoint .
```

One view may retain only the person. Another may retain only the contact
point. The rich source records both endpoints and the relation. In the
first projection a person with two contact points looks like a person
with one. In the second a shared desk looks like an exclusive one.

A match between concepts is a further claim. For example,
[SKOS § 10.6.3](https://www.w3.org/TR/skos-reference/#L4414)<!-- cite:contact-skos -->
distinguishes the transitive `skos:exactMatch` from `skos:closeMatch`.
Here even a close match between the two types would miss the point.
Their connection is a directed relationship in a record. The example
motivates the model and supplies no new catalog alignment.

## The minimum information needed for recovery

Write `get : S → V` for a projection on its admitted sources. Pick two
distinct sources `s₁` and `s₂` that produce the same view `v`. A deterministic
recovery function on `v` alone has one result. It cannot equal both sources.
The counterexample depends on what counts as equality. A comparison that
ignores provenance cannot establish recovery of the provenance.

Now attach a complement `c(s)`. Any recovery satisfying
`recover(get(s), c(s)) = s` requires the pair `(get(s), c(s))` to
distinguish every such collision. Conversely, if that pair is injective,
its inverse exists on the image. This says nothing about the cost of
computing the inverse or its behavior outside the image. GMEOW requires
a realizable witness and an explicit admission policy.

In the address book, retaining only the number of omitted contact points
does not work. Two equally long lists can have different members.
Retaining the omitted edges with their endpoint identities distinguishes
those lists. To recover a complete source graph one must also retain
any omitted endpoint descriptions, statement context and graph membership.
See the [blood pressure example](usecase_openehr_bloodpressure.md) for
a concrete complement, its binding to an exact payload and what happens
when a witness is missing.

## Why successful recovery does not settle updates

An update also receives a prior source. For a source pair `(x, hidden)`,
consider `get(x, hidden) = x` and `put(v, (x, hidden)) = (v, hidden)`.
Reading after a write returns the edited view. Writing back the original
view returns the original pair. Two successive writes retain only the
second visible value and the original hidden value. All three observations
hold, yet loss of the prior source still loses the hidden value.

The [asymmetric lens laws, Definition 3.2 and discussion](https://www.cis.upenn.edu/~bcpierce/papers/lenses-toplas-final.pdf)<!-- cite:rationale-lenses -->
separate GetPut and PutGet from the stronger PutPut condition. GMEOW
also asks an independent question about recovery from an explicitly
chosen initial source. The [law table](../LOGIC-CORRESPONDENCE.md#independent-law-domains-and-evidence)
specifies the quantifiers and carriers. A test on views produced by
`get` alone omits independently edited inputs.

## Composition, merge and scope

A sequential projection through a second view can lose an additional
distinction. If the first leg identifies two sources, applying a deterministic
second leg to the same intermediate value cannot separate them. Recovery
therefore needs each omitted distinction to survive in an admitted carrier
along the whole path. Check the intermediate theory and context as well
as the types of the two endpoints.

Merging two sources poses a different problem. In the contact example a
shared phone number is compatible with multiple people. Treating it as
a key could collapse distinct subjects. State the common presentation,
identify only the elements justified by that presentation, and test the
induced maps. The [finite merge contract](../LOGIC-CORRESPONDENCE.md#authored-finite-presentation-merges)
specifies the actual certificate boundary. A union of records by itself
proves no universal property.

Keep confidence in the mapping separate from vagueness of the concept,
probability of an event, the mapping's context and its preservation
judgment. A highly confident assertion that a projection discards a field
is entirely coherent. A different standpoint or period can also change
the applicable correspondence.

## From a judgment to an artifact

The [grounding peers](../../../README.md) own the source terms and their
external targets. The [bridge inventory](../LOGIC-BRIDGES.md) records
specific commitments. The [generated views](../LOGIC-CORRESPONDENCE.md#one-mapping-and-its-views)
let other tools inspect or execute selected parts of the mapping. A
reverse query may find a possible preimage. To claim more, identify the
admitted sources, the view, the complement, any initial state, and the
law that was actually checked.

Compare [recovery from observed actions](usecase_openehr_taskplan_rchops21.md)
with the data case above. The plan witness must resolve to a specific
available plan. It cannot prove that an unreported action occurred.
The [fixtures](fixtures/README.md) list the executable inputs and their
verification boundaries.
