<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# What colour is the door?

A surveyor reports a blue door. A neighbour doubts the report. An inspector
checks the paint record and says the surveyor was wrong. The door was red.

A maintenance crew needs a colour. An investigator needs all three accounts.
If the database stores only the final answer, the investigator cannot tell
whether the door was repainted, the surveyor made a mistake, or the inspector
looked at the wrong record.

**GMEOW treats disagreement as part of the record.** It can represent a
correction with stronger evidence while retaining the account being corrected.

## Whose judgment is this?

[Wikidata's ranking guidance](https://www.wikidata.org/wiki/Help:Ranking)<!-- cite:position-ranks -->
allows several values for a property. Ranks let a query select a useful subset,
such as the most recent population estimate. That solves a real retrieval
problem. A different problem arises when readers disagree about which account
deserves priority.

In GMEOW, a ranking itself has an authoring standpoint and an effective time.
Two readers can order the same sources differently. Neither ranking becomes a
property of the door. A maintenance application can select the inspector's
account under its own policy and still explain that choice.

## Three questions and two clocks

- **Standpoint** asks whose frame the claim belongs to.
- **Source** asks who recorded it or supplied the evidence.
- **Confidence** asks how sure the assessor is.

An archive can faithfully record a position its archivist disputes. High
confidence in the transcription says little about the colour of the door.

The date of the inspection and the interval in which the door was blue can
also differ. A report written today may correct an account of last winter.
Keeping the two clocks separate lets a reader reconstruct what was believed
then and what is claimed about then today.

## The price of keeping both accounts

Consumers must decide what evidence to accept. An application that flattens
every reported proposition into an unconditional assertion can still produce
inconsistency. Attaching an annotation does not make arbitrary contradictions
safe. The [RDF 1.2 treatment of triple terms](https://www.w3.org/TR/rdf12-concepts/#section-triple-terms-reification)<!-- cite:position-triples -->
makes it possible to refer to a triple without asserting it.

In the [door example](../../slices/core/standpoint/examples/correction-and-disagreement.ttl),
the neighbour evaluates a claim and the inspector explicitly corrects it.
Neither act withdraws the surveyor's report.

Read the [standpoint contract](../../slices/core/standpoint/docs.md),
[revision and erasure](revision-and-erasure.md) and
[Principles 9 and 10](../../CONSTITUTION.md). [All positions](README.md).
