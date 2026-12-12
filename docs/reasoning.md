<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Running reasoning and validation

Choose a check based on the graph and question. The
[inference and validation contract](../slices/grounding/logic/design/LOGIC-VALIDATION.md#inference-and-validation)
explains the difference between a missing value, an inference and a contradiction.

| Task | Command | What to inspect |
| --- | --- | --- |
| Validate authored terms and shapes | `make validate` | Syntax, annotation completeness and constraints on the selected graph |
| Check logical consistency and derivations | `make reason` | Native reasoning diagnostics and explanations |
| Check queries over inferred facts | `make reason-verify` | Shared reasoning result and rows returned by the verification queries |
| Inspect the roles associated with findings | `gmeow-dev box-roles audit` | [Graph role diagnostics](four-boxes.md) |

A verification query reports a violation by returning a counterexample.
Start with the [shared queries](../queries/verify/) and the owning slice's
verification queries. A missing answer can depend on which graph was selected.
Compare the asserted input with its closure before changing an axiom.
See [competency questions](SLICE_GUIDE.md) for how to select the reasoning
required by an example.

The bundle carries explanations, the cross-check ledger and performance
records in `reasoning-archive`. Runtime readers select
`prepared-reasoning-archive` for operator rules, action policy and
verification. `canon-proof-admission` carries the JSON admission observation
and accepts a caller-supplied limit on decoded bytes.

For constraint authoring use the [shape migration workflow](MIGRATING-SHAPES-TO-LOGIC.md).
For a disagreement with an external taxonomy, inspect the
[bridge judgment](../slices/grounding/logic/design/LOGIC-BRIDGES.md).
For display suppression, withdrawal or erasure, apply the
[claim lifecycle contract](claim-lifecycle.md).
