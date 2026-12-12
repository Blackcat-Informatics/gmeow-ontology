<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# What should forgetting remove?

A person changes their name. An archive corrects a transcription error.
A subject requests erasure. A system with one “delete” button forces three
different decisions through the same operation.

**GMEOW separates what happened, what may be shown, and what may remain
in a governed store.**

## Four changes to the same record

| Event | Consequence |
| --- | --- |
| A person starts using a new name | The new usage succeeds the old one. An earlier usage can have been accurate in its own interval. |
| An archivist finds a misspelling | The correction records who disputes the earlier spelling. It does not grant authority to withdraw someone else's claim. |
| The holder withdraws a usage | Ordinary revision retains the record and suppresses the withdrawn usage from display. |
| An authorized erasure covers named records | The store removes those records and the fulfilled request itself. It retains no tombstone or deletion receipt for them. |

[PROV-O's revision and invalidation relations](https://www.w3.org/TR/prov-o/#wasRevisionOf)<!-- cite:position-revision -->
let provenance graphs describe derivation and the end of an entity's
availability. GMEOW makes an additional policy choice. A preserved derivation
history cannot silently defeat a decision to erase a selected object.

## The cost of an honest gap

Suppose a note points to a name usage that an authorized erasure removes.
The note falls outside the selection. Its reference may now lead nowhere.
Cascading through the link could erase someone else's note. Saving a list
of deleted identifiers would recreate part of the record the store was
required to remove. Consumers must tolerate the gap.

A request describes an action a subject seeks. A separate policy determines
authority, and the consuming store performs the removal. The ontology alone
cannot purge an independent export or establish compliance with a law.

See the [claim lifecycle contract](../claim-lifecycle.md),
[worked lifecycle relations](../../slices/core/standpoint/examples/claim-lifecycle.ttl),
[standpoints](standpoints.md) and [Principle 10](../../CONSTITUTION.md).
[All positions](README.md).
