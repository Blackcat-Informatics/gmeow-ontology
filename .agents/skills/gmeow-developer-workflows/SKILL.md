---
name: gmeow-developer-workflows
description: >-
  Select GMEOW build, lint, documentation publication and verification workflows.
  Use for repository setup, targeted checks, documentation previews and the quality gate.
---

# GMEOW developer workflows

Work in the assigned worktree. Consult [AGENTS.md](../../../AGENTS.md) and
the [pipeline contract](../../../docs/GATE-AND-PIPELINE.md). Use `make help`
to check current targets and `make install` for bootstrap.

| Goal | Command |
| --- | --- |
| Format or lint the selected source | `make fmt` or `make lint` |
| Check ontology sources | `make validate` |
| Reason and verify with one closure | `make reason-verify` |
| Exercise a crate against the selected test fixtures | `make nextest NEXTEST_FILTER='package(<crate>)'` |
| Materialize and run the full gate | `make check` |
| Render documentation independently | `make check-sync SYNC_MODE=update SYNC_OUTPUTS=docs` |

Use focused checks for affected behavior. Respect any explicitly narrowed
validation scope. Tests consume authenticated fixtures and must never
produce the corpus. Use the repository producer boundary for fixture
preparation. Record the exact scope and failures. A full gate already runs
the producer, so avoid a duplicate materialization.

## Documentation changes

Follow the [authoring skill](../gmeow-ontology-authoring/SKILL.md#grounding-and-publication).
Check relative links, fragments, citations and asset locations on GitHub.
Compare the [grounding contract](../../../slices/grounding/README.md),
[positions index](../../../docs/POSITIONS/README.md) and affected slice
pages with their generated counterparts. Check navigation in both directions,
seam links, page references, search and print targets.

For generator changes inspect `crates/docs-model`, `crates/docs`,
`crates/docs-print-source`, `crates/docs-print` and the relevant pipeline stage. Bind changed inputs
to the cache and preserve raw source digests. Exercise a synthetic document
model when the behavior only needs Markdown and citation records.
Keep standalone validation inputs with the validator when a test needs
to parse them directly. Link them from the slice's [fixture guide](../../../slices/grounding/logic/design/correspondence/fixtures/README.md).
Tests must never parse slice sources to reconstruct the corpus.
Keep generated outputs out of the commit. Use the configured hooks and
signing for the reviewed source changes.
