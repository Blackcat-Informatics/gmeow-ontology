<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Mathematical references and external identifiers

[Grounding](../../README.md) · [Mathematics](../docs.md) · [Logic](../../logic/docs.md) · [Language](../../lang/docs.md)

Start with the claim that needs support. For example, a formula for a variance
share needs a mathematical derivation or a domain source. A Wikidata item
identifies a related concept. Its identifier cannot establish the formula.
The [linear algebra contract](MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md#explained-variance-shares-and-declared-results)
keeps those two citations separate.

## What an external reference establishes

| Question | Check | Scope |
|---|---|---|
| What is the local object? | [Mathematical declarations](../module.ttl) and [expression model](MATHEMATICS-EXPRESSIONS.md) | Local definitions, carriers, relations and required frames |
| Which external term corresponds to it? | [Concept and symbol alignments](../mappings/equivalences.ttl), [quantity catalog](../mappings/quantity-bridges.ttl) and [statistical catalog](../mappings/statistical-bridges.ttl) | The source and target endpoints, relation, justification and preservation of a particular cell |
| Who owns a crossing? | [Grounding contract](../../README.md) and [projection ownership](MATHEMATICS-PROJECTIONS.md#shipped-grounding-laws-versus-projections) | Includes the SUMO quantity source and the bounded OBI process correspondence |
| What can a client exchange? | [Executable profiles](MATHEMATICS-PROJECTIONS.md#executable-selection-and-codec-profiles) and [ingestion](MATHEMATICS-BRIDGES.md) | Supported input, output and loss for the chosen profile |
| Which external statement supports a design choice? | Citations beside the claim and their [citation acts](../../../../metadata/references.ttl) | The identified section, definition, theorem or data record |

### Quantity, measurement and uncertainty

Separate a magnitude and its dimension from the observation reporting it.
[JCGM 100:2008, §3.1](https://www.bipm.org/documents/20126/2071204/JCGM_100_2008_E.pdf)<!-- cite:math-measurement-report -->
relates a measurement result to a specified measurand and its uncertainty.
The [measurement charter](MATHEMATICS-MEASURE-AND-DIMENSION.md) connects
quantity, dimension and factor units. The
[observation slice](../../../core/observations/docs.md) owns the reporting context.
An external unit IRI alone supplies neither the measurement procedure nor its error.

### Symbols, declarations and results

A dictionary symbol such as `arith1#plus` has a narrower role than a dictionary
page. Follow the [symbol examples](MATHEMATICS-NUMBERS-AND-SETS.md) to identify
the relevant operation. A special function can require additional conventions.
For example, [DLMF §5.2(i)](https://dlmf.nist.gov/5.2)<!-- cite:math-gamma-function -->
identifies the poles of Γ. A numeric profile still needs its own domain and
rejection rules. The [analysis charter](MATHEMATICS-ANALYSIS-AND-GEOMETRY.md)
distinguishes a declared property, a checkable witness and a law outside a profile.

For formal libraries, compare declarations with their hypotheses and environment.
For instance, the [mathlib definitions of root data](https://leanprover-community.github.io/mathlib4_docs/Mathlib/LinearAlgebra/RootSystem/Defs.html)<!-- cite:math-root-data -->
provide a reference for structure. The finite E8 action needs
[its own mathematical warrant](MATHEMATICS-ALGEBRA.md). A matching declaration
name alone supplies no proof translation.

### Statistical and computational results

Trace a result back to its [probability model](MATHEMATICS-PROBABILITY.md),
[estimand, procedure and assumptions](MATHEMATICS-STATISTICS.md).
A STATO or OBCS match identifies a related method. An RDF Data Cube
projection carries selected data and dimensions. The [runtime contract](MATHEMATICS-RUNTIME.md)
identifies which computations have an executable profile.

## Comparison targets by task

The following names are search leads for a particular interoperability question.
Use the catalogs above to determine whether a specific correspondence exists.
This list gives no import permission, maintenance assessment, or claim of codec
coverage. Before reusing material, identify the specific edition, source section,
terms of use and intended [citation](../../../../docs/CITATIONS.md).

| Task | Candidate comparisons |
|---|---|
| Unit and quantity identifiers | QUDT, OM 1.8, OM 2, UCUM, UO, SWEET, D-SI, UnitsML, MUO, cdt, OBOE |
| Metrology and certificates | VIM, GUM, DCC, D-SI |
| Datasets and observations | RDF Data Cube, SDMX, DDI-CDI, DCAT, CSVW, Frictionless Table Schema, Croissant, Schema.org, VoID, PROV-O, SOSA/SSN, Disco |
| Subject and bibliographic identifiers | MSC, arXiv, ACM CCS, zbMATH, Mathematical Reviews, DDC, UDC, LCC, PhySH |
| Named concepts, sequences and functions | Wikidata, DBpedia, OEIS, DLMF, MathWorld, nLab, PlanetMath, ProofWiki, OntoMathPRO |
| Notation, content and modules | MathML, OpenMath, OMDoc, MMT, sTeX, LaTeXML, SCSCP |
| Proof declarations and dependencies | Lean/mathlib, Metamath, Mizar, Rocq, Isabelle/AFP, HOL Light, Agda, Dedukti, OpenTheory, TPTP/TSTP |
| Algebra and symbolic assumptions | SageMath, GAP, Macaulay2, SymPy |
| Methods, processes and datatypes | STATO, OBCS, SIO, IAO, OBI, OntoDT, EXPO, XML Schema, IEEE 754 |
| Distributions and dependencies | ProbOnto, Distributome, UncertML, URW3, PR-OWL, BayesOWL, MEBN |
| Statistical models and execution | PMML, ONNX, XMLBIF, UAI, Stan, BUGS |
| Optimization and solver interchange | OSiL, OSrL, OSoL, OPTION, MINLPLib, CUTEst, COCONUT, NEOS |
| Learning runs and documentation | ML-Schema, MEX, Model Cards, MLflow, MCRO |
| Space and reference frames | IVOA STC, SWEET, EngMath |

For local treatments of geometry, information measures and embedding methods,
see [analysis and geometry](MATHEMATICS-ANALYSIS-AND-GEOMETRY.md),
[linear algebra and learning](MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md)
and the [topic crosswalk](MATHEMATICS-EXTERNAL-CORPUS-CROSSWALK.md).

## Algorithm-tagged digest datatypes

The mathematics owner declares `gmeow:blake3_256Digest` and
`gmeow:sha256Digest` as named RDF datatypes. The algorithm identity is part of
each value alongside its ordered 32 digest bytes. This is a declaration of
meaning, following the named-datatype pattern of `gmeow:linearRegex`; it is not
a `logic:Datarange` restriction or an equivalence with a string datatype.
`math:Sequence` is the existing reference for ordered values. No signed
`xsd:byte` value space is misidentified as an octet alphabet, and no new
function individual is introduced without a genuine domain and codomain.

The normative references are:

- *BLAKE3: one function, fast everywhere*, PDF version `20211102173700`,
  [pinned official specification](https://github.com/BLAKE3-team/BLAKE3-specs/blob/ac784c9f22a48327782f042ec2f4d8126b3b1744/blake3.pdf)<!-- cite:math-digest-blake3-256 -->.
  Sections 2.1 and 2.3 define the default 32-byte output and distinguish the
  plain hash mode from keyed hashing and key derivation; section 2.6 specifies
  extendable output. The datatype selects the default output length only.
- National Institute of Standards and Technology, *Secure Hash Standard (SHS)*,
  FIPS PUB 180-4, August 2015,
  [DOI 10.6028/NIST.FIPS.180-4](https://doi.org/10.6028/NIST.FIPS.180-4)<!-- cite:math-digest-sha256 -->.
  Section 6.2 specifies SHA-256. SHA-512/256 is a distinct algorithm and is excluded.
- [RDF 1.2 Concepts and Abstract Data Model](https://www.w3.org/TR/rdf12-concepts/)<!-- cite:math-digest-rdf-term-equality -->,
  section 3.4, supplies literal term equality: exact lexical form and datatype
  IRI both participate. See also [literal language and direction](../../lang/design/LANG-FORMS.md#literal-language-and-direction).

The local lexical convention is exactly 64 lowercase hexadecimal digits in
output-byte order, without a prefix or language tag. The algorithm specifications
ground the digest operations; RDF grounds term identity. The lowercase spelling
is this vocabulary’s explicit representation contract, not a claim that either
algorithm rejects a different display convention. A scheme’s domain-tagged input
can be hashed as actual bytes, but its identifier must not lose its scheme
meaning or become an assertion about different bytes.

The canonical citation ledger is `metadata/references.ttl`. These are by-reference
authorities, not imported algorithm implementations. The native reasoner admits
plain BLAKE3-256 and SHA-256 through strict algorithm-specific admission backed
by the substrate’s shared canonical hexadecimal decoder. Their values retain the
algorithm and 32 ordered bytes, so equal bytes under different algorithms remain
distinct, as do string and generic binary values. Each finite value space has
2^256 members; capacity reasoning proves every representable `u128` demand without
claiming an infinite space or an exact `u128` count. Invalid values remain
uninterpreted, and unsupported facets remain undecided. This interpretation does
not compute hashes or verify artifact bytes. MD5's corresponding native value
interpretation is described below. Existing `contentDigest` property ranges are
unchanged.

### MD5 digest identity

`gmeow:md5Digest` extends the same named-datatype pattern to the MD5 algorithm
and its ordered 16 output bytes. Its lexical contract is exactly 32 lowercase
hexadecimal digits in output-byte order, with no prefix or language tag.

*The MD5 Message-Digest Algorithm*,
[RFC 1321](https://www.rfc-editor.org/rfc/rfc1321)<!-- cite:math-digest-md5 -->, section 3 defines the
algorithm; section 3.5 orders the output bytes from the low-order byte of A
through the high-order byte of D. Appendix A.4's reference driver prints each
of the 16 output bytes with two lowercase hexadecimal digits. The datatype
selects byte-sequence inputs, while the algorithm description also admits
messages whose bit length is not a multiple of eight.

Use the supplied algorithm identifier for attribution. [RFC 6151, §2](https://www.rfc-editor.org/rfc/rfc6151.txt)<!-- cite:math-md5-collision -->
excludes MD5 for applications requiring collision resistance. Literal admission
does not confer that property. The RDF 1.2 term-identity reference and
`math:Sequence` grounding apply without asserting a value-space alias or
sequence instance. The native reasoner admits MD5 through the same canonical
hexadecimal decoder authority, after checking the complete literal's datatype,
language, direction and exact 32-digit length. Its values retain the algorithm
and 16 ordered bytes; strings, generic binary values and other algorithm values
remain distinct. The finite space has 2^128 members, beyond the exact `u128`
count domain. Capacity reasoning retains a sound lower bound rather than claiming
an infinite space or a saturated exact count. Invalid literals remain
uninterpreted, and unsupported facets remain undecided. Admission neither computes
hashes nor verifies artifact bytes. Source-supplied MD5 identity is preserved
alongside other algorithms; no digest is dropped or relabelled and no
`contentDigest` property contract is tightened.
