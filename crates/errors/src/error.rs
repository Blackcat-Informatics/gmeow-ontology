// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Diagnostic kinds for the substrate model and its RDF output.
//!
//! Parsing a user/tool-supplied [`Severity`] or
//! [`FindingCategory`] wire label is a HARD
//! failure surface: an unrecognized token has no silent default (no-optionality),
//! so a typo cannot degrade to a wrong severity/category. Each defect is a
//! [`DiagKind`](crate::diag::DiagKind) minted by `define_diag_kind!`, carrying a
//! stable registered [`Code`], a [`Grade`], and staying downcastable off the
//! [`Diag`](crate::diag::Diag) source.

use std::sync::Arc;

use crate::code::Code;
use crate::grade::{Grade, Severity, Standpoint};
use crate::model::FindingCategory;

crate::define_diag_kind! {
    /// An unrecognized diagnostic-severity label. `value` is the offending token
    /// (trimmed); the severity vocabulary has no silent fallback, so an unknown
    /// spelling is a hard fail rather than a degrade to a default severity.
    pub struct UnknownSeverityLabel { value: String }
    code = "errors.model.unknown-severity-label";
    grade = Grade::new(Severity::Error, FindingCategory::ModelingDisciplineViolation, Standpoint::Binding);
    message = "unknown diagnostic severity `{}`; expected error, warning, note, or info", value;
}

crate::define_diag_kind! {
    /// An unrecognized `logic:FindingCategory` wire label. `value` is the
    /// offending token (trimmed); the closed category taxonomy has no silent
    /// fallback, so an unknown spelling is a hard fail.
    pub struct UnknownFindingCategory { value: String }
    code = "errors.model.unknown-finding-category";
    grade = Grade::new(Severity::Error, FindingCategory::ModelingDisciplineViolation, Standpoint::Binding);
    message = "unknown finding category `{}`; expected one of the ten logic:FindingCategory wire values", value;
}

crate::define_diag_kind! {
    /// The destination refused an N-Quads write or flush.
    pub struct NQuadsWriteFailure { cause: Arc<std::io::Error> }
    code = "errors.rdf.nquads-write";
    grade = Grade::new(Severity::Error, FindingCategory::ModelingDisciplineViolation, Standpoint::Binding);
    message = "write N-Quads output: {}", cause;
    failure_class = "https://blackcatinformatics.ca/gmeow/PipelineNQuadsWriteRefused";
    source = failure => Some(failure.cause.as_ref());
}

impl NQuadsWriteFailure {
    /// Report the refusal while preserving its original I/O error.
    #[must_use]
    pub fn diagnostic(cause: std::io::Error) -> crate::Diag {
        crate::Diag::of_kind(Self {
            cause: Arc::new(cause),
        })
    }
}

/// The complete `gmeow-errors` diagnostic-code catalog, in registration
/// order. Every [`DiagKind`](crate::diag::DiagKind) minted here appears once —
/// [`register_all`] seeds them and the collision test proves the code strings are
/// distinct.
pub const ERRORS_DIAG_CODES: &[&str] = &[
    UnknownSeverityLabel::CODE,
    UnknownFindingCategory::CODE,
    NQuadsWriteFailure::CODE,
];

/// Eagerly intern every `gmeow-errors` diagnostic code, seeding the
/// process-wide code registry. Idempotent (each `register()` is a `LazyLock`).
pub fn register_all() -> Vec<Code> {
    vec![
        UnknownSeverityLabel::register(),
        UnknownFindingCategory::register(),
        NQuadsWriteFailure::register(),
    ]
}

#[path = "error.tests.rs"]
#[cfg(test)]
mod tests;
