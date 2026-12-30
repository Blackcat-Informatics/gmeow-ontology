// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The product identity of the snapshot carrier, derived without labelling it again.
//!
//! The certified carrier is the composition the coherence certificate covers plus the
//! certificate itself. The certificate already needs the canonical flat digest of that
//! composition, so the product identity folds that digest with the certificate text and
//! with the carrier facts the flat document cannot express:
//!
//! * every IRI-named graph, because the document has no line for an empty graph;
//! * which rows of a reifier are ordinary statements, because the document spells a
//!   reifier binding and an annotation exactly as it spells an ordinary quad;
//! * the typed handle commitments.
//!
//! A carrier fact this identity cannot bind is refused. It is never left out silently.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use gmeow_action_cache::content_digest;
use purrdf::{PipelineBundle, RdfDataset, TermId, TermRef};
use purrdf_hash::Domain;
use purrdf_hash::fixed::FixedState;

use crate::bundle::PipelineHandle;
use crate::error::CarrierDigest;
use crate::handle_identity::{HandleCommitment, typed_digest};

/// Versioned domain of the derived snapshot product identity.
const SNAPSHOT_PRODUCT_DOMAIN: Domain = Domain::new(b"snapshot-product-v1");

const RDF_REIFIES: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#reifies";

/// The content digests of the two parts a certified carrier is composed of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertifiedContent {
    composition: String,
    certificate: String,
}

impl CertifiedContent {
    /// `composition` is the canonical flat digest of the carrier before the certificate
    /// joins it, and `certificate_nquads` the complete text of the rows that join it.
    pub(crate) fn new(composition: String, certificate_nquads: &str) -> Self {
        Self {
            composition,
            certificate: content_digest(&[certificate_nquads.as_bytes()]),
        }
    }
}

/// A snapshot bundle ready for publication, with the digests its identity derives from.
///
/// The bundle's dataset must be exactly the composition and certificate that `content`
/// names.
#[derive(Debug)]
pub struct SnapshotPreparation {
    pub(crate) bundle: Arc<PipelineBundle<PipelineHandle>>,
    pub(crate) content: CertifiedContent,
}

fn refused(reason: &str) -> gmeow_errors::Diag {
    gmeow_errors::Diag::of_kind(CarrierDigest::new(format!(
        "the snapshot product identity cannot bind {reason}"
    )))
}

/// The product digest of a prepared snapshot. It canonicalizes nothing.
///
/// Equal digests mean isomorphic carriers with equal statement roles, named graphs and
/// typed handles.
///
/// # Errors
/// [`CarrierDigest`] for a sidecar, an unnamed empty graph, or a statement role the
/// identity cannot bind, and the reserved-spelling refusal of the flat canonical form.
pub(crate) fn snapshot_product_digest(
    bundle: &PipelineBundle<PipelineHandle>,
    content: &CertifiedContent,
    handles: &BTreeMap<String, HandleCommitment>,
) -> Result<String, gmeow_errors::Diag> {
    if !bundle.lookaside().is_empty() || bundle.blobs().iter().next().is_some() {
        return Err(refused("a lookaside record or a stored blob"));
    }
    if !bundle.provenance().public_projection().is_empty() {
        return Err(refused("a provenance occurrence"));
    }
    let dataset = bundle.dataset();
    crate::stages::carrier::require_native_stratum_roles(dataset)?;
    require_named_empty_graphs(dataset)?;
    let handles: Vec<(&str, &str)> = handles
        .values()
        .map(|binding| (binding.identity.as_str(), binding.digest.as_str()))
        .collect();
    let fields = typed_digest(&(
        &content.composition,
        &content.certificate,
        bundle.named_graph_iris(),
        ordinary_reifier_rows(dataset)?,
        handles,
    ));
    Ok(content_digest(&[
        SNAPSHOT_PRODUCT_DOMAIN.as_bytes(),
        fields.as_bytes(),
    ]))
}

/// Refuse a declared graph that has no row and no IRI: nothing else names it.
fn require_named_empty_graphs(dataset: &RdfDataset) -> Result<(), gmeow_errors::Diag> {
    let mut unnamed: BTreeSet<TermId> = dataset
        .named_graphs()
        .filter(|&graph| !matches!(dataset.resolve(graph), TermRef::Iri(_)))
        .collect();
    if unnamed.is_empty() {
        return Ok(());
    }
    let used = dataset
        .quads()
        .map(|quad| quad.g)
        .chain(dataset.reifiers_with_graph().map(|(_, _, graph)| graph))
        .chain(
            dataset
                .annotations_with_graph()
                .map(|(_, _, _, graph)| graph),
        );
    for graph in used.flatten() {
        unnamed.remove(&graph);
    }
    if unnamed.is_empty() {
        Ok(())
    } else {
        Err(refused("an empty graph named by a blank node"))
    }
}

/// The graph, reifier and predicate that name one group of rows.
type RowGroup<'a> = (Option<&'a str>, &'a str, &'a str);

/// The `(graph, reifier, predicate)` groups whose rows are ordinary statements, sorted.
///
/// The flat document shows which subjects are reifiers in which graph. A row of such a
/// subject is an annotation unless its group is listed here, so the document and this
/// list together determine the role of every row. A role outside that rule is refused.
fn ordinary_reifier_rows(dataset: &RdfDataset) -> Result<Vec<RowGroup<'_>>, gmeow_errors::Diag> {
    let reifiers: HashSet<(Option<TermId>, TermId), FixedState> = dataset
        .reifiers_with_graph()
        .map(|(reifier, _, graph)| (graph, reifier))
        .collect();
    let reifies = dataset.term_id_by_iri(RDF_REIFIES);
    let spells_binding = |predicate: TermId, object: TermId| {
        Some(predicate) == reifies && matches!(dataset.resolve(object), TermRef::Triple { .. })
    };

    let mut annotated: HashSet<(Option<TermId>, TermId, TermId), FixedState> = HashSet::default();
    for (reifier, predicate, object, graph) in dataset.annotations_with_graph() {
        if spells_binding(predicate, object) {
            return Err(refused("an annotation that spells a reifier binding"));
        }
        if !reifiers.contains(&(graph, reifier)) {
            return Err(refused(
                "an annotation whose subject has no reifier binding in its graph",
            ));
        }
        annotated.insert((graph, reifier, predicate));
    }

    let mut ordinary: BTreeSet<(Option<TermId>, TermId, TermId)> = BTreeSet::new();
    for quad in dataset.quads() {
        if spells_binding(quad.p, quad.o) {
            return Err(refused("an ordinary quad that spells a reifier binding"));
        }
        if !reifiers.contains(&(quad.g, quad.s)) {
            continue;
        }
        let group = (quad.g, quad.s, quad.p);
        if annotated.contains(&group) {
            return Err(refused(
                "a reifier that holds one predicate both as annotations and as ordinary quads",
            ));
        }
        ordinary.insert(group);
    }

    let name = |term: TermId| match dataset.resolve(term) {
        TermRef::Iri(iri) => Ok(iri),
        _ => Err(refused(
            "an ordinary quad of a reifier when the reifier or its graph is a blank node",
        )),
    };
    let mut rows = ordinary
        .into_iter()
        .map(|(graph, reifier, predicate)| {
            Ok((
                graph.map(name).transpose()?,
                name(reifier)?,
                name(predicate)?,
            ))
        })
        .collect::<Result<Vec<_>, gmeow_errors::Diag>>()?;
    rows.sort_unstable();
    Ok(rows)
}
