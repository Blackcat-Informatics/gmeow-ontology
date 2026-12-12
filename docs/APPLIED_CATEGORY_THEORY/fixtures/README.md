<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Grounding fixtures for the openEHR ⇄ GMEOW correspondence use cases

These artifacts exercise the [blood pressure](../usecase_openehr_bloodpressure.md)
and [task plan](../usecase_openehr_taskplan_rchops21.md) examples of
[the correspondence calculus](../take1.md).

## Files

| File | What it is | Provenance |
|---|---|---|
| `blood_pressure.source.json` | the unmodified openEHR `Blutdruck` COMPOSITION (RM instance) | **vendored** from [Genkidata](https://github.com/Berlin-Institute-of-Health/Genkidata) `compositions/blood_pressure.json`, © Berlin Institute of Health, **Apache-2.0** (see *Attribution*) |
| `blood_pressure.complement.ttl` | The complete RDF 1.2 source except the two selected `math:quantityValue` assertions. | GMEOW (CC-BY-4.0) |
| `blood_pressure.source.ttl` | The canonical source with the correspondence program, persistent qualities, framed measurements, German forms, scoped claims and competing result. | GMEOW (CC-BY-4.0) |
| `blood_pressure.augmented.json` | The embedded projection with a digest-bound Turtle document in `feeder_audit.original_content`. | Derived from the Apache-2.0 source and the CC-BY-4.0 complement. |
| `rchops21.plan.ttl` | `RCHOPS21` chemotherapy as a GMEOW `logic:Plan` | GMEOW (CC-BY-4.0) rendering derived from openEHR PROC 1.6.0; openEHR DLM **not** vendored (cited only) |
| `rchops21.observed.ttl` | a partial descriptive `RCHOPS21` record whose reported occurrences carry exact `logic:instantiatesPlan` + `logic:instantiatesSchema` witnesses | GMEOW (CC-BY-4.0); synthetic observed record, deliberately silent about unreported events |

## Executable evidence

- **Bounded path recovery.** The case
  `conformance/logic/cases/correspondence/openehr-bloodpressure-section-retraction/`
  supplies a three-edge source, a `gmeow:SeqPath` and a `logic:RecoveryCase`.
  The executor compares the recovered atoms to all three source edges.
- **Blood pressure.** The [API tests](../../../crates/logic-compile/tests/openehr_bloodpressure_roundtrip.rs)
  compare the embedded projection byte for byte, both carrier complements as
  canonical graphs and each recovered graph against its full RDF source. They
  exercise unchanged, single and successive edits with a nonempty prior,
  conflicting values and retained feeder material. The
  [worked example](../usecase_openehr_bloodpressure.md) specifies the validation
  boundary and rejection cases.
- **Template intervals.** The OPT reader checks both selected `C_DV_QUANTITY`
  ranges. The correspondence accepts zero and rejects the exclusive upper bound
  of `1000 mm[Hg]`. The separate
  [projection tests](../../../crates/logic-compile/src/opt_lift.tests.rs) cover
  the four combinations of endpoint inclusivity.
- **Process projection and witnessed recovery** — the optimized `stage-compile-logic` producer
  projects `rchops21.plan.ttl` under an explicit six-iteration bound and emits
  `generated/logic/rchops21-plan-projection.json`. The typed artifact retains the precondition and
  effect closures, tracked-state currency, guarded alternatives, outcome continuation,
  compensation, conditional additions, standpoint/source identity, loss evidence, and a portable
  certificate. Its bounded complement carries the complete admitted RDF carrier, including named
  graph placement and RDF-star/provenance terms. The same producer consumes
  `rchops21.observed.ttl`, requires exactly one plan and
  schema witness for every selected occurrence, and emits the independently checkable
  `generated/logic/rchops21-plan-recovery.json`. Unreported alternatives remain planned schemas;
  they are not fabricated as events or interpreted as evidence of non-execution. Off-plan
  occurrences remain explicit loss. `gmeow correspondence project-plan` and
  `gmeow correspondence recover-plan` expose the same paths over caller-owned RDF without a
  checkout.

The two external competency questions select their inputs explicitly for native
reasoning. The [blood pressure query](../../../slices/grounding/math/queries/competency/blutdruck-claims.rq)
uses the Turtle source. The [process query](../../../slices/grounding/logic/queries/competency/rchops21-reported.rq)
imports the plan into the reported occurrences and pins the three event and
schema pairs. Consult the [law domains](../../../slices/grounding/logic/design/LOGIC-CORRESPONDENCE.md#independent-law-domains-and-evidence)
before drawing conclusions beyond these cases.

## External validation

Use the [standalone probes](../../../validations/openehr-bloodpressure/README.md)
to compare both JSON inputs under a specific openEHR validator and template.
A result for a different composition digest gives no evidence for this payload.
The EHRbase and Archie probes run outside the internal correspondence checks.

## Attribution (Apache-2.0, Genkidata)

`blood_pressure.source.json` (and the structure of `blood_pressure.augmented.json`) derive from
the Genkidata project — OpenEHR sample data, Berlin Institute of Health — licensed Apache-2.0.
The underlying `Blutdruck` template and the `openEHR-EHR-OBSERVATION.blood_pressure.v2` /
`...COMPOSITION.registereintrag.v1` archetypes are from the GECCO / NUM dataset (Peter L. Reichertz
Institut für Medizinische Informatik). No warranty; values are synthetic (systolic magnitude `1.0`
is a test value, not clinical data).
