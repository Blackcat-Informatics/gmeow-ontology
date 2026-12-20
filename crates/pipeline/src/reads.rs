// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Declared and recorded reads of one stage product by one consumer.
//!
//! A dependency edge of the build graph says more than "this stage runs after that one".
//! It says which lanes of the producer's product the consumer reads. The authored
//! pipeline description declares that read set on the edge; the scheduler hands the
//! consumer a view of the product that records each access made through the lane
//! accessors (`bundle`, `handle`, `rep_blob`, `dataset`, `dataset_arc`, `artifact`,
//! `artifacts`, `artifact_refs`, `span_index`); and the recorded reads are compared with
//! the declaration when the stage returns. A read the edge does not
//! declare and a declared read the stage never made are both failures, so the graph a
//! plan is derived from is the graph the stage bodies execute.
//!
//! The reads a stage body made are recorded on its stage receipt
//! ([`crate::cache::ReceiptReads`]), outside the action key, so a stage served from the cache
//! re-serves the reads recorded when it ran, and a receipt written before reads were recorded
//! states that none were. [`crate::run_record`] publishes them as RDF 1.2, and the
//! `logic:Constraint`s of the pipeline slice grade that record through the native engine
//! (`gmeow-dev pipeline-run-grade`): no dataflow edge of `gmeow:pipeline-build` lacks a recorded
//! read, and no product lacks a reader or an exit. The grade is edge-level: an edge is read
//! when its consumer read any lane of it, or when it declares identity only. This module's
//! lane-level comparison stays the enforcing check of every run.
//!
//! The declaration also decides retention. A product keeps its carrier until the last
//! consumer whose edge declares a carrier read has run. An internal `pipeline/` artifact
//! that any consumer in the run declares is kept through every release of its producer
//! until the run ends, whether or not that consumer has run yet. In an enforcing
//! run that releases carriers, named representation bytes remain live through
//! their last declared reader or a whole-carrier reader, and while another
//! visible lookaside record references the same digest.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

use crate::cache::{ReceiptEdgeReads, ReceiptReads};
use crate::node::GMEOW;

/// One readable lane of a stage product.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Read {
    /// The whole carrier through the raw bundle: dataset, typed handles,
    /// representation blobs, lookaside records and provenance.
    Carrier,
    /// The frozen dataset.
    Dataset,
    /// One typed handle, by its key.
    Handle(String),
    /// One representation blob, by its lane label.
    BlobRep(String),
    /// One byte artifact, by its exact logical path.
    Artifact(String),
    /// The whole committed byte-artifact lane.
    AllArtifacts,
    /// No lane: the edge orders the two stages and folds the producer's identity into
    /// the consumer's cache key. Declared explicitly, so an edge that carries no data is
    /// a visible decision and never an unread dependency.
    Identity,
}

impl Read {
    /// Whether this read needs the producer's live carrier. Byte artifacts survive the
    /// carrier's release (internal ones when a consumer declares them), so they do not.
    #[must_use]
    pub const fn needs_carrier(&self) -> bool {
        matches!(
            self,
            Self::Carrier | Self::Dataset | Self::Handle(_) | Self::BlobRep(_)
        )
    }

    /// Whether a declaration of `self` permits the access `other`.
    ///
    /// The whole byte-artifact lane covers COMMITTED artifacts only. An internal
    /// `pipeline/` artifact is permitted only by a declaration that names its exact path,
    /// because retention keeps an internal artifact only when it is named.
    #[must_use]
    pub fn covers(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Carrier, access) => access.needs_carrier(),
            (Self::AllArtifacts, Self::Artifact(path)) => !is_internal_artifact(path),
            (Self::AllArtifacts, Self::AllArtifacts) => true,
            (Self::Identity, _) | (_, Self::Identity) => false,
            (declared, access) => declared == access,
        }
    }

    /// The Turtle predicate-object pair that declares this read on a
    /// `gmeow:BuildDataFlow` edge.
    #[must_use]
    pub fn turtle(&self) -> String {
        match self {
            Self::Carrier => "gmeow:flowReadsLane gmeow:laneCarrier".to_owned(),
            Self::Dataset => "gmeow:flowReadsLane gmeow:laneDataset".to_owned(),
            Self::AllArtifacts => "gmeow:flowReadsLane gmeow:laneAllArtifacts".to_owned(),
            Self::Identity => "gmeow:flowReadsLane gmeow:laneIdentity".to_owned(),
            Self::Handle(key) => format!("gmeow:flowReadsHandle <{key}>"),
            Self::BlobRep(rep) => format!("gmeow:flowReadsBlobRep {rep:?}"),
            Self::Artifact(path) => format!("gmeow:flowReadsArtifact {path:?}"),
        }
    }

    /// The spelling of this read on a stage receipt: a lane name, or a lane name and its key.
    #[must_use]
    pub fn record(&self) -> String {
        match self {
            Self::Carrier => "carrier".to_owned(),
            Self::Dataset => "dataset".to_owned(),
            Self::AllArtifacts => "all-artifacts".to_owned(),
            Self::Identity => "identity".to_owned(),
            Self::Handle(key) => format!("handle:{key}"),
            Self::BlobRep(rep) => format!("blob-rep:{rep}"),
            Self::Artifact(path) => format!("artifact:{path}"),
        }
    }

    /// Parse the receipt spelling written by [`Self::record`].
    #[must_use]
    pub fn from_record(text: &str) -> Option<Self> {
        match text {
            "carrier" => Some(Self::Carrier),
            "dataset" => Some(Self::Dataset),
            "all-artifacts" => Some(Self::AllArtifacts),
            "identity" => Some(Self::Identity),
            _ => {
                let (kind, key) = text.split_once(':')?;
                match kind {
                    "handle" => Some(Self::Handle(key.to_owned())),
                    "blob-rep" => Some(Self::BlobRep(key.to_owned())),
                    "artifact" => Some(Self::Artifact(key.to_owned())),
                    _ => None,
                }
            }
        }
    }

    /// Parse a `gmeow:flowReadsLane` individual.
    #[must_use]
    pub fn from_lane_iri(iri: &str) -> Option<Self> {
        match iri.strip_prefix(GMEOW)? {
            "laneCarrier" => Some(Self::Carrier),
            "laneDataset" => Some(Self::Dataset),
            "laneAllArtifacts" => Some(Self::AllArtifacts),
            "laneIdentity" => Some(Self::Identity),
            _ => None,
        }
    }
}

impl std::fmt::Display for Read {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Carrier => f.write_str("the whole carrier"),
            Self::Dataset => f.write_str("the dataset"),
            Self::AllArtifacts => f.write_str("every committed byte artifact"),
            Self::Identity => f.write_str("its identity only"),
            Self::Handle(key) => write!(f, "handle <{key}>"),
            Self::BlobRep(rep) => write!(f, "representation blob {rep:?}"),
            Self::Artifact(path) => write!(f, "artifact {path:?}"),
        }
    }
}

/// Whether a logical artifact path is an internal dataflow artifact (not a committed output).
#[must_use]
pub fn is_internal_artifact(path: &str) -> bool {
    path.starts_with(crate::bundle::INTERNAL_ARTIFACT_PREFIX)
}

/// The reads one consumer declares over one producer's product.
pub type ReadSet = BTreeSet<Read>;

/// Whether `declared` permits `access`.
#[must_use]
pub fn permits(declared: &ReadSet, access: &Read) -> bool {
    declared.iter().any(|read| read.covers(access))
}

/// Whether any declared read needs the producer's live carrier.
#[must_use]
pub fn needs_carrier(declared: &ReadSet) -> bool {
    declared.iter().any(Read::needs_carrier)
}

/// The internal `pipeline/` artifacts a read set names. A release drops every internal
/// artifact except those some consumer of the run declares; those are kept through every
/// release of the producer until the run ends.
pub fn internal_artifacts(declared: &ReadSet) -> impl Iterator<Item = &str> {
    declared.iter().filter_map(|read| match read {
        Read::Artifact(path) if is_internal_artifact(path) => Some(path.as_str()),
        _ => None,
    })
}

/// The declared reads of one edge, and what the consumer actually read through it.
#[derive(Debug)]
pub struct EdgeAccess {
    consumer: String,
    producer: String,
    declared: ReadSet,
    observed: Mutex<ReadSet>,
}

impl EdgeAccess {
    /// The access record of `consumer` reading `producer` under `declared`.
    #[must_use]
    pub fn new(consumer: &str, producer: &str, declared: ReadSet) -> Arc<Self> {
        Arc::new(Self {
            consumer: consumer.to_owned(),
            producer: producer.to_owned(),
            declared,
            observed: Mutex::new(ReadSet::new()),
        })
    }

    /// Record one access. The access is always recorded and never refused here: the
    /// stage finishes, and the scheduler then reports every undeclared and every unmade
    /// read of the stage together instead of the first one a run happens to reach.
    pub fn record(&self, access: Read) {
        self.observed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(access);
    }

    /// Whether the declaration permits `access`.
    #[must_use]
    pub fn permits(&self, access: &Read) -> bool {
        permits(&self.declared, access)
    }

    /// The consuming stage.
    #[must_use]
    pub fn consumer(&self) -> &str {
        &self.consumer
    }

    /// The producing stage.
    #[must_use]
    pub fn producer(&self) -> &str {
        &self.producer
    }

    /// The declared read set.
    #[must_use]
    pub const fn declared(&self) -> &ReadSet {
        &self.declared
    }

    /// Everything read through this edge so far.
    #[must_use]
    pub fn observed(&self) -> ReadSet {
        self.observed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The accesses made that the declaration does not permit.
    #[must_use]
    pub fn undeclared(&self) -> ReadSet {
        self.observed()
            .into_iter()
            .filter(|access| !self.permits(access))
            .collect()
    }

    /// Whether the declaration names no data lane: an edge that only orders the two
    /// stages and folds the producer's identity into the consumer's key.
    #[must_use]
    pub fn declares_identity_only(&self) -> bool {
        self.declared.iter().all(|read| *read == Read::Identity)
    }

    /// The row of this edge on a stage receipt, or `None` when the stage declared data
    /// lanes of the producer and read none of them.
    ///
    /// An edge that declares identity only is recorded as read through
    /// [`Read::Identity`]: it has no lane to exercise, so it is never unread.
    #[must_use]
    pub fn receipt_row(&self) -> Option<ReceiptEdgeReads> {
        let mut lanes: ReadSet = self.observed();
        if lanes.is_empty() {
            if !self.declares_identity_only() {
                return None;
            }
            lanes.insert(Read::Identity);
        }
        Some(ReceiptEdgeReads {
            producer: self.producer.clone(),
            lanes: lanes.iter().map(Read::record).collect(),
        })
    }

    /// The declared reads no access exercised. An identity-only declaration reads no
    /// lane, so there is nothing for an access to exercise.
    #[must_use]
    pub fn unread(&self) -> ReadSet {
        let observed = self.observed();
        self.declared
            .iter()
            .filter(|declared| **declared != Read::Identity)
            .filter(|declared| !observed.iter().any(|access| declared.covers(access)))
            .cloned()
            .collect()
    }
}

/// What a run does with a mismatch between declared and recorded reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadPolicy {
    /// A stage that reads what its edges do not declare, or does not read what they
    /// declare, fails the run at its end; its product is still handed to later stages but
    /// is not written to the stage cache. Every production run.
    Enforce,
    /// Reads are recorded and returned in `RunResult::recorded_reads`; no difference is
    /// reported and nothing is refused. Every product is handed
    /// over without releasing its carrier, but the whole-lane artifact accessors still
    /// return only committed artifacts and the internal ones the edge already names, so
    /// an internal artifact a stage reaches only through the whole lane is not
    /// discovered by the recorder and must be named by hand. Only the maintainer command
    /// that writes the read sets a tree's stage bodies make uses it.
    Record,
}

/// The reads of one stage that its dataflow edges do not declare, one line each, each
/// naming the consumer, the producer, the lane and the declaration to add. A stage that
/// failed or panicked part-way is reported by this alone: the reads it never reached are
/// not differences.
#[must_use]
pub fn undeclared_reads(edges: &[Arc<EdgeAccess>]) -> Vec<String> {
    let mut lines = Vec::new();
    for edge in edges {
        for access in edge.undeclared() {
            lines.push(format!(
                "{} read {access} of {} but its dataflow edge does not declare it; declare `{}`",
                edge.consumer,
                edge.producer,
                access.turtle()
            ));
        }
    }
    lines
}

/// The declared-versus-recorded mismatches of one executed stage, one line each.
#[must_use]
pub fn mismatches(edges: &[Arc<EdgeAccess>]) -> Vec<String> {
    let mut lines = undeclared_reads(edges);
    for edge in edges {
        for declared in edge.unread() {
            lines.push(format!(
                "{} declares it reads {declared} of {} and never did; remove `{}` or the edge",
                edge.consumer,
                edge.producer,
                declared.turtle()
            ));
        }
    }
    lines
}

/// The reads a stage receipt records for one executed stage: a row per edge it read
/// through ([`EdgeAccess::receipt_row`]) and whether its product holds an exit the authored
/// pipeline graph does not state ([`holds_unstated_exit`]).
///
/// # Errors
/// A product whose artifact lane cannot be listed.
pub fn receipt_reads(
    stage: &dyn crate::node::Stage,
    product: &crate::node::StageProduct,
    edges: &[Arc<EdgeAccess>],
) -> Result<ReceiptReads, gmeow_errors::Diag> {
    let mut rows: Vec<ReceiptEdgeReads> =
        edges.iter().filter_map(|edge| edge.receipt_row()).collect();
    rows.sort_unstable_by(|a, b| a.producer.cmp(&b.producer));
    Ok(ReceiptReads {
        edges: rows,
        holds_exit: holds_unstated_exit(stage, product)?,
    })
}

/// Whether the product leaves the pipeline by a route the authored pipeline graph cannot
/// state: it holds a committed byte artifact (a path outside the internal `pipeline/`
/// lane), or its stage is a validation gate ([`crate::node::Stage::verdict_gate`]).
///
/// The other exits, an attached named graph and the terminal sink capability, are
/// declarations of the pipeline graph and are read from it.
///
/// # Errors
/// A product whose artifact lane cannot be listed.
pub fn holds_unstated_exit(
    stage: &dyn crate::node::Stage,
    product: &crate::node::StageProduct,
) -> Result<bool, gmeow_errors::Diag> {
    Ok(stage.verdict_gate()
        || product
            .artifact_refs()?
            .keys()
            .any(|path| !is_internal_artifact(path)))
}

/// The report line for `stage`'s product when it is a dead product, or `None`.
///
/// A product is live when some stage of the pipeline declares an edge from it (an
/// ordering edge counts: the dependent's run is decided by it), when it holds an exit the
/// pipeline graph does not state ([`holds_unstated_exit`]), when its stage attaches a
/// named graph the terminal carries, or when its stage is the terminal sink.
/// Anything else is built, held and read by nothing.
///
/// # Errors
/// A product whose artifact lane cannot be listed.
pub fn dead_product(
    stage: &dyn crate::node::Stage,
    product: &crate::node::StageProduct,
    declared_readers: &BTreeSet<&str>,
) -> Result<Option<String>, gmeow_errors::Diag> {
    if declared_readers.contains(stage.id())
        || !stage.attaches_graphs().is_empty()
        || stage
            .capabilities()
            .iter()
            .any(|capability| capability == crate::node::SINK_CAPABILITY)
        || holds_unstated_exit(stage, product)?
    {
        return Ok(None);
    }
    Ok(Some(format!(
        "{} is a dead product: no stage reads it, it holds no committed artifact and it attaches no graph",
        stage.id()
    )))
}

/// The Turtle that declares exactly what was recorded over `edges`, in edge order.
#[must_use]
pub fn observed_turtle(edges: &[Arc<EdgeAccess>]) -> String {
    let mut ordered: Vec<_> = edges.iter().collect();
    ordered
        .sort_unstable_by(|a, b| (a.consumer(), a.producer()).cmp(&(b.consumer(), b.producer())));
    let mut out = String::new();
    for edge in ordered {
        let short = |stage: &str| stage.strip_prefix("stage-").unwrap_or(stage).to_owned();
        out.push_str(&format!(
            "gmeow:pipeline-dataflow-{}-{}\n    a gmeow:BuildDataFlow ;\n    gmeow:buildFlowFrom gmeow:{} ;\n    gmeow:buildFlowTo gmeow:{}",
            short(&edge.consumer),
            short(&edge.producer),
            edge.producer,
            edge.consumer
        ));
        let observed = edge.observed();
        if observed.is_empty() {
            out.push_str(" ;\n    ");
            out.push_str(&Read::Identity.turtle());
        }
        for access in observed {
            out.push_str(" ;\n    ");
            out.push_str(&access.turtle());
        }
        out.push_str(" .\n\n");
    }
    out
}

/// Run the committed-scope pipeline once under [`ReadPolicy::Record`] and return the
/// Turtle that declares exactly what each stage body read through each edge.
///
/// This is how the read sets of the pipeline description are authored and checked
/// against a tree: nothing is refused, every consumed product is handed over without
/// releasing its carrier, and the output is the declaration the stage bodies need, except
/// that an internal artifact a stage reaches only through the whole artifact lane is not
/// discovered (the whole-lane accessors return only committed artifacts and the internal
/// ones the edge already names) and must be named by hand. A stage served from the cache
/// records nothing, so the run uses no stage cache. It writes no output of the pipeline.
///
/// # Errors
/// Any failure of the pipeline run itself.
pub fn record_run(root: &std::path::Path, jobs: usize) -> Result<String, gmeow_errors::Diag> {
    let registry = crate::default_registry();
    let spec = crate::run::spec_for_scope(
        crate::full_spec(),
        crate::run::RunOutputScope::Committed,
        &registry,
    )?;
    let graph = spec.validate()?;
    let bound = crate::bind(&spec, &graph, &registry)?;
    let mut ctx = crate::RunContext::open_uncached(root, jobs);
    ctx.read_policy = ReadPolicy::Record;
    let result = crate::scheduler::run(&graph, &bound, &mut ctx)?;
    let mut out = observed_turtle(&result.recorded_reads);
    out.push_str(&observed_writes(&result.products)?);
    Ok(out)
}

/// What each stage's product carries, as Turtle comment lines: its byte artifacts, typed
/// handles and representation blobs. Read beside the recorded reads, it shows which
/// producer writes each lane a consumer reads.
fn observed_writes(
    products: &std::collections::BTreeMap<String, crate::node::StageProduct>,
) -> Result<String, gmeow_errors::Diag> {
    let mut out = String::from("# What each stage's product carries.\n");
    for (stage, product) in products {
        for path in product.artifact_refs()?.keys() {
            out.push_str(&format!("# {stage} artifact {path:?}\n"));
        }
        let bundle = product.raw_bundle();
        for key in bundle.handles().keys() {
            out.push_str(&format!("# {stage} handle <{key}>\n"));
        }
        let reps: BTreeSet<&str> = bundle
            .lookaside()
            .blobs
            .iter()
            .filter_map(|record| record.representation.as_deref())
            .collect();
        for rep in reps {
            out.push_str(&format!("# {stage} blob-rep {rep:?}\n"));
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "reads.tests.rs"]
mod tests;
