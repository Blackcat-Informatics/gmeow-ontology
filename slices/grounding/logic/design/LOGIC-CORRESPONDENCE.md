<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Logic — The Correspondence Calculus

[Grounding](../../README.md) · [Logic](../docs.md) · [Mathematical bridges](../../math/design/MATHEMATICS-BRIDGES.md) · [Translation](../../lang/design/LANG-TRANSLATION.md)

This page defines correspondence laws and their evidence requirements.
The [rationale](correspondence/rationale.md) explains the design choices.
Try them on a [blood pressure record](correspondence/usecase_openehr_bloodpressure.md)
or a [task plan](correspondence/usecase_openehr_taskplan_rchops21.md) using the
[worked fixtures](correspondence/fixtures/README.md). The [slice guide](../docs.md#correspondence-calculus)
distinguishes the cases exercised from the general laws.

## The document set

| Document | Role |
|---|---|
| [`LOGIC.md`](LOGIC.md) | manifesto, vision, lineage |
| [`LOGIC-IR.md`](LOGIC-IR.md) | the typed IR `logic:Correspondence` joins as the ninth node kind; the three IR commitments |
| [`LOGIC-RUNTIME.md`](LOGIC-RUNTIME.md) | the native execution engine the calculus lowers to |
| [`LOGIC-CONFORMANCE.md`](LOGIC-CONFORMANCE.md) | the Correspondence conformance category and its gates |
| `LOGIC-CORRESPONDENCE.md` (this) | the alignment calculus — node kind, law-spine, mnemomorphism, lowerings |

## The thesis

A single `logic:Correspondence` identifies the source and target theories,
the direction, the available operations, the laws claimed for them and the
evidence supporting each claim. A lawful update of a prior record may still
depend on data missing from the target. Recovery from the export alone has
its own [law and test domain](#independent-law-domains-and-evidence).

## One mapping and its views

For a simple alignment, author a reified RDF 1.2 match statement. For a
directional transformation, author a `gmeow:ProjectionMapping`. A grounding
adds an explicit class, morphism kind, preservation judgment and endpoints
to either form. The compiler retains the source identity across its views.

| View | What it exposes | What a consumer still needs |
|---|---|---|
| [SSSOM](https://mapping-commons.github.io/sssom/dev/)<!-- cite:logic-correspondence-sssom --> | A subject, a predicate and an object with mapping metadata. | Conditions that justify the chosen direction and relation strength. |
| [EDOAL](https://moex.gitlabpages.inria.fr/alignapi/edoal.html)<!-- cite:logic-correspondence-edoal --> | A correspondence between expressions that can describe more than a pair of names. | The admitted expression fragment and preservation judgment. |
| [FnO draft](https://w3id.org/function/spec/20230512/)<!-- cite:logic-correspondence-fno --> | A function description with inputs and outputs, from a [callable signature](../mappings/callable-signatures.ttl). | The implementation and its preconditions. |
| [SPARQL CONSTRUCT](https://www.w3.org/TR/sparql11-query/)<!-- cite:logic-correspondence-sparql --> | A graph instantiated from a template over matching solutions. | An independent argument for any inverse or update operation. |

For example, exporting a measurement magnitude may omit the source unit.
The generated query can produce the right number and still fail a recovery
claim. To test recovery, retain the required complement, run the reverse
operation from the declared initial state and compare the reconstructed
source with the original under the declared equality.

The realized grounding instance is
[`slices/grounding/logic/mappings/grounding-bridges.ttl`](../mappings/grounding-bridges.ttl).
Its `logic:GroundingCorrespondence` frontend marker requires explicit class/kind/preservation
judgments and compiles to a `logic:Correspondence` that retains the marker plus named
`logic:sourceEndpoint` and `logic:targetEndpoint`. Those records ship in the
`graph/correspondence-laws` named graph of `gmeow.gts`. The companion
`graph/correspondence` graph carries executable source and worked programs.
The installed consumer reads both inventories, refuses ambiguous identities
and prepares path certificates from the executable program. A structural
mapping declaration alone grants no execution authority.

Use `gmeow correspondence inspect` to find the correspondence IRI of a
realized projection binding. The `projection-binding-v2` identity covers
`lowering_residue`, the list of source expressions omitted during lowering.
An omitted filter can widen a match. Inspection flags any binding with
residue, and individual cell execution refuses it. Regenerate archives
that lack this field before use.

`gmeow correspondence cell <iri> <source>`
admits the owning profile from the selected bundle, checks the selected
binding's matched values, and executes its own forward CONSTRUCT over the
supplied default graph. Other bindings in the same profile contribute
neither matches nor output. Named source graphs require an explicit graph
selection before acquisition. The report binds the view to its source,
mapping, profile, program identities, preservation judgment and declared losses.
This operation produces no complement or law receipts and refuses prior
states, edits and recovery inputs. A target IRI alone cannot supply a put
program. For a resolved lens, the independent law domains below govern
recovery and updates.

## The ninth node kind

[`LOGIC-IR.md`](LOGIC-IR.md) defines the typed IR as a sum of node kinds. `logic:Correspondence` is a
node kind, defined *in terms of* the existing kinds rather than as a specialization of any one:

- a **meta-formula envelope** — the relation between a source pattern and a GMEOW pattern, with its
  caveats, standpoint index, and quantitative axes. It is meta-level (a statement *about* the
  relationship between propositions) and **stays meta**: it must not leak into object-level closure.
  The IR's stratification rule for any `holds`/truth predicate enforces this — it is how the current
  "never reasoned over" invariant survives while the correspondence itself becomes reasoned data;
- two **executable legs** — `get` (down-projection) and `put` (up-projection), each a
  transaction-program over the path semantics of [`LOGIC-TRANSACTION.md`](LOGIC-TRANSACTION.md)
  (`ins`/`del`, hypothetical execution, supersession-not-erasure). The leg body reuses the existing
  pattern/expression algebra and `logic:PathShape` ([`LOGIC-PATHS.md`](LOGIC-PATHS.md)) — no new
  pattern language is introduced;
- a set of **law constraints** — the laws the correspondence claims (`logic:GetPut`, `logic:PutGet`,
  `logic:PutPut`, `logic:SectionLaw`), each a `logic:LawClaim` whose **status reuses the foundation's
  executable discharge vocabulary** ([`LOGIC-FOUNDATION.md`](LOGIC-FOUNDATION.md), § Typed
  formalization governance): a `logic:DischargeVerdict` (`logic:ObligationDischarged` /
  `logic:ObligationUnknown` / `logic:ObligationViolated`) and, when applicable, the
  `logic:DischargeCondition` under which it was checked. A law proved in a certified fragment is
  `ObligationDischarged` under `logic:DischargeCertifiedFragment`; a refuted law is
  `ObligationViolated` with its countermodel; an authored-but-unchecked or inconclusive law is
  `ObligationUnknown`, carried forward, never silently passed.

A correspondence is a *new top-level kind*, not a meta-formula with an attached transaction-program,
because content-addressed identity and the preservation judgment must attach to the correspondence **as
a unit**: the loss ledger needs one preservation row per correspondence, hashing the relation, the
axes, the caveat, *and both legs* together, so it can attribute a dropped construct to the leg that
dropped it. This is the same reasoning that keeps `constraint` distinct from `derivation-rule`.

Concrete loss evidence is authored as `logic:lossyDrop` literals on the owning
correspondence. Every literal retains its lexical form, datatype, language and RDF 1.2
base direction through the typed carrier, content identity and canonical projection;
the correspondence's standpoint, provenance evidence and legs qualify that same owner.
Human loss reports may display lexical messages while retaining the native evidence.
Caveats and preservation rungs do not imply particular drops, and one cell's evidence
must never be copied to an unrelated cell. A declared judgment with no concrete loss
asserts no fabricated residue: `ExactPreservation` rejects any loss, `Unsupported`
requires actual evidence, and loss evidence without `preservationKind` is rejected.
Identity labels never count as residue. Program-level unowned `lossyDrop` declarations
are unsupported and rejected; each actual distinction must name its correspondence.
These declarations are evidence disclosures, not discharged laws or fusion certificates.

### Catalogue admission and law execution

The selected native `gmeow prove` operation accounts a successfully compiled
correspondence through the named `MetatheoryDeclaration` catalogue route. It
lists the actual owner and its exact consumed record statements. This accounts
the declaration; it does not execute the correspondence, its laws or its legs.
Claimed discharge verdicts remain declarations, not proof evidence for the
surrounding object theory.

The existing correspondence reader issues record support only after the whole
owner compiles successfully. Support retains original graph placement and every
physical statement or annotation carrier of a consumed RDF value. It includes
the fields actually read from law and caveat records and from owned recovery
Formula and Term syntax. Formula memo hits retain the same source reads through
shared traces; neither reconstruction reuse nor a serialized observation grants
ownership. The versioned compiler trace, source inventory, selected masks and
native admission consume that one authority.

Catalogue statements remain included source obligations while being absent from
both native object premises and the selected raw OWL view. A record statement
cannot authorize a deduplicated atomic Formula that the object profile does not
account for. Independent Formula and reification contributors retain their own
admission. Pure statement-backed axioms do not acquire a duplicate inventory row.

The module resolver owns the exact physical `logic:inModule` rows consumed by
each active syntax owner's validated coordinate. These rows retain their owner's
inclusion, exclusion and diagnostic boundaries. They remain report obligations
outside native object premises and direct Statement axiom contributors;
independent Formula and reification contributors keep their own admission. The
correspondence reader does not claim these selection records as catalogue fields.

Ownership is exact, never subject-wide. An unrelated domain type, object fact or
unread field on a correspondence, law, caveat or term node remains an ordinary
obligation. Unsupported fields still block completion. Shared syntax retains its
actual selected owners, including a rule that shares a carrier with an excluded
correspondence. Malformed owners publish no accepted partial support; excluded
modules, untranslated contexts and unsupported owner families retain their named
boundaries. This catalogue route does not enlarge the FOF admission contract.

`logic:hasLens` remains reserved correspondence syntax when its owner is rejected
or absent. Its field follows only the correspondence owner; an unrelated role on
the same node cannot authorize it. Rejected and orphan links retain their source
boundaries outside native and OWL object premises. Independent assertions through
reification retain their own admission.

`logic:hasLens` is optional. When present it has exactly one distinct absolute
IRI value with an actual default-graph `logic:Lens` declaration. The typed IR,
content identity and faithful transport retain that reference; canonical
correspondence projection includes its required Lens declaration. Authored-source
record support owns only the link, leaving the target's declaration, fields and
any standalone `TransactionProgram` as independent obligations. No link resolves
an executable leg or discharges a lens law. A present witness-retention flag is
an untagged `xsd:boolean` literal; Boolean-looking text of another datatype is
malformed, not a default value.

### The relation lattice

The correspondence's relation is a typed `logic:CorrespondenceRelation` on an ordered lattice, not a
free string: `equiv` ⊐ {`subsumes`, `subsumedBy`} ⊐ `overlaps` ⊐ `relatedMatch`, with `disjoint` as
the negative pole. The lattice supplies typed relation strength for projection overclaim checks;
each lowering retains its documented preservation limits.

Directional predicates describe the object relative to the subject. The
[SKOS Reference, §§8 and 10](https://www.w3.org/TR/skos-reference/)<!-- cite:correspondence-skos-direction -->
makes `broadMatch` a subproperty of `broader` and `narrowMatch` a subproperty
of `narrower`. The mapping properties are inverses. With the source as subject,
GMEOW encodes direction as follows.

| Canonical relation | Inclusion | Directional SKOS row | Corresponding class edge | EDOAL |
| --- | --- | --- | --- | --- |
| `SubsumedBy` | source ⊆ view | source `skos:broadMatch` view | source `subClassOf` view | `<=` |
| `Subsumes` | source ⊇ view | source `skos:narrowMatch` view | view `subClassOf` source | `>=` |

These inclusions are non-strict. The
[RDF 1.2 Schema draft, §§2.2.4–5](https://www.w3.org/TR/rdf12-schema/)<!-- cite:logic-correspondence-schema -->
likewise places the subclass or subproperty in subject position. A SKOS link
between concepts alone does not entail a class inclusion. A class-level
export needs a separate warrant for that stronger interpretation.

This table states semantic direction, not an unconditional export guarantee. The
canonical correspondence graph retains `Subsumes` or `SubsumedBy`; its conservative
positive-match projection emits `skos:relatedMatch` for either. The SSSOM lowering
retains an admitted native cell's original predicate and endpoints, while EDOAL
profile bindings retain their declared `<=` or `>=` direction. A native alignment
cell acquires no executable get/put legs, mnemomorphic claim or discharged law from
its directional predicate. The law-spine and its evidence obligations remain separate.

### Frontend versus canonical form

The mapping source can express an alignment cell or a directional projection.
The compiler resolves it to a correspondence with the available endpoints,
relations, caveats and laws. A cell may have a meaningful alignment with no
executable operation.

## Orientation convention

For a grounding, GMEOW is the source `S` and the external vocabulary is the
view `V`. A correspondence admitting an asymmetric lens can expose a forward
operation `get : S → V` and an update `put : V × S → S`. In this notation
`put` takes the edited view first and the prior source second. The type alone
does not establish any law.

If distinct sources share a view, recovering the source without a prior state
requires enough additional information to distinguish them. That information
can travel in the view or in a bound complement. An injective forward map
can admit an inverse on its image without additional data.

This orientation is also an ownership rule: grounding catalogs live in `lang:`, `math:`, or
`logic:` according to their semantic domain, and their external vocabulary is always the target.
For the formal grounding catalog, gUFO, BFO, OBO/RO, SUMO, OWL/RDFS, and SHACL are therefore views
of `logic:`, never sources from which `logic:` is defined.

### The quantity boundary — a peer-owned source endpoint

A catalog is selected by its **external** surface, but a row's GMEOW-side endpoint is selected by
**which slice owns the concept**, and for one row the two land in different slices. SUMO is an
upper ontology, so its boundary is `logic:`-owned and its rows live in
[`mappings/grounding-bridges.ttl`](../mappings/grounding-bridges.ttl). SUMO nonetheless carries a
`Quantity` class. The [grounding contract](../../README.md) assigns
dimensioned magnitude to [mathematics](../../math/design/MATHEMATICS-MEASURE-AND-DIMENSION.md).
The row is `math:Quantity skos:broadMatch sumo:Quantity`, a
`logic:BridgeView` / `logic:CommitmentShiftingBridge` at `logic:ValidationOnly`.
The [SUMO declaration for Quantity](https://raw.githubusercontent.com/ontologyportal/sumo/master/Merge.kif)<!-- cite:logic-correspondence-sumo -->
covers both numbers and physical quantities. The local `math:Quantity`
requires one explicit `math:Dimension`. Keeping the mathematical endpoint
avoids a competing `logic:Quantity` definition.

This is the single place `logic:` names a grounding peer's term structurally, and it is registered
as such: the **quantity-boundary seam** (`logic:` → `math:`, carrying exactly `math:Quantity`) in
the seam registry of [`../manifest.ttl`](../manifest.ttl). The seam carries one term on purpose —
it sanctions naming the peer-owned quantity authority as a bridge row's source endpoint, and
nothing else. Any further `logic:` → peer reference needs its own registration or, more usually,
belongs in the peer that owns the term.

## The ordered law-spine

The following order is a **local classification** of permissible claims.
[Profunctor Optics, §2](https://arxiv.org/pdf/1703.10857)<!-- cite:logic-correspondence-optics -->
motivates distinctions between forms of access. It does not establish a
total order on invertibility. In particular, a non-injective `get` can occur
in a well-behaved lens if `put` uses the prior source.

| Rung | Categorical structure | Laws claimable | Reading |
|---|---|---|---|
| **Isomorphism** | iso (`get∘put = id`, `put∘get = id`) | full round-trip both directions | conf-1.0 equivalence |
| **Section / retraction** | split mono with a left inverse on the admitted image | recover the source from the augmented view and the declared initial state | **perfect subsumption** on that domain |
| **Well-behaved lens** | asymmetric lens | GetPut + PutGet (PutPut optional) | structured→flat downcast with sound update |
| **Lossy lens** | lens, non-injective `get` | one direction faithful; inverse needs witness/claim/defaults | most schema.org/FOAF downcasts |
| **Prism** | partial map `S → V + S` on a sum/optional | match/build on the in-focus variant only | applies on one variant, passes through otherwise |
| **Affine correspondence** | co-projection onto a shared component | laws on the shared component only | "similar but not quite"; vague-determinacy targets |
| **Bridge view** | commitment-shifting comorphism | *no* satisfaction-preservation claim | BFO / DOLCE / SUMO / YAMATO / Cyc (CycL) |

The two partial-alignment rungs are distinct: a **prism** focuses an optional/sum variant (match-or-pass-through), an **affine correspondence** focuses a sub-structure source and view share. Both sit below the lossy lens and above the bridge view.

Two cross-cutting qualifiers:

- `logic:morphismKind` distinguishes `logic:InstitutionMorphism` from
  `logic:CommitmentShiftingBridge`. Record any satisfaction-preservation
  claim for a specified source and target theory. A bridge cannot authorize
  `owl:equivalentClass` merely because two labels match. See the
  [foundation catalog](LOGIC-BRIDGES.md) for individual judgments.
- **`mnemomorphic? ∈ {yes, no}`** records whether the forward leg retains a source witness.
  The declared rung stays fixed. Recovery evidence must exercise the witness.

**Context order as a bridge example.** Suppose a mapping takes two comparable
external contexts to two standpoints and preserves the order of generality.
That establishes monotonicity on that pair. To claim a lattice map, establish
the existence of the relevant meets and joins and show they are preserved.
To claim truth preservation, also compare satisfaction of the relevant
sentences in the related models. The [OpenCyc rows](LOGIC-BRIDGES.md)
carry only the judgments stated for the named endpoints.

Composition can only weaken the rung, never strengthen it (§ Composition).

## Mnemomorphism

An augmented forward map `get⁺(s) = (get(s), w(s))` carries a witness `w(s)` in a
complement space `W`. For each `v ∈ V`, the witness must distinguish any two
different sources in the fiber `{s ∈ S | get(s) = v}`. The image of `get` lies
in `V`, so subtracting it from `S` cannot define the missing information.
The correspondence is **mnemomorphic** when its actual reconstruction satisfies
`put(get⁺(s), s₀) = s` under the declared initial-state policy. This makes
`get⁺` a bijection onto its image. Surjectivity onto all admitted views
requires independent evidence.

For example, take `get(x, y) = x` and `put(v, (x, y)) = (v, y)`. All three
update laws hold. From a fixed initial pair `(x₀, y₀)`, recovery yields
`(x, y₀)`, which loses `y` whenever `y ≠ y₀`. Carrying `w(x, y) = y` and
restoring that coordinate in the augmented put recovers each original pair.

**Reverse evaluation.** Solving `get(s) = v` can produce a candidate
preimage. In the pair example every `(v, y)` is a candidate. Only an update
that retains the old `y` satisfies GetPut on all admitted pairs. When there
is no prior state, a direct test of the declared recovery policy must show
how the missing coordinate is supplied. Record the law, the domain and the
outcome separately.

### Genuine recovery cases

`logic:RecoveryCase` is the executable evidence for source recovery.  A correspondence links zero or
more cases through `logic:recoveryCase`; each case owns exactly one `logic:recoveryTransform`, an
ordered `∀(source → view)` formula.  The native executor supports the positive-conjunctive binary
RDF-atom fragment: it deterministically instantiates every variable in the complete declared source
pattern, constructs the view, runs the candidate inverse, and compares the recovered RDF atom set to
the source.  Every attached case is conjunctive evidence: all must recover; the first missing or
fabricated atom yields `ObligationViolated` with a deterministic countermodel.

That formula does not replace the correspondence legs.  For every attached case the executor
resolves the actual `logic:getLeg` and `logic:putLeg` transaction bodies, executes their normalized
`logic:LegPath` relations on the same complete source seed, requires the relations to agree under
inversion, and requires every variable-bound endpoint selected by the executable get to survive in
the formula-constructed view.  Constants and predicates may change under the declared transform;
variable bindings may not silently disappear.  A missing, malformed, empty, or unrelated leg body
therefore violates the obligation even when the unchanged recovery formula can invert itself.  The
formula and the resolved bodies are one cross-checked proof object; neither is an independent semantic
source.

Recovery formulas and resolved path bodies lower directly to PurRDF's typed query
algebra. Native algebra admission still applies before execution; constructing
algebra does not waive IRI, variable, path or registry checks. The resolved legs
are prepared once for all cases of a correspondence, while each case executes
against its own immutable source and retains its own countermodel. Atomic path
recovery uses the same typed admission. SPARQL text is an explicit input or output
surface, not transport between these compiler and execution steps.

Compilation derives the correspondence program once and passes that exact program
to native law execution. Gates and returned projection artifacts retain its
executed verdicts, so grading an additional composition does not repeat put
derivation or law execution. Program handle identities bind the complete canonical
correspondence payload, including selected legs, standpoint, determinacy,
mnemomorphic claims and each law's verdict and evidence class. Length-framed
caveats and collection boundaries prevent prose from impersonating identity
structure. Cache hydration must reject a typed payload whose semantic identity
differs from the program re-derived from its backing graph.

The production up-projection program likewise admits fact and claim legs as native
query algebra once per mapping inventory. Its reified-claim layout is shared with
the exported put-query template: mapping evidence, confidence and the distinction
between a claim and an asserted relation have one definition across both surfaces.
Independent inputs share prepared plans while retaining separate execution state
and per-query namespaces for newly created claim cells.

The executor's synthetic view and seed IRIs live only under
`https://blackcatinformatics.ca/logic/recovery#` and
`https://blackcatinformatics.ca/logic/recovery-seed/`.  Authored formulas and leg predicates in
those exact execution namespaces fail closed before seed construction; neighboring canonical
`logic:recovery*` vocabulary remains ordinary usable RDF vocabulary.

A recovery case is deliberately **neutral**.  Strong correspondences carry cases that discharge;
lossy correspondences may carry a refuting case, so changing only the rung or the
`logic:mnemomorphic` boolean cannot manufacture a proof.  The `gmeow:WritingSystem → lang:Script`
case, for example, includes `gmeow:writingSystemType` and `gmeow:textDirection` in the source while
the view omits them, and therefore reds if promoted to section/retraction.

This is a bounded query-class discharge, not a theorem over every possible RDF graph.  The authored
source pattern states the scope and must contain the distinctions on which injectivity depends;
`logic:DischargeBoundedCorpus` records that honesty boundary.  An atomic one-triple path has a
complete synthesized case.  A composite path has hidden intermediate structure and therefore stays
`ObligationUnknown` without an authored complete case — `put = get.invert()` is only candidate
construction, never evidence.

At the **process layer** the in-band witness is realized by a pair of back-references an executed
occurrence carries: `logic:instantiatesSchema` (occurrence → `logic:ActionSchema`, the reusable type)
and `logic:instantiatesPlan` (occurrence → the `logic:Plan` it was executed under, the whole planned
skeleton). Together they are the in-band complement that lets a plan↔execution-record correspondence's
`put` leg recover the planned portion of a run rather than synthesize a plausible plan — the openEHR
Instruction-State-Machine linkage (Instruction → Activity → Action) made canonical. Where the witness
is present the planned portion round-trips; the off-plan reality is an honest loss-ledger entry, never
a failure.

## Independent law domains and evidence

The [original asymmetric lens laws, §3](https://www.cis.upenn.edu/~bcpierce/papers/lenses-toplas-final.pdf)<!-- cite:logic-correspondence-lens -->
distinguish GetPut and PutGet from the optional PutPut law. GMEOW tests
each separately and adds a recovery obligation. Let `s` be an admitted
rich source, `v`, `v₁` and `v₂` independently admitted views, and `s₀`
the explicitly selected initial source for recovery.

| Law | Executed equality | Required input domain |
| --- | --- | --- |
| GetPut | `put(get(s), s) = s` | admitted sources, including nonempty prior state |
| PutGet | `get(put(v, s)) = v` | admitted edited views paired with admitted prior sources |
| PutPut | `put(v₂, put(v₁, s)) = put(v₂, s)` | independently selected successive edits and prior sources |
| SectionLaw | `put(get⁺(s), s₀) = s` | augmented forward views with their required recovery witnesses and declared initial-state policy |

An augmented view includes its load-bearing complement. Every equality compares
the complete declared carrier: graph scope, RDF 1.2 terms, standpoint, provenance,
complements and loss evidence. A missing or corrupt selected complement fails
admission; a `mnemomorphic` flag does not substitute for the witness. Each verdict
binds the exact correspondence, theories, legs, context/caveats, inputs,
`ReasoningContract` and discharge condition.

Checking `get(put(get(s), s₀)) = get(s)` on source-generated views establishes
only that forward-image domain. It does not establish PutGet on independently
edited views, GetPut with prior state, or PutPut. Synthetic recovery cases and
bounded corpora retain `DischargeBoundedCorpus` with their exact coverage.
Unrestricted rewrites require a checked certified-fragment derivation whose
applicability premises hold at the use site. Sample agreement alone cannot
provide that authority.

Synthetic branch-domain admission is also bounded: at most 4,096 distributed
branches, 65,536 pattern occurrences and 128 nested algebra edges. The shared
native query is prepared before law execution; distribution checks its projected
branch and pattern counts before allocating their Cartesian product. The combined
case adds one seed and repeats the admitted pattern inventory once. Malformed or
non-carrier queries and excessive expansion fail admission, rather than yielding
an empty or truncated domain. These limits bound GMEOW's recovery-case synthesis;
they are distinct from the native query runtime's execution budget.

### Native atomic focus and complement execution

An atomic property lens selects ordinary assertions of one source predicate and
renames it to a view predicate, optionally reversing endpoints. Its update is
`put(v, s) = residual(s) ∪ inverseFocus(v)`. The residual retains all assertions
outside the selected focus, statement reifier bindings, annotations, graph
declarations and native source sidecars. Quoted historical statements remain
statements about their original values; updating a magnitude does not rewrite
its earlier provenance record. This primitive does not own edits to metadata.
Acquisition requires native statement classification: a flat wire carrier with
unfolded reifier declarations must cross its import boundary first. Otherwise
table-dependent focus selection could mistake statement annotations for ordinary
assertions. The lens refuses that ambiguity rather than silently normalizing or
reinterpreting the selected source.

The operation has a fixed graph catalogue, including empty named graphs. An
independently edited view must remain within that catalogue and the selected
predicate. A new assertion cannot silently become an annotation of a residual
reifier. Such edits fail admission. Inputs to the native shared-scope update
entry point already share an explicit blank-node identity authority; parsing an
independent document does not establish that authority.

The augmented view carries its required residual as an immutable native handle.
The explicit `EmptyWithComplement` initial-state policy reconstructs the rich
source from that residual and the inverse focus. The residual is a suppression
view over the original native dataset; subsequent edits share it and retain only
the current focus. No complete source is serialized or materialized by get/put.
Complete-carrier materialization used by a bounded law comparison is a separate
evidence boundary. Persisting or exporting this augmented value must preserve
the complement; the projected RDF view alone is not a recovery artifact.

The native executor checks GetPut, PutGet, PutPut and SectionLaw separately.
For resolved atomic pairs, the synthetic domain includes a source assertion,
an independent prior and two edits. Recovery starts with the fixed graph
catalogue or the selected residual. Each execution uses the resolved candidate
put. A single formula case for an institution isomorphism also admits
independent edits when its universally bound subject occurs in one ordinary
atom per side, both atoms use the same predicate and fixed IRI objects, and
the resolved legs are the direct and inverse paths for that predicate. Its
focus consists of default-graph assertions with the selected object. Updates
preserve other values of the predicate, named-graph assertions and graph
declarations. The producer checks a separate prior and edit for this fragment.
Other formula cases supply the source-recovery domain alone. The producer
records these bounded observations in `generated/logic/correspondence-laws.json`.
No observation on this finite domain certifies unrestricted rewriting.

Native atomic composition executes get left to right and put right to left. Each
intermediate view predicate must match the next source predicate. This is an
admission check on the selected atomic carrier types, not a general theorem about
the correspondence wrapper's theories or quantitative axes. It composes executable
lenses, not `LegPath::Seq` relational paths: following a path through intermediate
nodes does not establish that those nodes can be recovered from its endpoints.
Every original stage retains its own inversion and native retention checks; two inversions
cannot erase a literal-subject refusal at the intermediate stage.

The first complement retains the rich source. Later complements retain only the
fixed graph catalogue: their inputs are typed, freshly projected atomic views,
whose ordinary assertions all belong to the next focus. Those intermediate
complements share one native graph catalogue. The augmented terminal view owns
the ordered complements and checks their exact stage programs and
retention policies at recovery. Discarding an intermediate view does not discard
its recovery information or retain its obsolete payload through a residual base.

On reverse execution, complete-focus reuse requires an operation-local witness:
the residual comes from the typed graph-catalogue boundary, has no ordinary,
reifier or annotation rows, and the native focus and graph catalogue belong to
the actual immutable publication. Only then can the preceding stage consume the
native focus directly instead of compacting the intermediate composite. Every
preceding stage still admits and executes its own put. This check proves the
specific carrier replacement against its complete input; its operational trace
is neither a sampled law discharge nor an unrestricted optimizer certificate.
Whole-carrier law comparisons remain a separate evidence boundary.

## The quantitative and contextual axes

A correspondence carries each axis **separately**, because they answer different questions and the
single `gmeow:confidence` of the old DSL destroys the distinctions:

- `logic:confidence` — the curator's epistemic confidence that the alignment is correct;
- `logic:evidenceStrength` — provenance-derived warrant (manual / lexical / structural / LLM);
- `logic:weight` — solver ranking, when competing correspondences exist for one source;
- `logic:probability` — only under a declared dependency model; most carry none;
- `logic:Determinacy` — whether the *target relationship* is ontically crisp or vague. "Similar but
  not quite" is `determinacy = vague` + `class = affine`, **not** low-confidence equivalence.

Admission to a selected typed representation must distinguish an absent field from
an unrecognized, malformed or conflicting present value. A scalar representation
cannot choose one of several authored values; admitting that multiplicity requires
an explicit contextual lowering that preserves every alternative. Enum values use
their canonical `logic:` identities. Malformed quantitative values cannot erase an
axis, and a malformed witness-retention flag cannot become false. Every declared
law, recovery, caveat and selected-program reference must be accounted for; filtering
an unreadable member out of the collection is not a legal lowering.

Quantitative coordinates retain the complete authored RDF literal, including its
numeric datatype and lexical form, through typed compilation, program identity,
canonical graph projection and cache ingress. Numerically equal literals are not
thereby the same authored RDF term. The native scalar profile admits finite RDF
integer, decimal, float and double values within the native datatype's supported
precision; confidence, evidence strength and probability additionally require
`[0, 1]`. Unsupported precision, a nonnumeric datatype or a conflicting scalar
fails admission. Range validation uses the declared numeric value, without first
rounding an exact decimal through `binary64`. SSSOM and EDOAL's `binary64` measures
are explicit lossy export boundaries whose loss records name the dropped RDF
identity; those export values never become canonical input coordinates.

Caveat ownership survives every typed program boundary. A correspondence's
identity includes its limitations; assembling a new program, deriving a put leg
or attaching law evidence cannot detach them. Named textual caveats preserve
their identity and every authored comment in the correspondence IR. Comments
form an unordered RDF set with no preferred language; their complete lexical
forms, datatypes, languages and base directions survive compilation, cache
transport and faithful projection. Numeric-looking comment text is never
coerced into a quantitative axis. Formula-valued caveats require
their own typed lowering and meta-level admission; retaining prose does not
discharge those obligations.

Every correspondence is **standpoint-indexed** (`gmeow:accordingTo`, the typed context algebra of
[`LOGIC-SEMANTICS.md`](LOGIC-SEMANTICS.md)). An unindexed correspondence holds in
`gmeow:unspecifiedStandpoint` — **unspecified, not universal** — which kills the silent-universality bug where
a curated alignment is applied where it was never validated.

## Composition and merge

Author a named `logic:CorrespondenceComposition` with exactly one
`logic:compositionFirst`, `logic:compositionSecond` and `logic:compositionResult`.
These reference correspondence individuals; acquisition executes first then
second, while updates execute second then first. Every selected declaration
enters the canonical IR, the program's content identity and the production
composition report. `logic:hasComposition` records membership in the projected
program. Malformed declarations retain their original source diagnostics and
fail production admission; a missing member cannot become an empty inspection.

The declaration gate requires explicit source and target endpoint references
on both members and the result. The middle references must match, and the result
must name the chain's outer endpoints. All three `gmeow:accordingTo` references
must match exactly, including absence: an unspecified standpoint does not grant
universal applicability. Cross-context composition requires an explicit context
transport judgment. These reference checks prove neither theory equivalence nor
execution or fusion. The original source selection retains its annotations and
provenance; the declaration's named identity remains visible in the gate report.

**Sequential composition.** State the execution order explicitly. If
`C₁ : A → B` executes first and `C₂ : B → C` second, the forward function
is `get₂ ∘ get₁`. The composite cannot claim a stronger rung than the checked
premises support. Keep each law's status and union the unsupported constructs.
Use the declared t-norm for confidence, the minimum for evidential strength,
and the declared additive policy for weight. A probability requires an
explicit cross-chain model. These are GMEOW composition rules. Each law is checked
with its exact domains and premises. A refuted premise blocks a compositional
certificate; its countermodel remains a premise witness and is not relabeled as
a countermodel of the final composite without executing that composite.

Quantitative execution selects named `logic:Formula` roots with
`logic:compositionAxisRule`. These references, and the composition-owned
`logic:confidenceIndependenceEvidence` and
`logic:probabilityIndependenceEvidence`, survive canonical IR and graph/cache
transport. Each rule branch binds that exact selection and the ordered
first/second/result records. The executor resolves the already-parsed source
Formula through the original immutable frontend publication; it does not
reparse a rule language or recover authority from a report.

Axis rule bodies use a positive, composition-local input fragment: the three
member references, selected rule references, independence assumptions, four
member coordinates, evidence scales, probability models and evidence sources.
Explicit member bindings admit both aliases and constants. These facts come
from the typed composition and correspondence records; an unrelated record
cannot become available merely because another composition shares its batch.
An unsupported predicate or foreign subject fails admission, even when no
result value is claimed. It must not be interpreted as a missing premise.

A body may read a `composedConfidence`, `composedEvidenceStrength`,
`composedWeight` or `composedProbability` value on that same composition only
when the selected native rules include a producer for that coordinate. Native
derivations supply these values; authored observations never seed them. Rule
selection order does not determine availability. Missing admitted premises can
still yield `not-evaluated` for an unclaimed value, subject to the completion
and claim checks below.

The canonical policies are `composeConfidenceProduct` (requiring the explicit
confidence independence assumption), `composeConfidenceMinimum`,
`composeConfidenceLukasiewicz`, `composeEvidenceMinimum`, `composeWeightAdd`,
and `composeIndependentProbability`. There is no implicit product selection.
Evidence minimum requires all three correspondences to name the same
`logic:evidenceScale`. Probability product requires all three to name
`logic:IndependentCorrespondenceProbabilities` through
`logic:crossChainProbabilityModel`, together with the composition's probability
independence evidence. This is distinct from the existing fact-level
`logic:FullIndependence` model. Other dependency models require their own
explicit source rules; naming an arbitrary model cannot imply multiplication.
An assumption reference records what the curator assumed for these exact
operands and standpoint; it is not a proof of independence.

`logic:evidenceSource` retains the full qualitative justification identity.
The mapping frontend never invents numerical warrant bands from SEMAPV terms
or their local names. An authored score and its warrant scale are separate
claims. In the [rationale](correspondence/rationale.md), `manualSemanticReview`
identifies a kind of evidence. It supplies no numerical `evidenceStrength`. Observation provenance
in the worked examples must likewise remain qualitative unless an explicit
numerical interpretation is authored.

Native rules emit composition-owned `composedConfidence`,
`composedEvidenceStrength`, `composedWeight` and `composedProbability`.
These observations remain separate from the independently authored result
correspondence. Present result claims must agree numerically with a derived
value; absent prerequisites, conflicting outputs or incomplete execution
cannot validate a claimed value. With no claimed output, missing premises are
reported as `not-evaluated`, and an unselected axis as `not-selected`.
Numerical agreement preserves the original literal identity in the source;
it never rewrites that literal into the computed representation.

The selected numeric datatype retains its precision, rounding and definedness
boundaries. A mathematical t-norm name does not establish reassociation of
finite machine arithmetic: floating-point operations and bounded decimal
intermediates need not be associative. Certified fusion must establish both
value preservation and definedness for the admitted input profile and original
rule order. Bounded example agreement cannot supply that proof.

The native executor groups compatible selections within a standpoint, reuses
bounded formula and prepared-program analyses, and seeds typed values directly
into the native store. It retains the exact source roots, assumptions and
native derivations. A user-authored policy remains a conditional calculation:
executing it does not prove it is a t-norm, a calibrated dependency model or an
unrestricted rewrite law. Neither this result nor agreement on the worked
cases certifies optic fusion. Structural and per-law admission still apply.

The declaration gate therefore checks each claimed law against that same law's
declarations and executed evidence on both premises. A successful GetPut cannot
substitute for missing SectionLaw evidence, and an unrelated unknown SectionLaw
cannot erase supported GetPut evidence. Its aggregate status is a summary of
premise bounds, not a verdict on the final composite. Likewise, the weakest
member's declared rung supplies only a necessary weakening bound; it does not
compute a resulting optic type, approximation polarity or quantitative axis.
Those judgments remain owned by canonical composition rules and typed admission.

**Merge (the colimit/pushout direction)** — combining incoming data from several sources into GMEOW
simultaneously is a **colimit/pushout in the category of theories**, gluing along the shared GMEOW apex
without collapsing distinct, possibly contested, contexts. A pushout that would force `owl:sameAs`-style
collapse of standpoint-indexed claims is ill-formed (Principles 5/9): the merge is a colimit in a
category whose objects carry standpoint indices, so contested claims coexist.

The executable merge category is **finite standpoint-indexed theory
presentations**, with an explicit shared apex and two typed embeddings. Merge
forms the disjoint union and identifies only the corresponding images of apex
symbols at their declared indices. It transports every signed axiom, caveat,
provenance record, complement and loss record. Opposing claims remain distinct,
including when they share a standpoint. A context mismatch cannot be repaired
by silently declaring contexts equal.

The result carries both injections and evidence that the square commutes. Given
a compatible pair of presentation maps into another admitted presentation, its
factorization must agree on the shared apex and be unique on the transported
generators. This is a checkable universal property in the declared presentation
category; it does not claim decidable equivalence or complete inference for
arbitrary first-order theories. Those reasoning boundaries stay explicit in the
selected contract.

The native presentation API makes this category explicit. An object carries a
finite typed signature and **closed canonical `Formula` sentences**, each with
an axiom-or-caveat kind, an independent positive-or-negative support sign, and
an immutable evidence publication. Generator positions belong to that exact
presentation; source names are co-equal historical metadata. Equal names alone
never identify two generators. Each context fixes world, standpoint, time, path,
module and modality; declared empty contexts also survive transport. The entire
selected reasoning contract is retained unchanged.

A presentation map is total on generators, preserves their exact roles and
context, retains every source name, and sends every decorated signed sentence to
a target sentence modulo the shared IR's alpha and connective normalization.
It does not discharge a sentence by entailment. Evidence identity is the exact
immutable native publication, including original provenance, complement and
loss information; separate evidence records cannot be replaced by equal labels
or equal serialized bytes. Historical evidence is interpreted together with the
explicit symbol bindings, rather than rewritten as if it originated downstream.
General maps may identify generators, while the merge span and injections must
be injective. These choices define the executable presentation category rather
than implying decidability for arbitrary theories or every Common Logic surface.

`CheckedPushout` independently checks the supplied square: the injections must
cover every output generator, intersect exactly on the apex images, preserve
exactly the union of source names and contexts, and carry exactly the transported
signed sentences and evidence. This excludes commuting quotients with extra
identifications and commuting extensions with extra axioms. For any admitted
cocone agreeing on the apex, the induced map is checked on both injections;
their joint coverage proves uniqueness on every output generator. This argument
is structural, independent of the size or success of a test corpus.

Sentence analysis is shared with its native formula body, and transport updates
only symbol bindings. Canonical comparison uses the existing IR normalization
under those bindings without constructing a translated formula or reparsing RDF.
Provenance and complements retain their native dataset handles. Deterministic
admission limits refuse excess work rather than truncating a result. The checked
square is an invocation-local witness tied to the exact immutable publications
and native engine descriptor; it is not a serialized rewrite certificate or a
claim that the selected reasoning contract has been executed. Canonical-source
admission and production scheduling must establish their own corresponding
execution judgments before consuming this operation as an optimization.

### Authored finite presentation merges

The source-aware compiler retains the selected `logic:presentationFormula` roots
with their exact source bindings. They remain owned sentences, including when
their support is negative; they do not become global axioms. Native source merge
execution consumes this same immutable compilation and its original document
occurrences. It neither reparses the source nor reconstructs those formulas.

The compiler stores the complete presentation declaration catalog in typed IR:
named contracts, contexts, signatures, signed sentences, evidence, presentations,
maps and selected merges. Standalone declarations remain in this catalog even
when no merge is selected. Formula bodies are shared with their original compiler
owners. Structural declaration fields do not also enter the flat axiom list.
A malformed declaration is an explicit refused IR value, including its original
source roots; caching or exporting it cannot turn refusal into an empty success.

Canonical RDF 1.2, CLIF, CGIF and XCL retain these declarations and their original
named references. The Common Logic metadata writers consume native RDF directly;
XCL serializes its required terminal N-Triples payload once. These projections
carry declarations, not native execution witnesses. OWL, gUFO, Datalog and N3
disclose the presentation and merge operations they cannot express.

Historical blank-node names and evidence origins require both their native label
and source scope. Terminal RDF carries these values in a `ScopedBlankReference`
with `sourceBlankLabel` and `sourceBlankScope`; source lowering reconstructs the
same native resource value. A reference is metadata, so relabeling its anonymous
transport node does not change the historical identity it describes. Direct
native blank resources remain valid authored input. Neither spelling establishes
provenance authority or equates generators: execution still binds the exact
immutable source publication independently. Anonymous transport bindings use
fresh labels disjoint from the emitted dataset and cannot collide with authored
record IRIs.

The source grammar uses named records in the default source graph. A declared
`logic:PresentationMerge`, or a member required by `logic:hasPresentationMerge`,
selects an operation. Missing or mistyped records, ambiguous singleton fields,
and presentation declarations in another graph are explicit failures. Graph
placement is not interpreted as a world or standpoint. Evidence may contain
arbitrary native named graphs and RDF 1.2 metadata, retained in its source owner.

| Record | Required content |
|---|---|
| `PresentationMerge` | `mergeLeft` and `mergeRight`, naming the two embedding maps |
| `PresentationMap` | `mapSource`, `mapTarget`, and one `generatorBinding` per source generator, with `bindingSource` and `bindingTarget` |
| `FinitePresentation` | `presentationContract`, plus explicit `presentationContext`, `presentationSymbol` and `presentationSentence` memberships; any membership set may be empty |
| `PresentationContext` | Named `presentationWorld` and exact untagged `xsd:string` or `xsd:token` code for `presentationModality`; named standpoint, time, path and module coordinates use their corresponding `presentation*` properties when specified |
| `PresentationSymbol` | `symbolContext`, native resource `symbolName` values, and its complete roles: true individual/variadic selectors or fixed relation/function arities |
| `PresentationSentence` | `presentationFormula`, `sentenceContext`, `sentenceSign`, `sentenceKind`, `sentenceEvidence`, and total `sentenceBinding` records with `bindingName` and `bindingSymbol` |
| `PresentationEvidence` | Native `evidenceOrigin`, explicit co-holding `preservationKind` values, and every `unsupportedConstruct` on its existing string-literal surface |

`PositiveSupport` and `NegativeSupport` are independent of `PresentationAxiom`
and `PresentationCaveat`. A source binding translates named Formula symbols,
never literal datatypes or lexical evidence. Fixed relation arities are
nonnegative, fixed function arities are positive, and a nullary function uses
the individual role. A selected boolean role must be true. Temporal coordinates
name resources whose descriptions remain in the original source publication.

The finite presentation index is explicit: no scope is inherited from a map,
binding, sentence or enclosing formula. Additional execution annotations
(`logic:standpoint`, `accordingTo`, `world`, `time`, `path`, `modality`,
`confidence`, `inModule`, `imports`, or `gmeow:accordingTo`) on these selected
records require a contextual lowering and are refused by this admission boundary.
That rule covers nested formula and term-carrier syntax through the shared source
ownership graph. Sorted variables similarly require a sort-preserving lowering;
retaining their original RDF is not a proof that an unsorted sentence preserves
their meaning. Modal source constructors require a lowering bound to the selected
presentation world; a default-world standard translation does not satisfy it.
These refusals do not apply to evidence metadata, whose scope is retained as
evidence rather than interpreted as the sentence's execution index. Named graphs
outside the selected source grammar are never silently unioned into that index.
Scope attached through RDF 1.2 reification of an asserted syntax statement is
also part of admission, including metadata on metadata. A provenance-only
reifier remains evidence; a standpoint annotation on the selected statement
cannot escape admission merely by using a reifier. Unasserted quotations and
reification in another graph do not import scope into the selected source graph.

The same named evidence record shares one immutable native publication across
all selected presentations. Distinct evidence records stay distinct even if
their origin labels agree. Both provenance and complement retain the complete
compiler source owner, including its original-to-canonical term correspondence;
they are not fabricated by projecting the sentence's visible atoms. The selected
contract must have a successful original compiler owner without unresolved
extraction diagnostics. Registry and syntax limits refuse excess work without
publishing a partial merge set.

The production compile stage executes selected source merges and emits
`generated/logic/presentation-merges.json`. This terminal report stores each
original formula and evidence definition once, explicit injection maps, every
result context and generator, and each transported signed sentence's bindings.
Its source document receipts travel with the producer's authenticated source
dependency. The report cannot be hydrated into an optimization certificate:
native witnesses remain tied to the exact source publication and engine, and
any downstream optimization still requires its complete execution judgment.

## A unifying lattice-graded reading

The [class of a correspondence](#the-ordered-law-spine), its
[quantitative axes](#the-quantitative-and-contextual-axes) and a
[GMN security label](../../lang/design/LANG-GMN.md) can all be tracked
through a composition. Their combination rules differ. A confidence t-norm
on the unit interval can only decrease or retain each operand. An additive
weight can increase, and a disclosure restriction may have to become stricter.

A common representation needs an order and a combination operation for each
coordinate. The existence of an order alone does not establish a lattice,
and an order-preserving map need not preserve a join. Any additional law
requires explicit premises and a check on the declared domain.

## Preservation is the lens-law framework (reuse, do not reinvent)

Let `C` be the set of canonical answers visible to an agreed query class
and `P` the projected answers interpreted in that same space. These
relationships concern the answers, independently of the concrete data
needed for reconstruction.

| Claim | Required comparison |
|---|---|
| `logic:SoundUnderApproximation` | `P ⊆ C`, so a missing answer is possible |
| `logic:CompleteOverApproximation` | `C ⊆ P`, so a spurious answer is possible |
| Both inclusions on the same domain | `C = P` for the selected observations |
| Source recovery | `put(get⁺(s), s₀) = s` for every admitted source under the declared equivalence |
| [Update laws](#independent-law-domains-and-evidence) | Separate comparisons for original, edited and successively edited views |

Two distinct records might have the same magnitude, so an exact magnitude
query result leaves source recovery open. One successful round trip
establishes agreement on that input. To generalize, provide either an
exhaustive comparison on a finite domain or a proof.

`logic:LawClaim` records a verdict and its conditions. Reject a lowering that
upgrades a caveated overlap to exact equivalence or a commitment-shifting
bridge to an institution morphism. Sharing an input correspondence does not
remove the need to check each target's output.

## The lowerings (target dialects)

The following table describes design targets. Check the [realized
operations](../docs.md#correspondence-calculus) and the preservation judgment
of the selected cell before relying on a view.

| Target | Lowers from | Typical preservation |
|---|---|---|
| SSSOM | the meta-formula's 1:1 lattice band | exact for `equiv`; else under-approx; drops caveat/laws/legs |
| EDOAL | the `get` leg + relation lattice + measure | under-approx; drops SOL caveats, the `put` leg, world/standpoint scope |
| FnO | transform functions referenced by `get` | exact for signatures; validation-only for entailment |
| SPARQL CONSTRUCT | `get` compiled to the closed algebra | the faithful executable down-projection; profile losses explicit |
| up-lift | the admitted `put` leg | updates use the prior source, recovery needs its own evidence, and missing witnesses remain unsupported |
| OWL alignment axioms | the relation, DL-expressible band | under-approx; `unsupported` for caveated overlaps and bridges |
| OAEI / Alignment-API XML | the correspondence set | compare the selected `align:measure` with the source quantity, including its scale |
| [GMN](../../lang/design/LANG-GMN.md) | GMN-0 normal form and a pinned codebook | test the alias inverse on the admitted image and require every linked annotation needed for recovery |

Every lowering is a **legalization** (see [`LOGIC-IR.md`](LOGIC-IR.md) § IR commitments): a total
function into `⟨ legal output ⊕ flagged residue ⟩`; the loss ledger is the residue set.

## The IR commitments

Three commitments are recorded in [`LOGIC-IR.md`](LOGIC-IR.md) and are load-bearing for this calculus:

1. **Lowering is legalization** (`logic:ConversionTarget`) — the target names the legal IR or
   dialect, and partial conversion leaves an illegal construct in place, flagged: the "unsupported
   carried and flagged, never dropped" rule. This is distinct from `logic:ProjectionTarget`, which
   requests an output presentation without defining the legality domain or changing entailments.
2. **Every annotation is typed `logic:loadBearing` or droppable** — a display hint is droppable; the
   in-band complement and the axes are load-bearing (`put` needs them for `u∘d = id`). *Without this
   bit the section/retraction rung cannot be verified*, so it is in the node type from the start.
3. **The `logic:RelationalCore` dialect** — the logical↔physical lowering waist between `logic:` and the
   native execution engine; every execution strategy targets it.

## Execution

The [reasoning contract](LOGIC-CONTRACT.md) selects the execution policy.
The [runtime](LOGIC-RUNTIME.md) can evaluate a forward leg as a join plan.
An update may need prior state, additional rules or a witness. A law check
runs the operations in the order required by that law and compares the
declared observations. A content digest can identify an exact result only
under its declared canonicalization and digest domain.

Static legs and shared type, effect, termination, signature and closure analyses
are prepared once for their exact identities. Native datasets and typed results
cross execution boundaries directly. Text serialization belongs at selected
input/output boundaries. Bounded caches may reuse exact immutable inputs;
statistics fingerprints may rank plans but cannot identify cached answers.

Identity elimination, reassociation, common-subexpression reuse, pushdown,
cancellation and fusion each require a checked fragment/effect/contract
certificate. Physical fusion preserves every logical stage contract, required
check, provenance edge, complement and loss obligation. Template-created blank
nodes retain their allocation scope across transformations. If bounded optimizer
search yields no certified improvement, execution uses the original admitted
program. Search limits cannot suppress an output or waive an obligation.

The native pure-read planner computes a bounded equivalence class for each
endpoint-set path. It checks associativity, converse distribution, duplicate
alternative elimination and single-predicate projection within their declared
domains. A fused join retains the source, middle witness and target. Certificate
replay checks each transformation against the original logical stages and
their shared reasoning contract before the prepared query runs. The execution
receipt binds the selected certificate to the actual input.

[Role projection](./LOGIC-AGENTIC-MODALITY.md#finite-role-projection) uses
this join to recover protocol, message and role witnesses. The role checker
also verifies causal visibility, authority and the observed prefix. The
catalog's selected role correspondence carries its scoped judgment as
`logic:roleProjectionEvidence` in `graph/correspondence-laws`. This record
includes the input and law identities, physical plan, hidden messages and
observed commitment positions. It grants no recovery or update law.

## Conformance

A new **Correspondence** conformance category ([`LOGIC-CONFORMANCE.md`](LOGIC-CONFORMANCE.md))
generalizes the Common-Logic round-trip gate, with five decisive gates: the **Law gate** (a
correspondence may not claim a law it fails), the **Overclaim gate** (a bridge view cannot emit
equivalence; a claimed rung must be satisfiable by the lowered legs), the **Round-trip gate** (iso and
section/retraction execute complete recovery cases and reproduce the declared source atom set), the
**Mnemomorphism gate** (a recoverability claim must actually recover the source), and the
**Composition gate** (composing may only preserve or weaken claims).

## openEHR data and process boundaries

The [blood-pressure profile](correspondence/usecase_openehr_bloodpressure.md)
projects two `DV_QUANTITY` magnitudes into a supplied RM composition under the
pinned Blutdruck template. Recovery requires the selected embedded or
hash-bound sidecar complement. Updates require the original witnessed view
and matching prior RDF source. Native path, unit and interval checks have
narrower scope than external RM and template validation. Each external
observation applies only to the tested composition, template and validator.

The [process case](correspondence/usecase_openehr_taskplan_rchops21.md)
connects [openEHR Task Planning, §§4.6 and 8](https://specifications.openehr.org/releases/PROC/latest/task_planning.html)<!-- cite:logic-correspondence-openehr -->
to `logic:Plan` by reference. The authored plan and recorded occurrences remain
distinct. The YAMATO refinements in
[foundational bridging](LOGIC-BRIDGES.md) distinguish
persistent qualities, open actions, closed events, causal parts and temporal
parts. An ISM plan/schema link is a recovery witness only when its
complete referenced content is available under an authenticated identity; missing
or corrupt selected witnesses fail admission. Fixture agreement, by-reference
mapping rows and interval-lowering tests do not establish general store
replacement or authorize unrestricted composition/fusion.

## Constitutional alignment

One canonical source; every surface a generated projection carrying an honest preservation judgment
(Principle 4). Maximal bridging by reference, never `owl:sameAs` collapse (Principle 5). The logic —
now including alignment — is canonical; SSSOM/EDOAL/FnO/SPARQL/OWL-alignment are lossy projections
(Principle 17). The correspondence calculus is the third consolidation under this doctrine, peer to the
process model and the typed compositional meta-semantics, all sharing the native execution engine.
