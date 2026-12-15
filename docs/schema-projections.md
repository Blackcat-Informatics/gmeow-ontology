<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Schema projections from one compilation

JSON Schema, OpenAPI, LinkML, TypeScript, GraphQL and Pydantic share one native
PurRDF compilation. Run `make check-sync SYNC_MODE=update` to update the artifacts.
CI checks drift with `make check-sync` using the authenticated producer.

GMEOW's canonical **logic:** ontology projects an OWL 2 DL view and **SHACL** shapes
*derived* from the EL-safe cardinality/class/datatype/node-kind/value-set axioms
authored in each slice's `module.ttl` (never hand-authored — see
[`docs/MIGRATING-SHAPES-TO-LOGIC.md`](./MIGRATING-SHAPES-TO-LOGIC.md)). SHACL is a
*constraint* language that validates the well-formedness of instance data, and
because every developer schema surface below is compiled from that SAME SHACL shape
union, every one of them is a **closed-world structural** contract: `required`,
`enum`, `pattern`, cardinality, and ranges are all real, not stubs.

This document inventories all six generated artifacts and exactly what each one's
own target-language emitter loses (and why) once it renders the shared compiled
schema.

---

## 1. The shared compiled schema

The [JSON Schema stage](../crates/pipeline/src/stages/json_schema.rs) owns the
[compilation](../crates/pipeline/src/stages/schema_compile.rs). It combines the
authored SHACL files with the current run's generated shapes and OWL 2 DL
projection. PurRDF emits JSON Schema draft 2020-12 and OpenAPI 3.1.
GMEOW adds the ontology's open value vocabularies as enum definitions in the
JSON Schema. The live validator keeps those vocabularies open.

The schema compiler resolves domains and ranges of projected properties
from the authored modules, including signatures expressed in RDFS. A union
remains a single expression. Properties with no domain or a universal domain
admit every eligible class unless another constraint applies.
The OWL compiler gives anonymous
restrictions, class expressions, enumerations, data ranges and covering unions
content-addressed identifiers. Within the schema input only, these identifiers
use a private namespace outside the vocabulary prefixes. This preserves the
axioms and shared references without creating a public record type for each
anonymous expression. The published OWL graph keeps its original identifiers.

The stage publishes both documents and records compilation losses in the
diagnostics graph. It also publishes `pipeline/schema-classes.json` for internal
use. This artifact lists active class targets and synthesized open classes
separately so Pydantic can enforce their documentation rules without retaining
the property-by-class coverage report.

The [developer schema stage](../crates/pipeline/src/stages/schemas.rs) renders
TypeScript and GraphQL from the enriched definitions and adjusts property names
only for LinkML. The [Pydantic stage](../crates/pipeline/src/stages/pydantic.rs)
joins those same definitions and class identities with the current term manifest,
constraint catalog and documentation. Neither stage reads the generated schema
files from disk. The three stages share the serialization buffer resource to
keep their peak allocations from overlapping.

### JSON Schema construct → representation

| SHACL construct | Representation |
|-----------------|-----------------|
| `sh:minCount ≥ 1` | `required` (the property is actually mandatory) |
| `sh:minCount` / `sh:maxCount` | `minItems` / `maxItems` (or a single value for `maxCount 1`) |
| `sh:in` | `enum` |
| `sh:pattern` | `pattern` |
| `sh:minInclusive` / `sh:maxInclusive` / `sh:minExclusive` / `sh:maxExclusive` | numeric `minimum` / `maximum` / `exclusiveMinimum` / `exclusiveMaximum` |
| `sh:closed` | `additionalProperties: false` |
| `sh:datatype` / `sh:nodeKind` | typed-literal / node-reference value schemas |

These schemas **actually validate instance data**. They drive `gmeow validate --schema`
and IDE autocomplete for the YAML-LD-star surface.

`gmeow validate` dispatches by file type: RDF serializations
(`.nq`/`.trig`/`.ttl`/`.nt`/`.rdf`/`.jsonld`) run repo-free SHACL + OntoUML
conformance against the bundled shapes, while `.json`/`.yaml` run JSON-Schema
instance validation. Passing `--schema` forces the JSON-Schema path for any
input — so a JSON-LD instance is checked against this schema with
`gmeow validate --schema … instance.jsonld`, whereas a bare `instance.jsonld`
is validated as an RDF graph.

### The `@type`-discriminated envelope

The JSON Schema validates a JSON-LD `@graph` of instance nodes against a single
`$defs/Node` envelope. `Node` discriminates on `@type`: an `allOf` of conditionals reads
*if `@type` includes `gmeow:<Class>` (as a bare string or inside an array), then the node MUST
satisfy `#/$defs/<Class>`*. So a node is validated against the class def(s) named in its own
`@type`, and **an instance missing a property required by its class is REJECTED** (closed-world
enforcement). Nodes typed only by unmodeled classes fall through permissively.

### What is lost at compile time (and why)

This is a **lossy** projection (CONSTITUTION Principle 17 / the loss ledger). Every
loss below is dropped ONCE, at this shared compile step, so it is never re-lost
independently by each of the six downstream renderers. `purrdf::shapes::json_schema::compile`
records each drop as a `LossRecord` and annotates the affected schema with a `$comment`:

* **`sh:sparql` (SHACL-AF) constraints** have no JSON Schema equivalent and are **DROPPED**.
  A JSON Schema cannot run a SPARQL query, so these node- and property-level constraints are
  omitted (and logged). This is the analogue of the ShEx/SPARQL loss: structural well-formedness
  is preserved, but arbitrary SPARQL-expressed business rules are not.
* **External (non-gmeow) class references** degrade to a permissive node reference / string.
  A `gmeow:` class with no NodeShape likewise degrades to a node reference (no `$def` is emitted).
* **OWL constructs never expressible in SHACL to begin with** — intersection/union
  restrictions, `owl:inverseOf`, RDF 1.2 reification/standpoint metadata, the four-clocks
  temporal model — are not carried by the SHACL shape union in the first place, so no
  compiled `$defs` (JSON Schema, LinkML, TypeScript, GraphQL, or Pydantic) ever sees them.
  They remain canonical only at the OWL/RDF-1.2 layer (`ontology/modules/`,
  `dsl/statements/`, `statements/gmeow.rdf12.ttl`); consult that layer, or the reasoned
  OWL, for logical completeness.

Because it validates structure but is **not an entailment relation**, the projection is ledgered
`logic:ValidationOnly` — see
[`slices/grounding/logic/examples/projection-loss-ledger.ttl`](../slices/grounding/logic/examples/projection-loss-ledger.ttl),
entry `ex:shaclJsonSchemaReport`.

---

## 2. LinkML, TypeScript, GraphQL, Pydantic — purrdf-native renderers over the same `$defs`

`gmeow.linkml.yaml`, `gmeow.ts`, `gmeow.graphql` (+ `gmeow.graphql.name-map.json`), and
the `gmeow_models/` Pydantic v2 package are ALL rendered from the shared
`CompiledSchema` above by `purrdf::shapes::linkml`,
`purrdf::shapes::typescript`, `purrdf::shapes::graphql`, and `purrdf::shapes::pydantic`
respectively — filesystem-free, deterministic emitters that consume the compiled
`$defs` and return an in-memory artifact package. None of them reads the OWL ontology
or the SHACL shapes directly, and none of them is derived through another one of
these four (in particular, TypeScript/GraphQL/Pydantic are **not** projected "through
LinkML" — that was the former hand-rolled model, retired in this cutover). Because
they share the compiled `$defs`, all four inherit the closed-world guarantees of §1:
`required`, `enum`, cardinality, and ranges are real, not inferred or stubbed.

Losses at this layer are downstream of the §1 compile step: each emitter's own
target-language type system cannot express every JSON Schema construct, and each
emitter records what it drops on its own `LossLedger`, at the JSON Pointer location
of the affected construct. gmeow aggregates and logs each package's ledger (`tracing`
targets `schemas_loss` / `pydantic_loss`, one event per `(code, reason)` pair) — never
a silent drop.

### 2.1 LinkML (`gmeow.linkml.yaml`)

The LinkML 1.11 emitter receives the same enriched schema as TypeScript and
GraphQL. GMEOW selects PurRDF's `SanitizePolicy::Rename`. It preserves the
source name as an alias and reports the mapping to each generated slot name.
GMEOW logs the count and examples under `schemas_loss` with `surface = "linkml"`
and `construct = "property-name"`. Required slots follow the compiled schema's
`required` array, including requirements from ontology restrictions.

### 2.2 TypeScript (`gmeow.ts`)

`purrdf::shapes::typescript::emit_typescript` targets TypeScript 7.0 under `strict`
and `exactOptionalPropertyTypes`, using type aliases (which preserve unions,
intersections, tuples, literal values, and recursive JSON-object compatibility
without declaration merging). JSON Schema assertions with no exact structural
type-system equivalent — e.g. `pattern`, numeric bounds, `format` — are recorded on
the package's loss ledger at their JSON Pointer location rather than silently
enforced; no output path degrades to `any`.

### 2.3 GraphQL (`gmeow.graphql` + `gmeow.graphql.name-map.json`)

`purrdf::shapes::graphql::emit_graphql` targets the GraphQL September 2025
type-system (a type-system fragment, not an executable service — operation roots,
resolvers, authorization, and pagination stay caller-owned). Every structural object
is emitted as paired output/input types. GraphQL variable coercion is not JSON Schema
validation, so differences such as singleton-list coercion, fixed input-field sets,
custom-scalar behavior, and required/null presence are recorded on the package's loss
ledger.

`gmeow.graphql.name-map.json` is a **new artifact** in this cutover: the
source-field/enum-value → GraphQL-identifier codec `emit_graphql` produces alongside
the SDL. GraphQL's identifier grammar rejects characters a compacted CURIE local part
may legally carry (e.g. `signatureSchemeBLS12-381`), so the emitter renames such
fields/enum values for the SDL and ships the canonical mapping rather than requiring
a consumer to guess the normalization rule. It is shipped, not dropped —
no-optionality forbids silently discarding a produced artifact.

### 2.4 Pydantic (`gmeow_models/`)

`purrdf::shapes::pydantic::emit_pydantic` renders one Pydantic v2 model per compiled
`$def`, with field aliases matching the JSON property names and a class-owned
`model_json_schema()` hook onto the SAME compiled `$defs` — so `model_json_schema(by_alias=True)`
reconstructs the originating JSON Schema definition. JSON Schema assertions with no
exact Pydantic runtime-annotation equivalent are recorded on the package's loss
ledger the same way. GMEOW routes slice terms to their owning modules and places
generated envelopes, enums and structural helpers in `schema_helpers`. Each slice model's
`model_config["json_schema_extra"]` carries its IRI, CURIE, `definitionDigest` and
documentation URL. The class docstring carries its definition and usage coat;
the module identifies the slice, tier and DOI, and the package README indexes the
same topology. Definition digests come from the current pipeline run's term
manifest, including all four registered ontology namespaces. The manifest and term
pages include named, documented `logic:QualityValue`, `logic:Situation` and `logic:Type`
individuals that project to classes. An explicit class or property declaration
determines the page category when a term also carries one of these sorts.
Missing documentation, ownership or a required digest fails the export.

The [slice manifest vocabulary](../slices/vocabulary.ttl) defines its own classes,
including `gmeow:Slice`. A model for one of these classes belongs in `schema_helpers`.
Its class declaration must match the target IRI and identify the manifest ontology
as its owner. The vocabulary supplies the label and definition. The model records
the class IRI in `sourceClass` and the vocabulary path in `sourceArtifact`.

The openEHR importer owns two source-specific template namespaces. Its generated
validation classes are routed to `schema_helpers`, with `sourceClass` retaining
the original class IRI and `sourceArtifact` naming the template. They have no
fabricated slice owner or ontology definition digest. Distinct target IRIs that
collapse to one schema key, or documentation naming a different target IRI, fail
the export rather than borrowing another class's metadata.

The Rust checks exercise emitted routing, metadata and reference wiring. They do
not execute Python imports or prove Pydantic runtime schema agreement. A live
Python import/schema lane remains a separate acceptance requirement.

---

## 3. What changed from the former OWL → LinkML model

Before this cutover, JSON Schema/OpenAPI were already SHACL-native, but LinkML,
TypeScript, and GraphQL were a **separate** hand-rolled projection that read the
composed OWL/RDF carrier dataset directly (`rdfs:subClassOf`, `owl:ObjectProperty`,
`rdfs:domain`/`rdfs:range`, …) and Pydantic was rendered *from that LinkML schema*.
That path is open-world by construction — OWL's absence-of-a-triple is not
negation — so it could never mark a slot `required`, dropped every OWL restriction
(intersection/cardinality), `owl:inverseOf`, and the RDF 1.2 reification/standpoint
layer, and collapsed multiple `rdfs:domain`/`rdfs:range` values to "keep the first,
warn about the rest."

Each target renders from the same compiled definitions. Target-language
limitations still apply. A TypeScript type alias cannot express `pattern`,
and a GraphQL identifier cannot contain a hyphen.

**Ontology coverage.** Every developer schema is compiled in
`SchemaSurfaceMode::OntologyComplete` from the SHACL shape union and the run's OWL 2 DL
projection. Properties that an active SHACL property shape declares keep their shape
constraints. A property that the ontology declares only through OWL or RDFS axioms (for
example the email slice's `gmeow:resentDate` and `gmeow:resentMessageId`) is also
surfaced, as an optional field typed from its effective domain and range. No
closed-world constraint is invented for such a property: it is never required, and
only forward functionality makes it scalar. An ontology class with no SHACL target
class receives an open carrier definition, and the Pydantic package routes every
carrier class to a documented source as described in section 2.4. PurRDF's coverage
manifest accounts for every ontology property, including those excluded by namespace,
domain or an authoritative closed shape, and the compiler reports it under the
`schema_coverage` tracing target.

---

## 4. Generator-specific caveats

| Generator | Package layout | Known limitation |
|-----------|-----------------|-------------------|
| **JSON Schema** | Single file | `sh:sparql` constraints are dropped (no equivalent); external / NodeShape-less classes degrade to a node reference. |
| **OpenAPI** | Single file | Minimal path set (`GET /entities/{id}`) added for spec validity; not a functional API definition. Inherits the JSON Schema losses. |
| **LinkML** | Single file | A compacted-CURIE property whose local part is not a valid NCName is renamed for this surface only (§2.1); the rename is logged. |
| **TypeScript** | Single `.d.ts` | Assertions with no structural type-system equivalent (`pattern`, numeric bounds, `format`) are recorded on the loss ledger, not enforced by the type. |
| **GraphQL** | SDL + `name-map.json` | Identifier-illegal source names (e.g. `signatureSchemeBLS12-381`) are renamed for the SDL; the shipped `name-map.json` carries the canonical original ↔ GraphQL-identifier mapping. |
| **Pydantic** | `gmeow_models/` — slice modules, `schema_helpers.py`, `_base.py`, `__init__.py`, `py.typed`, `__about__.py`, `README.md` | Ontology metadata and documentation are joined to the shared compiled schema. Generated schema helpers carry no invented ontology identity. The ontology's version stamps `__about__.py`. Rust structural checks do not establish live Python import; `make maint-pydantic-conformance` is the off-gate check that does. |

---

## Using the schemas

```bash
# Generate all artifacts into dist/schemas/
make check-sync SYNC_MODE=update

# Verify they match the current ontology + shapes (CI gate)
make check-sync SYNC_MODE=check

# Validate an instance document against the SHACL-derived JSON Schema
gmeow validate --schema dist/schemas/gmeow.schema.json instance.jsonld
```

Output files:

* `dist/schemas/gmeow.schema.json` — JSON Schema (closed-world, native from SHACL)
* `dist/schemas/gmeow.openapi.json` — OpenAPI 3.1 (closed-world, native from SHACL)
* `dist/schemas/gmeow.linkml.yaml` — LinkML 1.11 schema (closed-world, native from SHACL)
* `dist/schemas/gmeow.ts` — TypeScript 7.0 declarations (closed-world, native from SHACL)
* `dist/schemas/gmeow.graphql` + `dist/schemas/gmeow.graphql.name-map.json` — GraphQL SDL + canonical name map (closed-world, native from SHACL)
* `gmeow_models/` — Pydantic v2 package (closed-world, native from SHACL)

These are **build artifacts** (`dist/` is git-ignored). Do not edit them by hand.
If a term is wrong, fix the canonical `logic:` axioms in the slice's `module.ttl` — the
pipeline derives the SHACL shapes those axioms compile into, and every schema
surface above compiles from that SAME shape union — then re-run
`make check-sync SYNC_MODE=update`.
