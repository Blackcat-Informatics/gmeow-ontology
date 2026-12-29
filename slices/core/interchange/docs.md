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
| `gmeow:revisionNumber` | The positive number of a revision within its definition |
| `gmeow:PhysicalBinding` | One revision's layout, excluded features and operation plans |
| `gmeow:FormatFeature` | A named variant of the bytes that a revision can exclude |
| `gmeow:OperationUse` | One operation use: a required operation, its part and its operands; in a plan, also its order |
| `gmeow:OperandBinding` | The source of one parameter's value in a step |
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
`gmeow:StorageBinding` attaches a field to a column or a layout part, and one field may have
several.

## Physical bindings

A format definition states how its values are laid out in bytes and which operations read and
write them. A `gmeow:PhysicalBinding` holds this for one `gmeow:ProfileRevision`. It names a
`lang:SerializationLayout`, whose parts and encoding rules are terms of the language slice.

**Identity.** Four things are recorded apart from one another:

| Question | Answer |
|---|---|
| Which definition is this? | `gmeow:versionOf`, an absolute identifier |
| Which revision of it? | `gmeow:revisionNumber`, a positive integer |
| Which edition of a specification does it follow? | `dcterms:hasVersion` on the work that the revision cites |
| Which definition language is it written in? | `dcterms:hasVersion` on the sign system named by `gmeow:profileContext` |

The ordered model is stated by field declarations. The written form is stated by
`gmeow:profileFormat`. Neither is read from the other.

**Plans.** `gmeow:describeSteps`, `gmeow:readSteps` and `gmeow:writeSteps` each hold an ordered
list of operation uses. A binding without a plan for a direction does not define that direction.
Each use names the `logic:CallableSignature` it requires. The signature states the parameters, and
the use states where each value comes from: a literal, the bytes of a part, a declared field or the
result of another use. `lang:whenEncoding` limits a use to parts written in one encoding.
`gmeow:repeatsOver` names the part whose occurrences bound a repetition.
`gmeow:whenFeatureObserved` limits a use to input that shows a feature. Such a use is listed in
`gmeow:conditionalReadSteps`, not in a plan. A receiver without its operation refuses only input
that shows the feature.

**Exclusions.** `gmeow:excludesFeature` states that a revision does not allow a feature, in any
direction. A feature that no binding of a revision excludes is admitted by the definition. A receiver
still needs every operation that input with the feature requires. Three conditions stay separate:

| Condition | Where it is found |
|---|---|
| The definition excludes a feature | On the physical binding, with no receiver involved |
| A receiver lacks an operation | A required signature that `gmeow:providesOperation` does not list |
| The bytes are damaged | Only in the outcome of an attempt to read them |

A receiver that can process an excluded feature still does not make it allowed. No property links a
receiver to a feature. A `gmeow:AdapterCapability` states what a receiver supplies. It gives no
permission to run anything.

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
* A revision with a physical binding names its definition and its number. One number names one
  revision of a definition.
* A revision has at most one physical binding, so a second binding cannot omit an exclusion.
* A storage binding names a column or a layout part, and not both.
* An operand has exactly one source. An operand taken from a result names the use that produces it.
* A type binding matches its independently negotiated schema pin, and one source has one binding.

A combination or claim that breaks a rule may be recorded together with a
`gmeow:ExchangeReport` that refuses it and states the code. The record then stays in the graph as a
refusal and not as a usable result.

## What the evidence shows

A digest, a cell occurrence and a reconstructed matrix in an example are asserted evidence. An example digest is
synthetic, or is the SHA-256 value of a named external artifact. The gate checks that the records are consistent; it does not recompute a digest or
replay a reconstruction. A lens law recorded with an unknown verdict is claimed and not proved.

The gate does not check that every member of a plan is an operation use, that a bound parameter
belongs to the required signature, or that a result comes from an earlier step.

Publishing a profile, mapping or report grants no authority to run, retrieve or edit anything.
Recovering a source through a mapping does not license editing through it.

## Coverage

Each directed domain map has an accepted case and each domain and constructor has a refused one.
Every case declares that it covers only its checked instance. The examples are
`examples/coverage.ttl` (datatype boundaries), `examples/csv-json.ttl` (a tabular to object
exchange with a shape witness) and `examples/climate.ttl` (a synthetic satellite footprint
flattened to a table). The model named in the last example is fictional and supports no scientific
finding.

`examples/lines-definition.ttl` gives two revisions of one definition that differ only in an excluded
feature. `examples/parquet-definition.ttl` gives a columnar layout with nested parts, conditional
encodings and one plan for each direction. The [competency questions](tests/competency.ttl) ask which
variants a revision reads and emits, which required operations a receiver lacks, and which features
a revision excludes.
