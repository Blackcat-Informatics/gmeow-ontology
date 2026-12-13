---
name: gmeow-developer-start-issue
description: >-
  Guides the agent in properly framing and beginning work on a GitHub issue in the GMEOW repository.
  Use when a new issue has been assigned, picked up, or needs analysis before implementation.
---

# GMEOW Developer — Starting a GitHub Issue

This skill governs how an agent transitions from "issue assigned" to "implementation ready" in the GMEOW ontology repository. It is a behavioural contract: follow it in order, do not skip steps, and cite the [CONSTITUTION.md](../../../CONSTITUTION.md) principles that govern every decision.

> **Meta-rule:** If any step below conflicts with a Constitution principle, the principle wins. Either revise the step or amend the Constitution in the same pull request — never silently override.

---

## 1. Before You Start — Read the Constitution

Every issue is a design decision. Before touching code, mappings, or ontology modules:

1. Open [`CONSTITUTION.md`](../../../CONSTITUTION.md) and read the principles.
2. Identify which principles are most relevant to the issue at hand.
3. Cite the principle(s) by number (e.g. "Principle 4", "Principles 5 & 9") in your branch plan, commit messages, and eventual PR description.
4. If the issue appears to conflict with a principle, flag it **immediately** in the issue thread or PR description. A design that conflicts with a principle must either:
   - be revised to comply, **or**
   - ship together with an explicit amendment to `CONSTITUTION.md`.

> **Never silently override a principle.** Principle numbers are stable identifiers across history.

---

## 2. Scope the issue

Read the issue and all comments. Identify the requested behavior, applicable
principles, dependency boundaries and acceptance evidence. Keep tracker
references on the forge. Follow the authorized scope for external updates.

## 3. Worktree discipline

Use the [repository worktree workflow](../../../AGENTS.md) and reuse
the worktree for the issue through integration. Keep scratch evidence
under the main checkout's `.stage/`. Preserve sibling work.

## 4. Ontological Orientation — Projections, Logic, and Linkage

Read the [grounding contract](../../../slices/grounding/README.md) and
the owning slice before deciding whether the change concerns meaning,
mathematical structure, logical content or a domain use. Check the
[positions index](../../../docs/POSITIONS/README.md) for the rationale.

- Locate the term's owner and any existing mapping. Follow the
  [authoring skill](../gmeow-ontology-authoring/SKILL.md#grounding-and-publication)
  to plan the change and its citation and publication checks.
- Author validation in `logic:`, statements in `dsl/statements/` and
  mappings in the owning slice. Shared projection material lives in
  `dsl/mappings/`. External vocabularies provide typed target views.
- Identify the concrete input, preservation claim and counterexample.
  Record what the generated view can and cannot establish.

## 5. Research First, Mint Second

**Researching existing ontologies, vocabularies, or standards that could augment or align with current work is ALWAYS a good idea.**

Before proposing a new GMEOW term or mapping, investigate:

- **Surface vocabularies:** schema.org, FOAF, vCard, GeoSPARQL, GEDCOM, DOAP, PROV-O, ORG, SKOS, DCTerms
- **Foundational / upper ontologies:** gUFO, BFO 2020, DOLCE
- **Domain ontologies:** FIBO (finance), OWL-Time (temporal), QUDT / OM (measurement), Lexvo (language)
- **Hubs & knowledge bases:** Wikidata (QIDs for entities, PIDs for properties)

Document your findings in the issue or PR — even if the conclusion is "nothing suitable exists; minting new." This audit trail is valuable for reviewers and future maintainers.

> **Tip:** If you find a partial match, model the GMEOW term correctly and bridge to the weaker form by reference (Principle 1: *SOTA by being SOTA* — model what should have been written, never inherit the weakness).

---

## 6. Git Workflow

### 6.1 Synchronize when integration requires it

Use `stagectl sync` to integrate the actual base through an ordinary merge
when needed. Assess both sides of each conflict. Validate the affected
behavior and finish the recorded synchronization. A clean branch can
integrate directly when its base advances.

### 6.2 Push and integrate

Push normally. Preserve signed history and all commit hooks. Use the
[repository merge procedure](../../../AGENTS.md) for integration.

### 6.3 Conventional Commits

Use [Conventional Commits](https://www.conventionalcommits.org/):

- `feat:` — new functionality or ontology terms
- `fix:` — bug fixes
- `docs:` — documentation-only changes
- `refactor:` — internal restructuring without behaviour change
- `test:` — test additions or updates
- `chore:` — maintenance work

Cite applicable Constitution principles by number.

## 7. Issue-to-PR Checklist

Before declaring an issue "ready to implement" or opening a pull request, verify:

- [ ] Constitution principle(s) identified and cited in issue/PR description
- [ ] Worktree created under `.worktrees/` on a descriptive branch
- [ ] Research conducted: existing ontologies/vocabularies checked before minting
- [ ] Semantic authority, projections and statement metadata located in their owning sources
- [ ] Primary citations and crosslinks checked against the affected designs
- [ ] Branch synchronized with `origin/main` by an ordinary merge when integration requires it, without rewriting history
- [ ] Required checks run and any validation limits reported
- [ ] Commit messages follow Conventional Commits and cite principles where relevant

---

## See Also

- [`gmeow-developer-workflows`](../gmeow-developer-workflows/SKILL.md) — running `make` targets, formatting, tests
- [`gmeow-ontology-authoring`](../gmeow-ontology-authoring/SKILL.md) — editing ontology modules, mappings, statements
- [`CONSTITUTION.md`](../../../CONSTITUTION.md) — the principles
- [`CONTRIBUTING.md`](../../../CONTRIBUTING.md) — human-facing contribution guide
