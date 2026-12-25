<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Interchange: what an exchange keeps, loses and can recover

> **Slice:** `https://blackcatinformatics.ca/gmeow/slices/interchange` · **tier: core**

Moving data between representations changes it in ways that a successful parse does not show.
This slice records, for one versioned profile and one directional mapping, which distinctions
survive, which are lost, what a receiver needs to recover them, and what evidence supports each
claim. A statement about one checked instance is never read as a statement about every admitted
value.

## Terms

| Term | Meaning |
|---|---|
| `gmeow:ProfileRevision` | An immutable revision of a format, scope, context, dependencies and fields |
| `gmeow:FieldDeclaration` | A field's domain, presence rule, bounds and, for a quantity, unit, frame, method and uncertainty |
| `gmeow:DirectionalMapping` | One direction of conversion between two revisions |
| `gmeow:PreservationClaim` | A claim that a mapping keeps one kind of distinction, with its extent and evidence |
| `gmeow:FidelityLossEntry` | One ledger entry at the contract, projected or realized stage |
| `gmeow:RecoveryWitness` | The complement or companion that recovery consumes, identified by digest |
| `gmeow:ExchangeReport` | The outcome of one operation: committed, or refused with a code |
| `gmeow:ConformanceCase` | One executed input with its expected disposition |

Datatype domains and constructors are terms of the mathematics slice. Serialization forms,
occurrences and physical columns are terms of the language slice. Preservation kinds,
correspondences and lens laws are terms of the logic slice. Meaning and storage are separate: a
`gmeow:StorageBinding` attaches a field to a column or member, and one field may have several.

## The datatype binding

The mathematics and language slices carry the datatype domains, their directed maps and the
serialization forms of a bounded binding aligned to
[ISO/IEC 11404:2007](https://www.iso.org/standard/39479.html)<!-- cite:interchange-gpd -->.
The binding covers exactly the declared domains and constructors and claims no other conformance.
The tabular form follows
[RFC 4180, section 2](https://www.rfc-editor.org/rfc/rfc4180#section-2)<!-- cite:interchange-csv -->,
the ordered object form
[RFC 8259, section 4](https://www.rfc-editor.org/rfc/rfc8259#section-4)<!-- cite:interchange-json -->,
and the columnar annotations
[Parquet logical types](https://github.com/apache/parquet-format/blob/master/LogicalTypes.md)<!-- cite:interchange-parquet -->.
The terms serve the
[isotrip fidelity contract](https://github.com/Blackcat-Informatics/isotrip/blob/ca30cdaab81284cc4a32d56070c923a6db083cb6/reference/isotrip-0.3/isotrip-fidelity-0.3.md)<!-- cite:interchange-isotrip -->.

## Rules

* A claim over every admitted value carries evidence of the same extent. A counterexample excludes
  such a claim.
* A count is either known and stated, or unknown and absent. Unknown is never zero.
* A composite mapping does not claim exact preservation when any member step has a realized
  irreversible loss.
* A committed residual exchange delivers a witness whose digest equals the committed one.
* A committed exchange that realizes an irreversible loss names the authorization for that feature.
* A refused exchange delivers no product.
* A type binding matches its independently negotiated schema pin, and one source has one binding.

A combination or claim that breaks a rule may be recorded together with a
`gmeow:ExchangeReport` that refuses it and states the code. The record then stays in the graph as a
refusal and not as a usable result.

## What the evidence shows

A digest, a cell occurrence and a reconstructed matrix in an example are asserted evidence about
synthetic data. The gate checks that the records are consistent; it does not recompute a digest or
replay a reconstruction. A lens law recorded with an unknown verdict is claimed and not proved.

Publishing a profile, mapping or report grants no authority to run, retrieve or edit anything.
Recovering a source through a mapping does not license editing through it.

## Coverage

Each directed domain map has an accepted case and each domain and constructor has a refused one.
Every case declares that it covers only its checked instance. The examples are
`examples/coverage.ttl` (datatype boundaries), `examples/csv-json.ttl` (a tabular to object
exchange with a shape witness) and `examples/climate.ttl` (a synthetic satellite footprint
flattened to a table). The model named in the last example is fictional and supports no scientific
finding.
