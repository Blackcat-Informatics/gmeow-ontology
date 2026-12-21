<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Who gets to name a subject?

A directory receives a name in two scripts from the person it describes.
A matching service proposes a third spelling from an old invoice. Which
one should appear on a badge?

**A subject's own account of their identity has the highest authority.**
Several names can belong to one subject on equal terms. A badge needs a
display choice. Turning that choice into a permanent ranking of all names
would silently export one occasion's assumptions to every other occasion.

## Give the preference a context

The [vCard specification, §§ 5.3 and 6.2.1](https://www.rfc-editor.org/rfc/rfc6350#section-5.3)<!-- cite:position-names -->
allows multiple formatted names and an optional preference among instances
of a property. This is useful for a contact application choosing a default.
It tells a recipient little about the authority behind a spelling or where
the subject uses it.

The [names example](../../slices/core/names/examples/person-names.ttl)
separates the subject, name forms and uses. A badge printer can select a
displayable form for the occasion and script. The invoice remains evidence
of what the invoicing service printed. Repeating that evidence across a
thousand imports gives the service no additional right to name the person.

## A rule that works in both directions

The principle also applies to a digital subject capable of self-assertion.
A human operator's label for a software agent and the agent's own declared
name have different sources. Preserve that distinction in the same way as
when software assigns a label to a human. Recording who made a declaration
does not establish consciousness, legal status or control of an account.

The same restraint applies across facets. A name supplies no license to
infer pronouns, gender, orientation or language proficiency.

## What a consumer still owes

A consumer needs evidence that the declaration really came from the subject.
It also needs an explicit display policy and a way to withhold withdrawn
forms. When evidence is absent, leave the attribution unresolved. A convenient
guess can otherwise follow someone across every downstream system.

See [names and usage](../../slices/core/names/docs.md),
[identity mappings](../identity-mapping.md), [revision and erasure](revision-and-erasure.md)
and [Principle 9](../../CONSTITUTION.md). [All positions](README.md).
