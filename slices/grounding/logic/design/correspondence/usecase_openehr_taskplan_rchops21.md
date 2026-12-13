<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# What can an execution record recover about a plan?

The [openEHR PROC 1.6.0 example, § 5.3](https://specifications.openehr.org/releases/PROC/Release-1.6.0/process_examples.html)<!-- cite:example-rchops -->
specifies a diagnosis precondition and six cycles separated by three weeks.
Its decision logic gives tracked information a limited lifetime, including
three days for the neutrophil measurement. The example illustrates the
difference between an instruction to act and a report of what happened.
This discussion concerns data modelling only.

## What the fixture represents

The [`RCHOPS21` plan](fixtures/rchops21.plan.ttl) is an authored interpretation
of selected features. The [process bridges](../../mappings/plan-enactment-bridges.ttl)
identify targets by reference. No complete translation of TP-VML or a
Decision Logic Module follows from those mappings.

| Distinction | Representation in the fixture |
| --- | --- |
| Eligibility to start | The `logic:precondition` on the plan requires the diagnosis predicate. |
| Repetition | A `logic:Loop` states the cycle count and period. Its body names a serial plan. |
| Decision within a cycle | A `logic:GuardedBranch` chooses between administration and deferral using tracked state. The currency on that state distinguishes stale information from a negative measurement. |
| Possible outcomes | A continuation and a compensating action belong to different outcomes. The high-IPI conditional step names two additional schemas. |
| Reports | The [observation fixture](fixtures/rchops21.observed.ttl) selects three occurrences with plan and schema identifiers. |

The choices of schemas, compensation and reported occurrences are GMEOW
modelling decisions. The fixture does not evaluate clinical rules or establish
that any of the actions occurred. Serial order expresses a constraint on the
plan. It supplies no independent evidence of causation.

## Where information is lost

An acyclic graph cannot retain a loop as a back edge. A known finite count
allows an explicit expansion. Omitting the count, period or guards could leave
the same ordered nodes for plans with different execution conditions.
An unbounded loop has no such finite expansion.

Consider two plans that differ only in their unreported alternative.
Both can explain the same three reports. Even a perfect copy of the reports
cannot distinguish those plans by itself. A witness that names an available,
authenticated plan and the corresponding schemas lets a reader recover the
planned structure. A plan identifier alone cannot recreate a missing plan.
Silence about a step leaves its occurrence unknown.

## Native executable surface

The installed CLI projects the caller's canonical plan and rechecks its source-bound certificate:

```console
gmeow correspondence project-plan \
  slices/grounding/logic/design/correspondence/fixtures/rchops21.plan.ttl \
  --plan urn:gmeow:plan:rchops21 --format json
```

The selected fixed count is an explicit bounded-unrolling contract. For this source it produces
six cycles and 30 prescriptive positions while retaining the condition/effect fact closures,
tracked-state freshness, both guarded alternatives, nondeterministic outcomes, compensation, and
the high-IPI conditional additions. The positions are never represented as observed events.

Witnessed recovery requires the still-available canonical plan source and the descriptive record:

```console
gmeow correspondence recover-plan \
  slices/grounding/logic/design/correspondence/fixtures/rchops21.plan.ttl \
  slices/grounding/logic/design/correspondence/fixtures/rchops21.observed.ttl \
  --plan urn:gmeow:plan:rchops21 --format json
```

Every selected occurrence must carry exactly one matching `logic:instantiatesPlan` and exactly one
`logic:instantiatesSchema`; absence or ambiguity fails admission. The returned receipt binds the
source projection certificate and the canonical observed-input digest. It recovers the planned
skeleton only. It does not infer order, timing, outcomes, unreported events, or execution of the
other guarded branch. The optimized producer emits the same two results as
`generated/logic/rchops21-plan-projection.json` and
`generated/logic/rchops21-plan-recovery.json`.

## Scope of the evidence

A bounded projection, a report linked to an available plan and a stateful
update each make a different claim. The [law domains](../LOGIC-CORRESPONDENCE.md#independent-law-domains-and-evidence)
specify the evidence each requires. Compare the [blood pressure case](usecase_openehr_bloodpressure.md),
where a complement actually carries the source facts omitted from a data
view, and the [derivation](rationale.md) of the recovery condition.
