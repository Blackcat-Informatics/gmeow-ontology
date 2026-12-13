<!--
SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
SPDX-License-Identifier: CC-BY-4.0
-->

# The slice-quality rubric

Every slice in GMEOW can be lifted — more information moved into the ontology,
more grounding on the triad, more linkage and projection, richer examples and
counter-examples, honest translations. What was missing was a **measuring
instrument**: a single, opinionated, deterministic way to score a slice against
the richness bar and say, in ranked order, what to fix next. This slice is the
**rubric** that instrument reads.

Its thesis is *rubric-as-data*. The quality axes, the tier ladder, the per-tier
score thresholds, the uplift advice text, each axis's read scope, and every dated
exemption are **ontology-resident individuals** here — not constants buried in
Rust. The `gmeow-dev slice-quality` advisor ships only a small, closed set of
measurement primitives; this slice tells it which axes exist, how they combine,
and what to say when a slice falls short. Tuning a threshold, minting a new tier,
or adding an axis is a slice edit and a regenerate, never a code fork. The single
`gmeow:sliceQualityRubric` Profile names the six descriptor properties every axis
carries and the three open value vocabularies — axes, tiers, and context scopes —
they draw from.

## Grades form a lattice

The tier ladder — Registered, Grounded, Linked, Exemplified, Maximal — is a
bounded lattice grounded in `logic:QualityValue`, ordered by `gmeow:tierRank`. A
slice does not get one score; it gets a **grade vector**, one grade per axis. The
familiar single roll-up tier is the **unweighted lattice meet** of that vector:
the weakest axis caps the slice. That is deliberate. A slice with maximal
grounding but no translations and a slice with full translations but no grounding
demand opposite uplift work; collapsing either to an average would hide exactly
the gap the advisor exists to surface. The scalar tier is therefore a *lossy
projection* of the vector, and — like every lossy projection in GMEOW — it carries
a preservation judgment rather than pretending nothing was lost.

`gmeow:axisWeight` never enters that meet. It orders **advice**: which weak axis
to fix first. The score stays honest; the priorities stay useful.

## Read cross-slice, advise single-slice

Some axes must read widely — inferential centrality needs the merged closure,
domain-twin detection needs the whole reference graph. Others need only the slice
itself. This is declared as data with `gmeow:axisContextScope`, a coeffect grade
from slice-local through the merged closure. Whatever an axis *reads*, its advice
is always about the **one target slice**. The scope declaration makes that rule
checkable instead of a matter of trust: a slice-local axis that reaches into the
merged graph is a gated violation.

## Honest gaps, not silent ones

Where a measurement genuinely depends on a producer that has not yet landed, the
rubric carries a dated `gmeow:AxisExemption` rather than quietly dropping the axis.
Every exemption names the axis it covers, states its reason in doctrine terms,
stamps the date it was minted, and names the Rust symbol whose appearance makes it
**stale** — so an exemption can never harden into permanent optionality.

## Its own capstone

This slice is the exemplar of the standard it defines. It must itself score
**Maximal** on its own rubric — full annotation coats, tri-language translations,
and rationales that state the ontological reason an axiom holds and name no test
artifact. The check of the rubric against its own rubric is the standing
regression test that keeps the instrument honest.

## Explicit consumer measurement profiles

`gmeow slice quality ./principia --profile external-sacred --format json` selects
an ontology-authored measurement contract before the consumer admits required
capabilities. The default `full` profile selects every rubric axis. The
`external-sacred` profile excludes GMEOW GMN dictionary coverage and glyph
optimization with explicit reasons; it continues to measure foreign documentation,
manifest/module hygiene, competency coverage and box-role discipline. Documentation
maturity uses the foreign slice's own files rather than requiring a GMEOW checkout.
A profile never waives repository quality floors or changes axis thresholds.

`gmeow:QualityMeasurementProfile` binds the unique `gmeow:qualityProfileKey`, a
known `gmeow:qualityProfileTargetTier`, and the explicit measured-by-default rule
`gmeow:qualityProfileDefaultApplicability gmeow:qualityMeasured`. Each
`gmeow:qualityProfileApplicability` decision is a typed
`gmeow:QualityAxisApplicability` naming exactly one known axis through
`gmeow:qualityApplicabilityAxis`, its `gmeow:qualityApplicabilityStatus`, and a
non-empty `gmeow:qualityApplicabilityReason`. Unknown profiles, ambiguous scalar
fields, unknown axes and conflicting decisions fail admission.

`gmeow:QualityApplicability` distinguishes required measurement
(`gmeow:qualityMeasured`), deliberately excluded measurements
(`gmeow:qualityNotApplicable`), and known unsupported measurements
(`gmeow:qualityUnsupported`). A measured axis is reported as passed or failed
against the selected target tier. Not-applicable axes retain their reasons and
are visibly excluded from the measured denominator. Unsupported axes remain
visible and make the operation incomplete; they cannot become a complete passing
roll-up. The numeric roll-up remains the existing unweighted meet of measured
axis grades. A profile selecting no measurements fails rather than earning a
vacuous top tier. The quality command exits `0` for a complete assessment and
`3` for an incomplete assessment with unsupported measurements. A complete
assessment may contain failed grades; tier enforcement belongs to slice lint.

The consumer resolves declared `logic:imports`, `owl:imports` and
`gmeow:sliceDependsOn` owners from the embedded bundle or supplied `imports/*.ttl`
documents. It includes their transitive declarations, owned terms, named formula and rule structure, RDF lists, structural
blank nodes and native statement metadata. A reference to an unrelated named
term does not import its surrounding ontology. Missing selected imports or
capabilities fail; no network fetch or checkout discovery substitutes for them.

The report's `quality_profile` metadata binds the selected profile and its
identity, the rubric bundle identity, the exact foreign file-map identity, the
admitted imports, every axis outcome and the measured/excluded/unsupported
counts. Moving an unchanged corpus directory does not change its input identity;
changing any supplied file does. Shared axes retain their measurements when a
profile changes applicability elsewhere. Human, JSON and SARIF projections retain
axis dispositions and reasons.

## Literal language and direction

The natural-language fields `gmeow:qualityApplicabilityReason` admit
plain text with unspecified language, language-tagged text, and RDF 1.2 directional
text. Supplied public or private-use language tags remain part of the literal.
The canonical value restrictions derive the validation view; they do not add a
closed-world requirement for an explicitly asserted subject type. A machine key,
source expression, or byte payload uses its own declared property and datatype.
See [literal policy](../../grounding/lang/design/LANG-FORMS.md#literal-language-and-direction) for the shared contract.

## Recorded corpus witnesses

A `QualityAssessmentCorpus` carries two separate witnesses.
`versionFingerprint` identifies the authored source set the sweep scored.
`qualityRecordFingerprint` identifies the reconstructed recorded grade vector,
using the `qualityRecordFingerprintV1` datatype. It is a scheme-specific
fingerprint, not a `contentDigest` of the RDF serialization.

The reader preserves and checks the complete native typed literal. Its lexical
form is exactly 64 lowercase hexadecimal digits without a prefix, language tag
or direction. Missing, malformed, wrongly typed or conflicting witness terms
fail the read. Identical terms repeated across graph labels remain one witness.
The admitted term must equal the recomputed typed value before grades are
returned. The source-set witness is still checked independently for freshness.

The scheme’s byte framing and source-independent reconstruction are specified
in [the rubric design](design/rubric.md#version-one-quality-record-fingerprint).
The migration changes the witness property and literal identity while preserving
the hash preimage and its BLAKE3 result. It adds no generic datatype parser,
second grading engine or alternate corpus producer.
