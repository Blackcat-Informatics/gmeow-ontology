<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Places — every locus names its frame

> **Slice:** `https://blackcatinformatics.ca/gmeow/slices/places` · **tier: core**
> The Location-as-reference-frame engine: one frame discipline from latitude to chromosome, currency to C-space.

A coordinate without its frame is a bare number, and GMEOW forbids bare numbers
(Principle 11). This slice carries that discipline to its logical end: **the reference frame
is the universal abstraction for "where"**. Geographic places, virtual venues, storage
buckets, celestial positions, robot poses, latent embeddings, and biological-sequence loci
are all positions in explicit `gmeow:ReferenceFrame`s, distinguished by open realm, kind,
and metric vocabularies rather than parallel class hierarchies. Granularity is a *value*,
never a subclass: country, room, star, and SNP are all first-class, QID-bearing entities
chained by containment.

Contested geography gets the standpoint treatment, not a dispute mechanism:
a Crimea-class sovereignty conflict is two `gmeow:accordingTo`-annotated
`gmeow:containedInPlace` statements; an endonym/exonym conflict is two co-equal place
namings. Competing claims coexist on equal terms (Principle 9). Keep records their own
holders withdraw or replace (Principle 10). Use `gmeow:displayable false` for global
suppression of a record, such as when a holder suppresses a superseded name for every
reader. Choose which contested claims to show according to the reader's policy at
projection. The solver handles CIDR containment, calendar and assembly liftover, geodesic
distance, transform-tree math and RCC8 closure (Principle 12). The slice models structure
and `gmeow:frameSolver` names the engine.

## The location umbrella

### gmeow:Location

The umbrella Kind: a locus where an entity can be situated, reside, or occur. Structural
SubKinds exist only where the *structure* differs (network addresses vs coordinates vs
storage paths); everything else is a type value.

### gmeow:Place · gmeow:placeType

A geographic location at any granularity; the kind (country … room, ~600 GeoNames feature
codes) is the open `gmeow:placeType` value, non-functional because multi-source
classifications coexist as evidence.

Use `gmeow:placeSupersededBy` from a former town to the distinct municipality that
succeeds it after a merger. Its inverse, `gmeow:placeSupersedes`, can link the successor
to each predecessor. Keep the predecessor place and leave display decisions to the
reader's policy at projection. Record an alternate or historical name of the same place
as a `gmeow:NameUsage` of a `gmeow:PlaceName`.

### gmeow:VirtualLocation · gmeow:StorageLocation

The online venue (video conference, website, metaverse room — open
`gmeow:virtualLocationType`) and the byte locus (bucket, filesystem path, content-addressed
store — `gmeow:storageMedium`, functional because the medium is constitutive). A storage
device may sit at a geographic `gmeow:physicalPlace`; a virtual location has
`gmeow:accessUrl` as its flat shortcut.

### gmeow:CelestialLocation

Astronomical loci from spacecraft to galaxy cluster (`gmeow:celestialObjectType`), carrying
`gmeow:CelestialCoordinates` (right ascension, declination, epoch) in explicit sky frames —
ICRS, FK5, Galactic — per Principle 11.

### gmeow:BiologicalSequenceLocation

biological-sequence design: a sequence feature (gene, exon, SNP, CDS) is a locus in a versioned reference
assembly treated as a linear 1-D frame. It bears `gmeow:SequenceCoordinates` with explicit
start, end, and strand; the kind is the open `gmeow:sequenceFeatureType` (aligned by
reference to Sequence Ontology). FALDO positions map directly; liftover between assemblies is
`gmeow:transformsTo` executed by an external solver (Principle 12).

## The reference-frame engine (Principle 11)

### gmeow:ReferenceFrame

The universal "where" abstraction: a system relative to which coordinates and measurements
are expressed. Frames carry a `gmeow:frameRealm`, a `gmeow:frameKind`, a `gmeow:hasMetricKind`,
and axes; they nest via `gmeow:parentFrame` and convert via `gmeow:transformsTo`. The slice
ships ~60 seeded frames — `gmeow:referenceFrameWGS84`, `referenceFrameICRS`,
`referenceFrameGRCh38`, `referenceFrameInternet`, `referenceFrameSRGB`, currencies, calendars
— so most facts pick a frame rather than mint one.

### gmeow:FrameRealm · gmeow:FrameKind · gmeow:MetricKind

Three open value vocabularies (Principle 9). The realm is the domain
(`gmeow:frameRealmTerrestrial`, `frameRealmCelestial`, `frameRealmVirtual`,
`frameRealmMathematical`, `frameRealmRobotic`, `frameRealmBiological`, and the
`gmeow:frameRealmNarrative` the narrative extension builds on). The kind is the structure
(geodetic, Cartesian, topological, linear-sequence). The metric is how distance is computed
(`gmeow:metricGeodesic`, `metricEuclidean`, `metricCosine`, `metricEditDistance`,
`metricGraphHops`) — the computation itself is solver-layer.

### gmeow:SpatialCoordinates · gmeow:coordinateFrame · gmeow:Axis

A position in a frame. `gmeow:coordinateFrame` names that frame (a `gmeow:requiresFrame`
warning fires on a frameless coordinate); `gmeow:hasAxis` enumerates the frame's
`gmeow:Axis` individuals. The slice seeds ~150 axes (latitude, IPv6, valence, joint angles,
sequence position). High-dimensional and ∞-D spaces use one axis plus a
`gmeow:hasCoordinateMatrix` shape, not n axis individuals — the ontology carries structure,
the solver carries cardinality (Principle 12).

## The geographic 80% and its promotions

### gmeow:hasCoordinates · gmeow:hasGeometry

Flat shortcuts to a point (`gmeow:GeoCoordinates`: `gmeow:latitude`/`gmeow:longitude`/
`gmeow:elevation`) and a shape (`gmeow:Geometry`: `gmeow:asWKT`/`gmeow:asGeoJSON`). Both are
`coarsenGuarded` and resolve by property chain to the reified `gmeow:CoordinateObservation`
(via `gmeow:coordinateResult` / `gmeow:geometryResult`), which carries provenance, frame,
confidence, and standpoint when the bare value is not enough (Principle 3).

### gmeow:containedInPlace · gmeow:Geocode

`gmeow:containedInPlace` is the transitive nesting spine (room ⊂ building ⊂ city ⊂ country),
inverse `gmeow:containsPlace`; closure is solver work, not asserted triples. Alternative
geocodes (geocoding design — Plus Code, what3words, geohash, H3, MGRS, UN/LOCODE, mile-marker)
are `gmeow:Geocode` strings in an explicit `gmeow:geocodeFrame` attached by `gmeow:hasGeocode`;
conversion to WGS84 is solver-layer. `gmeow:h3` carries the H3 hierarchical hexagonal cell
index; its resolution (0-15) is encoded directly in the 64-bit cell index and mirrored
declaratively on `gmeow:h3Resolution`. Because the index itself carries the resolution it is
precision-bearing — both `gmeow:h3` and `gmeow:h3Resolution` are `coarsenGuarded` and
`avoidForConsumer gmeow:consumerPublicSite`, so the index must be coarsened (re-celled to a
lower resolution) or otherwise guarded before disclosure. A high (fine) resolution sits at or near
`gmeow:granularityPoint` on the spatial `gmeow:GranularityLevel` disclosure ladder; a public
projection must not emit a resolution finer than the declared disclosure granularity permits,
the H3-native analogue of coarsening `gmeow:hasCoordinates` before publication.

## Time-scoped and contested situations

### gmeow:JurisdictionTenure · gmeow:ContainmentTenure

The flat transitive containment is the 80% case; promote to these `gmeow:TimeScopedRelation`
SubKinds (time-scoped place design) when period, standpoint, or contestation matters. Contested sovereignty is
multiple co-existing, confidence-weighted, standpoint-indexed JurisdictionTenures, never a
single winner (Principle 9). Both carry their interval via `gmeow:duringInterval` (temporal
slice).

### gmeow:RegulatoryOverlay · gmeow:overlayType

Legal overlays beyond sovereignty (regulatory-overlay design/vertical/maritime/aviation-zone design) — zoning, protected areas, restricted airspace,
maritime and aviation zones, NOTAMs — as reified situations binding a place
(`gmeow:overlayPlace`), an authority (`gmeow:overlayAuthority`), an open `gmeow:overlayType`,
and an optional `gmeow:overlayRegulation` RightsStatement for the deontic rules. 3D bounds are
frame-relative ScalarQuantities in explicit vertical frames; contested overlays coexist.

### gmeow:LandTenure · gmeow:CadastralReference

The cadastral realm (cadastral design, LADM/INSPIRE): ownership, lease, easement, mortgage, usufruct as
`gmeow:LandTenure` situations binding a place, a party, a rights statement, and an open
`gmeow:tenureType`; structured identifiers (folio, title, lot, parcel ID) as
`gmeow:CadastralReference`. Contested titles coexist; lapsed tenures keep their record with
`gmeow:displayable false` (Principle 10).

## Solver layer & alignment

The slice carries structure; the solver carries computation (Principle 12). The RCC-8 region
relations (`gmeow:rcc8dc` … `gmeow:rcc8eq`) are pairwise-disjoint by axiom, but their
exhaustiveness and composition are solver work; CIDR/DNS resolution, coordinate liftover,
transitive closure, area and intersection math, and frame transforms all live below the OWL
core. Alignment is by reference across a deliberate superset — schema.org, GeoSPARQL,
GeoNames, Getty TGN, Wikidata, WGS84, BOT, ifcOWL, IVOA, UAT, SWEET, FALDO, Sequence Ontology,
ISO 19152 LADM, INSPIRE — projected through profile mappings (SSSOM rows at the alignment
window). GMEOW's addition is that every frame is first-class and self-describing rather than
an opaque IRI.

## Qualitative placement in a frame

`besideOf`, `onTopOf`, `insideOf`, `seenThrough`, `hangsFrom` and `nearTo` relate entities in a
selected spatial frame. `placedIn` relates an entity to a named place, and `madeOf` relates a
physical thing to the material it is made of:

- `besideOf` is lateral placement and is symmetric within that frame. It requires
  neither contact nor a shared boundary and does not supply a distance.
- `onTopOf` is direct upper-surface support, not merely being above another
  object. The relevant orientation belongs to the frame. No transitivity is declared.
- `insideOf` is direct interior placement. It does not assert part-whole or set
  membership, type participants as Locations, or declare transitivity.
- `seenThrough` is visibility through an intervening aperture of the target. The target
  is the aperture, not an occluder, and the relation asserts visibility only: it does not
  place the subject inside, behind or in contact with the target.
- `hangsFrom` is suspension below a point of attachment on the target. It is directed,
  not transitive, and is not the support from below that `onTopOf` expresses.
- `nearTo` is proximity without containment or support. It is symmetric within
  that frame and asserts no distance, contact or shared boundary.
- `placedIn` states that an entity is located inside a named `Place`, without stating its
  relation to other things there. It is not transitive and does not assert parthood. Use
  `containedInLocation` for Location-to-Location containment and `containedInPlace` for
  Place-to-Place containment.
- `madeOf` states the material a physical thing is made of. Its range is a plain `Entity`
  because the vocabulary declares no material class. It is not parthood, which is `partOf`,
  and not concept decomposition, which is `composedOf`.

These relations do not alias `adjacentTo` between bordering Locations or
`containedInLocation`, the stronger transitive Location part-whole relation.
They also do not turn entities into `ImageRegion`s or invent numeric coordinates.

For a narrated or imagined scene, retain the world/frame and attributing vantage
on an Observation and reify the placement statement with RDF 1.2 `rdf:reifies`.
The quoted triple does not assert an unscoped real-world fact. Query the reified
statement together with its frame and vantage; do not discard that scope when
recalling it. The [worked placements](examples/qualitative-placement.ttl) retain
all three relations in a narrative frame, with no bare global placement triples.
Image `SceneGraphEdge` remains a region-to-region interface; world entities and
their depicted image regions are separate identities.

A `RelationClaim` groups one subject, one relation kind and one target into a single citable
statement. `relationSubject` and `relationTarget` name the two entries and `relationKind` names the
placement relation itself, such as `onTopOf`. The class is a `logic:Relator`, not a situation: it
is the truthmaker of the claiming, so contradictory claims about the same pair coexist, each with
its own source and frame.

## Dependencies

Depends on `kernel`, `coreference`, `documents`, `lifecycle`, `observations`, `rights`, and
`temporal` (tenure intervals). Consumed by every located fact — contacts, events, the mail
corpus, jurisdiction tenures, the GeoSPARQL projection — and by the narrative extension, whose
narrative frames live in the `gmeow:frameRealmNarrative` defined here.
