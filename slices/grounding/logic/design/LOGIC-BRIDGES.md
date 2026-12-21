<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Foundation grounding correspondences

> **Status: realized and shipped.** The canonical source is
> [`slices/grounding/logic/mappings/grounding-bridges.ttl`](../mappings/grounding-bridges.ttl)
> and
> [`slices/grounding/logic/mappings/foundation-bridges.ttl`](../mappings/foundation-bridges.ttl).
> It compiles to content-addressed `logic:Correspondence` records in the
> `graph/correspondence-laws` named graph of `generated/dist/gmeow.gts`.
> The target-specific SSSOM tables under `generated/mappings/` are generated review views,
> not alignment authorities.

This is the concrete grounding instance of the correspondence calculus in
[`LOGIC-CORRESPONDENCE.md`](LOGIC-CORRESPONDENCE.md)
and its applied-category-theory rationale in
[the rationale](correspondence/rationale.md). It applies four constitutional
rules together:

- **Principle 4:** one canonical source; SSSOM and other interchange dialects are
  projections of it.
- **Principle 5:** external ontologies are bridged by reference; their
  commitments do not silently become GMEOW truth.
- **Principle 7:** catalog size, target validity, orientation, policy, generated
  views, and shipped-bundle presence are executable gates.
- **Principle 17:** `logic:` is the rich source; prior logical and upper-ontology
  formalisms are typed views of it.

## Ownership and orientation

All formal and upper-ontology grounding is owned by the `logic:` grounding
slice. Every catalog row is oriented the same way:

```text
canonical grounding source  --get / projection-->  external target view
```

The external vocabulary is never the source from which GMEOW derives its
meaning. The [law domains](LOGIC-CORRESPONDENCE.md#independent-law-domains-and-evidence)
distinguish a candidate inverse from a verified update. A registered seam
permits the SUMO quantity row to name `math:Quantity` as its source.

Each authored row is a native alignment cell — a reified RDF-1.2 match statement
(`skos:*Match` / `owl:equivalent*`) carrying `gmeow:sssomFile` — whose reifier is
also an explicit `logic:GroundingCorrespondence`. A grounding row must state all
three judgments:

- `logic:morphismClass` — its position on the law spine;
- `logic:morphismKind` — an institution morphism or a commitment-shifting bridge;
- `logic:preservationKind` — what the target view preserves.

The compiler rejects incomplete combinations. In particular,
`logic:CommitmentShiftingBridge` requires `logic:BridgeView`; it cannot emit an
equivalence claim.

## The core six catalogs

| Target | Morphism policy | Preservation policy | Coverage contract |
|---|---|---|---|
| **gUFO** | `AffineCorrespondence` + `InstitutionMorphism` | `ValidationOnly` or `Unsupported` | Every class in the vendored gUFO surface has a row, including explicit dispositions for the audited relations; the floor is measured per term kind below |
| **BFO 2020** | `BridgeView` + `CommitmentShiftingBridge` | `ValidationOnly` | The category spine from entity/continuant/occurrent through material entity, disposition, quality, role, and process boundary |
| **OBO / RO** | `BridgeView` + `CommitmentShiftingBridge` | `ValidationOnly` | BFO `part of`/`precedes` and RO overlap, causal, disjointness, and membership relations |
| **SUMO** | `BridgeView` + `CommitmentShiftingBridge` | `ValidationOnly` | Foundational categories and structural relations used by the logic foundation |
| **OWL / RDFS** | `WellBehavedLens` + `InstitutionMorphism` | `SoundUnderApproximation` | The complete adapter, restriction, property-characteristic, and projector construct surface |
| **SHACL Core / AF** | `AffineCorrespondence` + `InstitutionMorphism` | `ValidationOnly` | Validation shapes, property paths, constraints, rules, targets, and logical constraint operators |

The [grounding inventory](../../README.md#grounding-inventory) reports
declarations by mapping file and admitted correspondences by family and
preservation judgment. Multiple cells may name one target. Extend the catalog
and its coverage test together when extending an adapter or target surface.

## The additive foundation catalog

`foundation-bridges.ttl` supplies by-reference rows without importing a target TBox.

| Target | Disposition |
|---|---|
| **DOLCE+DnS Ultralite (DUL)** | Entity, Object, Event, Quality, Situation, and InformationObject as commitment-shifting `BridgeView`s |
| **IAO** | Information content entity as a close, validation-only bridge |
| **OBI** | Protocol and planned process are close matches. Assay and device narrow the enactment and functional complex categories. |
| **PATO** | Biomedical quality root as a close, validation-only bridge |
| **YAMATO 2021-08-08** | Version-pinned particular, independent entity, object, event, process, quality, amount-of-matter, quality-value, and role bridges |
| **OpenCyc 2012-05-10** | Permanent identifiers for Individual, Collection, Event, Role, InformationBearingThing, and Microtheory |

Each row carries `BridgeView` + `CommitmentShiftingBridge` + `ValidationOnly`.
Shared labels do not erase differences in identity,
participation, process/event, role, collection, or microtheory commitments.
YAMATO uses the versioned
`http://www.hozo.jp/owl/YAMATO20210808.miz.owl#` namespace. OpenCyc uses the
`http://sw.opencyc.org/concept/` identifiers. The
[Hozo release listing](https://www.hozo.jp/onto_library/upperOnto.htm)<!-- cite:bridge-yamato -->
identifies the YAMATO OWL export. The [OpenCyc archive](https://github.com/therohk/opencyc-kb)<!-- cite:bridge-cyc -->
distinguishes the permanent-ID file from the human-readable export.
The archive is a distribution mirror.

### gUFO is a projection floor, not the canon

The [gUFO definition of external dependence](https://nemo-ufes.github.io/gufo/#externallyDependsOn)<!-- cite:cbf1a257d1552e9e -->
assigns that property to an extrinsic mode. The gUFO catalog distinguishes validation from unsupported projections.
The unsupported cases preserve the following distinctions.

- `logic:Disposition` against gUFO's coarser `gufo:IntrinsicMode`;
- the five temporary-situation reifiers, represented canonically by
  `logic:Fluent` plus RDF 1.2 statement metadata; and
- `gufo:externallyDependsOn`, whose gUFO domain is disjoint from the relator type a
  `gmeow:Commitment` has, so the generated view does not emit the edge.

The vendored gUFO source remains an interoperability and conformance input
during the transition away from external terms in domain slices. It does not
outrank `logic:` as the grounding authority.

### The gUFO floor is measured over every vendored term

The row count mixes class coverage, property coverage and explicit replacements, so
it does not measure the floor. The floor check derives its denominator from the
declarations of the vendored source itself: every term in the gUFO namespace, by the kind
its declaration gives it. The source declares 49 classes, 40 object properties and 7
data properties, and no annotation property, individual or datatype of its own. The
external annotation properties, the `xsd:date` datatype, `time:Instant` and the two
disjointness axioms the file also contains are not gUFO terms and are outside the
denominator.

Each term is joined to every catalog cell that names it as target, and each cell keeps
its own source identity, so a many-to-one mapping stays visible: `logic:Aspect` is the
source for `gufo:Aspect`, `gufo:IntrinsicAspect` and `gufo:ExtrinsicAspect`, and
`gufo:IntrinsicMode` is the target of both `logic:Mode` and `logic:Disposition`.

A cell is judged on the native claim, and its target claim is reported beside it:

| Judgment | Native evidence required |
|---|---|
| Earned counterpart | The cell is an exact, close or narrow match. The source is declared with the target's kind and carries a `gmeow:graphBoxRole`. For a property, the source carries every characteristic gUFO states for the target, as a type or through a characteristic assertion. |
| Native replacement | The cell is a related match that states a non-blank `gmeow:lossyDrop`, and the source is declared with the target's kind, carries a `gmeow:graphBoxRole`, and carries every characteristic gUFO states for a property. |
| Validation-only match | A cell exists, but it is a broad match, or it is a related match with no non-blank `gmeow:lossyDrop`, or the source is not declared with the target's kind, lacks a `gmeow:graphBoxRole`, or lacks a characteristic gUFO states. The catalog validates; the native claim is not earned. |
| Uncovered | No cell names the term. |

An earned counterpart establishes that the native source relates to the gUFO target at the same or a wider
relation (a `skos:narrowMatch` cell states that the source includes the view), that the source is declared
with the target's kind, that it is a member of a graph box, and that it carries the target's characteristics.
It does not establish structural subsumption, disjointness, or domain and range parity. One wider native term
may therefore earn several disjoint gUFO terms, as `logic:Aspect` does for the intrinsic and extrinsic aspects.

A term takes the strongest judgment among its cells. The target claim, validation-only
or unsupported, never raises or lowers the native judgment: `logic:Mode` earns the
`gufo:IntrinsicMode` counterpart, and `logic:Disposition` is a validation-only broad match whose
gUFO downprojection is unsupported.

| gUFO kind | Terms | Earned counterpart | Native replacement | Validation-only match | Uncovered |
|---|---:|---:|---:|---:|---:|
| Class | 49 | 42 | 7 | 0 | 0 |
| Object property | 40 | 38 | 0 | 2 | 0 |
| Data property | 7 | 7 | 0 | 0 | 0 |
| Annotation property, individual, datatype | 0 | 0 | 0 | 0 | 0 |

The three dependence judgments are measured with their own evidence.
`gufo:historicallyDependsOn` is an earned counterpart of `logic:historicallyDependsOn`,
which carries the transitive characteristic. `gufo:externallyDependsOn` is a validation-only
match: `gmeow:commitmentBeneficiary` is a broad match, and its unsupported target claim does
not change that judgment. `gufo:inheresIn` is a validation-only match, because `gmeow:bearer`
is a broad match to the gUFO relation. The temporary-situation reifier classes are covered by
the `logic:Fluent` replacement that the worked example `criticism-fixes.ttl` exercises. The event
and situation types are covered by the `logic:Event` and `logic:Situation` replacements.

The floor reads the grounding correspondences only. The core alignment module
(`slices/core/kernel/mappings/equivalences.ttl`) also names `gufo:isComponentOf`,
`gufo:isCollectionMemberOf` and `gufo:isSubCollectionOf` under `gmeow:partOf`. Those alignments
are outside the grounding catalog and carry no `logic:preservationKind`, so the floor does not
measure them. The grounding catalog covers the three properties from `logic:` sources of their own.

`logic:Disposition` is a broad match to `gufo:IntrinsicMode`, because gUFO's mode is the coarser
class. `logic:Mode` is the earned counterpart of that term. `logic:Event` and `logic:Situation` are
related matches to `gufo:EventType` and `gufo:SituationType`: their sorts are the type-level targets
of the projection and make no identity claim, so they are native replacements.

The temporary-situation role properties and the qualified standing relations are earned counterparts of
native `logic:` properties of the same names. `logic:standsIn` has the range `logic:Situation` and no domain, and
its five qualified sub-properties relate a `logic:Endurant` to the `logic:Fluent` that replaces the
temporary-situation class. Each `logic:concerns*` property has the domain `logic:Fluent`; the range is the
native counterpart of the gUFO range (`logic:Endurant`, `logic:NonRigidType`, `logic:EndurantType`,
`logic:QualityValue` or `logic:RelationshipType`), and `logic:concernsQualityValue` is a datatype property. The
six properties gUFO states as functional (`concernsNonRigidType`, `concernsQualityType`,
`concernsReifiedQualityValue`, `concernsRelatedEndurant`, `concernsRelationshipType` and
`concernsTemporaryWhole`) are typed `logic:functionalProperty` in the owning module. The cells are close
matches with a validation-only preservation kind: the generated gUFO view cannot restore the specific
temporary-situation domain or range class, which `logic:Fluent` replaces. A fluent that a qualified standing
relation reaches is also a `logic:Situation`, because the sub-property inherits the range of `logic:standsIn`.

`gufo:isProperPartOf` is an earned counterpart of `logic:properPartOf`. gUFO specializes parthood
by sort, and each specialization has a native `logic:subPropertyOf` of `logic:properPartOf` with
its own domain and range: `logic:aspectProperPartOf`, `logic:eventProperPartOf`,
`logic:objectProperPartOf`, `logic:situationProperPartOf`, `logic:componentOf` and, under object
parthood, `logic:subCollectionOf` and `logic:subQuantityOf`. The aspect, event, object,
sub-collection and sub-quantity properties assert the transitivity gUFO states for them. The
component and situation properties assert none. gUFO declares no transitivity for
`gufo:isSituationProperPartOf`, and states that `gufo:isComponentOf` is not transitive in the
general case, with particular sub-properties possibly transitive. The native module defines no
intransitive characteristic for components; the absence of transitivity is the recorded judgment,
and no term expresses it. Each native property inherits the asymmetry and irreflexivity of
`logic:properPartOf`, which the gUFO view does not emit, and each cell states that loss. The floor does not compare subsumption, domain or range.

`gufo:isCollectionMemberOf` is an earned counterpart of `logic:memberOf` by a narrow match.
`logic:memberOf` is not parthood: it is no subproperty of `logic:properPartOf`, and the
parthood relation among collections is `logic:subCollectionOf`. gUFO places membership under
object proper parthood, and the cell states that the native relation does not carry the
subsumption or the intransitivity gUFO states for membership, which has no native axiom.
`gufo:constitutes` is an earned counterpart of `logic:constitutes`, a relation between concrete
individuals that carries no parthood subsumption and for which gUFO states no characteristic.

`gufo:mediates` is an earned counterpart of `logic:mediates`, which asserts the asymmetry and
irreflexivity gUFO states for it and carries a `gmeow:graphBoxRole`. The cell keeps the
validation-only target claim and states that the relator-mediation discipline stays native.

`gufo:categorizes` is an earned counterpart of `logic:categorizes`, a relation from a higher-order `logic:Type` to the
`logic:Type` whose instances it may classify, and `gufo:partitions` is an earned counterpart of `logic:partitions`, its
`logic:subPropertyOf`. gUFO states no characteristic for either. The classification itself is `logic:instanceOf`; the
exactly-one reading of partitioning is a documented use in gUFO and an axiom in neither vocabulary. The gUFO domain
also excludes the types of individuals, which the native signature does not assert, and each cell states that loss.
`gufo:isDerivedFrom` is an earned counterpart of `logic:isDerivedFrom`, whose domain is the union of
`logic:ComparativeRelationshipType` and `logic:MaterialRelationshipType` and whose range is `logic:EndurantType`. The gUFO
guidance that a material relationship type derives from an extrinsic aspect and a comparative one from an intrinsic aspect is
prose in gUFO and is not asserted natively.

The quality-value links are earned counterparts of native properties of the same names: `logic:hasQualityValue` relates a
`logic:ConcreteIndividual` to a literal value and `logic:hasReifiedQualityValue` relates it to a `logic:QualityValue`,
`logic:hasAssociatedQualityValueType` relates a `logic:EndurantType` to the `logic:AbstractIndividualType` of its values, and
`logic:hasValueComponent` relates a `logic:QualityValue` to a component literal. gUFO states no characteristic for any of them,
and no existing `logic:` value predicate stands in for these links: `logic:hasValue` is a restriction value, not a quality value.

The temporal boundaries are earned counterparts of native properties of the same names. `logic:hasBeginPoint` and
`logic:hasEndPoint` relate a `logic:ConcreteIndividual` to a reified instant, with the range `logic:AbstractIndividual` that an
instant class specializes; the gUFO range is the OWL-Time instant, a narrowing the native signature does not assert, and the cells state
it. The four literal forms (`hasBeginPointInXSDDate`, `hasBeginPointInXSDDateTimeStamp`, `hasEndPointInXSDDate` and
`hasEndPointInXSDDateTimeStamp`) are datatype properties typed `logic:functionalProperty`, the characteristic gUFO states for them. The
event and participation relations (`broughtAbout`, `contributedToTrigger`, `manifestedIn`, `participatedIn`, `wasCreatedIn` and
`wasTerminatedIn`) are earned counterparts whose domains and ranges are the native `logic:Event`, `logic:Situation`,
`logic:Aspect`, `logic:Object` and `logic:Endurant`; gUFO states no characteristic for them.

The universal claim, that every gUFO term has a native counterpart or a stated replacement, holds for every term except the two decided
terms `gufo:inheresIn` and `gufo:externallyDependsOn`, which the foundation charter excepts by decision. Those two keep their measured
validation-only judgments and stay listed as gaps; every other gUFO term is an earned counterpart or a native replacement.

The coverage test holds a family list that contains exactly the two decided exceptions, and the check requires that list to equal
the measured gaps: covering a term removes it from its family, and a gap can never be absent from the list. The test asserts the
universal claim, so a gUFO term that loses its counterpart fails it. Full semantic coverage requires qualifying evidence for every
promised counterpart.
Characteristic parity is measured; domain and range parity are not machine-compared.

### BFO, OBO, and SUMO are bridge views

BFO, OBO/RO, and SUMO make ontological commitments that do not coincide with
the GMEOW foundation. Their rows therefore carry
`logic:BridgeView`, `logic:CommitmentShiftingBridge`, and
`logic:ValidationOnly`. The SSSOM predicate may express a curated close or
related match, but the compiler never upgrades those rows to
`owl:equivalentClass` or an equivalent preservation claim.

Consult the [BFO release structure](https://github.com/BFO-ontology/BFO-2020)<!-- cite:26fb2f97548a220b -->
for the distinction between Common Logic modules and the OWL artifact.
The [SUMO source](https://github.com/ontologyportal/sumo/blob/master/Merge.kif)<!-- cite:bridge-sumo -->
places both Object and Process under Physical. The catalog's selected
correspondences do not assert the whole hierarchy.

BFO target classes and labels are checked against the offline snapshot at
`imports/targets/bfo.ttl`. BFO/OBO/SUMO target axioms remain outside the
object-level reasoned closure.

### OWL and SHACL are dialect boundaries

The [OWL 2 EL grammar](https://www.w3.org/TR/owl2-profiles/#OWL_2_EL)<!-- cite:bridge-owl -->
limits which class expressions the profile can express. GMEOW classifies
the OWL/RDFS catalog as a sound under-approximation. Its
rows cover the named constructs actually handled by the adapter, restriction
frontend, and OWL projector; adding compiler support without a catalog row is a
test failure.

The [SHACL validation procedure](https://www.w3.org/TR/shacl/#validation)<!-- cite:bridge-shacl -->
produces a report. [SHACL Advanced Features § 8](https://www.w3.org/TR/shacl-af/#rules)<!-- cite:bridge-af -->
also specifies rules that can produce inferred triples. The GMEOW
catalog uses `ValidationOnly` for these rows, including the deliberate
`logic:onClass` split between OWL qualified restrictions and SHACL class
targets.

## What ships

The correspondence compiler emits a content-addressed record for every row.
Every shipped grounding record has:

- `rdf:type logic:Correspondence` and
  `rdf:type logic:GroundingCorrespondence`;
- exactly one `logic:sourceEndpoint` and `logic:targetEndpoint`;
- exactly one morphism class, morphism kind, and preservation kind; and
- a link to the authoring cell through the correspondence frontend.

These records ride the `graph/correspondence-laws` named graph in
`generated/dist/gmeow.gts`. That graph is meta-level correspondence data: it is
part of the shipped ontology, but it is not injected into object-level closure.
This is the intended distinction from ordinary documentation-only projections.

The generated SSSOM views are:

```text
generated/mappings/gmeow-logic-gufo.sssom.tsv
generated/mappings/gmeow-logic-bfo.sssom.tsv
generated/mappings/gmeow-logic-obo.sssom.tsv
generated/mappings/gmeow-logic-sumo.sssom.tsv
generated/mappings/gmeow-logic-owl.sssom.tsv
generated/mappings/gmeow-logic-shacl.sssom.tsv
generated/mappings/gmeow-logic-dul.sssom.tsv
generated/mappings/gmeow-logic-iao.sssom.tsv
generated/mappings/gmeow-logic-pato.sssom.tsv
generated/mappings/gmeow-logic-yamato.sssom.tsv
generated/mappings/gmeow-logic-opencyc.sssom.tsv
```

The retired `gmeow-foundational.sssom.tsv` is an orphan and must not return.

## Extending the grounding surface

1. Add or update the `logic:` source term in
   `slices/grounding/logic/module.ttl` with the required annotations.
2. Add the correspondence cell to the appropriate canonical catalog under
   `slices/grounding/logic/mappings/`, oriented `logic:` → external target.
3. Declare morphism class, morphism kind, and preservation kind explicitly.
4. Extend the pinned target-surface test. For a by-reference ontology, add only
   the smallest legal validation snapshot needed to verify target IRIs.
5. Regenerate from canonical sources; never edit a generated SSSOM table or the
   GTS bundle by hand.

```bash
make validate
make check
GMEOW_CONFORMANCE_FILTER=conformance_foundational_bridging \
  cargo nextest run -p gmeow-validate --test conformance_suite
cargo nextest run -p gmeow-pipeline --test correspondence_laws_bundle
```

## The LOZE target inventory

The pinned LOZE release is vendored verbatim under `imports/loze/`: five Turtle
modules and the separate concretization rule. `imports/loze/inventory.json` is
the grounding-target inventory derived from those bytes with the native RDF
codec by `gmeow-dev loze-inventory`; it is never hand-written.

- A `named` row is one named class or property: 109 in total, 63 in the
  foundation, 8 in materials and composition, 15 in temporal relations, 9 in
  artefacts, information and instructions, and 14 in the suggested social
  extension.
- An `axiom` row is a formal commitment owned by the named construct that
  authors it: every anonymous class or datatype expression, every inverse and
  transitive law, every partition, and the plain subsumption, signature,
  equivalence and disjointness axioms. An owner with several partitions marks
  each one with its ordinal and the group size, so independent partitions
  stay distinct.
- A `definition` row is a commitment stated in a `skos:definition`; it is
  labelled `definition-only`. Formal rows are labelled `formal-axiom`.
- The `rule` row is the concretization rule as a target of its own, with the
  SHA-256 of the rule file and the constructs it refers to.
- Every row names its module, that module's SHA-256 digest and its owner.

`gmeow-dev loze-inventory` fails on a module whose digest differs from the pin,
a per-module count or total other than the baseline, an IRI declared more than
once (so removing one IRI and duplicating another cannot hide behind an
unchanged total), an anonymous node no named construct owns, a statement it
cannot classify, and a published inventory that is not the derivation of the
pinned source. `--write` publishes the inventory; `--vendor` re-fetches the
pinned files and refuses any whose digest differs. Derivation reads bytes and
never writes the pinned source. The upstream release is CC BY 4.0, credited to
Semantic Partners in `NOTICE`.

## The BFO 2020 Common Logic input

The October 2026 revision of BFO 2020 (`bd1fb61c5fa4e358fc9690f0d214b1ac63fae594`) is
vendored verbatim under `imports/bfo-2020/`, mirroring the upstream `21838-2` layout.
`imports/bfo-2020/inventory.json` is derived from those bytes by `gmeow-dev bfo-inventory`
with a native Common Logic reader; it is never hand-written. Each file has one role:

- **core module**: the thirteen theory modules, the top-level `common-logic/*.cl` files other
  than the temporalized-relations profile;
- **temporalized relations**: the separately published definitions, which upstream
  publishes twice with identical bytes, so both paths are pinned;
- **contribution**: the Allen interval definitions, which are not part of the distribution;
- **model**: `model/model.cl`, the supplied satisfying interpretation, never a theory axiom;
- **OWL rendering**: `owl/bfo-core.ofn`, kept as a comparison;
- **scope**: the `common-logic` README that names the modules.

An occurrence is one sentence of a core module, keyed by its module and the upstream axiom
identifier in its comment, with a digest of the sentence's canonical form. Fourteen
identifiers appear in two modules because the body is shared; each is two occurrences. The
inventory also records each module's identity, sentence count and occurrence-list digest, the
signature of every relation (arity, declaring modules, applications), and the identity of
the model, separate from the theory.

The pinned revision reproduces 342 core occurrences, 258 containing a ternary application
and 547 ternary `instance-of` applications, with 40 OWL core object properties as a
comparison. The December 2025 revision (`b06e26a3422ba68b314122f8ee4f9bfb05d3347c`) is
recorded as provenance with 343, 259, 550 and 40.

`gmeow-dev bfo-inventory` fails on a file whose bytes differ from the pin, a module that
names another identity (a model supplied in place of theory axioms), a theory form that
is not a sentence, a sentence without exactly one identifier, a repeated occurrence, a
module whose sentence count or occurrence-list digest differs (so removing one sentence and
duplicating another cannot hide behind an unchanged count), a relation applied with two
arities or without a declaration, any figure other than the baseline, and a published
inventory that is not the derivation of the pinned source. `--write` publishes the
inventory; `--vendor` re-fetches the pinned files and refuses any whose digest differs. The
upstream release is CC BY 4.0, credited in `NOTICE`.

### Compiling external Common Logic

`read_external_clif` in the `clif` module of `gmeow-logic-compile` reads unmodified external
Common Logic into the canonical formula IR. It is the only reader for a document without a GMEOW
payload, and `clif_authority` decides which reader a text belongs to: a document with the
`;; @@gmeow-rdf-meta@@` line is a GMEOW export read from that payload alone, and any other
document is external source read from its sentences alone. The native reader refuses a document
with sentences but no payload, and names the external reader in the refusal.

The external reader keeps the `cl:ttl` module wrappers and their nesting, the `cl:outdiscourse`
declarations, the bracketed source identifier of each `cl:comment`, and each sentence's line
and column. A bare symbol bound by an enclosing quantifier is a variable, the innermost binder
of a name wins, and every other symbol is a constant. Every symbol maps to one IRI under a
caller-supplied namespace, so a symbol has one identity across modules. `(= a b)` is the
relation `owl:sameAs`; `if` is ordered, `iff` is an equivalence, and applications keep their
argument order. A relation or function symbol has one arity per document.

Unrecognized structure, an unclosed or unbalanced parenthesis, an arity conflict, an unbound
`?variable`, a relation applied outside its module's `cl:outdiscourse`, and a document with no
sentence are errors that name the document, module, sentence identifier, line and column. No
partial theory is returned. `ExternalClifTheory::to_module_dataset` carries each module as a
`logic:Module` with its sentences as `logic:hasFormula` trees, the form the native reasoner
selects by module.

## The LOZE catalog family

LOZE is a registered catalog family under the native kernel guard, owned by the
`logic:` grounding slice (`gmeow:catalogFamily-loze` in
[`catalog-families.ttl`](../../../../dsl/mappings/catalog-families.ttl)). The family names a
`gmeow:CatalogSource` pin that binds the upstream revision, each module's ontology IRI,
import graph, SHA-256 and named-construct count, the rule file's SHA-256, the derived
inventory path, the CC BY 4.0 licence and credit line, and the citation in
[`references.ttl`](../../../../metadata/references.ttl). The pin reuses the sources contract
(`gmeow:contentDigest`, `gmeow:sourceLocation`), the versions contract
(`gmeow:versionFingerprint`) and the rights contract (`gmeow:attributionText`).

The mappings stage admits every LOZE grounding target against the vendored bytes and
refuses:

- a module whose bytes, ontology header or imports differ from the pin, or an inventory row
  attributed to another module digest (wrong module identity);
- an IRI declared twice, or a module below or above its pinned count, so removing one IRI
  and duplicating another cannot hide behind an unchanged total;
- an IRI declared by two modules, a pinned family with several owners, or a source bound
  by two families (ambiguous owner);
- a target that is not a named construct of a registered module (unregistered IRI);
- a row with no native evidence from a physical home of the owning slice (grounding
  authored outside the owning slice);
- a source no citation act cites.

`loze-bridges.ttl` in the `logic:` mappings carries the scoped row `logic:Event` to
`loze:Eventuality`, a commitment-shifting, validation-only view from narrower to broader.
A cited source is followed to its module, target and native owner by
`pinned_source::follow_cited_source` over the admitted rows.

## The LOZE coverage inventory

`imports/loze/coverage.json` is the coverage inventory, generated by
`gmeow-dev loze-coverage --write` from the target inventory, every slice manifest and the
authored plan `imports/loze/coverage-plan.json`. The plan groups the 109 named constructs and
the concretization rule into families, so every target has exactly one row and every row
maps to targets. For each row the plan records the native owner term (or none), the intended
law, the scoped boundary, the implementation owner, the intended consumers of a family with
no native owner, the named query and the status. The generator adds each target's module and
form, the slice that declares the native owner, the consuming slices (the slices whose
manifests depend on the owner's slice) and whether the named query exists under a slice's
`queries/competency` or `queries/verify`.

A row is `proposed` or `verified`; only verified targets count as coverage, and a row is
verified only when it names a query that exists. Plausible false friends carry a recorded
failure reason: `logic:Aggregate` is an emergence verdict rather than a class of things,
`gmeow:hasParticipant` is the agent-only shortcut, `gmeow:Duration` is a length rather than
an individuated period, and `logic:Situation` is disjoint with `logic:Event`.

`gmeow-dev loze-coverage` fails on a target in no family or in two, a family naming an
unknown target, a native owner or false-friend candidate no slice module declares, an
implementation owner or consumer without a slice manifest, a family with neither a native
owner nor intended consumers, a false friend without a reason, a verified row without an
existing query, and a published inventory that is not the derivation of its inputs.

## The LOZE composition trace

`imports/loze/composition-trace.json` traces each LOZE bridge row through its GMEOW identity
into the other bridge rows, generated by `gmeow-dev loze-trace --write` from the `logic:`
mapping catalogs. A LOZE row grounds a `logic:` term `M` in a LOZE target. Every other
grounding row with source `M` reaches an external target through the same intermediate
identity, and the trace composes each such pair of legs into a LOZE-to-external row.

- A shared external target proves nothing. Only legs that share their GMEOW source compose,
  so two LOZE targets bridged onto one external target from different identities yield no row.
- The composed relation is computed from the two legs' relations to `M`. It is `exactMatch`
  only when both legs are `exactMatch` rows with `ExactPreservation`. A leg that is
  commitment-shifting or validation-only yields at most a subsumption, and two legs that both
  sit above or both below `M` yield `relatedMatch`.
- Each composed row names the intermediate identity, the guard under which it holds and the
  union of the legs' stated losses and commitment shifts.
- A sibling leg is composed only when its target belongs to a traced catalog family (gUFO,
  BFO, DUL, P-Plan, PROV-O, schema.org HowTo, OPMW, BPMN, RO-Crate, Apache Airflow, CWL, WDL,
  Temporal, Nextflow, openEHR Task Planning) and its preservation judgment is not
  `Unsupported`. Every other sibling is listed as excluded with its reason, so each sibling is
  either composed or excluded.

Each composed row ships in the correspondence-laws graph of `gmeow.gts` as an authored
`logic:CorrespondenceComposition` in `loze-bridges.ttl`. Its first leg is the converse of the
LOZE row (`loze:Eventuality skos:narrowMatch logic:Event`), its second leg is the existing
grounding row from the intermediate identity to the external target, and its result is the
composite (`loze:Eventuality skos:relatedMatch <target>`). The composite carries the guard in
its stated loss. The converse and the composites are alignment cells, not
`logic:GroundingCorrespondence` rows: `logic:` stays the single source of every grounding, so
the grounding-source ownership check never sees a `loze:` source.

A composition names its members by the alias (named reifier) of an alignment cell. The mappings
stage resolves each alias to the cell's correspondence identity, refuses a reference that names no
cell, and refuses a composition whose middle endpoints differ, whose result does not start at the
first leg's source and end at the second leg's target, whose members differ in standpoint, or
whose result rung is stronger than its parts.

`gmeow-dev loze-trace` fails on an exact row without two exact legs, a row without a guard or
on an undeclared intermediate, a LOZE leg whose target is not a named construct of the
inventory, a sibling leg that is neither composed nor excluded, a composed row with no authored
composite, and a published trace that is not the derivation of the catalogs.

## Explicit non-foundation dispositions

The catalog treats Sequence Ontology (`SO_`) and Emotion Ontology
(`MFOEM_`) as domain references. Neither supplies an admitted foundation
bridge. A new bridge needs an owned source term and a warrant specific
to the proposed relation. See [external grounding ownership](../../README.md#external-grounding-ownership).
