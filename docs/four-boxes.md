<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# ABox, TBox, RBox, CBox, ConfigBox in GMEOW

Use [graph-box organization](../slices/grounding/logic/design/LOGIC-FOUNDATION.md#graph-box-organization)
to interpret the roles in a validation report. A finding about a relation
can carry both the path role and the context of the statement it traverses.
For instance, `gmeow:boxCBox` can explain a missing source on an assertion.
Use `gmeow:boxConfigBox` to identify a package configuration problem.

## Validation

The Rust structural lint requires explicit `gmeow:graphBoxRole` values on every
typed GMEOW term and verifies that role objects are typed
`gmeow:GraphBoxRole`. The authored SHACL completeness shapes mirror the required
IRI-valued role check for classes, properties, datatypes, and ontology headers;
individual/value-vocabulary coverage stays in the Rust structural lint and the
`gmeow-dev box-roles audit` report so validation does not need an expensive
catch-all SHACL target.

The Rust `gmeow_shacl` validator uses these roles as diagnostics. Existing
result keys remain stable. When shapes or paths carry `gmeow:graphBoxRole`,
Python-facing result dictionaries may also include optional role arrays, and
human-facing validation output may prefix messages with `[CBox]`, `[RBox]`,
`[ConfigBox]`, and similar labels. Property-shape roles augment parent shape
roles, path roles augment source roles, and reifier-shape results preserve the
inner reifier shape roles while adding the CBox context.

Repository maintainers can run `gmeow-dev box-roles audit` to inspect source
coverage and role distribution. This stays on `gmeow-dev` because it reads the
checkout; the public `gmeow` CLI only consumes bundled snapshots.

For the scope of `sh:reifierShape` and the selected SHACL draft, see
[the validation design](../slices/grounding/logic/design/LOGIC-VALIDATION.md).
