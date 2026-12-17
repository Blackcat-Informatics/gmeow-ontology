<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Citations

GMEOW keeps one canonical citation ledger at `metadata/references.ttl`.
Generated bibliography formats live under `generated/references/` and are never
hand-edited.

This follows Principle 4: the Turtle ledger is the source of truth; CSL JSON,
BibTeX, and Markdown are lossy projections for tools and readers.

## Citing GMEOW Itself

GMEOW has a registered DOI — the **concept DOI**
[`10.67342/26w4o`](https://doi.org/10.67342/26w4o) — the always-latest citation
anchor. Cite it with the complete author list, title and identifier in
[`CITATION.cff`](../CITATION.cff).

The DOI denotes the lineage (the FRBR Work); to pin the exact release you reasoned
over, also cite its `owl:versionIRI` (`https://blackcatinformatics.ca/gmeow/<version>`)
and, for byte-exact identity, the release's GTS head id / SWHID. See
[`docs/dois.md`](./dois.md) for the single-anchor DOI strategy.

## What Goes In The Ledger

Record durable references that GMEOW cites in authored files, docs, code
comments, issues, PRs, review comments, or examples:

- external standards, vocabularies, schemas, ontologies, and specifications
- DOI-backed papers, datasets, software releases, or reports
- web pages used as external authority or source material
- explicit bibliographic citation strings already present in data fixtures or docs
- GitHub issue, PR, or review text that cites an external source

Do not treat every internal tracker reference as a bibliography item. An
internal issue or PR becomes a citing carrier when its body or comments cite an
external work.

## Authoring Rule

Use the existing citation model:

- The cited thing is a `gmeow:CreativeWork`.
- The citation relationship is a `gmeow:CitationAct`.
- Use `gmeow:viaSelector` with a `gmeow:Selector` when the file path, line,
  comment URL, page, or quote matters.
- Use `gmeow:bibliographicCitation` only as a display string on the cited work.
  It is not the canonical citation relationship.
- Add source locations as `gmeow:sourceLocation`; use stable URLs, file paths,
  or original filenames.

Prefer `gmeow:intentBridgedByReference` for standards and vocabularies aligned
by reference. Use `gmeow:intentCitesAsDataSource` when the cited work is evidence
or source material for a claim.

## Citing a source on a published page

Use a descriptive link at the claim. Put the act key in an HTML comment
immediately after the link. GitHub shows readable prose and a working link.
For example, the [grounding position](POSITIONS/grounding.md) cites a
specific section of MathML.

```markdown
[Content MathML § 4.2](https://www.w3.org/TR/MathML3/chapter4.html)<!-- cite:position-mathml -->
```

1. Read the primary source. Check the edition, status, relevant passage and
   hypotheses. Distinguish a draft from a recommendation, and a registry
   identifier from evidence for a theorem. Label secondary context and
   comparisons. A specification alone cannot establish local conformance.
2. Reuse the cited work in the [ledger](../metadata/references.ttl).
   Prefer a DOI for a new research work. Record the title, stable public
   location, display citation and verified metadata. Use `dc:type` for
   the CSL type, `dc:creator` for the ordered list of credit lines separated
   by escaped newlines, `dc:source` for the venue, `dc:identifier` for a bare
   DOI and `dcterms:issued` for a known publication date. Keep an organization
   on one line, including any conjunction in its name.
3. Give the citing page a creative work IRI under
   `https://blackcatinformatics.ca/gmeow/repo/` followed by its repository
   path. Create one citation act under
   `https://blackcatinformatics.ca/gmeow/references/citation/` per passage.
   The suffix is the marker key. Link both works, one intent and one selector.
   Record a section, definition, figure or other external pinpoint in
   `gmeow:selectorLocator` and the exact HTTPS destination in `gmeow:locusHref`.
4. Link other published pages with relative Markdown paths and GitHub heading
   fragments. A move must update the source links and the citing work IRI.
   Check the [grounding guide](../slices/grounding/README.md) and the
   [positions index](POSITIONS/README.md) for entry points.

The generator checks each marker against the ledger, groups references by
work on each page and links back to the passages that cite it. It rejects
unmarked grounding and position acts, duplicate keys, mismatched sources
or destinations and missing pinpoints. Code samples do not cite works.
Keep external authorities distinct from repository links to examples,
source files and checks.

## Updating The Ledger

Edit `metadata/references.ttl` directly. Preserve the cited and citing entity
IRIs, citation intent, authority, selectors, and exact source locations. GitHub
review and issue-comment labels include the exact `discussion_r…` or
`issuecomment-…` identity carried by their source URL; the references generator
fails if a label is unknown or disagrees with that URL.

After changing the canonical ledger, regenerate and validate its projections:

```bash
make check
```

`make check` materializes the exports through the single producer and then
gates them in the same run — there is no separate regenerate step.

## Generated Exports

The `references` generator owns:

- `generated/references/references.csl.json`
- `generated/references/references.bib`
- `generated/references/references.md`

If these drift, update `metadata/references.ttl` or rerun the generator. Do not
patch generated reference files directly.
