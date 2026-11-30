// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The projection of the medium pass's OUTPUT into the build-time
//! [`MEDIUM_REGISTRY_GRAPH`] named graph.
//!
//! Two record families are emitted, and both are GENERATED — never hand-authored:
//!
//! * `gmeow:CompressionDictionaryRealization`, the measured half of the
//!   definition/realization split: the content digest, the byte length, the zstd
//!   `Dictionary_ID` a frame header cites, and the strategy/target the trainer
//!   ACTUALLY produced. Requiring any of these on the AUTHORED
//!   `gmeow:CompressionDictionary` would be an unsatisfiable obligation — the digest
//!   cannot exist before the dictionary is trained;
//! * `gmeow:MediumEnvelope`, one per sealed frame.
//!
//! The MEASURED strategy is carried beside the authored one deliberately: a trainer
//! that fell back to raw content must say so, because the two produce different
//! decode-side expectations, and a realization silently claiming the authored intent
//! would be a second source of truth for what actually happened.

use std::collections::{BTreeMap, BTreeSet};

use purrdf::ir::RecordKind;
use purrdf::{
    DatasetView, GraphMatch, QuadIds, RdfDataset, RdfLiteral, RdfQuad, RdfTerm, TermId, TermRef,
};

use gmeow_logic::certificate::CanonProfileMarker;

use super::envelope::{DigestStratum, MediumEnvelope};
use super::registry::{DictionaryDef, DictionaryStrategy, MediumRegistry};
use super::{MEDIUM_REGISTRY_GRAPH, blake3_digest, dictionary_regression, is_canonical_digest};

const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const XSD_NON_NEGATIVE_INTEGER: &str = "http://www.w3.org/2001/XMLSchema#nonNegativeInteger";
const XSD_BOOLEAN: &str = "http://www.w3.org/2001/XMLSchema#boolean";

/// The GENERATED realization of one authored dictionary.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DictionaryRealization {
    /// `gmeow:realizesDictionary` — the authored definition's IRI.
    pub dictionary: String,
    /// The authored `gmeow:dictionaryVersion`, repeated so the retention constraint
    /// can compare an EMITTED version against what the definition still declares.
    pub version: String,
    /// `gmeow:measuredDictionaryStrategy` — the strategy the trainer ACTUALLY ran.
    ///
    /// Its own predicate rather than a second `gmeow:dictionaryStrategy`: the authored
    /// property is exactly-one on the DEFINITION and states the human's intent, while
    /// this one is what the build executed. Spelling both with
    /// one predicate made a definition and a realization indistinguishable to a
    /// reader, so a divergence between what was asked for and what ran had nowhere to
    /// be recorded.
    pub strategy: DictionaryStrategy,
    /// `gmeow:measuredDictionaryTargetLength` — the target the trainer was given,
    /// which is the declared target. Same split, same reason: the authored
    /// `gmeow:dictionaryTargetLength` is the DECLARED target and stays on the
    /// definition.
    pub target_length: usize,
    /// `gmeow:measuredCorpusSampleCount` — how many samples the declared corpus
    /// resolved to for THIS build.
    ///
    /// Measured, not authored: a corpus is a SELECTOR re-resolved every build, so its
    /// cardinality is a build product. It rides here because the dictionary-effect
    /// measurement is only interpretable beside it (see [`super::measure`]) and the
    /// terminal, which takes that measurement, cannot re-resolve the corpus without
    /// computing the same thing twice.
    pub corpus_sample_count: u64,
    /// `gmeow:measuredCorpusDigest` — the identity of the WHOLE corpus this build
    /// resolved, held-out members included, in canonical `blake3:` form.
    ///
    /// It rides on the SHIPPED realization so the corpus a dictionary answers to is a
    /// queryable fact rather than a claim in a maintainer's JSON: a consumer can see
    /// which corpus produced the bytes it is priming with, and the build refuses when
    /// the committed sweep evidence records a different one
    /// (`gmeow:MediumCorpusDrift`).
    pub corpus_digest: String,
    /// `gmeow:evidenceCorpusDigest` — the corpus identity the committed sweep evidence
    /// records for this dictionary, in canonical `blake3:` form.
    ///
    /// Equal to [`Self::corpus_digest`] when the evidence describes this build's corpus.
    /// An ordinary build may ship a realization where the two differ; it then trained at
    /// the declared point without current evidence, and `gmeow:evidenceCorpusStale` says
    /// so ([`Self::evidence_stale`]). A release build refuses that state before training.
    pub evidence_corpus_digest: String,
    /// Internal `blake3:<64 lowercase hex>` address, projected as a typed digest.
    pub content_digest: String,
    /// `gmeow:dictionaryByteLength` — what the trainer ACTUALLY returned, which may
    /// be under the requested target.
    pub byte_length: usize,
    /// `gmeow:zstdDictionaryId` — the `Dictionary_ID` every primed frame cites.
    pub zstd_dictionary_id: u32,
}

impl DictionaryRealization {
    /// `gmeow:evidenceCorpusStale`: whether the committed evidence describes a corpus
    /// other than the one this build resolved. Derived from the two digests rather than
    /// stored beside them, so the shipped flag cannot disagree with them.
    #[must_use]
    pub fn evidence_stale(&self) -> bool {
        self.evidence_corpus_digest != self.corpus_digest
    }

    /// The realization individual's IRI, derived from the dictionary id + version so
    /// two versions of one id never collide on one subject.
    #[must_use]
    pub fn iri(&self, def: &DictionaryDef) -> String {
        format!("{}realization/{}/{}", super::GMEOW, def.id, def.version)
    }
}

/// Measure a trained dictionary into its realization record.
///
/// `measured` is what the trainer ACTUALLY ran — the declared training point and the
/// corpus THIS build resolved. `evidence_corpus_digest` is the corpus identity the
/// committed sweep evidence records for the dictionary.
///
/// # Errors
/// The bytes do not parse as a finalized zstd dictionary (so no `Dictionary_ID`
/// exists to cite).
pub fn realize(
    def: &DictionaryDef,
    bytes: &[u8],
    measured: Measured,
    evidence_corpus_digest: String,
) -> Result<DictionaryRealization, gmeow_errors::Diag> {
    Ok(DictionaryRealization {
        dictionary: def.iri.clone(),
        version: def.version.clone(),
        strategy: measured.strategy,
        target_length: measured.target_length,
        corpus_sample_count: measured.corpus_sample_count,
        corpus_digest: measured.corpus_digest,
        evidence_corpus_digest,
        content_digest: blake3_digest(bytes),
        byte_length: bytes.len(),
        zstd_dictionary_id: super::train::zstd_dictionary_id(bytes)?,
    })
}

/// What the trainer ACTUALLY ran, handed to [`realize`] as one value.
///
/// Grouped rather than passed as three positionals so the two same-typed integers
/// (the target the trainer was given, the sample count the corpus resolved to) cannot
/// be transposed at a call site — they mean entirely different things and both are
/// plausible at either position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measured {
    /// The strategy that ran — the declared training point.
    pub strategy: DictionaryStrategy,
    /// The target length the trainer was given — likewise the declared point.
    pub target_length: usize,
    /// How many samples the trainer was actually handed on this build: the TRAINING
    /// side of the declared held-out split, not the whole resolved corpus.
    pub corpus_sample_count: u64,
    /// The identity of the WHOLE resolved corpus, held-out members included.
    pub corpus_digest: String,
}

/// Every emitted realization's version is still declared by the definition it
/// realizes (`logic:MediumDictionaryRetentionConstraint`).
///
/// Retiring a shipped version is a DATA-DESTROYING change: every artifact already
/// primed with it becomes undecodable the moment the version is dropped. So this is
/// never resolved by deleting the realization — the shipped bytes it describes still
/// exist.
///
/// # Errors
/// `MediumDictionaryRegression` for a realization whose definition no longer
/// declares its version (or no longer exists at all).
pub fn check_dictionary_retention(
    registry: &MediumRegistry,
    realizations: &[DictionaryRealization],
) -> Result<(), gmeow_errors::Diag> {
    for realization in realizations {
        let Some(def) = registry.dictionaries().get(&realization.dictionary) else {
            return Err(dictionary_regression(format!(
                "realization of <{}> version {:?} has no authored gmeow:CompressionDictionary at \
                 all — every artifact already primed with that version is now undecodable, and \
                 deleting the realization would not bring those bytes back",
                realization.dictionary, realization.version
            )));
        };
        if def.version != realization.version {
            return Err(dictionary_regression(format!(
                "realization of <{}> emits version {:?}, but its definition now declares only \
                 {:?} — retiring a shipped version orphans every artifact primed with it. Restore \
                 the dropped version rather than suppressing the check",
                realization.dictionary, realization.version, def.version
            )));
        }
    }
    Ok(())
}

/// Project realizations and envelopes into the [`MEDIUM_REGISTRY_GRAPH`] named
/// graph, as canonical quads in deterministic order.
///
/// # Errors
/// A realization whose authored definition is not registered, or a digest that is
/// not in canonical `blake3:<64 lowercase hex>` form (a malformed digest makes the
/// decoder's pre-priming comparison meaningless, so it is refused at emission rather
/// than shipped).
pub fn project(
    registry: &MediumRegistry,
    realizations: &[DictionaryRealization],
    envelopes: &[MediumEnvelope],
) -> Result<Vec<RdfQuad>, gmeow_errors::Diag> {
    let graph = RdfTerm::iri(MEDIUM_REGISTRY_GRAPH);
    let mut quads: Vec<RdfQuad> = Vec::new();
    let mut emit = |subject: &str, predicate: String, object: RdfTerm| {
        quads.push(RdfQuad::new(RdfTerm::iri(subject), predicate, object).in_graph(graph.clone()));
    };

    // One realization per dictionary in this emission, ordered independently of
    // the caller. Check conflicts before deduplication can discard evidence.
    let mut ordered = BTreeMap::new();
    for realization in realizations {
        if let Some(previous) = ordered.insert(realization.dictionary.as_str(), realization)
            && previous != realization
        {
            return Err(super::invalid_declaration(format!(
                "conflicting realization records describe dictionary <{}>",
                realization.dictionary
            )));
        }
    }
    for realization in ordered.into_values() {
        let def = registry
            .dictionaries()
            .get(&realization.dictionary)
            .ok_or_else(|| {
                super::invalid_declaration(format!(
                    "cannot project a realization of <{}>: it is not a registered \
                     gmeow:CompressionDictionary",
                    realization.dictionary
                ))
            })?;
        if !is_canonical_digest(&realization.content_digest) {
            return Err(super::digest_mismatch(format!(
                "realization of <{}> carries gmeow:dictionaryContentDigest {:?}, which is not \
                 written 'blake3:<64 lowercase hex>' — a decoder compares that literal against \
                 the dictionary it holds BEFORE priming, so a malformed value makes the primed \
                 decode unsafe",
                realization.dictionary, realization.content_digest
            )));
        }
        if !is_canonical_digest(&realization.corpus_digest) {
            return Err(super::digest_mismatch(format!(
                "realization of <{}> carries gmeow:measuredCorpusDigest {:?}, which is not \
                 written 'blake3:<64 lowercase hex>' — the committed sweep evidence is compared \
                 against that literal, and a free-form value could never match the corpus it \
                 claims to identify",
                realization.dictionary, realization.corpus_digest
            )));
        }
        if !is_canonical_digest(&realization.evidence_corpus_digest) {
            return Err(super::digest_mismatch(format!(
                "realization of <{}> carries gmeow:evidenceCorpusDigest {:?}, which is not \
                 written 'blake3:<64 lowercase hex>' — it is compared against \
                 gmeow:measuredCorpusDigest to state whether the committed evidence is stale",
                realization.dictionary, realization.evidence_corpus_digest
            )));
        }
        let subject = realization.iri(def);
        emit(
            &subject,
            RDF_TYPE.to_string(),
            RdfTerm::iri(gm("CompressionDictionaryRealization")),
        );
        emit(
            &subject,
            gm("realizesDictionary"),
            RdfTerm::iri(&realization.dictionary),
        );
        emit(
            &subject,
            gm("dictionaryVersion"),
            RdfTerm::literal(RdfLiteral::simple(&realization.version)),
        );
        // The MEASURED half of the definition/realization split. Deliberately NOT
        // `gmeow:dictionaryStrategy` / `gmeow:dictionaryTargetLength`: those two are
        // exactly-one on the AUTHORED definition and say what a human declared, while
        // these say what the build actually ran. One
        // predicate for both made the divergence unrecordable.
        emit(
            &subject,
            gm("measuredDictionaryStrategy"),
            RdfTerm::iri(realization.strategy.iri()),
        );
        emit(
            &subject,
            gm("measuredDictionaryTargetLength"),
            non_negative_integer(realization.target_length),
        );
        emit(
            &subject,
            gm("measuredCorpusSampleCount"),
            non_negative_integer(
                usize::try_from(realization.corpus_sample_count).unwrap_or(usize::MAX),
            ),
        );
        emit(
            &subject,
            gm("measuredCorpusDigest"),
            RdfTerm::literal(crate::projections::blake3_blob_literal(
                &realization.corpus_digest,
            )?),
        );
        emit(
            &subject,
            gm("evidenceCorpusDigest"),
            RdfTerm::literal(crate::projections::blake3_blob_literal(
                &realization.evidence_corpus_digest,
            )?),
        );
        emit(
            &subject,
            gm("evidenceCorpusStale"),
            RdfTerm::literal(RdfLiteral::typed(
                if realization.evidence_stale() {
                    "true"
                } else {
                    "false"
                },
                XSD_BOOLEAN,
            )),
        );
        emit(
            &subject,
            gm("dictionaryContentDigest"),
            RdfTerm::literal(crate::projections::blake3_blob_literal(
                &realization.content_digest,
            )?),
        );
        emit(
            &subject,
            gm("dictionaryByteLength"),
            non_negative_integer(realization.byte_length),
        );
        emit(
            &subject,
            gm("zstdDictionaryId"),
            non_negative_integer(realization.zstd_dictionary_id as usize),
        );
    }

    // Envelopes, in canonical frame order for the same reason.
    let ordered: BTreeMap<&str, &MediumEnvelope> =
        envelopes.iter().map(|e| (e.frame.as_str(), e)).collect();
    for envelope in ordered.into_values() {
        for (label, digest) in [
            ("gmeow:strataDigest", &envelope.strata_digest),
            ("gmeow:contentDigest", &envelope.content_digest),
        ] {
            if !is_canonical_digest(digest) {
                return Err(super::digest_mismatch(format!(
                    "envelope for frame <{}> carries {label} {digest:?}, which is not written \
                     'blake3:<64 lowercase hex>'",
                    envelope.frame
                )));
            }
        }
        let subject = envelope_iri(envelope);
        emit(
            &subject,
            RDF_TYPE.to_string(),
            RdfTerm::iri(gm("MediumEnvelope")),
        );
        emit(
            &subject,
            gm("envelopePayloadFrame"),
            RdfTerm::iri(&envelope.frame),
        );
        emit(
            &subject,
            gm("envelopeSchema"),
            RdfTerm::iri(&envelope.schema),
        );
        emit(
            &subject,
            gm("envelopeMedium"),
            RdfTerm::iri(&envelope.medium),
        );
        if let Some(dictionary) = &envelope.dictionary {
            emit(&subject, gm("envelopeDictionary"), RdfTerm::iri(dictionary));
        }
        emit(
            &subject,
            gm("envelopeDigestStratum"),
            RdfTerm::iri(envelope.stratum.iri()),
        );
        emit(
            &subject,
            gm("strataDigest"),
            RdfTerm::literal(crate::projections::blake3_blob_literal(
                &envelope.strata_digest,
            )?),
        );
        emit(
            &subject,
            gm("contentDigest"),
            RdfTerm::literal(crate::projections::blake3_blob_literal(
                &envelope.content_digest,
            )?),
        );
        let canon = &envelope.canon_profile;
        emit(
            &subject,
            gm("canonProfileId"),
            RdfTerm::literal(RdfLiteral::simple(&canon.profile_id)),
        );
        emit(
            &subject,
            gm("canonProfileVersion"),
            non_negative_integer(canon.profile_version as usize),
        );
        emit(
            &subject,
            gm("canonPresentationId"),
            RdfTerm::literal(RdfLiteral::simple(&canon.presentation_id)),
        );
        emit(
            &subject,
            gm("canonPresentationVersion"),
            non_negative_integer(canon.presentation_version as usize),
        );
    }

    Ok(quads)
}

/// Read the per-dictionary `gmeow:measuredCorpusSampleCount` back off an emitted
/// `graph/medium-registry` projection, keyed by `gmeow:dictionaryId`.
///
/// READ BACK rather than recomputed. The count is a property of the corpus THIS build
/// resolved, and the terminal — where the dictionary-effect measurement is taken —
/// has no corpus to re-resolve: re-deriving it there would either read the previous
/// build's bytes off disk or duplicate the producer's whole selector evaluation, and
/// the two copies could then disagree about a number that ships as ontology content.
///
/// # Errors
/// A realization whose `gmeow:realizesDictionary` is not a registered dictionary, or a
/// count that is not a non-negative integer. Both are declaration defects in a graph
/// this build itself produced, so neither is defaultable.
pub fn corpus_sample_counts(
    registry: &MediumRegistry,
    graph: &purrdf::RdfDataset,
) -> Result<BTreeMap<String, u64>, gmeow_errors::Diag> {
    use purrdf::RdfTerm as T;

    let quads = purrdf::flat_rdf_quads_from_dataset(graph);
    let realizations: Vec<&str> = quads
        .iter()
        .filter(|q| {
            q.predicate == RDF_TYPE && q.object == T::iri(gm("CompressionDictionaryRealization"))
        })
        .filter_map(|q| match &q.subject {
            T::Iri(iri) => Some(iri.as_str()),
            _ => None,
        })
        .collect();

    let mut out: BTreeMap<String, u64> = BTreeMap::new();
    for subject in realizations {
        let definition = quads
            .iter()
            .find(|q| q.subject == T::iri(subject) && q.predicate == gm("realizesDictionary"))
            .and_then(|q| match &q.object {
                T::Iri(iri) => Some(iri.clone()),
                _ => None,
            })
            .ok_or_else(|| {
                super::invalid_declaration(format!(
                    "the realization <{subject}> carries no gmeow:realizesDictionary, so its \
                     measured corpus size names no dictionary"
                ))
            })?;
        let def = registry.dictionaries().get(&definition).ok_or_else(|| {
            super::invalid_declaration(format!(
                "the realization <{subject}> realizes <{definition}>, which is not a registered \
                 gmeow:CompressionDictionary"
            ))
        })?;
        let count = quads
            .iter()
            .find(|q| {
                q.subject == T::iri(subject) && q.predicate == gm("measuredCorpusSampleCount")
            })
            .and_then(|q| match &q.object {
                T::Literal(literal) => Some(literal.lexical_form.clone()),
                _ => None,
            })
            .ok_or_else(|| {
                super::invalid_declaration(format!(
                    "the realization <{subject}> carries no gmeow:measuredCorpusSampleCount — the \
                     dictionary-effect measurement is only interpretable beside the size of the \
                     corpus the dictionary was trained over"
                ))
            })?;
        let parsed: u64 = count.parse().map_err(|_| {
            super::invalid_declaration(format!(
                "<{subject}> gmeow:measuredCorpusSampleCount {count:?} is not a non-negative \
                 integer"
            ))
        })?;
        out.insert(def.id.clone(), parsed);
    }
    Ok(out)
}

/// What a caller requires of a bundle's recorded dictionary evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceRequirement {
    /// Refuse only a realization that is positively flagged stale. A bundle with no
    /// dictionary evidence records is not stale, so it passes: the form a consumer uses
    /// for a release built before the records existed.
    RefuseStale,
    /// Also require the records themselves: the bundle must declare dictionaries and
    /// carry a realization for each. The form the release lanes use, because absent
    /// records cannot show that the evidence is current.
    RequireRecords,
}

/// The value of an `xsd:boolean` lexical form: `true` and `1` are true, `false` and `0`
/// are false, and anything else is not a boolean. Both evidence readers use it, so a
/// stale flag means the same thing to the tolerant and the strict form.
#[must_use]
fn xsd_boolean(lexical: &str) -> Option<bool> {
    match lexical {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

/// Describe every realization the bundle itself flags `gmeow:evidenceCorpusStale true`,
/// read tolerantly (only the flag and the two digests, as recorded) so a bundle that
/// predates part of the record shape is never misread as stale.
fn positively_stale(dataset: &purrdf::RdfDataset) -> Vec<String> {
    use purrdf::RdfTerm as T;
    let quads = purrdf::flat_rdf_quads_from_dataset(dataset);
    let literal = |subject: &RdfTerm, local: &str| -> String {
        quads
            .iter()
            .find(|q| &q.subject == subject && q.predicate == gm(local))
            .map_or_else(
                || "<not recorded>".to_string(),
                |q| match &q.object {
                    T::Literal(literal) => literal.lexical_form.clone(),
                    other => format!("{other:?}"),
                },
            )
    };
    let mut stale: Vec<String> = quads
        .iter()
        .filter(|q| q.predicate == gm("evidenceCorpusStale"))
        .filter(
            |q| matches!(&q.object, T::Literal(l) if xsd_boolean(&l.lexical_form) == Some(true)),
        )
        .map(|q| {
            let dictionary = quads
                .iter()
                .find(|d| d.subject == q.subject && d.predicate == gm("realizesDictionary"))
                .map_or_else(
                    || format!("{:?}", q.subject),
                    |d| match &d.object {
                        T::Iri(iri) => iri.clone(),
                        other => format!("{other:?}"),
                    },
                );
            let dictionary = quads
                .iter()
                .find(|d| {
                    d.predicate == gm("dictionaryId") && RdfTerm::iri(&dictionary) == d.subject
                })
                .and_then(|d| match &d.object {
                    T::Literal(literal) => Some(literal.lexical_form.clone()),
                    _ => None,
                })
                .unwrap_or(dictionary);
            format!(
                "{dictionary}: the sweep evidence was measured over corpus {} but the dictionary \
                 was trained from corpus {}",
                literal(&q.subject, "evidenceCorpusDigest"),
                literal(&q.subject, "measuredCorpusDigest"),
            )
        })
        .collect();
    stale.sort();
    stale.dedup();
    stale
}

/// Refuse a bundle whose dictionary evidence is not current, from the bundle's OWN
/// recorded terms.
///
/// A release ships dictionaries whose sweep evidence was measured over the corpus they
/// were trained from, so no realization may carry `gmeow:evidenceCorpusStale true`
/// ([`EvidenceRequirement::RefuseStale`]). With [`EvidenceRequirement::RequireRecords`]
/// the bundle must also declare dictionaries and carry a realization for each.
///
/// # Errors
/// `MediumCorpusDrift` naming every stale dictionary with both digests and, under
/// `RequireRecords`, the dictionaries that have no realization; under `RequireRecords`
/// also a bundle with no readable registry or a malformed realization.
pub fn require_current_evidence(
    dataset: &purrdf::RdfDataset,
    requirement: EvidenceRequirement,
) -> Result<(), gmeow_errors::Diag> {
    let mut problems: Vec<String> = Vec::new();
    let stale = positively_stale(dataset);
    if !stale.is_empty() {
        problems.push(format!("stale evidence ({})", stale.join("; ")));
    }
    if requirement == EvidenceRequirement::RequireRecords {
        let registry = MediumRegistry::from_dataset(dataset)?;
        if registry.dictionaries().is_empty() {
            problems.push(
                "the bundle declares no gmeow:CompressionDictionary, so it carries no dictionary \
                 evidence to show is current"
                    .to_string(),
            );
        } else {
            let realized = realizations(dataset)?;
            let missing: Vec<&str> = registry
                .dictionaries()
                .values()
                .filter(|def| !realized.contains_key(&def.iri))
                .map(|def| def.id.as_str())
                .collect();
            if !missing.is_empty() {
                problems.push(format!(
                    "no gmeow:CompressionDictionaryRealization for {missing:?}"
                ));
            }
        }
    }
    if problems.is_empty() {
        return Ok(());
    }
    Err(super::corpus_drift(format!(
        "the bundle's own dictionary records do not show current evidence: {}. A release is \
         built with `--profile release` (`make release`), which refuses stale evidence; \
         re-run `make maint-medium-sweep`, commit the table, and rebuild",
        problems.join("; ")
    )))
}

/// Read the emitted `gmeow:CompressionDictionaryRealization` records back off a folded
/// artifact, keyed by the authored dictionary IRI they realize.
///
/// READ BACK rather than recomputed, for the same reason as [`corpus_sample_counts`]:
/// a consumer holding only the bundle has no trainer to re-run, and a second derivation
/// could disagree with the bytes the header actually pins.
///
/// # Errors
/// A realization missing `gmeow:realizesDictionary`, or one whose byte length /
/// `Dictionary_ID` is not a non-negative integer. All three are declaration defects in
/// a graph the build itself produced, so none is defaultable.
pub fn realizations(
    graph: &purrdf::RdfDataset,
) -> Result<BTreeMap<String, DictionaryRealization>, gmeow_errors::Diag> {
    use purrdf::RdfTerm as T;

    let quads = purrdf::flat_rdf_quads_from_dataset(graph);
    let subjects: Vec<&str> = quads
        .iter()
        .filter(|q| {
            q.predicate == RDF_TYPE && q.object == T::iri(gm("CompressionDictionaryRealization"))
        })
        .filter_map(|q| match &q.subject {
            T::Iri(iri) => Some(iri.as_str()),
            _ => None,
        })
        .collect();

    let mut out = BTreeMap::new();
    for subject in subjects {
        let iri_of = |predicate: &str| -> Option<String> {
            quads
                .iter()
                .find(|q| q.subject == T::iri(subject) && q.predicate == gm(predicate))
                .and_then(|q| match &q.object {
                    T::Iri(iri) => Some(iri.clone()),
                    _ => None,
                })
        };
        let literal_of = |predicate: &str| -> Option<String> {
            quads
                .iter()
                .find(|q| q.subject == T::iri(subject) && q.predicate == gm(predicate))
                .and_then(|q| match &q.object {
                    T::Literal(literal) => Some(literal.lexical_form.clone()),
                    _ => None,
                })
        };
        let required =
            |value: Option<String>, predicate: &str| -> Result<String, gmeow_errors::Diag> {
                value.ok_or_else(|| {
                    super::invalid_declaration(format!(
                        "the realization <{subject}> carries no gmeow:{predicate} — a realization \
                     missing a measured coordinate is a DIFFERENT record, not a weaker one"
                    ))
                })
            };
        let dictionary = required(iri_of("realizesDictionary"), "realizesDictionary")?;
        let strategy_iri = required(
            iri_of("measuredDictionaryStrategy"),
            "measuredDictionaryStrategy",
        )?;
        let strategy = DictionaryStrategy::from_iri(&strategy_iri).ok_or_else(|| {
            super::invalid_declaration(format!(
                "the realization <{subject}> names gmeow:measuredDictionaryStrategy \
                 <{strategy_iri}>, which is not a declared gmeow:DictionaryStrategy"
            ))
        })?;
        let number = |predicate: &str| -> Result<u64, gmeow_errors::Diag> {
            let lexical = required(literal_of(predicate), predicate)?;
            lexical.parse::<u64>().map_err(|_| {
                super::invalid_declaration(format!(
                    "<{subject}> gmeow:{predicate} {lexical:?} is not a non-negative integer"
                ))
            })
        };
        let realization = DictionaryRealization {
            dictionary: dictionary.clone(),
            version: required(literal_of("dictionaryVersion"), "dictionaryVersion")?,
            strategy,
            target_length: usize::try_from(number("measuredDictionaryTargetLength")?)
                .unwrap_or(usize::MAX),
            corpus_sample_count: number("measuredCorpusSampleCount")?,
            corpus_digest: blake3_digest_value(&quads, subject, "measuredCorpusDigest")?,
            evidence_corpus_digest: blake3_digest_value(&quads, subject, "evidenceCorpusDigest")?,
            content_digest: blake3_digest_value(&quads, subject, "dictionaryContentDigest")?,
            byte_length: usize::try_from(number("dictionaryByteLength")?).unwrap_or(usize::MAX),
            zstd_dictionary_id: u32::try_from(number("zstdDictionaryId")?).unwrap_or(u32::MAX),
        };
        let stale = required(literal_of("evidenceCorpusStale"), "evidenceCorpusStale")?;
        let Some(stale) = xsd_boolean(&stale) else {
            return Err(super::invalid_declaration(format!(
                "<{subject}> gmeow:evidenceCorpusStale {stale:?} is not an xsd:boolean"
            )));
        };
        if stale != realization.evidence_stale() {
            return Err(super::invalid_declaration(format!(
                "<{subject}> states gmeow:evidenceCorpusStale {stale}, but its \
                 gmeow:evidenceCorpusDigest and gmeow:measuredCorpusDigest say the opposite"
            )));
        }
        if out
            .get(&dictionary)
            .is_some_and(|previous| previous != &realization)
        {
            return Err(super::invalid_declaration(format!(
                "conflicting realization records describe dictionary <{dictionary}>"
            )));
        }
        out.insert(dictionary, realization);
    }
    Ok(out)
}

/// Admit the complete BLAKE3 literal before recovering its internal blob address.
fn blake3_digest_value(
    quads: &[RdfQuad],
    subject: &str,
    local: &str,
) -> Result<String, gmeow_errors::Diag> {
    let predicate = gm(local);
    let mut digest: Option<String> = None;
    for quad in quads {
        if quad.subject != RdfTerm::iri(subject) || quad.predicate != predicate {
            continue;
        }
        let value = purrdf::TermValue::from_rdf_term(&quad.object);
        let (algorithm, hex) = crate::projections::admit_content_digest(&value)?;
        if algorithm != crate::projections::DigestAlgorithm::Blake3 {
            return Err(super::digest_mismatch(format!(
                "record <{subject}> requires a BLAKE3-256 {local}"
            )));
        }
        let address = format!("blake3:{hex}");
        if let Some(previous) = &digest
            && previous != &address
        {
            return Err(super::digest_mismatch(format!(
                "record <{subject}> carries conflicting {local} values"
            )));
        }
        digest = Some(address);
    }
    digest.ok_or_else(|| {
        super::invalid_declaration(format!("record <{subject}> carries no gmeow:{local}"))
    })
}

/// Select the registry's native rows without copying the rest of the artifact.
pub(crate) fn registry_records(
    dataset: &RdfDataset,
) -> impl Iterator<Item = (RecordKind, QuadIds)> + '_ {
    dataset
        .term_id_by_iri(MEDIUM_REGISTRY_GRAPH)
        .into_iter()
        .flat_map(move |graph| {
            let graph = GraphMatch::Named(graph);
            dataset
                .quads_for_pattern(None, None, None, graph)
                .map(|row| (RecordKind::Ordinary, row))
                .chain(
                    dataset
                        .reifier_quads_in_graph(graph)
                        .map(|row| (RecordKind::Reifier, row)),
                )
                .chain(
                    dataset
                        .annotation_quads_in_graph(graph)
                        .map(|row| (RecordKind::Annotation, row)),
                )
        })
}

/// IRI subjects declared as medium envelopes in the registry graph.
pub(crate) fn envelope_subjects(dataset: &RdfDataset) -> BTreeSet<TermId> {
    let Some(predicate) = dataset.term_id_by_iri(RDF_TYPE) else {
        return BTreeSet::new();
    };
    let Some(class) = dataset.term_id_by_iri(&gm("MediumEnvelope")) else {
        return BTreeSet::new();
    };
    registry_records(dataset)
        .filter(|(_, row)| row.p == predicate && row.o == class)
        .map(|(_, row)| row.s)
        .filter(|id| matches!(dataset.resolve(*id), TermRef::Iri(_)))
        .collect()
}

/// Read the emitted `gmeow:MediumEnvelope` records back off a folded artifact.
///
/// The inverse of the envelope half of [`project`], and the door
/// [`super::inspect::verify`] opens every envelope through: a digest that is never
/// re-derived from the bytes it claims to commit to is a comment.
///
/// # Errors
/// An envelope missing one of its six payload coordinates (`invalid_declaration`) or any of
/// its four canonical-profile coordinates (`MediumProfileMismatch`), or naming a
/// `gmeow:DigestStratum` individual the vocabulary does not declare.
pub fn envelopes(dataset: &RdfDataset) -> Result<Vec<MediumEnvelope>, gmeow_errors::Diag> {
    use purrdf::RdfTerm as T;

    let subjects = envelope_subjects(dataset);
    let quads = registry_records(dataset)
        .filter(|(_, row)| subjects.contains(&row.s))
        .map(|(_, row)| {
            let TermRef::Iri(predicate) = dataset.resolve(row.p) else {
                return Err(super::invalid_declaration(
                    "medium envelope predicate must be an IRI",
                ));
            };
            Ok(RdfQuad::new(
                dataset.to_owned_term(row.s),
                predicate,
                dataset.to_owned_term(row.o),
            ))
        })
        .collect::<Result<Vec<_>, gmeow_errors::Diag>>()?;

    let mut out = Vec::with_capacity(subjects.len());
    for subject in subjects.iter().filter_map(|id| match dataset.resolve(*id) {
        TermRef::Iri(iri) => Some(iri),
        _ => None,
    }) {
        let iri_of = |predicate: &str| -> Option<String> {
            quads
                .iter()
                .find(|q| q.subject == T::iri(subject) && q.predicate == gm(predicate))
                .and_then(|q| match &q.object {
                    T::Iri(iri) => Some(iri.clone()),
                    _ => None,
                })
        };
        let required =
            |value: Option<String>, predicate: &str| -> Result<String, gmeow_errors::Diag> {
                value.ok_or_else(|| {
                    super::invalid_declaration(format!(
                        "the envelope <{subject}> carries no gmeow:{predicate} — ten of the eleven \
                     envelope fields are unconditionally exactly-one (the four canonical-profile \
                     coordinates are read separately), because a projection \
                     missing a coordinate is a different claim rather than a weaker one"
                    ))
                })
            };
        let canon_profile = read_canon_profile(&quads, subject)?;
        let stratum_iri = required(iri_of("envelopeDigestStratum"), "envelopeDigestStratum")?;
        let stratum = if stratum_iri == DigestStratum::WholePayload.iri() {
            DigestStratum::WholePayload
        } else if stratum_iri == DigestStratum::PayloadExcludingMediumEnvelope.iri() {
            DigestStratum::PayloadExcludingMediumEnvelope
        } else {
            return Err(super::invalid_declaration(format!(
                "the envelope <{subject}> names gmeow:envelopeDigestStratum <{stratum_iri}>, \
                 which is not a declared gmeow:DigestStratum — a digest over an unnamed region \
                 commits to nothing a reader can recompute"
            )));
        };
        out.push(MediumEnvelope {
            frame: required(iri_of("envelopePayloadFrame"), "envelopePayloadFrame")?,
            schema: required(iri_of("envelopeSchema"), "envelopeSchema")?,
            medium: required(iri_of("envelopeMedium"), "envelopeMedium")?,
            dictionary: iri_of("envelopeDictionary"),
            stratum,
            strata_digest: blake3_digest_value(&quads, subject, "strataDigest")?,
            content_digest: blake3_digest_value(&quads, subject, "contentDigest")?,
            canon_profile,
        });
    }
    out.sort();
    Ok(out)
}

/// Read the canonical profile an envelope records, refusing an envelope that records none.
///
/// A missing or malformed coordinate is refused as a profile mismatch rather than
/// defaulted to the profile this build implements: assuming the reader's own profile
/// would turn an unmarked artifact into a silent claim about how its digests were made.
fn read_canon_profile(
    quads: &[RdfQuad],
    subject: &str,
) -> Result<CanonProfileMarker, gmeow_errors::Diag> {
    use purrdf::RdfTerm as T;

    let literal_of = |local: &str| -> Result<String, gmeow_errors::Diag> {
        quads
            .iter()
            .find(|q| q.subject == T::iri(subject) && q.predicate == gm(local))
            .and_then(|q| match &q.object {
                T::Literal(literal) => Some(literal.lexical_form.clone()),
                _ => None,
            })
            .ok_or_else(|| {
                super::profile_mismatch(format!(
                    "the envelope <{subject}> records no gmeow:{local} — an unmarked envelope \
                     does not say which canonical profile its digests were produced under, so \
                     it is refused rather than assumed to match this reader; regenerate the \
                     artifact with a build that records the profile"
                ))
            })
    };
    let version_of = |local: &str| -> Result<u32, gmeow_errors::Diag> {
        let lexical = literal_of(local)?;
        lexical.parse::<u32>().map_err(|_| {
            super::profile_mismatch(format!(
                "the envelope <{subject}> records gmeow:{local} {lexical:?}, which is not a \
                 non-negative integer version"
            ))
        })
    };
    Ok(CanonProfileMarker {
        profile_id: literal_of("canonProfileId")?,
        profile_version: version_of("canonProfileVersion")?,
        presentation_id: literal_of("canonPresentationId")?,
        presentation_version: version_of("canonPresentationVersion")?,
    })
}

/// The envelope individual's IRI: derived from the frame it describes, so an
/// envelope is addressable from the frame and two envelopes over one frame collapse
/// onto one subject rather than accumulating.
fn envelope_iri(envelope: &MediumEnvelope) -> String {
    format!(
        "{}envelope/{}",
        super::GMEOW,
        blake3_digest(envelope.frame.as_bytes())
            .strip_prefix("blake3:")
            .expect("blake3_digest always carries the prefix")
    )
}

fn gm(local: &str) -> String {
    format!("{}{local}", super::GMEOW)
}

fn non_negative_integer(value: usize) -> RdfTerm {
    RdfTerm::literal(RdfLiteral::typed(
        value.to_string(),
        XSD_NON_NEGATIVE_INTEGER,
    ))
}

#[path = "rdf.tests.rs"]
#[cfg(test)]
mod tests;
