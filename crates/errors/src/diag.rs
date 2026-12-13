// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! [`Diag`] — the one content-bound value type: the `?`-propagated error, the
//! ledger finding, a witness node in a provenance DAG, and the log event.
//!
//! `Diag` is a single machine word (`Box<DiagInner>`), so `Result<T, Diag>` costs
//! nothing over `T` beyond the pointer niche. Propagation ergonomics are provided
//! without `anyhow`/`thiserror`:
//!
//! * a single blanket `impl<E: Error + Send + Sync> From<E> for Diag` — **the only
//!   `From`** (the coherence rule). It is legal precisely because `Diag` does *not*
//!   implement [`std::error::Error`]: were it to, this blanket would overlap the
//!   reflexive `impl<T> From<T> for T` that `?` relies on for `Diag -> Diag`. The
//!   crate compiling is itself the proof that `Diag: !Error`.
//! * [`downcast_ref`](Diag::downcast_ref) recovers the original typed error (kept
//!   as the diagnostic's live source), so a [`DiagKind`]'s specific code/grade
//!   survive conversion even though `?` gives the converted diagnostic the
//!   reserved [`foreign_code`](crate::code::foreign_code).
//! * [`ResultExt`] adds `.ctx`/`.with_ctx`/`.at`/`.for_focus`/`.grade` for the `?`
//!   path and `.or_collect` for the push-and-continue path (half of all emission
//!   sites are non-fatal collection, not `?`).
//! * [`diag!`](macro@crate::diag)/[`bail!`](macro@crate::bail)/[`ensure!`](macro@crate::ensure)
//!   capture the emit site via `#[track_caller]`.

use std::error::Error as StdError;
use std::fmt;
use std::num::NonZeroU32;
use std::panic::Location;

use serde::{Deserialize, Serialize};

use crate::code::{self, Code};
use crate::grade::{GateVerdict, Grade, Severity, Standpoint, gate};
use crate::model::{DiagnosticAttribution, FindingCategory, Location as SourceLocation};

/// A handle into the [`DiagLedger`](crate::ledger) arena. Like [`Code`], its
/// numeric value is an in-process handle only and is never serialized — DAG edges
/// are content-addressed by fingerprint at the serialization boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DiagRef(pub(crate) NonZeroU32);

// The arena constructor/accessor are consumed by the ledger's hash-consed arena;
// they live with the handle type they mint.
impl DiagRef {
    /// Construct from a 1-based arena position. Panics (HARD FAIL) on overflow.
    pub(crate) fn from_index(index: usize) -> Self {
        let one_based = u32::try_from(index)
            .ok()
            .and_then(|n| n.checked_add(1))
            .and_then(NonZeroU32::new)
            .expect("diagnostic arena handle space exhausted");
        DiagRef(one_based)
    }

    /// The 0-based arena index this handle points at.
    pub(crate) fn index(self) -> usize {
        self.0.get() as usize - 1
    }
}

/// A pipeline stage identifier. Diagnostics attached on the carrier path are
/// stamped with the stage that produced them (pin-on-attach).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct StageId(pub String);

impl StageId {
    pub fn new(id: impl Into<String>) -> Self {
        StageId(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for StageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The sub-statement role a diagnostic anchors to inside a quad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TermRole {
    Subject,
    Predicate,
    Object,
    Graph,
}

/// The offending focus node (an IRI / blank-node label / lexical key).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Focus(pub String);

/// A structured `observed`/`expected` value carried beside the message, so a
/// consumer can compare values without parsing prose.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Slot {
    pub lexical: String,
    pub datatype: Option<String>,
}

impl Slot {
    pub fn new(lexical: impl Into<String>) -> Self {
        Slot {
            lexical: lexical.into(),
            datatype: None,
        }
    }
    pub fn typed(lexical: impl Into<String>, datatype: impl Into<String>) -> Self {
        Slot {
            lexical: lexical.into(),
            datatype: Some(datatype.into()),
        }
    }
}

/// A secondary, labelled span — Rust-compiler-style multi-label diagnostics
/// ("defined here", "first use there"). LSP `publishDiagnostics` and
/// `gmeow explain` render these alongside the primary source context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    pub location: SourceLocation,
    pub text: String,
}

/// A standpoint-bearing piece of advice attached to a diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Advice {
    pub standpoint: Standpoint,
    pub text: String,
    pub help_uri: Option<String>,
}

/// The modality of per-term usage guidance projected onto a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuidanceModality {
    HowToUse,
    UseWhen,
    AvoidWhen,
}

impl GuidanceModality {
    /// The human-readable label prefix the CLI/HTML surfaces render beside the
    /// guidance text (e.g. `"  ↳ how to use: <text>"`).
    pub fn label(self) -> &'static str {
        match self {
            Self::HowToUse => "how to use",
            Self::UseWhen => "use when",
            Self::AvoidWhen => "avoid when",
        }
    }

    /// The local name of the matching `gmeow:finding*` RDF predicate this
    /// modality projects to, mirroring the `gmeow:` DSL vocabulary
    /// (`gmeow:findingHowToUse` / `gmeow:findingUseWhen` / `gmeow:findingAvoidWhen`).
    pub fn predicate_local(self) -> &'static str {
        match self {
            Self::HowToUse => "findingHowToUse",
            Self::UseWhen => "findingUseWhen",
            Self::AvoidWhen => "findingAvoidWhen",
        }
    }

    /// The pinned SARIF `properties` key this modality projects to — part of the
    /// sorted, deterministic `gmeow.*` property key schema.
    pub fn sarif_key(self) -> &'static str {
        match self {
            Self::HowToUse => "gmeow.howToUse",
            Self::UseWhen => "gmeow.useWhen",
            Self::AvoidWhen => "gmeow.avoidWhen",
        }
    }
}

/// Where a guidance claim's governing term came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuidanceSource {
    RuleGoverningTerm,
    DocumentedTerm,
}

/// One per-term usage-guidance claim projected verbatim from the bundle
/// documentation graph — NEVER fabricated at render time; honest absence
/// (a finding whose terms author none carries no Guidance).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guidance {
    pub modality: GuidanceModality,
    pub source: GuidanceSource,
    pub term_iri: String,
    pub text: String,
    pub standpoint: Standpoint,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help_uri: Option<String>,
}

/// A source region a mechanical edit touches — the SARIF `region` /
/// `deletedRegion` coordinates (1-based). Every coordinate is a genuine partial
/// function: a whole-line replacement carries no column, an insertion carries a
/// zero-width region. Absent coordinates are simply omitted from the projection.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Region {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_column: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_column: Option<u32>,
}

impl Region {
    /// Whether the region carries at least one coordinate (an all-`None` region
    /// projects to nothing).
    pub fn is_empty(&self) -> bool {
        self.start_line.is_none()
            && self.start_column.is_none()
            && self.end_line.is_none()
            && self.end_column.is_none()
    }
}

/// A concrete, mechanical edit a remediation can carry — enough to express one
/// SARIF `artifactChanges` entry: the repo-relative artifact to edit, the region
/// it touches, and the replacement text. This is the *mechanical* half of a
/// [`Remediation`]; most rules carry prose guidance only and leave it `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactChange {
    /// The repo-relative artifact URI the edit applies to (SARIF
    /// `artifactLocation.uri` — must be repo-relative, like every result
    /// location).
    pub artifact_uri: String,
    /// The region the edit deletes/replaces.
    pub region: Region,
    /// The text inserted in place of the region.
    pub replacement: String,
}

/// A standpoint-bearing *remediation*: the registry-authored "how to fix this"
/// guidance projected onto a finding (`gmeow:findingRemediation`). Unlike a plain
/// [`Advice`] suggestion, a remediation can carry a concrete [`ArtifactChange`]
/// that becomes a SARIF `fix` with `artifactChanges`. The `artifact_change` is a
/// genuine partial function — most rules have prose guidance but no mechanical
/// edit — not degraded optionality.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remediation {
    pub text: String,
    pub standpoint: Standpoint,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help_uri: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artifact_change: Option<ArtifactChange>,
}

impl Remediation {
    /// A prose-only remediation at the given standpoint (no help URI, no edit).
    pub fn new(text: impl Into<String>, standpoint: Standpoint) -> Self {
        Remediation {
            text: text.into(),
            standpoint,
            help_uri: None,
            artifact_change: None,
        }
    }

    /// Attach a mechanical [`ArtifactChange`] (the SARIF-fix edit).
    pub fn with_artifact_change(mut self, change: ArtifactChange) -> Self {
        self.artifact_change = Some(change);
        self
    }

    /// Attach an outward help URI.
    pub fn with_help_uri(mut self, uri: impl Into<String>) -> Self {
        self.help_uri = Some(uri.into());
        self
    }
}

/// The fingerprint *anchor* of a diagnostic — the stable identity coordinates.
/// Fingerprints key on `(code, category, this anchor, focus)`, never on the
/// message or context frames.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SourceContext {
    pub location: SourceLocation,
    /// Named graph identity. The native type guarantees an absolute IRI;
    /// it is never used to resolve or normalize source terms.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::source_graph"
    )]
    pub graph: Option<purrdf_core::BaseIri>,
    pub focus: Option<Focus>,
    pub term_role: Option<TermRole>,
    /// Digest of the typed PurRDF loss occurrence carried by a projection witness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loss_occurrence: Option<String>,
}

impl SourceContext {
    /// Whether this context names a *genuine* source position — a non-empty path,
    /// a named graph, a GTS wire coordinate, a logical anchor (e.g. a SHACL
    /// finding's focus-node IRI, which rides in
    /// `location.logical`), OR a focus node — as opposed to the empty/default anchor
    /// every locationless finding collapses onto. This is the guard the
    /// cross-node-glut meta-rule joins on: only a non-trivial anchor is typed
    /// `gmeow:NonTrivialAnchor`, so the glut join never fires on the shared default
    /// anchor of locationless findings (`gmeow:NonTrivialAnchor` doctrine). Because
    /// the anchor fingerprint keys on `logical` (see `DiagFingerprint::anchor`), a
    /// finding located solely by `logical` IS a genuine, joinable anchor and must
    /// not be excluded here.
    pub fn is_non_trivial(&self) -> bool {
        self.location.path.as_deref().is_some_and(|p| !p.is_empty())
            || self
                .location
                .logical
                .as_deref()
                .is_some_and(|l| !l.is_empty())
            || self.focus.as_ref().is_some_and(|f| !f.0.is_empty())
            || self.graph.is_some()
            || self.location.gts_term_id.is_some()
            || self.location.gts_quad_index.is_some()
            || self.location.gts_reifier_id.is_some()
            || self.location.gts_frame_index.is_some()
            || self.location.gts_segment_index.is_some()
    }
}

/// One `.ctx`/`.with_ctx` frame, innermost first, each stamped with the Rust
/// call site that added it.
#[derive(Debug, Clone)]
pub struct ContextFrame {
    pub label: String,
    pub at: &'static Location<'static>,
}

/// The ambient pipeline locus a diagnostic was emitted from: the Rust emit site
/// (always), plus the scheduler-stamped stage once it is folded onto the carrier
/// (filled at attach time).
#[derive(Debug, Clone)]
pub struct PipelineLocus {
    pub emitted_at: &'static Location<'static>,
    pub stage: Option<StageId>,
}

impl PipelineLocus {
    #[track_caller]
    pub fn here() -> Self {
        PipelineLocus {
            emitted_at: Location::caller(),
            stage: None,
        }
    }
}

/// A domain error type that opts into a stable [`Code`] and a default [`Grade`]
/// and can be recovered from a [`Diag`] by [`downcast_ref`](Diag::downcast_ref).
pub trait DiagKind: StdError + Send + Sync + 'static {
    /// The registered code for this kind.
    fn code(&self) -> Code;
    /// The default grade. Override to change severity/category/standpoint.
    fn grade(&self) -> Grade {
        Grade::new(
            Severity::Error,
            FindingCategory::ModelingDisciplineViolation,
            Standpoint::Binding,
        )
    }
    /// The ontology failure-class IRI this kind is the Rust PRODUCER of — the
    /// `gmeow:enforcesFailureClass` individual a raised diagnostic instantiates.
    ///
    /// `None` is the honest default: most kinds name a defect the ontology has
    /// not (yet) minted a typed failure class for, and inventing an IRI for them
    /// would be a second source of truth. A kind that DOES declare one is bound
    /// to it bijectively — the repo-static bijection gate proves the IRI resolves
    /// to a real failure-class individual and that no such individual is left
    /// without a producer, so the annotation can never drift into decoration.
    fn failure_class(&self) -> Option<&'static str> {
        None
    }
}

/// The boxed payload behind the one-word [`Diag`].
#[derive(Debug)]
pub struct DiagInner {
    pub grade: Grade,
    pub code: Code,
    pub message: String,
    /// `.ctx` frames, innermost first.
    pub context: Vec<ContextFrame>,
    /// DAG antecedents — handles into the ledger arena (resolved through the
    /// ledger, never walked from the live `Diag` alone).
    pub antecedents: Vec<DiagRef>,
    /// The live `dyn Error` source chain — kept in-process only and flattened to
    /// structured frames exactly once, at the serialization boundary.
    pub source: Option<Box<dyn StdError + Send + Sync + 'static>>,
    pub source_ctx: SourceContext,
    pub attributions: Vec<DiagnosticAttribution>,
    pub advice: Vec<Advice>,
    /// registry-authored remediations (the "how to fix" payload projected as
    /// `gmeow:findingRemediation` and rendered into SARIF `fixes`).
    pub remediation: Vec<Remediation>,
    /// Per-term usage guidance (howToUse/useWhen/avoidWhen) joined from the bundle
    /// documentation graph — projected onto
    /// [`Finding::guidance`](crate::model::Finding), never fabricated at render
    /// time.
    pub guidance: Vec<Guidance>,
    /// The logic-world quad-reifier IRIs this diagnostic's verdict derives FROM
    /// (`gmeow:findingDerivedFromQuad`) — the explain-skeleton cited IRIs of the
    /// reasoned quads that fired. Empty for a non-reasoned diagnostic.
    pub derived_from_quads: Vec<String>,
    /// Actual IRI-typed evidence terms, distinct from quad-reifier provenance.
    pub cited_iris: Vec<String>,
    pub labels: Vec<Label>,
    pub tags: Vec<String>,
    /// The DOCUMENTED ontology terms this diagnostic structurally concerns (a SHACL
    /// violation's constrained `sh:path` property, etc.) — payload, NOT an identity
    /// field, projected onto [`Finding::documented_terms`](crate::model::Finding)
    /// for the docs per-term "Diagnostics you might hit" join.
    pub documented_terms: Vec<String>,
    /// The TYPED conformance-failure class this diagnostic instantiates — the IRI the
    /// violated law declares through `gmeow:enforcesFailureClass`. Payload, NOT an
    /// identity field (the code + anchor already fix the content address), projected
    /// onto [`Finding::failure_class`](crate::model::Finding).
    pub failure_class: Option<String>,
    pub observed: Option<Slot>,
    pub expected: Option<Slot>,
    pub locus: PipelineLocus,
}

/// The one content-bound diagnostic value. One machine word wide.
///
/// Deliberately does **not** implement [`std::error::Error`] (see the module
/// docs) nor `serde::Serialize` (only the lowered
/// [`DiagNode`](crate::ledger::DiagNode) is serializable).
pub struct Diag(Box<DiagInner>);

/// Keep a complete diagnostic inside a standard error chain without flattening
/// its code, grade, context or original typed source. Display includes its full
/// diagnostic context; the owned value remains available for structured inspection.
#[derive(Debug)]
pub struct PreservedDiagnostic(
    /// The complete original diagnostic and its live typed source.
    pub Diag,
);

impl fmt::Display for PreservedDiagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:#}", self.0)
    }
}

impl StdError for PreservedDiagnostic {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        self.0
            .inner()
            .source
            .as_deref()
            .map(|source| source as &dyn StdError)
    }
}

impl Diag {
    /// Build a binding-grade modeling error with a registered diagnostic code.
    #[track_caller]
    #[must_use]
    pub fn modeling_error(code: &str, message: impl Into<String>) -> Self {
        Self::new(
            code::register_code(code),
            Grade::new(
                Severity::Error,
                FindingCategory::ModelingDisciplineViolation,
                Standpoint::Binding,
            ),
            message,
        )
    }

    /// Build a diagnostic from an explicit registered code, grade, and message.
    #[track_caller]
    pub fn new(code: Code, grade: Grade, message: impl Into<String>) -> Self {
        Diag(Box::new(DiagInner {
            grade,
            code,
            message: message.into(),
            context: Vec::new(),
            antecedents: Vec::new(),
            source: None,
            source_ctx: SourceContext::default(),
            attributions: Vec::new(),
            advice: Vec::new(),
            remediation: Vec::new(),
            guidance: Vec::new(),
            derived_from_quads: Vec::new(),
            cited_iris: Vec::new(),
            labels: Vec::new(),
            tags: Vec::new(),
            documented_terms: Vec::new(),
            failure_class: None,
            observed: None,
            expected: None,
            locus: PipelineLocus::here(),
        }))
    }

    /// Build a diagnostic from a [`DiagKind`], preserving its code, grade and
    /// declared failure class, with the typed value downcastable off the source.
    #[track_caller]
    pub fn of_kind<K: DiagKind>(kind: K) -> Self {
        let code = kind.code();
        let grade = kind.grade();
        let failure_class = kind.failure_class().map(str::to_owned);
        let message = kind.to_string();
        let mut diag = Diag::new(code, grade, message).with_source(kind);
        diag.0.failure_class = failure_class;
        diag
    }

    /// Build a NON-GATING **note** — general-purpose chatter that narrates a run's
    /// progress. It carries the [`FindingCategory::Transient`] chatter kind at
    /// [`Severity::Note`] from an [`Standpoint::Advisory`] stance, so it can never
    /// reach the gate.
    #[track_caller]
    pub fn note(code: Code, message: impl Into<String>) -> Self {
        Diag::new(
            code,
            Grade::new(
                Severity::Note,
                FindingCategory::Transient,
                Standpoint::Advisory,
            ),
            message,
        )
    }

    /// Build a NON-GATING **info** witness — the lowest-severity chatter. It
    /// carries the [`FindingCategory::Transient`] chatter kind at [`Severity::Info`]
    /// from an [`Standpoint::Advisory`] stance, so it can never reach the gate.
    #[track_caller]
    pub fn info(code: Code, message: impl Into<String>) -> Self {
        Diag::new(
            code,
            Grade::new(
                Severity::Info,
                FindingCategory::Transient,
                Standpoint::Advisory,
            ),
            message,
        )
    }

    pub fn code(&self) -> Code {
        self.0.code
    }
    pub fn grade(&self) -> Grade {
        self.0.grade
    }
    /// The gate verdict for this diagnostic, via the single policy morphism.
    pub fn gate(&self) -> GateVerdict {
        gate(self.0.grade)
    }
    pub fn message(&self) -> &str {
        &self.0.message
    }
    pub fn emitted_at(&self) -> &'static Location<'static> {
        self.0.locus.emitted_at
    }
    pub fn inner(&self) -> &DiagInner {
        &self.0
    }
    pub fn inner_mut(&mut self) -> &mut DiagInner {
        &mut self.0
    }

    /// Recover the original typed error kept as this diagnostic's source.
    pub fn downcast_ref<T: StdError + 'static>(&self) -> Option<&T> {
        self.0.source.as_ref().and_then(|e| e.downcast_ref::<T>())
    }

    /// Whether this diagnostic's source is a `T`.
    pub fn is<T: StdError + 'static>(&self) -> bool {
        self.downcast_ref::<T>().is_some()
    }

    // --- builders (the sole mutation surface) --------------------------------

    /// Retain an operation's original typed cause until ledger lowering. The
    /// diagnostic's domain code, grade and observation remain unchanged.
    /// Replacing an existing causal chain is an invariant violation.
    pub fn with_source(mut self, source: impl StdError + Send + Sync + 'static) -> Self {
        assert!(
            self.0.source.is_none(),
            "diagnostic source must not replace an existing causal chain"
        );
        self.0.source = Some(Box::new(source));
        self
    }

    #[track_caller]
    pub fn with_context(mut self, label: impl Into<String>) -> Self {
        self.0.context.push(ContextFrame {
            label: label.into(),
            at: Location::caller(),
        });
        self
    }
    pub fn with_focus(mut self, focus: impl Into<String>) -> Self {
        self.0.source_ctx.focus = Some(Focus(focus.into()));
        self
    }
    pub(crate) fn with_loss_occurrence(mut self, digest: String) -> Self {
        self.0.source_ctx.loss_occurrence = Some(digest);
        self
    }
    /// Retain the original named graph as a typed source-identity coordinate.
    pub fn with_graph(mut self, graph: purrdf_core::BaseIri) -> Self {
        self.0.source_ctx.graph = Some(graph);
        self
    }
    pub fn with_term_role(mut self, role: TermRole) -> Self {
        self.0.source_ctx.term_role = Some(role);
        self
    }
    pub fn with_location(mut self, location: SourceLocation) -> Self {
        self.0.source_ctx.location = location;
        self
    }
    pub fn with_grade(mut self, grade: Grade) -> Self {
        self.0.grade = grade;
        self
    }
    pub fn with_tag(mut self, tag: impl Into<String>) -> Self {
        self.0.tags.push(tag.into());
        self
    }
    pub fn with_advice(mut self, advice: Advice) -> Self {
        self.0.advice.push(advice);
        self
    }
    /// Attach a registry-authored [`Remediation`] (the "how to fix" payload).
    pub fn with_remediation(mut self, remediation: Remediation) -> Self {
        self.0.remediation.push(remediation);
        self
    }
    /// Attach a per-term [`Guidance`] claim (howToUse/useWhen/avoidWhen), joined
    /// from the bundle documentation graph.
    pub fn with_guidance(mut self, guidance: Guidance) -> Self {
        self.0.guidance.push(guidance);
        self
    }
    /// Attach the quad-reifier IRIs (`gmeow:findingDerivedFromQuad`) this
    /// diagnostic's verdict derives from — the explain-skeleton citations of the
    /// reasoned quads that fired.
    pub fn with_derived_from_quads(
        mut self,
        quads: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.0
            .derived_from_quads
            .extend(quads.into_iter().map(Into::into));
        self
    }
    pub fn with_label(mut self, label: Label) -> Self {
        self.0.labels.push(label);
        self
    }
    /// Carry citations obtained from typed IRI bindings, never from rendered prose.
    pub fn with_cited_iris(mut self, iris: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.0.cited_iris.extend(iris.into_iter().map(Into::into));
        self
    }
    pub fn with_observed(mut self, slot: Slot) -> Self {
        self.0.observed = Some(slot);
        self
    }
    /// Attribute this diagnostic to a DOCUMENTED ontology term it structurally
    /// concerns (e.g. a SHACL violation's constrained `sh:path` property). Payload,
    /// never an identity field, so attributing a witness never perturbs its content
    /// address; projected onto [`Finding::documented_terms`](crate::model::Finding).
    pub fn with_documented_term(mut self, term_iri: impl Into<String>) -> Self {
        self.0.documented_terms.push(term_iri.into());
        self
    }
    /// Name the TYPED conformance-failure class this diagnostic instantiates — the
    /// IRI the violated law declares through `gmeow:enforcesFailureClass`. Payload,
    /// never an identity field, so naming the class never perturbs the witness's
    /// content address; projected onto
    /// [`Finding::failure_class`](crate::model::Finding).
    pub fn with_failure_class(mut self, class_iri: impl Into<String>) -> Self {
        self.0.failure_class = Some(class_iri.into());
        self
    }
    pub fn with_expected(mut self, slot: Slot) -> Self {
        self.0.expected = Some(slot);
        self
    }
    pub fn with_attribution(mut self, attribution: DiagnosticAttribution) -> Self {
        self.0.attributions.push(attribution);
        self
    }
    pub fn with_antecedents(mut self, antecedents: impl IntoIterator<Item = DiagRef>) -> Self {
        self.0.antecedents.extend(antecedents);
        self
    }
    /// Set the scheduler-stamped stage (used at carrier attach time).
    pub fn with_locus(mut self, stage: StageId) -> Self {
        self.0.locus.stage = Some(stage);
        self
    }
}

/// A conversion from any `std::error::Error` into a diagnostic. THIS IS THE ONLY
/// `From` impl for `Diag` (the coherence rule); all other constructions go
/// through the named builders above. The converted error is kept live as the
/// source so it stays downcastable.
impl<E: StdError + Send + Sync + 'static> From<E> for Diag {
    #[track_caller]
    fn from(err: E) -> Self {
        let message = err.to_string();
        Diag::new(
            code::foreign_code(),
            Grade::new(
                Severity::Error,
                FindingCategory::ModelingDisciplineViolation,
                Standpoint::Binding,
            ),
            message,
        )
        .with_source(err)
    }
}

impl fmt::Debug for Diag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl fmt::Display for Diag {
    /// `{}` prints the head message; `{:#}` walks the context frames (outermost
    /// in) and the live `dyn Error` source chain. The DAG antecedents are walked
    /// through the ledger, which owns the arena, not from the live value.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.message)?;
        if f.alternate() {
            for frame in self.0.context.iter().rev() {
                write!(f, "\n  in {}", frame.label)?;
            }
            let mut source = self.0.source.as_ref().map(|b| b.as_ref() as &dyn StdError);
            while let Some(err) = source {
                write!(f, "\n  caused by: {err}")?;
                source = err.source();
            }
        }
        Ok(())
    }
}

// --- propagation ergonomics ---------------------------------------------------

/// Anything a non-fatal diagnostic can be collected into (the push-and-continue
/// sink). A plain `Vec<Diag>` is a sink; the [`DiagLedger`](crate::ledger) is the
/// production sink that also stamps stage attribution.
pub trait DiagSink {
    fn collect(&mut self, diag: Diag);
}

impl DiagSink for Vec<Diag> {
    fn collect(&mut self, diag: Diag) {
        self.push(diag);
    }
}

/// Ergonomic combinators over `Result<T, E: Into<Diag>>`.
pub trait ResultExt<T> {
    /// Add a context frame.
    fn ctx(self, label: impl Into<String>) -> Result<T, Diag>;
    /// Add a lazily-computed context frame (only built on the error path).
    fn with_ctx<F, S>(self, f: F) -> Result<T, Diag>
    where
        F: FnOnce() -> S,
        S: Into<String>;
    /// Attach a source location.
    fn at(self, location: SourceLocation) -> Result<T, Diag>;
    /// Attach an offending focus node.
    fn for_focus(self, focus: impl Into<String>) -> Result<T, Diag>;
    /// Override the grade.
    fn grade(self, grade: Grade) -> Result<T, Diag>;
    /// The push-and-continue seam: on `Err`, collect the diagnostic into `sink`
    /// and return `None`; on `Ok`, return `Some(value)`. Symmetric to `?` but
    /// non-fatal.
    fn or_collect<S: DiagSink>(self, sink: &mut S) -> Option<T>;
}

impl<T, E: Into<Diag>> ResultExt<T> for Result<T, E> {
    #[track_caller]
    fn ctx(self, label: impl Into<String>) -> Result<T, Diag> {
        self.map_err(|e| e.into().with_context(label))
    }
    #[track_caller]
    fn with_ctx<F, S>(self, f: F) -> Result<T, Diag>
    where
        F: FnOnce() -> S,
        S: Into<String>,
    {
        self.map_err(|e| e.into().with_context(f()))
    }
    #[track_caller]
    fn at(self, location: SourceLocation) -> Result<T, Diag> {
        self.map_err(|e| e.into().with_location(location))
    }
    #[track_caller]
    fn for_focus(self, focus: impl Into<String>) -> Result<T, Diag> {
        self.map_err(|e| e.into().with_focus(focus))
    }
    #[track_caller]
    fn grade(self, grade: Grade) -> Result<T, Diag> {
        self.map_err(|e| e.into().with_grade(grade))
    }
    fn or_collect<S: DiagSink>(self, sink: &mut S) -> Option<T> {
        match self {
            Ok(value) => Some(value),
            Err(e) => {
                sink.collect(e.into());
                None
            }
        }
    }
}

/// Collect every `Ok` from an iterator of results, pushing each `Err`'s
/// diagnostic into `sink` and continuing — the batch form of
/// [`ResultExt::or_collect`].
pub trait ResultIterExt<T> {
    fn collect_all<S: DiagSink>(self, sink: &mut S) -> Vec<T>;
}

impl<T, E, I> ResultIterExt<T> for I
where
    E: Into<Diag>,
    I: IntoIterator<Item = Result<T, E>>,
{
    fn collect_all<S: DiagSink>(self, sink: &mut S) -> Vec<T> {
        let mut out = Vec::new();
        for item in self {
            if let Some(value) = item.or_collect(sink) {
                out.push(value);
            }
        }
        out
    }
}

// --- macros -------------------------------------------------------------------

/// Build a [`Diag`] from a registered code and a formatted message.
///
/// `diag!(code, "message {x}")` — `code` is a registered [`Code`]; the format
/// arguments follow. The emit site is captured via `#[track_caller]`.
#[macro_export]
macro_rules! diag {
    ($code:expr, $($arg:tt)+) => {
        $crate::diag::Diag::new(
            $code,
            $crate::grade::Grade::new(
                $crate::grade::Severity::Error,
                $crate::model::FindingCategory::ModelingDisciplineViolation,
                $crate::grade::Standpoint::Binding,
            ),
            ::std::format!($($arg)+),
        )
    };
}

/// Return early with a [`Diag`]: `bail!(code, "message {x}")` or `bail!(kind)`.
#[macro_export]
macro_rules! bail {
    ($code:expr, $($arg:tt)+) => {
        return ::core::result::Result::Err($crate::diag!($code, $($arg)+))
    };
    ($kind:expr) => {
        return ::core::result::Result::Err($crate::diag::Diag::of_kind($kind))
    };
}

/// Bail with a [`Diag`] unless a condition holds:
/// `ensure!(cond, code, "message {x}")`.
#[macro_export]
macro_rules! ensure {
    ($cond:expr, $code:expr, $($arg:tt)+) => {
        if !($cond) {
            $crate::bail!($code, $($arg)+);
        }
    };
}

/// Define a domain error type that is a [`DiagKind`] in one place — the
/// mechanical-conversion seam the downstream error-enum migrations build on.
///
/// It generates the struct, its `Display` (from a positional format string over
/// the fields — positional `{}` is used, not implicit `{field}` capture, because
/// the latter does not work through a macro metavariable), its
/// [`std::error::Error`] impl, and its [`DiagKind`] impl, and it registers the
/// code lazily-once via a `LazyLock`. Each type also gets an associated
/// `register()` for eager startup seeding and a `CODE` string constant.
///
/// ```ignore
/// define_diag_kind! {
///     /// No stage implementation is registered under `impl_key`.
///     pub struct UnknownStageImpl { stage: String, impl_key: String }
///     code = "pipeline.unknown-stage-impl";
///     grade = Grade::new(Severity::Error, FindingCategory::ModelingDisciplineViolation, Standpoint::Binding);
///     message = "no impl `{}` for stage `{}`", impl_key, stage;
/// }
/// ```
///
/// # Binding a kind to its ontology failure class
///
/// An OPTIONAL trailing `failure_class = "<IRI>";` clause binds the kind to the
/// `gmeow:enforcesFailureClass` individual it produces, generating a
/// `FAILURE_CLASS: Option<&'static str>` constant and the matching
/// [`DiagKind::failure_class`](crate::diag::DiagKind::failure_class) accessor.
/// Omitting it yields `None` — the default, and the only honest answer for a kind
/// whose defect the ontology names no failure class for.
///
/// ```ignore
/// define_diag_kind! {
///     /// A blob rep the payload-schema registry does not know.
///     pub struct MediumUnknownSchema { message: String }
///     code = "pipeline.medium.unknown-schema";
///     grade = Grade::new(Severity::Error, FindingCategory::ModelingDisciplineViolation, Standpoint::Binding);
///     message = "unknown payload schema: {}", message;
///     failure_class = "https://blackcatinformatics.ca/gmeow/MediumUnknownSchema";
/// }
/// ```
///
/// An optional `source = kind => expression;` clause supplies the original
/// typed cause through `std::error::Error::source`. The expression borrows the
/// generated kind as `kind` and returns an optional error reference.
///
/// A leading `native_cause;` marker on a single-`String`-field declaration adds
/// an optional shared native error cause, with `new` and `caused_by` constructors.
/// It retains the original cause through `Error::source`.
#[macro_export]
macro_rules! define_diag_kind {
    (
        native_cause;
        $(#[$meta:meta])*
        $vis:vis struct $name:ident { $field:ident : String $(,)? }
        code = $code:literal;
        grade = $grade:expr;
        message = $msg:literal $(, $marg:ident)* $(,)?;
        $(failure_class = $failure_class:literal;)?
    ) => {
        $crate::impl_diag_kind! {
            @define
            $(#[$meta])*
            $vis struct $name {
                $field: ::std::string::String,
                cause: ::std::option::Option<
                    ::std::sync::Arc<dyn ::std::error::Error + ::std::marker::Send + ::std::marker::Sync>
                >
            }
            code = $code;
            grade = $grade;
            message = $msg $(, $marg)*;
            $(failure_class = $failure_class;)?
            source = failure => failure.cause.as_deref()
                .map(|cause| cause as &(dyn ::std::error::Error + 'static));
        }

        impl $name {
            /// Describe a refusal with no lower native error cause.
            pub fn new($field: ::std::string::String) -> Self {
                Self {
                    $field,
                    cause: ::std::option::Option::None,
                }
            }

            /// Retain a native cause beneath this downcastable diagnostic kind.
            pub fn caused_by(
                $field: ::std::string::String,
                cause: impl ::std::error::Error + ::std::marker::Send + ::std::marker::Sync + 'static,
            ) -> Self {
                Self {
                    $field,
                    cause: ::std::option::Option::Some(::std::sync::Arc::new(cause)),
                }
            }
        }
    };
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident { $( $field:ident : $fty:ty ),* $(,)? }
        code = $code:literal;
        grade = $grade:expr;
        message = $msg:literal $(, $marg:ident)* $(,)?;
        $(failure_class = $failure_class:literal;)?
        $(source = $source_self:ident => $source:expr;)?
    ) => {
        $crate::impl_diag_kind! {
            @define
            $(#[$meta])*
            $vis struct $name { $( $field: $fty ),* }
            code = $code;
            grade = $grade;
            message = $msg $(, $marg)*;
            $(failure_class = $failure_class;)?
            $(source = $source_self => $source;)?
        }
    };
}

/// Bind an existing diagnostic payload to its registered code and grade.
///
/// This is the same registration authority used by [`define_diag_kind!`]. Use it
/// when a payload owns non-cloneable evidence or a custom display/source chain;
/// it does not replace those implementations or flatten their causes.
///
/// The internal `@define` arm serves `define_diag_kind!`; production declarations
/// use the public authoring forms with literal diagnostic codes.
#[macro_export]
macro_rules! impl_diag_kind {
    (
        @define
        $(#[$meta:meta])*
        $vis:vis struct $name:ident { $( $field:ident : $fty:ty ),* $(,)? }
        code = $code:literal;
        grade = $grade:expr;
        message = $msg:literal $(, $marg:ident)* $(,)?;
        $(failure_class = $failure_class:literal;)?
        $(source = $source_self:ident => $source:expr;)?
    ) => {
        $(#[$meta])*
        #[derive(::std::fmt::Debug, ::std::clone::Clone)]
        $vis struct $name {
            $( pub $field: $fty ),*
        }

        $crate::impl_diag_kind! {
            $name;
            code = $code;
            grade = $grade;
            $(failure_class = $failure_class;)?
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                let Self { $( $field ),* } = self;
                $( let _ = &$field; )*
                ::std::write!(f, $msg $(, $marg)*)
            }
        }

        impl ::std::error::Error for $name {
            $(fn source(&self) -> ::core::option::Option<&(dyn ::std::error::Error + 'static)> {
                let $source_self = self;
                $source
            })?
        }
    };
    (
        $name:ty;
        code = $code:literal;
        grade = $grade:expr;
        $(failure_class = $failure_class:literal;)?
    ) => {
        impl $name {
            /// This kind's registered code string. (Not every caller reads it;
            /// generated API items carry `allow(dead_code)`.)
            #[allow(dead_code)]
            pub const CODE: &'static str = $code;

            /// The ontology failure-class IRI this kind produces, or `None` when
            /// the kind declares no `failure_class` clause. Materialized as a
            /// CONSTANT (not merely a trait method) so a static census can read it
            /// off the source without instantiating the kind.
            #[allow(dead_code)]
            pub const FAILURE_CLASS: ::core::option::Option<&'static str> = {
                #[allow(unused_mut, unused_assignments)]
                let mut declared: ::core::option::Option<&'static str> =
                    ::core::option::Option::None;
                $( declared = ::core::option::Option::Some($failure_class); )?
                declared
            };

            /// The registered [`Code`](crate::code::Code) handle for this kind,
            /// interned once on first use (idempotent). Call eagerly at startup
            /// to seed the registry before any `intern`.
            pub fn register() -> $crate::code::Code {
                static CODE: ::std::sync::LazyLock<$crate::code::Code> =
                    ::std::sync::LazyLock::new(|| $crate::code::register_code($code));
                *CODE
            }
        }

        impl $crate::diag::DiagKind for $name {
            /// Reuse the payload's single interned registration handle.
            fn code(&self) -> $crate::code::Code {
                Self::register()
            }
            /// Return the declared grade without inspecting or consuming the evidence.
            fn grade(&self) -> $crate::grade::Grade {
                $grade
            }
            /// Expose the declared ontology failure class without constructing a payload.
            fn failure_class(&self) -> ::core::option::Option<&'static str> {
                Self::FAILURE_CLASS
            }
        }
    };
}

#[path = "diag.tests.rs"]
#[cfg(test)]
mod tests;
