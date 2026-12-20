// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Shippable-CLI diagnostic kinds.
//!
//! The `gmeow` front door drives the shared `purrdf` RDF pipeline, reads the
//! embedded bundle, and ingests user sources. Each failure surface is a HARD fail
//! (no-optionality) minted as a [`DiagKind`](gmeow_errors::DiagKind) by
//! [`define_diag_kind!`](gmeow_errors::define_diag_kind); the underlying
//! `purrdf`/bundle helpers still report `String`/`Display` errors, whose text is
//! preserved verbatim in the kind's `detail` at the crate boundary.

use gmeow_errors::{FindingCategory, Grade, Severity, Standpoint, define_diag_kind};

define_diag_kind! {
    /// A shared RDF-pipeline step (fold, parse, project, serialize) failed.
    pub struct RdfPipelineFailed { detail: String }
    code = "gmeow-cli.rdf.pipeline-failed";
    grade = Grade::new(Severity::Error, FindingCategory::ModelingDisciplineViolation, Standpoint::Binding);
    message = "{}", detail;
}

define_diag_kind! {
    /// Reading a blob out of the embedded `gmeow.gts` bundle failed.
    pub struct BundleReadFailed { detail: String }
    code = "gmeow-cli.bundle.read-failed";
    grade = Grade::new(Severity::Error, FindingCategory::ModelingDisciplineViolation, Standpoint::Binding);
    message = "{}", detail;
}

define_diag_kind! {
    /// Reading or parsing the user-supplied source (file / stdin / GTS) failed.
    pub struct SourceReadFailed { detail: String }
    code = "gmeow-cli.source.read-failed";
    grade = Grade::new(Severity::Error, FindingCategory::DataShapeViolation, Standpoint::Binding);
    message = "{}", detail;
}

define_diag_kind! {
    /// A projected byte stream was not valid UTF-8 for a text output.
    pub struct OutputEncodingFailed { detail: String }
    code = "gmeow-cli.output.encoding-failed";
    grade = Grade::new(Severity::Error, FindingCategory::DataShapeViolation, Standpoint::Binding);
    message = "{}", detail;
}

define_diag_kind! {
    /// `gmeow describe` could not resolve the query to any bundle term (across all
    /// registered namespaces). The `detail` carries the backend's message, which
    /// includes any near-miss suggestions.
    pub struct DescribeUnresolved { detail: String }
    code = "gmeow-cli.describe.unresolved";
    grade = Grade::new(Severity::Error, FindingCategory::ModelingDisciplineViolation, Standpoint::Binding);
    message = "{}", detail;
}

define_diag_kind! {
    /// `gmeow describe` matched a bare local name in more than one namespace — a
    /// HARD fail (no silent `gmeow:` precedence). The `detail` lists the candidate
    /// CURIEs the caller must disambiguate between.
    pub struct DescribeAmbiguous { detail: String }
    code = "gmeow-cli.describe.ambiguous";
    grade = Grade::new(Severity::Error, FindingCategory::ModelingDisciplineViolation, Standpoint::Binding);
    message = "{}", detail;
}

define_diag_kind! {
    /// A `gmeow hybrid-query --purremb` selection input (a hex identity, an enum code,
    /// or the term kind) was malformed or unknown — a HARD fail (no silent
    /// reinterpretation). The `detail` carries the specific mismatch.
    pub struct PurrembSelectionInvalid { detail: String }
    code = "gmeow-cli.hybrid-query.purremb-selection";
    grade = Grade::new(Severity::Error, FindingCategory::DataShapeViolation, Standpoint::Binding);
    message = "{}", detail;
}

/// A selected consumer-prover operation failed. The structured payload is the
/// operation's exact evidence, never inferred from the human-readable message.
#[derive(Debug)]
pub(crate) struct ProverFailed {
    pub(crate) reason: String,
    pub(crate) detail: String,
    pub(crate) evidence: serde_json::Value,
    pub(crate) cause: Option<Box<dyn std::error::Error + Send + Sync>>,
}

impl std::fmt::Display for ProverFailed {
    /// Render the prover failure summary without flattening its retained evidence.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.detail)
    }
}

impl std::error::Error for ProverFailed {
    /// Expose the preserved upstream diagnostic, when this failure has one.
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.cause
            .as_deref()
            .map(|cause| cause as &dyn std::error::Error)
    }
}

gmeow_errors::impl_diag_kind! {
    ProverFailed;
    code = "gmeow-cli.prove.failed";
    grade = Grade::new(
        Severity::Error,
        FindingCategory::IncompleteCheck,
        Standpoint::Binding,
    );
}

#[path = "error.tests.rs"]
#[cfg(test)]
mod tests;
