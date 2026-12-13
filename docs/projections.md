<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Projections — exporting GMEOW to pure FOAF / schema.org / GeoSPARQL / vCard

Choose a profile for the receiving application. Check its declared losses
before using the result. The [correspondence calculus](../slices/grounding/logic/design/LOGIC-CORRESPONDENCE.md#one-mapping-and-its-views)
explains how a single mapping supplies SSSOM, EDOAL, FnO and executable
views. A term match alone supplies no guarantee of round-trip recovery.

## Run it

```sh
gmeow project                       # project the worked-example fixtures, all profiles
gmeow project --profile schema-org  # one profile
gmeow project --data mydata.ttl     # project your own GMEOW data
```

Outputs a round-trip-verified `dist/gmeow-example-<profile>.ttl` for each profile that has a
worked-example fixture (schema.org, GeoSPARQL, vCard, FOAF, iCalendar, OWL-Time today). The
complete projection set — those plus ODRL, CC REL, Dublin Core, SPDX, BOT, RDF Data Cube
(`qb` — now DSD-complete with per-observation DataSet + DataStructureDefinition),
OntoLex-Lemon, W3C Web Annotation, DCAT 3 (`dcat` — instance datasets +
distributions + checksums, the DCAT catalog leg; see
[research-objects.md](./research-objects.md)), and the five standpoint
projections (CRMinf,
Web Annotation, PROV-O, schema:Claim, Standpoint-OWL 2) — is generated as
`generated/queries/*.rq` by `make check`. A
target-by-target summary with spec links is in the
[README projection-targets table](../README.md#projection-targets).

## Transformation types (worked on locations + naming + languages)

| Type | Example | Function |
|---|---|---|
| **value→class** | `placeType placeTypeCountry` → `rdf:type schema:Country` | `fnPlaceTypeToClass` |
| **datatype retag** | `gmeow:asWKT "POINT…"` (rdfs:Literal) → `geo:asWKT …^^geo:wktLiteral` | `fnRetagWkt` |
| **multi-property combine** | `latitude` + `longitude` → `POINT(lon lat)^^geo:wktLiteral` | `fnLatLongToWktPoint` |
| | `languageCode` + `scriptCode` → BCP-47 `ja-Hani` (`schema:alternateName`) | `fnComposeBcp47` |
| **compose / select** | displayable `fullName` → `schema:name`/`vcard:fn`/`foaf:name` | `fnSelectDisplayName` |
| | displayable endonym `PlaceName` → `schema:name` (frame choice, not a primary) | `fnSelectEndonym` |
| | displayable exonym `PlaceName` → `schema:alternateName` | `fnSelectExonym` |
| **relator flatten** | `LanguageProficiency` (agent×lang×level) → `schema:knowsLanguage` (lossy) | `fnProficiencyToKnownLanguage` |
| **value→property by sub-value** | `honorific` (+ position) → `schema:honorificPrefix`/`Suffix` | `fnHonorificToAffix` |
| **structured→flat field** | nickname-purpose `PersonName` → `foaf:nick` / `vcard:nickname` / `schema:alternateName` | `fnNicknameName` |
| | birth event (`eventType` birth) `eventTime`, via the principal `Participation` → `schema:birthDate` / vCard `BDAY` | `fnBirthEventToDate` |
| | `Membership` `Role` → `schema:jobTitle` / vCard `TITLE` | `fnMembershipToJobTitle` |
| | `hasWebPage` → `schema:url` / `foaf:homepage` / `vcard:hasURL` | `fnWebPageToUrl` |
| | `subOrganizationOf` → `schema:department` | `fnSubOrgToDepartment` |
| **domain conversion** (catalog) | transliteration / transcription / translation as `fno:Function`s | `functions.fno.ttl` |
| **lossy drop** | `StorageLocation`, fine place types, `authorityLink`, pronouns, `NameUsage`, version lineage, proficiency level | — |

The **structured→flat field** transforms are the contact-card downcasts: GMEOW has
**no** flat `nickname` / `birthDate` / `jobTitle` properties — a nickname is a
structured `PersonName`, a birth date is a `Birth` event, a job title is a `Role` in
a `Membership` — so the flat schema.org / vCard / FOAF fields are *reconstructed on
projection*, never stored. `gmeow:description` (the one genuinely-unstructured note)
and `gmeow:hasWebPage` are 1:1 / near-1:1 renames.

The **language conversion catalog** (`projections/functions.fno.ttl`) is a
different use of FnO: it declares Hepburn / Pinyin / ISO 233 / IPA / translate as
*domain* functions (script→script, language→language), each linked to its
`gmeow:TransliterationScheme` value individual, so a `gmeow:romanization` records
*how* it was derived. These are declarative specs with no bound executor.

## Profile lossiness

- **schema.org** — richest fit: place value→class, decomposed addresses, GeoCoordinates, co-equal `schema:name`s, honorifics, `schema:Language`/`ComputerLanguage` with composed BCP-47 tags and flattened `schema:knowsLanguage`. Drops StorageLocation, fine place types, NameUsage/register/script, proficiency level, version lineage.
- **GeoSPARQL** — geometry only: `geo:Feature` + WKT (retagged), lat/long→POINT, `geo:sfWithin`. Drops names, addresses, types.
- **vCard** — contact-card fit: `vcard:fn`, `vcard:given-name`/`family-name`, `vcard:nickname`, `vcard:bday`, `vcard:title`, `vcard:Address` components, `vcard:hasURL`, `vcard:hasGeo`, and free-text `vcardx:pronouns` (the RFC 9554 extension — no core vCard-RDF predicate exists). Drops the nested place hierarchy + QIDs, geometry.
- **FOAF** — lowest common denominator: place+coords → `wgs84:SpatialThing`, `foaf:name`, `foaf:based_near`. Drops nearly all structure.
- **iCalendar** — calendar fit: a `gmeow:Event` → `ical:Vevent` with `ical:dtstart`/`dtend` (from the crisp interval, the point `eventTime`, or the fuzzy `earliestStart`/`latestEnd` bounds), `ical:summary` (the event-type label), `ical:location`, and `ical:attendee` (the flat participants). Drops the reified `Participation` roles/periods/confidence/standpoint, the open type vocabulary beyond one summary label, `temporalPrecision`, the sub-event tree, and `EventSeries` recurrence.
- **OWL-Time** — temporal-relation fit: the 13 Allen relations between events (`gmeow:before`/`during`/`meets`/…) → OWL-Time's `time:interval*` relations 1:1, so an OWL-Time-aware reasoner runs interval-algebra inference over the result (the events are treated as their `time:ProperInterval` extents). Drops everything but the qualitative temporal ordering. See [TQL](temporal-queries.md).

## Naming: the co-equality + deadname contract (honoured by every profile)

The names model has no "primary" name (anti-colonial co-equality) and a single
display control, `gmeow:displayable`. The projection therefore:

- emits **every** displayable `fullName` as a target name property, so names
  in two scripts can both appear as `schema:name` values,
- **suppresses** any `displayable false` name — a recorded deadname is never
  emitted to any target. (`fnSelectDisplayName`.)

## Single-source compilation

The authoring source is a GMEOW-grounded Turtle frontend (vocabulary in
`dsl/mappings/vocabulary.ttl`, all in the `gmeow:` namespace, a spec layer never
reasoned over):

- `slices/<group>/<name>/mappings/equivalences.ttl` — slice-owned native alignment
  cells (a reified `skos:*Match`/`owl:equivalent*` statement carrying
  `gmeow:sssomFile`), one per SSSOM row.
- `slices/<group>/<name>/mappings/projections-<profile>.ttl` — slice-owned
  `gmeow:ProjectionMapping` cells.
- `dsl/mappings/projections/*.ttl` — shared or cross-slice projection enrichment.
- `slices/<group>/<name>/mappings/callable-signatures.ttl` — canonical `logic:CallableSignature` interfaces; FnO is generated.

Each projection cell produces one CONSTRUCT branch and names an **anchor** (the
node the output hangs on), a GMEOW-side graph pattern, and per-profile
**bindings** (target term, EDOAL relation, target kind, transform, confidence,
SSSOM emission metadata, and loss notes). The irregular transforms (BCP-47
compose, WKT POINT, the `vcard:Name` mint) are expressed in a small **closed
algebra** (`CONCAT`/`COALESCE`/`IF`/`STR`/`IRI`/`STRDT`/`regex` +
alt/seq/zero-or-more property paths) — **no raw SPARQL** appears in the source.

```sh
make check-sync SYNC_MODE=update   # render registered generated artifacts from canonical sources
make check-sync                    # CI gate: fail if a materialized artifact is stale
```

For a mapping that selects a literal correspondence, follow the
[language projection contract](../slices/grounding/lang/design/LANG-PROJECTIONS.md#selected-literal-projection-contracts).
Check the [preservation judgment](../slices/grounding/logic/design/LOGIC-CORRESPONDENCE.md)
before promising consumers a reverse operation.

### Authoring a mapping

Every DSL term carries an `rdfs:label` + `skos:definition` in
`dsl/mappings/vocabulary.ttl` — that file is the authoritative field/operator
reference. There are two cell types.

**A cross-ontology term link** → one SSSOM row. Add it to the matching
slice-local `mappings/equivalences.ttl`:

```turtle
# The native RDF-1.2 form: the match relation is asserted directly on the term, and
# the SSSOM side-data rides the statement's reifier. The predicate is one of
# skos:*Match / owl:equivalent* / owl:sameAs / rdfs:sub*Of.
gmeow:Person owl:equivalentClass foaf:Person {|
    gmeow:confidence    1.0 ;
    gmeow:objectLabel   "person" ;                # optional → object_label column
    gmeow:justification semapv:ManualMappingCuration ;
    gmeow:sssomFile     "gmeow-classes.sssom.tsv"
|} .
```

**A projection (a lossy downcast)** → an EDOAL cell + FnO function + a SPARQL
branch. Add it to the owning slice's `mappings/projections-<profile>.ttl` when
the mapping belongs to a slice, or to `dsl/mappings/projections/<profile>.ttl`
when it is shared projection enrichment. A cell names an **anchor** (the node the
output hangs on) and a **value**, a GMEOW-side graph pattern of `gmeow:atom`s,
and one `gmeow:hasBinding` per target profile:

```turtle
gmeow:mapSchemaBirthDate a gmeow:ProjectionMapping ;
    rdfs:label "Birth life-event date → schema:birthDate"@en ;
    gmeow:hasMappingPattern [
        gmeow:anchor "person" ; gmeow:value "bdate" ;
        gmeow:atom (
            [ gmeow:subjectVar "birth" ; gmeow:predicate gmeow:eventType ; gmeow:objectValue gmeow:eventTypeBirth ]
            [ gmeow:subjectVar "p" ; gmeow:predicate gmeow:participationEvent ; gmeow:objectVar "birth" ]
            [ gmeow:subjectVar "p" ; gmeow:predicate gmeow:participationRole ; gmeow:objectValue gmeow:roleParticipantPrincipal ]
            [ gmeow:subjectVar "p" ; gmeow:predicate gmeow:participationParticipant ; gmeow:objectVar "person" ]
            [ gmeow:subjectVar "birth" ; gmeow:predicate gmeow:eventTime ; gmeow:objectVar "bdate" ] ) ;
        gmeow:edoalPath true ] ;                         # entity1 ← derived compose/inverse path
    gmeow:hasBinding [
        gmeow:profile "schema-org" ; gmeow:toPredicate schema:birthDate ;
        gmeow:relation "<=" ; gmeow:transform gmeow:fnBirthEventToDate ; gmeow:confidence 0.95 ] .
```

Key authoring choices, each a single field on the pattern or binding:

- **value→class** (`gmeow:valueClassMap`) — a source value individual → a target
  class (`placeTypeCountry → schema:Country`), rendered as a SPARQL `VALUES` table
  plus EDOAL `AttributeValueRestriction` cells.
- **suppression** (`gmeow:suppressWhen`) — the displayable/deadname contract, a
  `FILTER NOT EXISTS`.
- **generalization / coarsening** (`gmeow:coarsenTo`) — the *other* half of
  disclosure control by projection (CONSTITUTION P10): a value marked
  `gmeow:coarsenTo <GranularityLevel>` is emitted at a **coarser** level rather than
  withheld. Authored as a pair of complementary cells — the precise value guarded by
  `suppressWhen` on `coarsenTo`, and a coarsen cell that walks `gmeow:containedInPlace+`
  (the mereology spine) to the enclosing ancestor at the target level and emits *its*
  value. "A coarser region rather than exact coordinates, never deletion." Worked in
  the GeoSPARQL (`mapGeoPointCoarsened`) and schema.org (`mapSchemaPlaceCoordsCoarsened`)
  projections; aligned by reference to `dpv:Generalisation`. Heavier geomasking /
  k-anonymity stays in the solver layer (P12). The access/consent *trigger* on this
  same control is PRIV-GEN.
- **composed/derived values** (`gmeow:bind` / `gmeow:mint`) — a closed expression
  algebra (`gmeow:opConcat`, `opIf`, `opStrDatatype`, `opStrLang`, … — never raw
  SPARQL); multi-triple outputs use `gmeow:templateAtoms`.
- **EDOAL entity1** — `gmeow:edoalPath true` derives the relation path for a
  traversal; otherwise `gmeow:edoalSource` names the salient term; otherwise the
  projection is structural / SSSOM-backed (no EDOAL cell).

After any change, run `make check` or the registered generator in check mode; the
compiler runs the cross-layer invariants on its own output and refuses to emit on
violation. Never hand-edit generated mapping artifacts under `generated/mappings/`,
`generated/projections/`, or `generated/queries/` — `make check-sync` fails on drift.

## Model notation

The [generated GMN projections](../slices/grounding/lang/design/LANG-GMN.md#generated-projections)
describe the versioned grammars, metrics, verbalizations and training outputs.
