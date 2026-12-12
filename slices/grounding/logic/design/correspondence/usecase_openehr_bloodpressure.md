<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# A witnessed correspondence for openEHR blood pressure

The GECCO `Blutdruck` example maps two framed quantities to a pair of
`DV_QUANTITY` magnitudes in an existing openEHR composition. A recovery witness
carries the rest of the RDF 1.2 source. The example exercises the data axis of
[the correspondence calculus](rationale.md) alongside the
[`RCHOPS21` plan](usecase_openehr_taskplan_rchops21.md). The
[logic design](../LOGIC-CORRESPONDENCE.md#independent-law-domains-and-evidence)
defines the independent law domains.

## 1. Inputs

Use the [fixture inventory](fixtures/README.md) for provenance and licensing.
The caller supplies a source graph in Turtle, a prior openEHR Reference Model
(RM) composition in JSON and the Operational Template (OPT) in XML. The fixture
uses a synthetic Genkidata composition with a German observation, a FHIR
practitioner as composer and a feeder audit carrying a versioned FHIR
Observation identifier. Its values serve only as structural test data.

The local validator admits the OPT whose SHA-256 is
`d693f52cb66f0914c198ed9a048cc34b2e4b8d48db1d020ecf7d633e8da21523`.
It reads the intervals and units for both selected fields. The check covers
this template and these two coordinates. Full Archetype Definition Language
(ADL) conformance and clinical interpretation lie outside its scope.

## 2. Source and standpoint

Each `gmeow:Observation` refers to a persistent `gmeow:Quality` of the subject.
The quality instantiates `gmeow:pressure` and plays the `logic:Role` for
`at0004` or `at0005`. In the template context, a `lang:Denotation` links the
German word form to that role. The role, full RM path and German label must
agree.

The observation points to an individual `math:Quantity` through
`gmeow:observationResult`. The quantity carries the unit, named reference frame,
pressure dimension M L⁻¹ T⁻² and exact decimal `math:quantityValue`.
`gmeow:trueQuantity` identifies the frame-independent magnitude. The observation
method records an instrumental reading. The authority, attribution and time
must match the feeder identifier, composer and RM event.

A named `rdf:reifies` resource quotes the edge from observation to result.
Its `gmeow:accordingTo` agrees with the observation's `gmeow:vantage` and the
selected correspondence standpoint. The quoted result identity survives
magnitude edits. A second standpoint reports a different systolic value for
the same persistent quality. This claim has a distinct quantity and no selected
RM path. It stays in the complement, even after an edit.

## 3. Program and RM paths

The selected `logic:Correspondence` is
`urn:openehr:blutdruck:magnitudeProjection`. The compiler reads the named cell
and resolves both transaction programs. The forward predicate must equal its
source endpoint, `math:quantityValue`. The independently resolved put leg must
reverse that predicate. The target endpoint is
`urn:openehr:blutdruck:rmMagnitude`. Exact preservation applies to the
augmented target carrying the witness. Separate authored recovery transforms
and law claims are outside this atomic profile.

The RM root is `openEHR-EHR-COMPOSITION.registereintrag.v1`. The local
`urn:openehr:blutdruck:rmPath` field selects a full path under
`/content[openEHR-EHR-OBSERVATION.blood_pressure.v2]/data[at0001]/events[at0006]/data[at0003]`.

| Path suffix | German form | Quantity in the example |
|---|---|---|
| `/items[at0004]/value` | Systolisch | `1.0 mm[Hg]` |
| `/items[at0005]/value` | Diastolisch | `60.0 mm[Hg]` |

The same local codes occur in the composition context. Only the selected
observation, point event and item tree supply coordinates. Each selected node
must be unique under its parent. Array positions may vary at acquisition.

## 4. Acquisition and edits

`Blutdruck::get` reads the two source magnitudes into the supplied RM envelope.
It removes exactly those two assertions from the RDF source and canonicalizes
the remaining default graph, including RDF 1.2 statement annotations. Existing
feeder history and unrelated RM fields remain intact. JSON layout may change.

`Blutdruck::recover` validates the original witnessed composition and restores
the two magnitudes through the declared put leg. A missing, damaged or mismatched
witness fails. The returned Turtle preserves RDF identity up to canonical blank
node labels.

`Blutdruck::put` additionally requires the nonempty prior source and a separate
edited composition. The prior graph must equal recovery of the original
projection. Only the two selected magnitudes may change. Subject, event,
element order, labels, roles, units, audit, witness and other RM content remain
fixed. Apply a further edit to a fresh projection of the updated source using
the original RM envelope. This refreshes the witness binding.

## 5. Choose a witness carrier

The [openEHR Common Information Model § 3.2.5](https://specifications.openehr.org/releases/RM/Release-1.1.0/common.html)<!-- cite:example-feeder -->
describes `original_content` as the original material from the feeder system.
Embedding a GMEOW complement there is a convention specific to this example.
Choose the sidecar when that distinction matters.

- `--embedded` uses an unoccupied `feeder_audit.original_content` field. It
  writes a `DV_PARSABLE` with formalism `text/turtle`. The first line is a
  binding comment. A populated slot causes an error.
- `--sidecar FILE` writes a JSON document with `binding` and `turtle` members.
  This preserves any existing original content and avoids attributing the
  complement to the originating feeder system. Recovery requires the exact
  emitted composition bytes, including whitespace.

Both bindings hash the validator identity, OPT digest, composition digest and
complement digest with SHA-256. The embedded binding uses the pretty-serialized
composition without its new payload. Neither carrier searches the other.
A digest detects substitutions against the supplied witness. A party able to
replace both files can recompute the digest, so authenticity needs an external
trust mechanism.

## 6. Run the installed CLI

Supply paths to local inputs. These commands assume `source.ttl`, `prior.json`
and `Blutdruck.opt` in the current directory. For `put`, save a copy of
`view.json` as `edited.json` and change one selected magnitude.

```sh
gmeow correspondence blood-pressure --template Blutdruck.opt get source.ttl prior.json view.json --embedded
gmeow correspondence blood-pressure --template Blutdruck.opt recover view.json recovered.ttl --embedded
gmeow correspondence blood-pressure --template Blutdruck.opt put source.ttl view.json edited.json updated.ttl --embedded
```

For a separate witness, use `--sidecar witness.json` on each command. The
installed binary reads caller-supplied files. Acquisition reports the validator
identity and SHA-256 digests of the OPT, correspondence program content key,
composition and complement.

## 7. Law evidence

| Domain | Comparison |
|---|---|
| Source recovery | Recover from the witnessed view alone and compare the entire canonical source. |
| GetPut | Apply the unedited view to a matching nonempty prior source. Every assertion must survive. |
| PutGet | Project the updated graph into the same RM envelope. The selected values must match the edit. |
| PutPut | Compare two successive edits with a direct edit to the final values, including all other source assertions. |

The [production API tests](../../../../../crates/logic-compile/tests/openehr_bloodpressure_roundtrip.rs)
exercise both carriers and reject stale priors, damaged complements and incorrect
leg or path selections. The [math competency query](../../../math/queries/competency/blutdruck-claims.rq)
selects the external source explicitly and checks the role, frame, competing
claim and scoped reifiers under native reasoning. The separate three-edge
recovery case in the [fixture inventory](fixtures/README.md) checks a bounded
path transform. These domains give no general permission for optimizer rewrites
or replacement of an openEHR store.

## 8. Decimal boundary

Both template intervals are `[0, 1000)` in `mm[Hg]`. Zero is admissible and
`1000` is excluded. Each value must be a lexical decimal admissible as a JSON
number and as an `xsd:decimal`. The adapter retains its decimal spelling and
compares bounds without binary floating-point rounding. An alternative unit,
ambiguous path or out-of-range value fails before the operation returns a result.

## 9. External validation

The [standalone validator lane](../../../../../validations/openehr-bloodpressure/README.md)
compares the source and embedded compositions under EHRbase or Archie. Record
the exact OPT, input composition, augmented composition and validator identities
with the result. A result applies only to those artifacts. The internal path
and interval validator supplies no external CDR verdict. The FHIR identifier is
provenance and provides no evidence for a separate FHIR ingestion or merge.
